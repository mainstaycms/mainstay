//! What the contract suite can't see of media: the originals on disk, and the copies of a size
//! declared after an image was stored.

use app::content::media::files::{self, Store};
use app::content::media::size::{Format, Size};
use app::content::media::{CENTRE, write_missing_copies};
use image::{DynamicImage, Rgba, RgbaImage};
use laravel::db;
use laravel::testing::prelude::*;
use serde_json::Value;

const ADMIN: &str = "mst_FakeTestTokenAdmin000000000000000000000000000000";
/// `contract/fixtures/media/restricted.png`, item 14.
const RESTRICTED_ORIGINAL: &[u8] = include_bytes!("../../../contract/fixtures/media/restricted.png");

fn hash_of(cover: &Value) -> String {
    let address = cover["sizes"]["wide"]["webp"].as_str().expect("an address");
    let file = address.rsplit('/').next().expect("a name");

    file[..64].to_owned()
}

#[laravel::test]
async fn an_original_is_kept_and_no_route_serves_it(app: Application) -> laravel::Result<()> {
    let album = app.get("/api/mainstay/entries/album/2").token(ADMIN).await;
    album.assert_ok();
    let cover = album.json()["cover"].clone();
    let hash = hash_of(&cover);
    let signed = cover["sizes"]["wide"]["webp"].as_str().expect("an address").to_owned();

    assert_eq!(
        std::fs::read(files::path(Store::Originals, &hash))?,
        RESTRICTED_ORIGINAL
    );
    app.get(&signed).await.assert_ok();
    app.get(format!("{signed}0")).await.assert_status(403);
    let (address, signature) = signed.split_once("signature=").expect("a signature");
    let recased = format!("{address}signature={}", signature.to_uppercase());
    app.get(&recased).await.assert_status(403);
    let renamed = recased.replace("signature=", "sig%6Eature=");
    app.get(&renamed).await.assert_status(403);
    app.get(&signed).header("if-none-match", "*").await.assert_ok();
    for extension in ["png", "webp", "avif"] {
        app.get(format!("/media/{hash}.{extension}")).await.assert_status(404);
    }
    // A restricted copy at the public route, its own name and a token notwithstanding.
    let file = signed
        .rsplit('/')
        .next()
        .expect("a name")
        .split('?')
        .next()
        .expect("a name");
    app.get(format!("/media/{file}")).token(ADMIN).await.assert_status(404);

    Ok(())
}

#[laravel::test]
async fn any_tag_of_a_public_file_is_not_modified(app: Application) -> laravel::Result<()> {
    let album = app.get("/api/mainstay/entries/album/1").await;
    let copy = format!("/media/{}-300.webp", hash_of(&album.json()["cover"]));

    app.get(&copy).header("if-none-match", "*").await.assert_status(304);

    Ok(())
}

#[laravel::test]
async fn a_copy_of_a_size_no_field_declares_is_written_when_asked_and_not_served(
    app: Application,
) -> laravel::Result<()> {
    let album = app.get("/api/mainstay/entries/album/1").await;
    album.assert_ok();
    let hash = hash_of(&album.json()["cover"]);
    let undeclared = Size { width: 7, height: None };
    let name = undeclared.copy_name(&hash, CENTRE, Format::Webp);

    write_missing_copies(vec![undeclared]).await?;

    assert!(files::path(Store::Copies, &name).is_file());
    assert_eq!(write_missing_copies(vec![undeclared]).await?, 0);
    app.get(format!("/media/{name}")).await.assert_status(404);

    Ok(())
}

fn without_a_key() -> Application {
    app::testing::configure().with_env("APP_KEY", "").create()
}

/// A write naming a restricted item would otherwise be stored and then fail to sign its answer.
#[laravel::test(app = without_a_key)]
async fn without_a_signing_key_every_request_is_refused_and_nothing_stored(app: Application) -> laravel::Result<()> {
    app.post("/api/mainstay/entries/gallery")
        .token(ADMIN)
        .header("content-type", "application/json")
        .body(br#"{"data":{"title":"t","photo":14}}"#.to_vec())
        .await
        .assert_status(500);
    app.get("/api/mainstay/types").await.assert_status(500);
    app.get("/up").await.assert_ok();
    assert_eq!(app.scope(async || db::table("gallery").count().await).await?, 0);

    Ok(())
}

#[test]
fn what_a_transparent_pixel_hides_does_not_colour_a_copy() {
    let stripes = RgbaImage::from_fn(400, 4, |x, _| {
        Rgba(if x % 2 == 0 {
            [255, 255, 255, 255]
        } else {
            [0, 255, 0, 0]
        })
    });

    let copy = files::resize(DynamicImage::ImageRgba8(stripes), 100, 1).into_rgba8();

    assert_eq!(copy.get_pixel(50, 0).0, [255, 255, 255, 128]);
}
