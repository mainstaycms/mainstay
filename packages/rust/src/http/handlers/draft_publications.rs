//! Publishing a draft, which writes it live and deletes it.

use laravel::config::Section;
use laravel::prelude::*;
use serde_json::Value;

use crate::access::caller::Caller;
use crate::config::content::Content;
use crate::http::handlers::entries::EntryId;
use crate::operations::drafts;

pub async fn store(
    Params(id): Params<EntryId>,
    caller: Caller,
    content: Section<Content>,
) -> laravel::Result<Json<Value>> {
    Ok(Json(drafts::publish(&caller, id.0, &content.locales).await?))
}
