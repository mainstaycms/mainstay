//! What the contract suite can't send of paths: entries from before their type had a route, rows
//! left by a type that lost one, and a publish whose steps would collide one by one.

use app::content::{self, paths};
use laravel::db::{self, col, values};
use laravel::testing::prelude::*;
use serde_json::Value;

const PAGES: &str = "/api/mainstay/entries/page";
const DRAFTS: &str = "/api/mainstay/drafts";
const PATH: &str = "/api/mainstay/path";
const ADMIN: &str = "mst_FakeTestTokenAdmin000000000000000000000000000000";

async fn page(app: &Application, section: &str, slug: &str, dutch: &str) -> i64 {
    let created = app
        .post(PAGES)
        .token(ADMIN)
        .json(json!({ "data": { "title": "t", "section": section, "slug": slug } }))
        .await;
    created.assert_status(201);
    let id = created.json()["id"].as_i64().expect("an id");
    update(app, id, json!({ "title": "t", "slug": dutch }), "nl").await;

    id
}

async fn update(app: &Application, id: i64, data: Value, locale: &str) {
    app.patch(format!("{PAGES}/{id}"))
        .token(ADMIN)
        .json(json!({ "data": data, "locale": locale }))
        .await
        .assert_ok();
}

async fn uri(app: &Application, id: i64, locale: &str) -> Value {
    let read = app.get(format!("{PAGES}/{id}?locale={locale}")).token(ADMIN).await;
    read.assert_ok();

    read.json()["uri"].clone()
}

#[laravel::test]
async fn sync_gives_entries_from_before_a_route_the_paths_that_can_be_had(app: Application) -> laravel::Result<()> {
    let first = page(&app, "news", "one", "een").await;
    let second = page(&app, "news", "two", "twee").await;
    let third = page(&app, "news", "three", "drie").await;
    db::table("mainstay_paths").delete().await?;
    // What no write would store: a value that is no path segment, and one another entry has.
    let slug_of = |id: i64, slug: &'static str| {
        db::table("page_locales")
            .filter(col("parent_id").eq(id) & col("locale").eq("nl"))
            .update(values! { slug: slug })
    };
    slug_of(second, "een").await?;
    slug_of(third, "Not One").await?;
    db::table("mainstay_paths")
        .insert(values! { locale: "en", path: "/gone", type: "sample", entry_id: 1 })
        .await?;
    assert_eq!(uri(&app, first, "en").await, Value::Null);

    let left_out = paths::fill_in(content::types()).await?;

    assert_eq!(left_out.len(), 2, "{left_out:?}");
    assert_eq!(uri(&app, first, "nl").await, "/news/pagina/een");
    assert_eq!(uri(&app, second, "en").await, "/news/two");
    assert_eq!(uri(&app, second, "nl").await, Value::Null);
    assert_eq!(uri(&app, third, "nl").await, Value::Null);
    assert!(paths::find("/gone", "en").await?.is_none());
    assert_eq!(paths::fill_in(content::types()).await?.len(), 2);

    Ok(())
}

#[laravel::test]
async fn a_locale_that_never_had_a_path_stands_in_the_way_of_its_own_writes_only(
    app: Application,
) -> laravel::Result<()> {
    let id = page(&app, "news", "one", "een").await;
    db::table("mainstay_paths").delete().await?;
    db::table("page_locales")
        .filter(col("parent_id").eq(id))
        .update(values! { slug: "Not One" })
        .await?;

    // Names nothing a path is built from, so it succeeds and the paths stay unbuilt.
    update(&app, id, json!({ "title": "other" }), "en").await;
    assert_eq!(uri(&app, id, "en").await, Value::Null);

    // Names one, so that locale's path is owed, and the stored slug is none.
    let refused = app
        .patch(format!("{PAGES}/{id}"))
        .token(ADMIN)
        .json(json!({ "data": { "section": "blog" } }))
        .await;
    refused.assert_unprocessable().assert_json_count_at("errors", 2);

    update(&app, id, json!({ "slug": "one" }), "en").await;
    assert_eq!(uri(&app, id, "en").await, "/news/one");
    assert_eq!(uri(&app, id, "nl").await, Value::Null);
    update(&app, id, json!({ "slug": "een" }), "nl").await;
    assert_eq!(uri(&app, id, "nl").await, "/news/pagina/een");

    Ok(())
}

#[laravel::test]
async fn a_publish_judges_the_paths_it_leaves_and_none_between_its_steps(app: Application) -> laravel::Result<()> {
    let holder = page(&app, "to", "other", "een").await;
    let id = page(&app, "from", "one", "een").await;
    let save = |data: Value, locale: &'static str| {
        app.post(DRAFTS)
            .token(ADMIN)
            .json(json!({ "type": "page", "entry": id, "data": data, "locale": locale }))
    };
    // Once the English step has moved the section, the Dutch path is `holder`'s until the Dutch
    // step moves the slug.
    save(json!({ "section": "to", "title": "moved" }), "en")
        .await
        .assert_ok();
    let draft = save(json!({ "slug": "twee" }), "nl").await;
    draft.assert_ok();

    app.post(format!("{DRAFTS}/{}/publish", draft.json()["id"]))
        .token(ADMIN)
        .await
        .assert_ok()
        .assert_json_path("uri", "/to/one");

    assert_eq!(uri(&app, id, "nl").await, "/to/pagina/twee");
    assert_eq!(uri(&app, holder, "nl").await, "/to/pagina/een");

    Ok(())
}

#[laravel::test]
async fn a_path_no_entry_could_have_finds_nothing(app: Application) -> laravel::Result<()> {
    page(&app, "news", "one", "een").await;

    for query in ["uri=%2Fnews%2Fone%00x", "uri=%2FNEWS%2FONE", "uri=%2Fnews%2Fon%C3%A9"] {
        app.get(format!("{PATH}?{query}")).await.assert_not_found();
    }

    Ok(())
}
