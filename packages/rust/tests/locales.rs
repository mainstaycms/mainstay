use laravel::testing::prelude::*;

const ENTRIES: &str = "/api/mainstay/entries";

#[laravel::test]
async fn a_listing_holds_and_counts_only_the_locales_entries(app: Application) -> laravel::Result<()> {
    app.get(format!("{ENTRIES}/article?locale=nl"))
        .await
        .assert_ok()
        .assert_json_path("data.0.locale", "nl")
        .assert_json_path("meta.total", 18);

    Ok(())
}

#[laravel::test]
async fn a_translation_has_its_own_values_and_shares_the_rest(app: Application) -> laravel::Result<()> {
    app.get(format!("{ENTRIES}/article/102?locale=%20nl%20"))
        .await
        .assert_ok()
        .assert_json_path("locale", "nl")
        .assert_json_path("slug", "beuk")
        .assert_json_path("blurb", json!(null))
        .assert_json_path("views", 20);

    Ok(())
}

#[laravel::test]
async fn an_entry_not_written_in_the_locale_is_not_found(app: Application) -> laravel::Result<()> {
    app.get(format!("{ENTRIES}/article/128")).await.assert_not_found();
    app.get(format!("{ENTRIES}/article/128?locale=nl")).await.assert_ok();
    app.get(format!("{ENTRIES}/blog_post/2?locale=nl"))
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn a_locale_that_is_not_configured_is_unprocessable(app: Application) -> laravel::Result<()> {
    for path in ["article", "article/101", "note", "article?page=99"] {
        let separator = if path.contains('?') { '&' } else { '?' };

        app.get(format!("{ENTRIES}/{path}{separator}locale=NL"))
            .await
            .assert_unprocessable();
    }

    Ok(())
}

fn dutch_first() -> Application {
    app::testing::configure().with_env("MAINSTAY_LOCALES", "nl,en").create()
}

#[laravel::test(app = dutch_first)]
async fn the_first_configured_locale_is_read_when_none_is_named(app: Application) -> laravel::Result<()> {
    app.get(format!("{ENTRIES}/article/128"))
        .await
        .assert_ok()
        .assert_json_path("locale", "nl");

    Ok(())
}
