use laravel::http::{Next, Request, Response, header, middleware};

const XSRF_COOKIE_PREFIX: &[u8] = b"XSRF-TOKEN=";

/// The web group's forgery check hands every response a script-readable copy of the form token. The admin's
/// pages carry the token in their forms and meta tag, so the cookie is only one more place for it to leak from.
/// Runs outside the check, so it sees the cookie once it is set.
#[middleware]
pub async fn strip_xsrf_cookie(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await.into_http();
    let kept: Vec<_> = response
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter(|value| !value.as_bytes().starts_with(XSRF_COOKIE_PREFIX))
        .cloned()
        .collect();

    response.headers_mut().remove(header::SET_COOKIE);

    for value in kept {
        response.headers_mut().append(header::SET_COOKIE, value);
    }

    Response::from_http(response)
}
