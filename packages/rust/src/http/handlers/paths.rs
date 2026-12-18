//! The entry at a path.

use laravel::config::Section;
use laravel::prelude::*;
use serde_json::Value;

use crate::access::caller::Caller;
use crate::config::content::Content;
use crate::http::handlers::entries::EntryParameters;
use crate::http::query_string::uri_parameter;
use crate::operations::entries::Reading;
use crate::operations::paths;

// `Caller` stands before `Query`, so that a bad token is refused before a bad query string.
pub async fn show(
    caller: Caller,
    Query(parameters): Query<EntryParameters>,
    content: Section<Content>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let asked = uri_parameter(request.uri().query());
    let reading = Reading {
        locale: parameters.locale.as_deref(),
        depth: parameters.depth.as_deref(),
    };

    Ok(Json(paths::show(&caller, asked, &content.locales, reading).await?))
}
