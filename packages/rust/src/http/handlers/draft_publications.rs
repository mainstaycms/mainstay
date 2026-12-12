//! Publishing a draft, which writes it live and deletes it.

use laravel::config::Section;
use laravel::prelude::*;
use serde_json::Value;

use crate::access::caller::Caller;
use crate::config::content::Content;
use crate::content::draft::publish;
use crate::content::embed;
use crate::content::listing::DEFAULT_DEPTH;
use crate::http::handlers::drafts::Found;
use crate::http::handlers::entries::EntryId;

/// No body is read, and no query parameter looked at.
pub async fn store(
    Params(id): Params<EntryId>,
    caller: Caller,
    content: Section<Content>,
) -> laravel::Result<Json<Value>> {
    let found = Found::by_id(&caller, id).await?;
    let publisher = caller.publish_draft(found.content_type, found.of)?;

    let published = publish::publish(publisher, &found.draft, &content.locales).await?;

    let payload = embed::payload(
        found.content_type,
        published.entry,
        &published.locale,
        DEFAULT_DEPTH,
        |target| caller.readable(target),
    )
    .await?;

    Ok(Json(payload))
}
