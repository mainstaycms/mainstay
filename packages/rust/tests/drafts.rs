//! What the contract suite doesn't send of drafts: values at their limits kept as given, a required
//! boolean left empty, ids not given again, and the row a global's or an entry's one draft is held to.

use laravel::db::{self, col, values};
use laravel::testing::prelude::*;
use serde_json::Value;

const SAMPLES: &str = "/api/mainstay/entries/sample";
const DRAFTS: &str = "/api/mainstay/drafts";
const ADMIN: &str = "mst_FakeTestTokenAdmin000000000000000000000000000000";

async fn sample(app: &Application) -> i64 {
    let created = app
        .post(SAMPLES)
        .token(ADMIN)
        .json(json!({ "data": { "title": "t", "code": "c", "quantity": 2, "active": true } }))
        .await;
    created.assert_status(201);

    created.json()["id"].as_i64().expect("an id")
}

async fn save(app: &Application, body: Value) -> Value {
    let saved = app.post(DRAFTS).token(ADMIN).json(body).await;
    saved.assert_ok();

    saved.json()
}

#[laravel::test]
async fn a_required_boolean_held_empty_is_published_as_false(app: Application) -> laravel::Result<()> {
    let id = sample(&app).await;
    let draft = save(
        &app,
        json!({ "type": "sample", "entry": id, "data": { "active": null } }),
    )
    .await;
    assert_eq!(draft["fields"], json!(["active"]));

    let published = app.post(format!("{DRAFTS}/{}/publish", draft["id"])).token(ADMIN).await;

    published.assert_ok();
    published.assert_json_path("active", false);

    Ok(())
}

#[laravel::test]
async fn values_are_published_with_every_digit_nul_and_level_they_were_saved_with(
    app: Application,
) -> laravel::Result<()> {
    // The deepest document taken, which a draft wraps in three objects more.
    let quotes = 1021;
    let deep = format!(
        r#"{{"type":"doc","content":[{}{{"type":"paragraph","content":[{{"type":"text","text":"a\u0000b "}}]}}{}]}}"#,
        r#"{"type":"blockquote","content":["#.repeat(quotes),
        "]}".repeat(quotes),
    );
    let body = format!(
        r#"{{"type":"sample","data":{{"title":"t","code":"c","quantity":2,"weight":0.30000000000000004,"content":{deep}}}}}"#
    );
    let saved = app
        .post(DRAFTS)
        .token(ADMIN)
        .header("content-type", "application/json")
        .body(body)
        .await;
    saved.assert_ok();
    // The answer is too deep for the test client's parser.
    let id: i64 = db::table("mainstay_drafts").value("id").await?.expect("a draft");

    let published = app.post(format!("{DRAFTS}/{id}/publish")).token(ADMIN).await;

    published.assert_ok();
    let content = published.text();
    assert!(content.contains(&deep[..]), "the document is answered as saved");
    assert!(content.contains("0.30000000000000004"));

    Ok(())
}

#[laravel::test]
async fn a_refused_save_writes_nothing_and_a_draft_id_is_not_given_again(app: Application) -> laravel::Result<()> {
    let drafts = || db::table("mainstay_drafts").count();

    app.post(DRAFTS)
        .token(ADMIN)
        .json(json!({ "type": "sample", "data": { "quantity": 11 } }))
        .await
        .assert_unprocessable();
    app.post(DRAFTS)
        .token(ADMIN)
        .json(json!({ "type": "banner", "data": { "code": "c" } }))
        .await
        .assert_not_found();
    assert_eq!(drafts().await?, 0);

    let first = save(&app, json!({ "type": "sample", "data": {} })).await["id"]
        .as_i64()
        .expect("an id");
    app.delete(format!("{DRAFTS}/{first}"))
        .token(ADMIN)
        .await
        .assert_status(204);
    let next = save(&app, json!({ "type": "sample", "data": {} })).await["id"]
        .as_i64()
        .expect("an id");

    assert!(next > first, "{next} {first}");

    Ok(())
}

