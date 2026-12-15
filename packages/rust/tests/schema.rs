use app::content;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

const API: &str = "/api/mainstay";
const VIEWER: &str = "mst_FakeTestTokenViewer00000000000000000000000000000";
const ADMIN: &str = "mst_FakeTestTokenAdmin000000000000000000000000000000";

async fn schema(app: &Application, secret: Option<&str>) -> TestResponse {
    let request = app.get(format!("{API}/schema"));

    match secret {
        Some(secret) => request.token(secret).await,
        None => request.await,
    }
}

fn private_handles() -> Vec<&'static str> {
    content::types()
        .iter()
        .filter(|content_type| !content_type.is_public)
        .map(|content_type| content_type.handle)
        .collect()
}

#[laravel::test]
async fn nobody_is_described_the_public_types_and_told_of_no_private_one(app: Application) -> laravel::Result<()> {
    let private = private_handles();
    let public = content::types().len() - private.len();
    let response = schema(&app, None).await;

    response
        .assert_ok()
        .assert_header("cache-control", "private, no-store")
        .assert_json_path("$schema", "https://json-schema.org/draft/2020-12/schema");

    let document = response.json();
    let by_handle = document["$defs"]
        .as_object()
        .expect("definitions")
        .keys()
        .filter(|name| name.starts_with(char::is_lowercase))
        .count();
    let text = document.to_string();

    assert_eq!(by_handle, public);
    for handle in private {
        assert!(!text.contains(&format!("\"{handle}\"")), "{handle}");
    }

    Ok(())
}

#[laravel::test]
async fn a_reference_to_several_types_names_them_only_to_a_caller_who_reads_every_one(
    app: Application,
) -> laravel::Result<()> {
    let type_of_either =
        |document: Value| document["$defs"]["link"]["properties"]["either"]["anyOf"][0]["properties"]["type"].clone();

    assert_eq!(
        type_of_either(schema(&app, None).await.json()),
        json!({ "type": "string" })
    );
    assert_eq!(
        type_of_either(schema(&app, Some(VIEWER)).await.json()),
        json!({ "enum": ["sample", "scrap"] })
    );

    Ok(())
}

#[laravel::test]
async fn an_internal_field_is_in_the_definition_only_of_a_caller_who_sees_it(app: Application) -> laravel::Result<()> {
    for (secret, expected) in [(None, false), (Some(VIEWER), false), (Some(ADMIN), true)] {
        let document = schema(&app, secret).await.json();
        let definition = &document["$defs"]["sample"];
        let is_listed = definition["properties"].get("secret").is_some();
        let is_required = definition["required"]
            .as_array()
            .is_some_and(|names| names.iter().any(|name| name == "secret"));

        assert_eq!((is_listed, is_required), (expected, expected), "{secret:?}");
    }

    Ok(())
}

#[laravel::test]
async fn a_token_that_is_not_stored_is_refused_and_a_write_is_not_allowed(app: Application) -> laravel::Result<()> {
    schema(&app, Some("mst_nope"))
        .await
        .assert_status(401)
        .assert_header("www-authenticate", "Bearer");
    app.post(format!("{API}/schema")).await.assert_status(405);
    app.delete(format!("{API}/schema")).await.assert_status(405);

    Ok(())
}
