use laravel::axum::body::Body;
use laravel::axum::http::{HeaderMap, StatusCode};
use laravel::config::Section;
use laravel::prelude::*;
use serde::de::{Deserialize, Deserializer, Error as _};
use serde_json::{Value, json};

use crate::access::caller::Caller;
use crate::config::content::Content;
use crate::content::filter::parse_where;
use crate::content::listing::{Pagination, parse_sort};
use crate::content::locale::requested_locale;
use crate::content::payload::entry_payload;
use crate::content::refusal::Refusal;
use crate::content::submission::Submission;
use crate::content::{declared_type, store};
use crate::http::json_body::json_body;
use crate::http::where_parameter::where_parameter;

#[laravel::query]
pub struct ListingParameters {
    sort: Option<String>,
    page: Option<String>,
    #[serde(rename = "perPage")]
    per_page: Option<String>,
    locale: Option<String>,
}

#[laravel::query]
pub struct EntryParameters {
    locale: Option<String>,
}

// `Caller` stands before `Query`, so that a bad token is refused before a bad query string.
pub async fn index(
    Params(handle): Params<String>,
    caller: Caller,
    Query(parameters): Query<ListingParameters>,
    content: Section<Content>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let readable = caller.read(declared_type(&handle)?)?;
    let pagination = Pagination::parse(parameters.page.as_deref(), parameters.per_page.as_deref())?;
    let locale = requested_locale(parameters.locale.as_deref(), &content.locales)?;
    let filters = parse_where(where_parameter(request.uri().query())?.as_deref(), readable)?;
    let sort = parse_sort(parameters.sort.as_deref(), readable)?;

    let page = store::page_of(readable, locale, &filters, &sort, pagination).await?;
    let payloads: Vec<Value> = page
        .entries
        .into_iter()
        .map(|entry| entry_payload(entry, readable.content_type, locale))
        .collect();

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
    let readable = caller.read(declared_type(&handle)?)?;
    let locale = requested_locale(parameters.locale.as_deref(), &content.locales)?;
    let missing = || Refusal::not_found(format!("there is no such {handle} in `{locale}`"));
    let entry_id = id.0.ok_or_else(missing)?;

    let entry = store::find(readable, locale, entry_id).await?.ok_or_else(missing)?;

    Ok(Json(entry_payload(entry, readable.content_type, locale)))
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
    let readable = caller.create(declared_type(&handle)?)?;
    let bytes = json_body(&headers, body).await?;
    let submission = Submission::parse(&bytes)?;
    let locale = requested_locale(submission.locale.as_deref(), &content.locales)?;
    let values = submission.values_for(readable.content_type)?;

    let entry = store::create(readable, locale, &values).await?;

    Ok((
        StatusCode::CREATED,
        Json(entry_payload(entry, readable.content_type, locale)),
    ))
}

/// The `{id}` of a path. Anything but plain digits is no route, so it is a `404` before the caller
/// is looked at; digits too large for any entry are `None`, a missing entry like any other.
#[derive(Debug, PartialEq, Eq)]
pub struct EntryId(Option<i64>);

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
