use app::access::token;
use app::content;
use laravel::db;
use laravel::testing::prelude::*;

const API: &str = "/api/mainstay";
const ADMIN: &str = "mst_FakeTestTokenAdmin000000000000000000000000000000";
const VIEWER: &str = "mst_FakeTestTokenViewer00000000000000000000000000000";

#[laravel::test]
async fn nobody_is_refused_a_private_type_and_not_listed_it(app: Application) -> laravel::Result<()> {
    for path in [
        "/types/memo",
        "/entries/memo",
        "/entries/memo/1",
        "/entries/memo/999",
        "/entries/memo/99999999999999999999",
        "/entries/memo?sort=nope",
        "/types/vault",
        "/globals/vault",
        "/globals/vault?locale=nl",
    ] {
        app.get(format!("{API}{path}"))
            .await
            .assert_status(401)
            .assert_header("www-authenticate", "Bearer");
    }
    app.get(format!("{API}/types"))
        .await
        .assert_ok()
        .assert_json_count_at("data", 15);

    Ok(())
}

#[laravel::test]
async fn a_token_that_is_not_stored_is_refused_before_anything_else(app: Application) -> laravel::Result<()> {
    let upper = ADMIN.to_uppercase();
    let extended = format!("{ADMIN}0");

    for secret in [&upper, &extended, &ADMIN[..51], &ADMIN[4..], "mst_%"] {
        for path in [
            "",
            "/types",
            "/types/nope",
            "/entries/article/101",
            "/entries/article?perPage=0",
        ] {
            app.get(format!("{API}{path}"))
                .header("authorization", format!("Bearer {secret}"))
                .header("accept", "text/html")
                .await
                .assert_status(401)
                .assert_header("www-authenticate", "Bearer")
                .assert_header("content-type", "application/json");
        }
    }
    app.get(format!("{API}/entries/article/abc"))
        .token("mst_nope")
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn internal_fields_are_absent_without_the_permission(app: Application) -> laravel::Result<()> {
    for secret in [None, Some(VIEWER)] {
        let get = |path: &str| {
            let request = app.get(format!("{API}{path}"));
            match secret {
                Some(secret) => request.token(secret),
                None => request,
            }
        };

        let post = get("/entries/blog_post/1").await;
        post.assert_ok();
        assert_eq!(post.json().get("budget"), None);
        get("/types/blog_post")
            .await
            .assert_ok()
            .assert_json_path_where("input.properties", |properties: serde_json::Value| {
                properties.get("budget").is_none()
            });
        get("/entries/blog_post?sort=budget").await.assert_unprocessable();
    }

    app.get(format!("{API}/entries/blog_post?sort=budget"))
        .token(ADMIN)
        .await
        .assert_ok()
        .assert_json_path_where("data.0", |post: serde_json::Value| post.get("budget").is_some());

    Ok(())
}

async fn issue(email: &str, capabilities: &[&str]) -> laravel::Result<String> {
    let capabilities = capabilities.iter().map(|name| (*name).to_owned()).collect();

    token::issue(email, "test", capabilities, content::types()).await
}

#[laravel::test]
async fn an_issued_secret_is_stored_hashed_and_goes_with_its_account(app: Application) -> laravel::Result<()> {
    let secret = issue("ADMIN@Example.Test", &["*"]).await?;
    let stored: Vec<String> = db::table("mainstay_tokens").pluck("token").await?;

    assert!(stored.contains(&token::hash(secret.as_bytes())));
    assert!(!stored.contains(&secret));
    app.get(format!("{API}/entries/memo/1"))
        .token(&secret)
        .await
        .assert_ok();

    db::table("mainstay_users")
        .filter(db::col("email").eq("admin@example.test"))
        .delete()
        .await?;
    app.get(API).token(&secret).await.assert_status(401);

    Ok(())
}

#[laravel::test]
async fn a_global_s_capabilities_are_named_by_its_handle_and_handed_out_as_an_entry_type_s(
    _app: Application,
) -> laravel::Result<()> {
    for (email, names) in [
        ("banner-writer@example.test", vec!["edit_banner", "publish_banner"]),
        (
            "admin@example.test",
            vec!["edit_globals", "publish_globals", "edit_vault"],
        ),
        ("banner-locked@example.test", vec!["edit_banner", "edit_globals"]),
    ] {
        assert!(issue(email, &names).await.is_ok(), "{email} {names:?}");
    }

    Ok(())
}

#[laravel::test]
async fn a_refused_token_is_not_stored(_app: Application) -> laravel::Result<()> {
    let before = db::table("mainstay_tokens").count().await?;

    assert!(issue("nobody@example.test", &[]).await.is_err());
    assert!(issue("admín@example.test", &[]).await.is_err());
    assert!(issue("viewer@example.test", &["edit_memos"]).await.is_err());
    assert!(issue("restricted@example.test", &["edit_entries"]).await.is_err());
    assert!(issue("admin@example.test", &["Edit_memos"]).await.is_err());
    assert!(issue("admin@example.test", &["edit_banners"]).await.is_err());
    assert!(issue("admin@example.test", &["edit_published_banner"]).await.is_err());
    assert!(issue("admin@example.test", &["delete_globals"]).await.is_err());
    assert!(issue("banner-writer@example.test", &["edit_globals"]).await.is_err());
    assert!(issue("banner-writer@example.test", &["publish_vault"]).await.is_err());
    assert!(issue("banner-locked@example.test", &["publish_banner"]).await.is_err());
    assert_eq!(db::table("mainstay_tokens").count().await?, before);

    Ok(())
}