#[laravel::test]
async fn a_body_that_cannot_be_read_one_way_is_refused_and_one_too_large_comes_first(
    app: Application,
) -> laravel::Result<()> {
    let raw = |body: String| app.post(DRAFTS).header("content-type", "application/json").body(body);

    for body in [
        r#"{"type":"sample","type":"sample","data":{}}"#,
        r#"{"type":"nope","x":1,"x":2}"#,
        r#"{"type":"\ud800","data":{}}"#,
        r#"{"type":"sample","data":{},"x":"\udc00"}"#,
    ] {
        raw(body.to_owned()).await.assert_unprocessable();
    }
    raw(r#"["\ud800"]"#.to_owned()).await.assert_status(401);
    raw(format!(r#"{{"type":"nope"}}{}"#, " ".repeat(1 << 20)))
        .await
        .assert_status(413);
    // Past every id, which is one nothing has.
    app.post(DRAFTS)
        .token(ADMIN)
        .header("content-type", "application/json")
        .body(r#"{"type":"sample","entry":9223372036854775808,"data":{}}"#)
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn a_refused_publish_names_no_target(app: Application) -> laravel::Result<()> {
    let target = sample(&app).await;
    let draft = save(
        &app,
        json!({ "type": "link", "data": { "title": "t", "lead": target } }),
    )
    .await;
    app.delete(format!("{SAMPLES}/{target}"))
        .token(ADMIN)
        .await
        .assert_status(204);

    let refused = app.post(format!("{DRAFTS}/{}/publish", draft["id"])).token(ADMIN).await;

    refused.assert_unprocessable();
    assert!(refused.json()["errors"]["lead"].is_array());
    assert!(!refused.text().contains(&target.to_string()), "{}", refused.text());

    Ok(())
}

#[laravel::test]
async fn an_added_locale_written_live_since_is_no_longer_added(app: Application) -> laravel::Result<()> {
    let id = sample(&app).await;
    let draft = save(
        &app,
        json!({ "type": "sample", "entry": id, "locale": "nl", "data": {} }),
    )
    .await;
    assert_eq!(draft["locales"], json!({ "nl": [] }));
    let path = format!("{DRAFTS}/{}", draft["id"]);

    // Nobody learns of a bad locale; one who may read the draft does, there or not.
    app.get(format!("{path}?locale=de")).await.assert_unauthorized();
    app.get(format!("{DRAFTS}?type=sample&entry={}&locale=de", id + 1000))
        .token(ADMIN)
        .await
        .assert_not_found();
    app.get(format!("{DRAFTS}?type=banner&locale=de"))
        .token(ADMIN)
        .await
        .assert_unprocessable();

    app.patch(format!("{SAMPLES}/{id}"))
        .token(ADMIN)
        .json(json!({ "locale": "nl", "data": { "title": "live" } }))
        .await
        .assert_ok();

    let read = app.get(&path).token(ADMIN).await;
    read.assert_ok();
    assert_eq!(read.json()["locales"], json!({}));
    let published = app.post(format!("{path}/publish")).token(ADMIN).await;
    published.assert_ok();
    published.assert_json_path("title", "t");

    Ok(())
}

#[laravel::test]
async fn the_schema_holds_an_entry_and_a_global_to_one_draft(_app: Application) -> laravel::Result<()> {
    for (handle, entry_id) in [("sample", 5_i64), ("banner", 0)] {
        let insert = || {
            db::table("mainstay_drafts").insert(values! {
                "type": handle,
                entry_id: entry_id,
                changes: "{}",
                updated_at: laravel::now().timestamp(),
            })
        };

        insert().await?;
        assert!(insert().await.is_err(), "{handle}");
        assert_eq!(
            db::table("mainstay_drafts")
                .filter(col("type").eq(handle))
                .count()
                .await?,
            1
        );
    }

    Ok(())
}
