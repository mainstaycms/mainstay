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
        .assert_json_count_at("data", 23);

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

/// Each request that names a type, `{type}` being the handle. Where it holds nothing that is judged
/// without the type, nobody's answer is the 401; otherwise only the same for every handle.
const NAMING_A_TYPE: [(&str, &str, Option<&str>, bool); 20] = [
    ("GET", "/types/{type}", None, true),
    ("GET", "/entries/{type}", None, true),
    (
        "GET",
        "/entries/{type}?locale=de&depth=9&sort=nope&perPage=0",
        None,
        false,
    ),
    (
        "GET",
        "/entries/{type}?sort=nope&where=%7B%22nope%22%3A%7B%22%3C%22%3A1%7D%7D",
        None,
        true,
    ),
    ("GET", "/entries/{type}/1", None, true),
    ("GET", "/entries/{type}/999999?locale=de&depth=9", None, false),
    ("POST", "/entries/{type}", Some(r#"{"data":{"title":"x"}}"#), true),
    (
        "POST",
        "/entries/{type}",
        Some(r#"{"data":{"title":"x"},"locale":"de"}"#),
        false,
    ),
    ("POST", "/entries/{type}", Some("{not json"), true),
    ("PATCH", "/entries/{type}/1", Some(r#"{"data":{"title":"x"}}"#), true),
    ("PATCH", "/entries/{type}/999999", Some("{not json"), true),
    ("DELETE", "/entries/{type}/1", None, true),
    ("GET", "/globals/{type}", None, true),
    ("GET", "/globals/{type}?locale=de&depth=9", None, false),
    (
        "PUT",
        "/globals/{type}",
        Some(r#"{"data":{"title":"x"},"locale":"en"}"#),
        true,
    ),
    ("PUT", "/globals/{type}", Some("{not json"), true),
    ("GET", "/drafts?type={type}", None, true),
    ("GET", "/drafts?type={type}&entry=1&locale=de", None, false),
    (
        "POST",
        "/drafts",
        Some(r#"{"type":"{type}","data":{"title":"x"}}"#),
        true,
    ),
    (
        "POST",
        "/drafts",
        Some(r#"{"type":"{type}","entry":1,"draft":1,"data":{"title":"x"}}"#),
        true,
    ),
];

fn private_handles() -> Vec<&'static str> {
    content::types()
        .iter()
        .filter(|content_type| !content_type.is_public)
        .map(|content_type| content_type.handle)
        .collect()
}

/// The whole answer but for the moment it was given at.
async fn whole_answer(
    app: &Application,
    method: &str,
    path: &str,
    body: Option<&str>,
) -> (u16, Vec<(String, String)>, String) {
    let request = match method {
        "POST" => app.post(format!("{API}{path}")),
        "PUT" => app.put(format!("{API}{path}")),
        "PATCH" => app.patch(format!("{API}{path}")),
        "DELETE" => app.delete(format!("{API}{path}")),
        _ => app.get(format!("{API}{path}")),
    };
    let request = request.header("accept", "application/json");
    let response = match body {
        Some(body) => {
            request
                .header("content-type", "application/json")
                .body(body.to_owned())
                .await
        }
        None => request.await,
    };
    let mut headers: Vec<(String, String)> = response
        .headers()
        .iter()
        .filter(|(name, _)| *name != "date")
        .map(|(name, value)| (name.to_string(), String::from_utf8_lossy(value.as_bytes()).into_owned()))
        .collect();
    headers.sort();

    (response.status().as_u16(), headers, response.text())
}

#[laravel::test]
async fn nobody_is_answered_a_private_type_as_a_type_that_is_not_there(app: Application) -> laravel::Result<()> {
    assert!(!private_handles().is_empty());

    for (method, path, body, is_the_401) in NAMING_A_TYPE {
        let named = |handle: &str| {
            (
                path.replace("{type}", handle),
                body.map(|body| body.replace("{type}", handle)),
            )
        };
        let (none_path, none_body) = named("nope");
        let none = whole_answer(&app, method, &none_path, none_body.as_deref()).await;

        if is_the_401 {
            assert_eq!(none.0, 401, "{method} {path}");
            assert!(none.1.contains(&("www-authenticate".to_owned(), "Bearer".to_owned())));
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(&none.2)?
                    .as_object()
                    .map(|body| body.len()),
                Some(1)
            );
        }

        for handle in private_handles() {
            let (path, body) = named(handle);

            assert_eq!(
                whole_answer(&app, method, &path, body.as_deref()).await,
                none,
                "{method} {path}"
            );
        }
    }

    Ok(())
}

#[laravel::test]
async fn nobody_is_answered_a_draft_naming_no_type_as_one_naming_a_private_type(
    app: Application,
) -> laravel::Result<()> {
    let none = whole_answer(&app, "POST", "/drafts", Some(r#"{"type":"memo","data":{}}"#)).await;

    assert_eq!(none.0, 401);
    for body in [
        r#"{"data":{"title":"x"}}"#,
        "{not json",
        r#"{"type":"","data":{}}"#,
        r#"{"type":"a\u0000b","data":{}}"#,
        r#"{"type":5,"data":{}}"#,
        "[]",
    ] {
        assert_eq!(whole_answer(&app, "POST", "/drafts", Some(body)).await, none, "{body}");
    }
    assert_eq!(whole_answer(&app, "GET", "/drafts", None).await, none);
    assert_eq!(whole_answer(&app, "GET", "/drafts?type=a%00b", None).await, none);

    Ok(())
}

#[laravel::test]
async fn nobody_is_still_told_a_public_type_of_another_shape_is_not_there(app: Application) -> laravel::Result<()> {
    for path in ["/globals/article", "/entries/banner", "/entries/banner/1"] {
        app.get(format!("{API}{path}")).await.assert_not_found();
    }
    app.delete(format!("{API}/entries/banner/1")).await.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn a_token_is_still_told_which_handles_are_not_there(app: Application) -> laravel::Result<()> {
    for path in [
        "/types/nope",
        "/entries/nope",
        "/entries/nope/1",
        "/globals/nope",
        "/globals/memo",
        "/entries/vault",
    ] {
        app.get(format!("{API}{path}")).token(ADMIN).await.assert_not_found();
    }
    app.post(format!("{API}/drafts"))
        .token(ADMIN)
        .json(json!({ "type": "nope", "data": {} }))
        .await
        .assert_not_found();
    app.post(format!("{API}/drafts"))
        .token(ADMIN)
        .json(json!({ "data": {} }))
        .await
        .assert_not_found();
    app.post(format!("{API}/entries/memo"))
        .token(VIEWER)
        .json(json!({ "data": {} }))
        .await
        .assert_forbidden();
    app.get(format!("{API}/entries/memo/1")).token(VIEWER).await.assert_ok();

    Ok(())
}
