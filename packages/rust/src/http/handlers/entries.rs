use laravel::axum::body::Body;
use laravel::axum::http::{HeaderMap, StatusCode};
use laravel::config::Section;
use laravel::prelude::*;
use serde::de::{Deserialize, Deserializer, Error as _};
use serde_json::{Value, json};

use crate::access::caller::Caller;
use crate::config::content::Content;
use crate::content::change::Adding;
use crate::content::content_type::ContentType;
use crate::content::embed;
use crate::content::filter::parse_where;
use crate::content::listing::{DEFAULT_DEPTH, Pagination, parse_depth, parse_sort};
use crate::content::locale::requested_locale;
use crate::content::owner::Owner;
use crate::content::refusal::Refusal;
use crate::content::submission::Submission;
use crate::content::{declared_entry_type, store};
use crate::http::json_body::json_body;
use crate::http::where_parameter::where_parameter;

#[laravel::query]
pub struct ListingParameters {
    sort: Option<String>,
    page: Option<String>,
    #[serde(rename = "perPage")]
    per_page: Option<String>,
    locale: Option<String>,
    depth: Option<String>,
}

#[laravel::query]
pub struct EntryParameters {
    pub locale: Option<String>,
    pub depth: Option<String>,
}

// `Caller` stands before `Query`, so that a bad token is refused before a bad query string.
pub async fn index(
    Params(handle): Params<String>,
    caller: Caller,
    Query(parameters): Query<ListingParameters>,
    content: Section<Content>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let readable = caller.read(declared_entry_type(&handle)?)?;
    let pagination = Pagination::parse(parameters.page.as_deref(), parameters.per_page.as_deref())?;
    let locale = requested_locale(parameters.locale.as_deref(), &content.locales)?;
    let filters = parse_where(where_parameter(request.uri().query())?.as_deref(), readable)?;
    let sort = parse_sort(parameters.sort.as_deref(), readable)?;
    let depth = parse_depth(parameters.depth.as_deref(), caller.most_depth())?;

    let page = store::page_of(readable, locale, &filters, &sort, pagination).await?;
    let payloads = embed::payloads(readable.content_type, page.entries, locale, depth, |target| {
        caller.readable(target)
    })
    .await?;

    Ok(Json(json!({
        "data": payloads,
        "meta": {
            "page": pagination.page,
            "perPage": pagination.per_page,
            "total": page.total,
            "lastPage": pagination.last_page(page.total),
        },
    })))
}

pub async fn show(
    Params((handle, id)): Params<(String, EntryId)>,
    caller: Caller,
    Query(parameters): Query<EntryParameters>,
    content: Section<Content>,
) -> laravel::Result<Json<Value>> {
    let readable = caller.read(declared_entry_type(&handle)?)?;
    let locale = requested_locale(parameters.locale.as_deref(), &content.locales)?;
    let depth = parse_depth(parameters.depth.as_deref(), caller.most_depth())?;
    let missing = || Refusal::not_found(format!("there is no such {handle} in `{locale}`"));
    let entry_id = id.0.ok_or_else(missing)?;

    let entry = store::find(readable, locale, entry_id).await?.ok_or_else(missing)?;

    let payload = embed::payload(readable.content_type, entry, locale, depth, |target| {
        caller.readable(target)
    })
    .await?;

    Ok(Json(payload))
}

// The body is taken raw, and last: the framework's `Request` parses it before the handler runs,
// which would judge it before the caller.
pub async fn store(
    Params(handle): Params<String>,
    caller: Caller,
    headers: HeaderMap,
    content: Section<Content>,
    body: Body,
) -> laravel::Result<(StatusCode, Json<Value>)> {
    let creator = caller.create(declared_entry_type(&handle)?)?;
    let readable = creator.readable;
    let bytes = json_body(&headers, body).await?;
    let submission = Submission::parse(&bytes)?;
    let locale = requested_locale(submission.locale.as_deref(), &content.locales)?;
    let values = submission.values_for(readable.content_type)?;

    let entry = store::create(readable, locale, &values, creator.account_id).await?;

    let payload = embed::payload(readable.content_type, entry, locale, DEFAULT_DEPTH, |target| {
        caller.readable(target)
    })
    .await?;

    Ok((StatusCode::CREATED, Json(payload)))
}

