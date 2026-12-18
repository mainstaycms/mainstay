//! Drafts: saved, read and discarded. Publishing is `draft_publications`.

use laravel::axum::body::Body;
use laravel::axum::http::{HeaderMap, StatusCode};
use laravel::config::Section;
use laravel::http::{IntoResponse, Response};
use laravel::prelude::*;
use serde_json::Value;

use crate::access::caller::Caller;
use crate::config::content::Content;
use crate::http::handlers::entries::EntryId;
use crate::operations::drafts;

#[laravel::query]
pub struct SubjectParameters {
    #[serde(rename = "type")]
    handle: Option<String>,
    entry: Option<String>,
    locale: Option<String>,
}

#[laravel::query]
pub struct DraftParameters {
    locale: Option<String>,
}

// `Caller` stands before `Query`, so that a bad token is refused before a bad query string.
pub async fn index(
    caller: Caller,
    Query(parameters): Query<SubjectParameters>,
    content: Section<Content>,
) -> laravel::Result<Json<Value>> {
    let draft = drafts::index(
        &caller,
        parameters.handle.as_deref(),
        parameters.entry.as_deref(),
        parameters.locale.as_deref(),
        &content.locales,
    )
    .await?;

    Ok(Json(draft))
}

pub async fn show(
    Params(id): Params<EntryId>,
    caller: Caller,
    Query(parameters): Query<DraftParameters>,
    content: Section<Content>,
) -> laravel::Result<Json<Value>> {
    Ok(Json(
        drafts::show(&caller, id.0, parameters.locale.as_deref(), &content.locales).await?,
    ))
}

// The body is taken raw, and last, so the caller is judged before it is.
pub async fn store(
    caller: Caller,
    headers: HeaderMap,
    content: Section<Content>,
    body: Body,
) -> laravel::Result<Response> {
    Ok(match drafts::store(&caller, &content.locales, &headers, body).await? {
        Some(draft) => Json(draft).into_response(),
        None => StatusCode::NO_CONTENT.into_response(),
    })
}

pub async fn destroy(Params(id): Params<EntryId>, caller: Caller) -> laravel::Result<StatusCode> {
    drafts::destroy(&caller, id.0).await?;

    Ok(StatusCode::NO_CONTENT)
}
