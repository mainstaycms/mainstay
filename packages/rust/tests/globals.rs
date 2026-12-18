use laravel::db;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::Value;

const BANNER: &str = "/api/mainstay/globals/banner";
const VAULT: &str = "/api/mainstay/globals/vault";
const ADMIN: &str = "mst_FakeTestTokenAdmin000000000000000000000000000000";
const VIEWER: &str = "mst_FakeTestTokenViewer00000000000000000000000000000";
const BANNER_WRITER: &str = "mst_FakeTestTokenBannerWriter00000000000000000000000";
const BANNER_EDIT_ONLY: &str = "mst_FakeTestTokenBannerEditOnly000000000000000000000";
const BANNER_PUBLISH_ONLY: &str = "mst_FakeTestTokenBannerPublishOnly000000000000000000";
const BANNER_LOCKED: &str = "mst_FakeTestTokenBannerLocked00000000000000000000000";
const ADMIN_ENTRIES: &str = "mst_FakeTestTokenAdminEntries00000000000000000000000";
const LARGEST_BODY: usize = 1024 * 1024;

async fn put(app: &Application, path: &str, token: Option<&str>, body: Value) -> TestResponse {
    let request = app.put(path).json(body);

    match token {
        Some(token) => request.token(token).await,
        None => request.await,
    }
}

async fn first_write(app: &Application) -> TestResponse {
    put(
        app,
        BANNER,
        Some(ADMIN),
        json!({ "data": { "heading": "Hallo", "code": "c", "quantity": 2 }, "locale": "nl" }),
    )
    .await
}

async fn rows(table: &str) -> laravel::Result<u64> {
    db::table(table).count().await
}

#[laravel::test]
async fn who_may_write_is_decided_before_the_body_is_looked_at(app: Application) -> laravel::Result<()> {
    let bodies = [String::new(), "{not json".to_owned(), " ".repeat(3 * LARGEST_BODY)];

    for body in &bodies {
        for (secret, status) in [
            (None, 401),
            (Some("mst_nope"), 401),
            (Some(VIEWER), 403),
            (Some(ADMIN_ENTRIES), 403),
            (Some(BANNER_EDIT_ONLY), 403),
            (Some(BANNER_PUBLISH_ONLY), 403),
            (Some(BANNER_LOCKED), 403),
        ] {
            let request = app.put(BANNER).header("content-type", "text/plain").body(body.clone());
            let response = match secret {
                Some(secret) => request.token(secret).await,
                None => request.await,
            };

            response.assert_status(status);
            assert_eq!(response.header("www-authenticate"), (status == 401).then_some("Bearer"));
        }
    }
    assert_eq!(rows("banner").await?, 0);

    Ok(())
}

