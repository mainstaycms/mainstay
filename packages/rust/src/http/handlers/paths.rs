//! The entry at a path.

use laravel::config::Section;
use laravel::prelude::*;
use serde_json::Value;

use crate::access::caller::Caller;
use crate::config::content::Content;
use crate::content::listing::parse_depth;
use crate::content::locale::requested_locale;
use crate::content::refusal::Refusal;
use crate::content::value::trimmed;
use crate::content::{declared_entry_type, embed, paths, store};
use crate::http::handlers::entries::EntryParameters;
use crate::http::query_string::uri_parameter;

/// Never a `401` or a `403`: an entry the caller may not read is as one that is not there, or a
/// refusal would tell that its path is taken.
// `Caller` stands before `Query`, so that a bad token is refused before a bad query string.
pub async fn show(
    caller: Caller,
    Query(parameters): Query<EntryParameters>,
    content: Section<Content>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let locale = requested_locale(parameters.locale.as_deref(), &content.locales)?;
    let depth = parse_depth(parameters.depth.as_deref(), caller.most_depth())?;
    let missing = || Refusal::not_found(format!("there is no entry at this path in `{locale}`"));
    let asked = uri_parameter(request.uri().query()).ok_or_else(missing)?;
    let uri = trimmed(&asked);

    let (handle, id) = paths::find(uri, locale).await?.ok_or_else(missing)?;
    let readable = declared_entry_type(&handle)
        .ok()
        .and_then(|content_type| caller.readable(content_type))
        .ok_or_else(missing)?;
    let entry = store::find(readable, locale, id)
        .await?
        // Moved since the path was looked up.
        .filter(|entry| entry.uri.as_deref() == Some(uri))
        .ok_or_else(missing)?;

    let payload = embed::payload(readable.content_type, entry, locale, depth, |target| {
        caller.readable(target)
    })
    .await?;

    Ok(Json(payload))
}
