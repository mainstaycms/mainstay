use laravel::axum::body::Body;
use laravel::axum::http::HeaderMap;
use laravel::config::Section;
use laravel::prelude::*;
use serde_json::Value;

use crate::access::caller::Caller;
use crate::config::content::Content;
use crate::http::handlers::entries::EntryParameters;
use crate::operations::entries::Reading;
use crate::operations::globals;

// `Caller` stands before `Query`, so that a bad token is refused before a bad query string.
pub async fn show(
    Params(handle): Params<String>,
    caller: Caller,
    Query(parameters): Query<EntryParameters>,
    content: Section<Content>,
) -> laravel::Result<Json<Value>> {
    let reading = Reading {
        locale: parameters.locale.as_deref(),
        depth: parameters.depth.as_deref(),
    };

    Ok(Json(globals::show(&caller, &handle, &content.locales, reading).await?))
}

// The body is taken raw, and last among the extractors, so the caller is judged first.
pub async fn update(
    Params(handle): Params<String>,
    caller: Caller,
    headers: HeaderMap,
    content: Section<Content>,
    body: Body,
) -> laravel::Result<Json<Value>> {
    Ok(Json(
        globals::update(&caller, &handle, &content.locales, &headers, body).await?,
    ))
}
