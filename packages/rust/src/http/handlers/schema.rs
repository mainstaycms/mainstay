use laravel::axum::http::HeaderValue;
use laravel::axum::http::header::CACHE_CONTROL;
use laravel::prelude::*;

use crate::access::caller::Caller;
use crate::content::schema;

/// The answer depends on the `Authorization` header, which no shared cache may be asked to tell apart.
const CACHED_NOWHERE: &str = "private, no-store";

pub async fn show(caller: Caller) -> impl IntoResponse {
    let readables: Vec<_> = caller.readables().collect();
    let document = schema::document(caller.audience(), &readables);

    (
        [(CACHE_CONTROL, HeaderValue::from_static(CACHED_NOWHERE))],
        Json(document),
    )
}
