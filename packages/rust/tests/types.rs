use laravel::testing::prelude::*;

const API: &str = "/api/mainstay";
const ADMIN: &str = "mst_FakeTestTokenAdmin000000000000000000000000000000";

#[laravel::test]
async fn the_root_names_the_app(app: Application) -> laravel::Result<()> {
    app.get(API)
        .await
        .assert_ok()
        .assert_json_path("name", "mainstay")
        .assert_json_path_where("version", |version: String| !version.is_empty());

    Ok(())
}

#[laravel::test]
async fn types_are_listed_in_declaration_order(app: Application) -> laravel::Result<()> {
    app.get(format!("{API}/types"))
        .await
        .assert_ok()
        .assert_json_count_at("data", 23)
        .assert_json_path("data.0.handle", "article")
        .assert_json_path("data.1.handle", "blog_post")
        .assert_json_path("data.2.handle", "note")
        .assert_json_path("data.3.handle", "sample")
        .assert_json_path("data.4.handle", "banner")
        .assert_json_path("data.4.shape", "global")
        .assert_json_path("data.5.handle", "person")
        .assert_json_path("data.6.handle", "story")
        .assert_json_path("data.7.handle", "link")
        .assert_json_path("data.8.handle", "board")
        .assert_json_path("data.9.handle", "tag")
        .assert_json_path("data.9.shape", "taxonomy")
        .assert_json_path("data.11.handle", "guide")
        .assert_json_path("data.12.handle", "card")
        .assert_json_path("data.13.handle", "essay")
        .assert_json_path("data.14.handle", "notice")
        .assert_json_path("data.15.handle", "ticker")
        .assert_json_path("data.16.handle", "page")
        .assert_json_path("data.16.routed", true)
        .assert_json_path("data.17.handle", "album")
        .assert_json_path("data.18.handle", "gallery")
        .assert_json_path("data.19.handle", "emblem")
        .assert_json_path("data.19.shape", "global")
        .assert_json_path("data.20.handle", "landing")
        .assert_json_path("data.21.handle", "showcase")
        .assert_json_path("data.22.handle", "slogan");

    Ok(())
}

#[laravel::test]
async fn a_type_describes_its_fields_as_json_schema(app: Application) -> laravel::Result<()> {
    app.get(format!("{API}/types/blog_post"))
        .await
        .assert_ok()
        .assert_json(json!({
            "handle": "blog_post",
            "label": "Blog Post",
            "shape": "entry",
            "routed": false,
            "public": true,
            "input": {
                "type": "object",
                "title": "BlogPost",
                "properties": {
                    "title": { "type": "string", "maxLength": 255 },
                    "content": {
                        "type": ["object", "null"],
                        "properties": { "type": { "const": "doc" }, "content": { "type": "array" } },
                        "required": ["type", "content"],
                    },
                    "slug": { "type": "string", "maxLength": 255 },
                    "words": { "type": ["integer", "null"] },
                    "pinned": { "type": "boolean" },
                },
                "required": ["title", "content", "slug", "words", "pinned"],
                "additionalProperties": false,
            },
        }));

    Ok(())
}

async fn vault(app: &Application, token: Option<&str>) -> laravel::testing::TestResponse {
    let request = app.get(format!("{API}/types/vault"));

    match token {
        Some(token) => request.token(token).await,
        None => request.await,
    }
}

#[laravel::test]
async fn a_global_is_described_without_a_title_and_its_internal_fields_are_left_to_who_edits_it(
    app: Application,
) -> laravel::Result<()> {
    vault(&app, None).await.assert_status(401);
    vault(&app, Some("mst_FakeTestTokenViewer00000000000000000000000000000"))
        .await
        .assert_ok()
        .assert_json(json!({
            "handle": "vault",
            "label": "Vault",
            "shape": "global",
            "routed": false,
            "public": false,
            "input": {
                "type": "object",
                "title": "Vault",
                "properties": { "text": { "type": ["string", "null"] } },
                "required": ["text"],
                "additionalProperties": false,
            },
        }));
    vault(&app, Some("mst_FakeTestTokenAdminGlobals00000000000000000000000"))
        .await
        .assert_ok()
        .assert_json_path_where("input.properties", |properties: serde_json::Value| {
            properties.get("secret").is_some() && properties.get("title").is_none()
        });

    Ok(())
}

#[laravel::test]
async fn an_unknown_type_is_not_found(app: Application) -> laravel::Result<()> {
    app.get(format!("{API}/types/nope")).await.assert_status(401);
    app.get(format!("{API}/types/nope"))
        .token(ADMIN)
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn a_handle_with_a_nul_byte_is_not_found(app: Application) -> laravel::Result<()> {
    for handle in ["%00", "a%00b"] {
        app.get(format!("{API}/types/{handle}")).await.assert_status(401);
        app.get(format!("{API}/entries/{handle}")).await.assert_status(401);
        app.get(format!("{API}/types/{handle}"))
            .token(ADMIN)
            .await
            .assert_not_found();
        app.get(format!("{API}/entries/{handle}"))
            .token(ADMIN)
            .await
            .assert_not_found();
    }

    Ok(())
}

#[laravel::test]
async fn a_path_that_is_not_utf8_is_a_bad_request(app: Application) -> laravel::Result<()> {
    for handle in ["%ff", "a%ffb", "%c3"] {
        app.get(format!("{API}/types/{handle}")).await.assert_status(400);
        app.get(format!("{API}/entries/{handle}/101")).await.assert_status(400);
    }

    Ok(())
}
