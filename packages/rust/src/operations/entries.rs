use laravel::axum::body::Body;
use laravel::axum::http::HeaderMap;
use serde_json::{Value, json};

use crate::access::caller::Caller;
use crate::content::change::Adding;
use crate::content::content_type::ContentType;
use crate::content::embed;
use crate::content::filter::parse_where;
use crate::content::listing::{DEFAULT_DEPTH, Pagination, parse_depth, parse_sort};
use crate::content::locale::requested_locale;
use crate::content::owner::Owner;
use crate::content::refusal::Refusal;
use crate::content::store;
use crate::content::submission::Submission;
use crate::http::json_body::json_body;

/// What a listing is asked, as the query string spells it. The filter is read where the route reads it, so
/// a fault in it is refused after those before it.
pub struct Listing<'a> {
    pub sort: Option<&'a str>,
    pub page: Option<&'a str>,
    pub per_page: Option<&'a str>,
    pub locale: Option<&'a str>,
    pub depth: Option<&'a str>,
    pub filter: Result<Option<String>, Refusal>,
}

/// What a read of one entry or global is asked.
#[derive(Default)]
pub struct Reading<'a> {
    pub locale: Option<&'a str>,
    pub depth: Option<&'a str>,
}

pub async fn index(caller: &Caller, handle: &str, locales: &[String], listing: Listing<'_>) -> laravel::Result<Value> {
    let readable = caller.read(caller.declared_entry_type(handle)?)?;
    let pagination = Pagination::parse(listing.page, listing.per_page)?;
    let locale = requested_locale(listing.locale, locales)?;
    let filters = parse_where(listing.filter?.as_deref(), readable)?;
    let sort = parse_sort(listing.sort, readable)?;
    let depth = parse_depth(listing.depth, caller.most_depth())?;

    let page = store::page_of(readable, locale, &filters, &sort, pagination).await?;
    let payloads = embed::payloads(readable.content_type, page.entries, locale, depth, caller).await?;

    Ok(json!({
        "data": payloads,
        "meta": {
            "page": pagination.page,
            "perPage": pagination.per_page,
            "total": page.total,
            "lastPage": pagination.last_page(page.total),
        },
    }))
}

pub async fn show(
    caller: &Caller,
    handle: &str,
    id: Option<i64>,
    locales: &[String],
    reading: Reading<'_>,
) -> laravel::Result<Value> {
    let readable = caller.read(caller.declared_entry_type(handle)?)?;
    let locale = requested_locale(reading.locale, locales)?;
    let depth = parse_depth(reading.depth, caller.most_depth())?;
    let missing = || Refusal::not_found(format!("there is no such {handle} in `{locale}`"));
    let entry_id = id.ok_or_else(missing)?;

    let entry = store::find(readable, locale, entry_id).await?.ok_or_else(missing)?;

    embed::payload(readable.content_type, entry, locale, depth, caller).await
}

/// The body is taken raw, so that the caller is judged before it is read.
pub async fn store(
    caller: &Caller,
    handle: &str,
    locales: &[String],
    headers: &HeaderMap,
    body: Body,
) -> laravel::Result<Value> {
    let creator = caller.create(caller.declared_entry_type(handle)?)?;
    let readable = creator.readable;
    let bytes = json_body(headers, body).await?;
    let submission = Submission::parse(&bytes)?;
    let locale = requested_locale(submission.locale.as_deref(), locales)?;
    let values = submission.values_for(readable.content_type)?;

    let entry = store::create(readable, locale, &values, creator.account_id).await?;

    embed::payload(readable.content_type, entry, locale, DEFAULT_DEPTH, caller).await
}

/// What the contract orders: the type, then the entry, then an update that names no locale needing
/// the entry written in the default one, then who may update, and only then the rest of the body.
/// The body is read early only for an entry not written in the default locale, to see whether it
/// names a locale; one that cannot be read names none, so it is that 404.
pub async fn update(
    caller: &Caller,
    handle: &str,
    id: Option<i64>,
    locales: &[String],
    headers: &HeaderMap,
    body: Body,
) -> laravel::Result<Value> {
    let content_type = caller.declared_entry_type(handle)?;
    caller.read(content_type)?;
    let (entry_id, owner) = find_owner(content_type, id).await?;

    let default_locale = requested_locale(None, locales)?;
    let is_written_by_default = store::is_written_in(content_type, entry_id, default_locale).await?;
    let (read, unread) = if is_written_by_default {
        (None, Some(body))
    } else {
        (Some(json_body(headers, body).await), None)
    };

    if matches!(&read, Some(read) if !read.as_ref().is_ok_and(|bytes| Submission::names_locale(bytes))) {
        return Err(Refusal::not_found(format!("there is no such {handle} in `{default_locale}`")).into());
    }

    let readable = caller.update(content_type, owner)?;
    let bytes = match read {
        Some(read) => read?,
        None => json_body(headers, unread.expect("a body not read yet")).await?,
    };
    let submission = Submission::parse(&bytes)?;
    let locale = requested_locale(submission.locale.as_deref(), locales)?;
    let is_written = store::is_written_in(content_type, entry_id, locale).await?;
    let adding = if is_written {
        Adding::Nothing
    } else {
        Adding::Translation
    };
    let change = submission.change_for(content_type, adding)?;
    let entry = store::update(readable, locale, entry_id, &change).await?;

    embed::payload(content_type, entry, locale, DEFAULT_DEPTH, caller).await
}

/// No body is read, and no query parameter looked at.
pub async fn destroy(caller: &Caller, handle: &str, id: Option<i64>) -> laravel::Result<()> {
    let content_type = caller.declared_entry_type(handle)?;
    caller.read(content_type)?;
    let (entry_id, owner) = find_owner(content_type, id).await?;
    caller.delete(content_type, owner)?;

    store::trash(content_type, entry_id).await
}

/// The entry's id and who made it, or the `404` of an entry that is not there, trashed or not
/// of this type.
async fn find_owner(content_type: &ContentType, id: Option<i64>) -> laravel::Result<(i64, Owner)> {
    let missing = || Refusal::not_found(format!("there is no such {}", content_type.handle));
    let entry_id = id.ok_or_else(missing)?;
    let owner = store::owner_of(content_type, entry_id).await?.ok_or_else(missing)?;

    Ok((entry_id, owner))
}