#[laravel::test]
async fn the_size_of_the_body_is_judged_before_the_locale_it_names_and_after_the_caller(
    app: Application,
) -> laravel::Result<()> {
    let huge = " ".repeat(2 * LARGEST_BODY);

    app.put(BANNER)
        .token(ADMIN)
        .header("content-type", "text/plain")
        .body(huge.clone())
        .await
        .assert_status(413);
    app.put(BANNER).token(VIEWER).body(huge).await.assert_status(403);
    // Another content type, or no body to read, names no locale, so a global not yet written is a 404.
    app.put(BANNER)
        .token(ADMIN)
        .header("content-type", "text/plain")
        .body(r#"{"data":{},"locale":"nl"}"#)
        .await
        .assert_status(404);
    assert_eq!(rows("banner").await?, 0);

    Ok(())
}

#[laravel::test]
async fn a_refused_first_write_leaves_the_global_unwritten(app: Application) -> laravel::Result<()> {
    for body in [
        json!({ "data": { "heading": "Hallo" }, "locale": "nl" }),
        json!({ "data": { "heading": "Hallo", "code": "c", "quantity": 11 }, "locale": "nl" }),
        json!({ "data": { "heading": "Hallo", "code": "c", "quantity": 2, "title": "x" }, "locale": "nl" }),
        json!({ "data": { "heading": "Hallo", "code": "c", "quantity": 2 } }),
    ] {
        let status = put(&app, BANNER, Some(ADMIN), body).await.status().as_u16();

        assert!([404, 422].contains(&status), "{status}");
    }

    assert_eq!(rows("banner").await?, 0);
    assert_eq!(rows("banner_locales").await?, 0);
    for locale in ["en", "nl"] {
        app.get(format!("{BANNER}?locale={locale}")).await.assert_not_found();
    }

    Ok(())
}

#[laravel::test]
async fn the_first_write_names_its_locale_and_fills_what_is_left_out(app: Application) -> laravel::Result<()> {
    let written = first_write(&app).await;
    written.assert_ok();
    let banner = written.json();

    assert_eq!(banner["locale"], "nl");
    assert_eq!(banner["createdAt"], banner["updatedAt"]);
    assert_eq!(banner["weight"], 1.5);
    assert_eq!(banner["tier"], 3);
    assert_eq!(banner["active"], false);
    assert!(banner.get("uri").is_none() && banner.get("title").is_none());
    app.get(BANNER).await.assert_not_found();
    assert_eq!(app.get(format!("{BANNER}?locale=nl")).token(ADMIN).await.json(), banner);

    Ok(())
}

#[laravel::test]
async fn a_write_is_a_merge_in_every_locale_and_never_changes_the_id(app: Application) -> laravel::Result<()> {
    let first = first_write(&app).await.json();
    let english = put(
        &app,
        BANNER,
        Some(BANNER_WRITER),
        json!({ "data": { "heading": "Hello", "rank": 5 }, "locale": "en" }),
    )
    .await;
    english.assert_ok();
    let english = english.json();

    assert_eq!(english["id"], first["id"]);
    assert_eq!(english["createdAt"], first["createdAt"]);
    assert_eq!(english["code"], "c");
    assert_eq!(english["rank"], 5);
    assert_eq!(rows("banner").await?, 1);

    let dutch = app.get(format!("{BANNER}?locale=nl")).token(ADMIN).await.json();
    assert_eq!(dutch["heading"], "Hallo");
    assert_eq!(dutch["rank"], 5);

    Ok(())
}

#[laravel::test]
async fn a_global_is_no_entry_type_and_an_entry_type_no_global(app: Application) -> laravel::Result<()> {
    first_write(&app).await.assert_ok();

    for path in [
        "/entries/banner",
        "/entries/banner/1",
        "/entries/vault",
        "/globals/sample",
        "/globals",
    ] {
        // Nobody is not told whether a handle it may not read is a type.
        let nobody = app.get(format!("/api/mainstay{path}")).await;
        if path == "/entries/vault" {
            nobody.assert_status(401);
        } else {
            nobody.assert_not_found();
        }
        app.get(format!("/api/mainstay{path}"))
            .token(ADMIN)
            .await
            .assert_not_found();
    }
    app.post("/api/mainstay/entries/banner")
        .token(ADMIN)
        .json(json!({ "data": {} }))
        .await
        .assert_not_found();
    put(&app, "/api/mainstay/globals/sample", Some(ADMIN), json!({ "data": {} }))
        .await
        .assert_not_found();
    for response in [
        app.post(BANNER).token(ADMIN).json(json!({ "data": {} })).await,
        app.patch(BANNER).token(ADMIN).json(json!({ "data": {} })).await,
        app.delete(BANNER).token(ADMIN).await,
    ] {
        response.assert_status(405);
    }
    assert_eq!(rows("banner").await?, 1);

    Ok(())
}

#[laravel::test]
async fn internal_fields_follow_the_edit_of_the_global_alone(app: Application) -> laravel::Result<()> {
    put(
        &app,
        VAULT,
        Some(ADMIN),
        json!({ "data": { "text": "t", "secret": "s" }, "locale": "en" }),
    )
    .await
    .assert_ok();

    for (token, sees) in [
        (Some(VIEWER), false),
        (Some(ADMIN_ENTRIES), false),
        (Some(BANNER_WRITER), false),
        (Some(BANNER_LOCKED), true),
        (Some(ADMIN), true),
    ] {
        let vault = app.get(VAULT).token(token.expect("a token")).await;
        vault.assert_ok();
        assert_eq!(vault.json().get("secret").is_some(), sees, "{token:?}");
    }
    app.get(VAULT).await.assert_status(401);

    Ok(())
}
