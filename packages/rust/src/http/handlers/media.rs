//! The public media route, and the answer both routes give.

use std::io::ErrorKind;

use laravel::axum::body::Body;
use laravel::axum::http::header::{
    CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_SECURITY_POLICY, CONTENT_TYPE, ETAG, IF_NONE_MATCH,
    X_CONTENT_TYPE_OPTIONS,
};
use laravel::axum::http::{HeaderMap, HeaderValue, StatusCode};
use laravel::prelude::*;
use laravel::task;

use crate::content;
use crate::content::media::{self, Served, size};

/// For a public file, whose name never changes what it serves.
const CACHED_FOR_GOOD: &str = "public, max-age=31536000, immutable";
const CACHED_NOWHERE: &str = "private, no-store";
const POLICY: &str = "default-src 'none'; sandbox";

pub async fn show(Params(file): Params<String>, headers: HeaderMap) -> laravel::Result<Response> {
    let served = media::served(&file, &size::declared(content::every_field()))
        .await?
        .filter(|served| !served.is_restricted);

    answer(served, &file, &headers).await
}

/// The file, or the one `404` of every name nothing is served under.
pub(super) async fn answer(served: Option<Served>, file: &str, headers: &HeaderMap) -> laravel::Result<Response> {
    let Some(served) = served else {
        return Ok(nothing());
    };
    // The name was found among the item's own, so it is safe in a header.
    let tag = format!("\"{file}\"");
    let cache = if served.is_restricted {
        CACHED_NOWHERE
    } else {
        CACHED_FOR_GOOD
    };
    let mut described = HeaderMap::new();
    described.insert(CACHE_CONTROL, HeaderValue::from_static(cache));
    described.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    described.insert(CONTENT_SECURITY_POLICY, HeaderValue::from_static(POLICY));

    if !served.is_restricted {
        described.insert(ETAG, HeaderValue::from_str(&tag)?);

        if holds(headers, &tag) {
            return Ok((StatusCode::NOT_MODIFIED, described).into_response());
        }
    }

    let path = served.path;
    // ponytail: the whole file is held in memory; stream it once documents can be uploaded.
    let bytes = match task::spawn_blocking(move || std::fs::read(path)).await? {
        Ok(bytes) => bytes,
        // A size declared since the image was stored, with `mainstay:sync` not yet run.
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(nothing()),
        Err(error) => return Err(error.into()),
    };
    let disposition = served.download_as.as_deref().map_or("inline".to_owned(), attachment);
    described.insert(CONTENT_TYPE, HeaderValue::from_str(&served.media_type)?);
    described.insert(CONTENT_DISPOSITION, HeaderValue::from_str(&disposition)?);

    Ok((described, Body::from(bytes)).into_response())
}

fn nothing() -> Response {
    let headers = [(CACHE_CONTROL, "no-store"), (X_CONTENT_TYPE_OPTIONS, "nosniff")];

    (StatusCode::NOT_FOUND, headers, "Not Found").into_response()
}

fn holds(headers: &HeaderMap, tag: &str) -> bool {
    headers
        .get_all(IF_NONE_MATCH)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .map(|held| held.trim().trim_start_matches("W/"))
        // `*` holds whatever tag there is.
        .any(|held| held == tag || held == "*")
}

/// `attachment` under the name, spelled out in UTF-8 beside an ASCII stand-in where it needs to be.
fn attachment(name: &str) -> String {
    let is_plain = |character: char| matches!(character, ' '..='~') && !matches!(character, '"' | '\\' | '%');
    let plain: String = name.chars().map(|c| if is_plain(c) { c } else { '_' }).collect();
    let header = format!("attachment; filename=\"{plain}\"");

    if plain == name {
        return header;
    }

    let encoded: String = name
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"!#$&+-.^_`|~".contains(&byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect();

    format!("{header}; filename*=UTF-8''{encoded}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_download_name_cannot_break_out_of_its_header() {
        assert_eq!(attachment("minutes.txt"), "attachment; filename=\"minutes.txt\"");
        assert_eq!(
            attachment("Brochüre 2026.pdf"),
            "attachment; filename=\"Broch_re 2026.pdf\"; filename*=UTF-8''Broch%C3%BCre%202026.pdf"
        );
        assert_eq!(
            attachment("a\";x=\"b.pdf"),
            "attachment; filename=\"a_;x=_b.pdf\"; filename*=UTF-8''a%22%3Bx%3D%22b.pdf"
        );
    }
}
