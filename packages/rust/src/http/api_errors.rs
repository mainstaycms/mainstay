use laravel::http::{IntoResponse, Json, Request, Response, header};
use serde_json::json;

use crate::app::API_PREFIX;

/// Errors of a matched API route are JSON already, because the `api` group expects it. A refusal
/// raised before a route matches, such as a `405` or a malformed path, would get the HTML page.
pub fn answer_in_json(response: Response, error: &laravel::Error, request: &Request) -> Response {
    if !is_under_api_prefix(request) || request.expects_json() {
        return response;
    }

    let mut answer = response.into_http();
    // The innermost error carries the message for the client; context around it is for the logs.
    let message = match error.chain().last() {
        Some(raised) if answer.status().is_client_error() => raised.to_string(),
        _ => "Server Error".to_owned(),
    };
    let body = Json(json!({ "message": message })).into_response().into_http();

    answer.headers_mut().remove(header::CONTENT_LENGTH);
    answer.headers_mut().extend(body.headers().clone());
    *answer.body_mut() = body.into_body();

    Response::from_http(answer)
}

fn is_under_api_prefix(request: &Request) -> bool {
    request.resembles(API_PREFIX) || request.resembles(&format!("{API_PREFIX}/*"))
}
