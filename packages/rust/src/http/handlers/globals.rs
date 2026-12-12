use laravel::axum::body::Body;
use laravel::axum::http::HeaderMap;
use laravel::config::Section;
use laravel::prelude::*;
use serde_json::Value;

use crate::access::caller::Caller;
use crate::config::content::Content;
use crate::content::change::Adding;
use crate::content::declared_global;
use crate::content::embed;
use crate::content::global;
use crate::content::listing::{DEFAULT_DEPTH, parse_depth};
use crate::content::locale::requested_locale;
use crate::content::refusal::Refusal;
use crate::content::submission::Submission;
use crate::http::handlers::entries::EntryParameters;
use crate::http::json_body::raw_body;

// `Caller` stands before `Query`, so that a bad token is refused before a bad query string.
pub async fn show(
    Params(handle): Params<String>,
    caller: Caller,
    Query(parameters): Query<EntryParameters>,
    content: Section<Content>,
) -> laravel::Result<Json<Value>> {
    let readable = caller.read(declared_global(&handle)?)?;
    let locale = requested_locale(parameters.locale.as_deref(), &content.locales)?;
    let depth = parse_depth(parameters.depth.as_deref(), caller.most_depth())?;
    let record = global::find(readable, locale)
        .await?
        .ok_or_else(|| Refusal::not_found(format!("the global {handle} is not written in `{locale}`")))?;

    let payload = embed::payload(readable.content_type, record, locale, depth, |target| {
        caller.readable(target)
    })
    .await?;

    Ok(Json(payload))
}

/// What the contract orders: the global, then who may write, then the body's size, then a write
/// that names no locale needing the global written in the default one, and only then the rest of
/// the body. The body is taken raw, and last among the extractors, so the caller is judged first.
pub async fn update(
    Params(handle): Params<String>,
    caller: Caller,
    headers: HeaderMap,
    content: Section<Content>,
    body: Body,
) -> laravel::Result<Json<Value>> {
    let global_type = declared_global(&handle)?;
    let readable = caller.write_global(global_type)?;
    let raw = raw_body(&headers, body).await?;
    let written = global::written_locales(global_type).await?;

    let default_locale = requested_locale(None, &content.locales)?;
    if !written.iter().any(|locale| locale == default_locale) && !raw.names_locale() {
        return Err(Refusal::not_found(format!("the global {handle} is not written in `{default_locale}`")).into());
    }

    let bytes = raw.into_json()?;
    let submission = Submission::parse(&bytes)?;
    let locale = requested_locale(submission.locale.as_deref(), &content.locales)?;
    let adding = match (written.is_empty(), written.iter().any(|stored| stored == locale)) {
        (true, _) => Adding::Record,
        (false, false) => Adding::Translation,
        (false, true) => Adding::Nothing,
    };
    let change = submission.change_for(global_type, adding)?;
    let (record, _) = global::write(readable, locale, &change).await?;

    let payload = embed::payload(global_type, record, locale, DEFAULT_DEPTH, |target| {
        caller.readable(target)
    })
    .await?;

    Ok(Json(payload))
}
