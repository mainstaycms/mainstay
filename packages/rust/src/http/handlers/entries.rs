use laravel::axum::body::Body;
use laravel::axum::http::{HeaderMap, StatusCode};
use laravel::config::Section;
use laravel::prelude::*;
use serde::de::{Deserialize, Deserializer, Error as _};
use serde_json::Value;

use crate::access::caller::Caller;
use crate::config::content::Content;
use crate::http::query_string::where_parameter;
use crate::operations::entries::{self, Listing, Reading};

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
    let listing = Listing {
        sort: parameters.sort.as_deref(),
        page: parameters.page.as_deref(),
        per_page: parameters.per_page.as_deref(),
        locale: parameters.locale.as_deref(),
        depth: parameters.depth.as_deref(),
        filter: where_parameter(request.uri().query()),
    };

    Ok(Json(entries::index(&caller, &handle, &content.locales, listing).await?))
}

pub async fn show(
    Params((handle, id)): Params<(String, EntryId)>,
    caller: Caller,
    Query(parameters): Query<EntryParameters>,
    content: Section<Content>,
) -> laravel::Result<Json<Value>> {
    let reading = Reading {
        locale: parameters.locale.as_deref(),
        depth: parameters.depth.as_deref(),
    };

    Ok(Json(
        entries::show(&caller, &handle, id.0, &content.locales, reading).await?,
    ))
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
    let payload = entries::store(&caller, &handle, &content.locales, &headers, body).await?;

    Ok((StatusCode::CREATED, Json(payload)))
}

pub async fn update(
    Params((handle, id)): Params<(String, EntryId)>,
    caller: Caller,
    headers: HeaderMap,
    content: Section<Content>,
    body: Body,
) -> laravel::Result<Json<Value>> {
    Ok(Json(
        entries::update(&caller, &handle, id.0, &content.locales, &headers, body).await?,
    ))
}

pub async fn destroy(Params((handle, id)): Params<(String, EntryId)>, caller: Caller) -> laravel::Result<StatusCode> {
    entries::destroy(&caller, &handle, id.0).await?;

    Ok(StatusCode::NO_CONTENT)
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
