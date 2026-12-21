use laravel::http::{Next, Request, Response, middleware};

use crate::identity::ADMIN_PREFIX;

/// The router decodes a path segment leniently, so bytes that are not UTF-8 would reach a handler as
/// replacement characters and read as an unknown handle instead of a malformed URL.
#[middleware]
pub async fn refuse_malformed_path_encoding(request: Request, next: Next) -> laravel::Result<Response> {
    if !decodes_to_utf8(request.path()) {
        laravel::abort!(400, "Malformed URL.");
    }

    Ok(next.run(request).await)
}

/// The framework looks an unmatched `GET` up among the public files before a fallback answers, and a path past the
/// file system's limit makes that lookup fail as a server fault. The admin's guests and accounts reach its fallback.
const LONGEST_ADMIN_PATH: usize = 4096;

#[middleware]
pub async fn refuse_too_long_admin_path(request: Request, next: Next) -> laravel::Result<Response> {
    if request.path().starts_with(ADMIN_PREFIX) && request.path().len() > LONGEST_ADMIN_PATH {
        laravel::abort!(414, "URI too long.");
    }

    Ok(next.run(request).await)
}

/// The framework looks a `HEAD` up among the public files as it does a `GET`, and a NUL in the path makes that lookup
/// fail as a server fault. No file or screen has one, so the path is not found, as a `GET` of it is.
#[middleware]
pub async fn refuse_nul_in_head_path(request: Request, next: Next) -> laravel::Result<Response> {
    if *request.method() == laravel::http::Method::HEAD && percent_decoded(request.path()).contains(&0) {
        laravel::abort!(404, "Not found.");
    }

    Ok(next.run(request).await)
}

fn decodes_to_utf8(path: &str) -> bool {
    std::str::from_utf8(&percent_decoded(path)).is_ok()
}

pub(crate) fn percent_decoded(path: &str) -> Vec<u8> {
    let bytes = path.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut position = 0;

    while position < bytes.len() {
        match hex_byte(bytes.get(position + 1..position + 3)) {
            Some(byte) if bytes[position] == b'%' => {
                decoded.push(byte);
                position += 3;
            }
            _ => {
                decoded.push(bytes[position]);
                position += 1;
            }
        }
    }

    decoded
}

fn hex_byte(digits: Option<&[u8]>) -> Option<u8> {
    let digits = std::str::from_utf8(digits?).ok()?;

    digits
        .bytes()
        .all(|digit| digit.is_ascii_hexdigit())
        .then(|| u8::from_str_radix(digits, 16).ok())
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_utf8_paths_decode() {
        for path in [
            "/entries/article",
            "/entries/%C3%A9",
            "/entries/a%00b",
            "/entries/100%",
            "/entries/%zz",
            "/entries/%+f",
        ] {
            assert!(decodes_to_utf8(path), "{path}");
        }
    }

    #[test]
    fn bytes_that_are_not_utf8_are_malformed() {
        for path in ["/entries/%ff", "/entries/a%ffb", "/entries/%c3", "/entries/%C3%28"] {
            assert!(!decodes_to_utf8(path), "{path}");
        }
    }
}
