//! The entry at a path.

use serde_json::Value;

use super::entries::Reading;
use crate::access::caller::Caller;
use crate::content::listing::parse_depth;
use crate::content::locale::requested_locale;
use crate::content::refusal::Refusal;
use crate::content::value::trimmed;
use crate::content::{declared_entry_type, embed, paths, store};

/// Never a `401` or a `403`: an entry the caller may not read is as one that is not there, or a
/// refusal would tell that its path is taken.
pub async fn show(
    caller: &Caller,
    asked: Option<String>,
    locales: &[String],
    reading: Reading<'_>,
) -> laravel::Result<Value> {
    let locale = requested_locale(reading.locale, locales)?;
    let depth = parse_depth(reading.depth, caller.most_depth())?;
    let missing = || Refusal::not_found(format!("there is no entry at this path in `{locale}`"));
    let asked = asked.ok_or_else(missing)?;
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

    embed::payload(readable.content_type, entry, locale, depth, caller).await
}