/// What the contract orders: the type, then the entry, then an update that names no locale needing
/// the entry written in the default one, then who may update, and only then the rest of the body.
/// The body is read early only for an entry not written in the default locale, to see whether it
/// names a locale; one that cannot be read names none, so it is that 404.
pub async fn update(
    Params((handle, id)): Params<(String, EntryId)>,
    caller: Caller,
    headers: HeaderMap,
    content: Section<Content>,
    body: Body,
) -> laravel::Result<Json<Value>> {
    let content_type = declared_entry_type(&handle)?;
    caller.read(content_type)?;
    let (entry_id, owner) = find_owner(content_type, id).await?;

    let default_locale = requested_locale(None, &content.locales)?;
    let is_written_by_default = store::is_written_in(content_type, entry_id, default_locale).await?;
    let (read, unread) = if is_written_by_default {
        (None, Some(body))
    } else {
        (Some(json_body(&headers, body).await), None)
    };

    if matches!(&read, Some(read) if !read.as_ref().is_ok_and(|bytes| Submission::names_locale(bytes))) {
        return Err(Refusal::not_found(format!("there is no such {handle} in `{default_locale}`")).into());
    }

    let readable = caller.update(content_type, owner)?;
    let bytes = match read {
        Some(read) => read?,
        None => json_body(&headers, unread.expect("a body not read yet")).await?,
    };
    let submission = Submission::parse(&bytes)?;
    let locale = requested_locale(submission.locale.as_deref(), &content.locales)?;
    let is_written = store::is_written_in(content_type, entry_id, locale).await?;
    let adding = if is_written {
        Adding::Nothing
    } else {
        Adding::Translation
    };
    let change = submission.change_for(content_type, adding)?;
    let entry = store::update(readable, locale, entry_id, &change).await?;

    let payload = embed::payload(content_type, entry, locale, DEFAULT_DEPTH, |target| {
        caller.readable(target)
    })
    .await?;

    Ok(Json(payload))
}

/// No body is read, and no query parameter looked at.
pub async fn destroy(Params((handle, id)): Params<(String, EntryId)>, caller: Caller) -> laravel::Result<StatusCode> {
    let content_type = declared_entry_type(&handle)?;
    caller.read(content_type)?;
    let (entry_id, owner) = find_owner(content_type, id).await?;
    caller.delete(content_type, owner)?;

    store::trash(content_type, entry_id).await?;

    Ok(StatusCode::NO_CONTENT)
}

/// The entry's id and who made it, or the `404` of an entry that is not there, trashed or not
/// of this type.
async fn find_owner(content_type: &ContentType, id: EntryId) -> laravel::Result<(i64, Owner)> {
    let missing = || Refusal::not_found(format!("there is no such {}", content_type.handle));
    let entry_id = id.0.ok_or_else(missing)?;
    let owner = store::owner_of(content_type, entry_id).await?.ok_or_else(missing)?;

    Ok((entry_id, owner))
}

/// The `{id}` of a path. Anything but plain digits is no route, so it is a `404` before the caller
/// is looked at; digits too large for any entry are `None`, a missing entry like any other.
#[derive(Debug, PartialEq, Eq)]
pub struct EntryId(pub Option<i64>);

impl<'de> Deserialize<'de> for EntryId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;

        parse_entry_id(&raw).ok_or_else(|| D::Error::custom("not an entry id"))
    }
}

/// Rust's integer parser would also take a leading `+`, hence the check of each byte.
fn parse_entry_id(raw: &str) -> Option<EntryId> {
    let is_digits = !raw.is_empty() && raw.bytes().all(|byte| byte.is_ascii_digit());

    is_digits.then(|| EntryId(raw.parse().ok()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_id_is_plain_digits() {
        assert_eq!(parse_entry_id("101"), Some(EntryId(Some(101))));
        assert_eq!(parse_entry_id("0"), Some(EntryId(Some(0))));
        assert_eq!(parse_entry_id("99999999999999999999"), Some(EntryId(None)));
    }

    #[test]
    fn anything_else_is_not_an_entry_id() {
        for raw in ["", "abc", "-1", "+101", "1.5", "1e2", " 1"] {
            assert_eq!(parse_entry_id(raw), None, "{raw}");
        }
    }
}
