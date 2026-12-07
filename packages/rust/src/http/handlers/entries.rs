use laravel::config::Section;
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::config::content::Content;
use crate::content::listing::{Pagination, parse_sort};
use crate::content::locale::requested_locale;
use crate::content::payload::entry_payload;
use crate::content::refusal::Refusal;
use crate::content::{declared_type, store};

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

pub async fn index(
    Params(handle): Params<String>,
    Query(parameters): Query<ListingParameters>,
    content: Section<Content>,
) -> laravel::Result<Json<Value>> {
    let content_type = declared_type(&handle)?;
    let pagination = Pagination::parse(parameters.page.as_deref(), parameters.per_page.as_deref())?;
    let locale = requested_locale(parameters.locale.as_deref(), &content.locales)?;
    let sort = parse_sort(parameters.sort.as_deref(), content_type)?;

    let page = store::page_of(content_type, locale, &sort, pagination).await?;
    let payloads: Vec<Value> = page
        .entries
        .into_iter()
        .map(|entry| entry_payload(entry, content_type, locale))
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
    Params((handle, id)): Params<(String, String)>,
    Query(parameters): Query<EntryParameters>,
    content: Section<Content>,
) -> laravel::Result<Json<Value>> {
    let content_type = declared_type(&handle)?;
    let locale = requested_locale(parameters.locale.as_deref(), &content.locales)?;
    let entry_id = parse_entry_id(&id)?;

    let entry = store::find(content_type, locale, entry_id)
        .await?
        .ok_or_else(|| Refusal::not_found(format!("there is no {handle} with id {id} in `{locale}`")))?;

    Ok(Json(entry_payload(entry, content_type, locale)))
}

/// Only plain digits name an entry; Rust's integer parser would also take a leading `+`.
fn parse_entry_id(raw: &str) -> Result<i64, Refusal> {
    let is_digits = !raw.is_empty() && raw.bytes().all(|byte| byte.is_ascii_digit());

    raw.parse()
        .ok()
        .filter(|_| is_digits)
        .ok_or_else(|| Refusal::not_found(format!("`{raw}` is not an entry id")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_id_is_plain_digits() {
        assert_eq!(parse_entry_id("101"), Ok(101));
        assert_eq!(parse_entry_id("0"), Ok(0));
    }

    #[test]
    fn anything_else_is_not_an_entry_id() {
        for raw in ["", "abc", "-1", "+101", "1.5", "1e2", " 1", "99999999999999999999"] {
            assert!(parse_entry_id(raw).is_err(), "{raw}");
        }
    }
}
