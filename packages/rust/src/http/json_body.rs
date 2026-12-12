//! The body of a write: at most 1 MiB, sent as `application/json`.

use std::future::poll_fn;
use std::pin::Pin;

use laravel::axum::body::{Body, HttpBody};
use laravel::axum::http::HeaderMap;
use laravel::axum::http::header::CONTENT_TYPE;

use crate::content::refusal::Refusal;
use crate::content::submission::Submission;

const LARGEST_BODY_BYTES: usize = 1024 * 1024;
/// How much of a body that is too large is still read, and thrown away. A client that is cut off
/// while sending sees a broken connection instead of the `413`.
const LARGEST_DRAINED_BYTES: usize = 16 * LARGEST_BODY_BYTES;
const JSON_MEDIA_TYPE: &str = "application/json";

/// A body within its size, not yet judged by its content type.
pub struct RawBody {
    bytes: Vec<u8>,
    is_json: bool,
}

impl RawBody {
    /// The bytes of a body sent as JSON, or the `422` of one that was not.
    pub fn into_json(self) -> laravel::Result<Vec<u8>> {
        if !self.is_json {
            return Err(Refusal::unprocessable(format!("send the body as {JSON_MEDIA_TYPE}")).into());
        }

        Ok(self.bytes)
    }

    /// The bytes of a body sent as JSON, `None` of one sent as anything else.
    pub fn json(self) -> Option<Vec<u8>> {
        self.is_json.then_some(self.bytes)
    }

    /// Whether the body is JSON that names a locale to write in; one sent as anything else names none.
    pub fn names_locale(&self) -> bool {
        self.is_json && Submission::names_locale(&self.bytes)
    }
}

/// The body whatever it was sent as, refused only when it is too large.
pub async fn raw_body(headers: &HeaderMap, body: Body) -> laravel::Result<RawBody> {
    Ok(RawBody {
        bytes: bounded(body).await?,
        is_json: is_json(headers),
    })
}

pub async fn json_body(headers: &HeaderMap, body: Body) -> laravel::Result<Vec<u8>> {
    raw_body(headers, body).await?.into_json()
}

async fn bounded(mut body: Body) -> laravel::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut length = 0;

    while let Some(frame) = poll_fn(|context| Pin::new(&mut body).poll_frame(context)).await {
        let Ok(frame) = frame else {
            laravel::abort!(400, "The body could not be read.");
        };
        // A frame that is not data is a trailer.
        let Ok(data) = frame.into_data() else { continue };
        length += data.len();

        if length <= LARGEST_BODY_BYTES {
            bytes.extend_from_slice(&data);
        } else if length > LARGEST_DRAINED_BYTES {
            break;
        }
    }

    if length > LARGEST_BODY_BYTES {
        return Err(Refusal::too_large(format!("the body is larger than {LARGEST_BODY_BYTES} bytes")).into());
    }

    Ok(bytes)
}

/// Parameters such as a charset are ignored, whatever bytes they hold; the body must be UTF-8
/// whatever they say.
fn is_json(headers: &HeaderMap) -> bool {
    headers
        .get(CONTENT_TYPE)
        .and_then(|value| value.as_bytes().split(|byte| *byte == b';').next())
        .is_some_and(|media_type| media_type.trim_ascii().eq_ignore_ascii_case(JSON_MEDIA_TYPE.as_bytes()))
}

#[cfg(test)]
mod tests {
    use laravel::axum::http::HeaderValue;

    use super::*;

    // The test client sends only ASCII headers.
    #[test]
    fn a_parameter_that_is_not_ascii_is_ignored() {
        let value = HeaderValue::from_bytes(b"application/json; a=\"\xc3\xa9\"").expect("a header value");

        assert!(is_json(&HeaderMap::from_iter([(CONTENT_TYPE, value)])));
    }
}
