//! The shared build of the admin, the files of `packages/cms/dist`, served unchanged from the copy compiled in.
//! Nothing is looked up on disk: a request names a file only by choosing among the ones listed here, so no path
//! can leave `dist`.

use laravel::axum::http::StatusCode;
use laravel::axum::http::header::{CACHE_CONTROL, CONTENT_TYPE, X_CONTENT_TYPE_OPTIONS};
use laravel::prelude::*;

pub const PREFIX: &str = "/vendor/mainstay";
pub const STYLESHEET: &str = "/vendor/mainstay/mainstay.css";
pub const SCRIPT: &str = "/vendor/mainstay/mainstay.js";

/// A browser asks again before it uses a copy, so it never keeps a stale build once `dist` changes.
const REVALIDATED: &str = "no-cache";

struct Asset {
    name: &'static str,
    media_type: &'static str,
    bytes: &'static [u8],
}

macro_rules! asset {
    ($name:literal, $media_type:literal) => {
        Asset {
            name: $name,
            media_type: $media_type,
            bytes: include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../cms/dist/", $name)),
        }
    };
}

static ASSETS: [Asset; 9] = [
    asset!("OFL.txt", "text/plain; charset=utf-8"),
    asset!("mainstay.css", "text/css; charset=utf-8"),
    asset!("mainstay.js", "text/javascript; charset=utf-8"),
    asset!("poppins-400-latin-ext.woff2", "font/woff2"),
    asset!("poppins-400-latin.woff2", "font/woff2"),
    asset!("poppins-500-latin-ext.woff2", "font/woff2"),
    asset!("poppins-500-latin.woff2", "font/woff2"),
    asset!("poppins-600-latin-ext.woff2", "font/woff2"),
    asset!("poppins-600-latin.woff2", "font/woff2"),
];

/// The file of `dist` named, to anyone, or the `404` of every other name.
pub async fn show(Params(name): Params<String>) -> Response {
    let Some(asset) = ASSETS.iter().find(|asset| asset.name == name) else {
        return (StatusCode::NOT_FOUND, "Not Found").into_response();
    };
    let headers = [
        (CONTENT_TYPE, asset.media_type),
        (CACHE_CONTROL, REVALIDATED),
        (X_CONTENT_TYPE_OPTIONS, "nosniff"),
    ];

    (headers, asset.bytes).into_response()
}
