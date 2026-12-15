//! The signed media route, which serves a restricted item to whoever holds its address.

use laravel::prelude::*;

use crate::content;
use crate::content::media::{self, size};
use crate::http::handlers::media::answer;

pub async fn show(Params(file): Params<String>, request: Request) -> laravel::Result<Response> {
    // Before the file is looked for, so a refusal tells nothing of what is there.
    if !is_query_as_issued(request.uri().query()) || !request.has_valid_signature() {
        laravel::abort!(403);
    }

    let served = media::served(&file, &size::declared(content::every_field())).await?;

    answer(served, &file, request.headers()).await
}

/// The framework decodes names and reads the signature's hex in either case; only the query as it
/// was issued is the address that was signed.
fn is_query_as_issued(query: Option<&str>) -> bool {
    query.unwrap_or_default().split('&').all(|pair| {
        let is_expiry = pair
            .strip_prefix("expires=")
            .is_some_and(|expires| expires.bytes().all(|byte| byte.is_ascii_digit()));
        let is_signature = pair
            .strip_prefix("signature=")
            .is_some_and(|signature| signature.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')));

        pair.is_empty() || is_expiry || is_signature
    })
}
