use laravel::testing::prelude::*;

const API: &str = "/api/mainstay";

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
        .assert_json_count_at("data", 4)
        .assert_json_path("data.0.handle", "article")
        .assert_json_path("data.1.handle", "blog_post")
        .assert_json_path("data.2.handle", "note")
        .assert_json_path("data.3.handle", "sample");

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
                    "slug": { "type": "string", "maxLength": 255 },
                    "words": { "type": ["integer", "null"] },
                    "pinned": { "type": "boolean" },
                },
                "required": ["title", "slug", "words", "pinned"],
                "additionalProperties": false,
            },
        }));

    Ok(())
}

#[laravel::test]
async fn an_unknown_type_is_not_found(app: Application) -> laravel::Result<()> {
    app.get(format!("{API}/types/nope")).await.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn a_handle_with_a_nul_byte_is_not_found(app: Application) -> laravel::Result<()> {
    for handle in ["%00", "a%00b"] {
        app.get(format!("{API}/types/{handle}")).await.assert_not_found();
        app.get(format!("{API}/entries/{handle}")).await.assert_not_found();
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
