//! Where the files of the media library are served, outside the API and its middleware: no session,
//! cookie or token is read.

use laravel::prelude::*;
use laravel::time::ToSpan;
use laravel::url;

use crate::http::handlers::{media, signed_media};

pub(crate) const MEDIA_PREFIX: &str = "/media";
/// How long a signed address works.
const SIGNED_MINUTES: i64 = 60;

pub fn routes(route: &mut Router) {
    route.get(&format!("{MEDIA_PREFIX}/{{file}}"), media::show);
    route.get(&format!("{MEDIA_PREFIX}/s/{{file}}"), signed_media::show);
}

/// The absolute address a file is downloaded at, on the scheme and host of the request: signed to
/// expire where its item is restricted.
pub fn address(file: &str, is_restricted: bool) -> laravel::Result<String> {
    if is_restricted {
        url::temporary_signed_route(signed_media::show, SIGNED_MINUTES.minutes(), file)
    } else {
        url::route(media::show, file)
    }
}
