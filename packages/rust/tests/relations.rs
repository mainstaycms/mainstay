//! What the contract suite can't see or doesn't send of relations: the queries a read makes, lists
//! longer than one statement takes, and what a write holds a new reference to.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use laravel::db::{self, col, values};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::Value;

const SAMPLES: &str = "/api/mainstay/entries/sample";
const LINKS: &str = "/api/mainstay/entries/link";
const BOARD: &str = "/api/mainstay/globals/board";
const ADMIN: &str = "mst_FakeTestTokenAdmin000000000000000000000000000000";
const MORE_THAN_A_STATEMENT_BINDS: i64 = 70_000;

async fn create(app: &Application, path: &str, data: Value) -> TestResponse {
    app.post(path).token(ADMIN).json(json!({ "data": data })).await
}

async fn created(app: &Application, path: &str, data: Value) -> i64 {
    let response = create(app, path, data).await;
    response.assert_status(201);

    response.json()["id"].as_i64().expect("an id")
}

async fn sample(app: &Application) -> i64 {
    created(app, SAMPLES, json!({ "title": "t", "code": "c", "quantity": 2 })).await
}

async fn read(app: &Application, path: String) -> Value {
    let response = app.get(path).token(ADMIN).await;
    response.assert_ok();

    response.json()
}

#[laravel::test]
async fn a_read_makes_no_more_queries_for_many_references_than_for_one(app: Application) -> laravel::Result<()> {
    let queries = Arc::new(AtomicUsize::new(0));
    db::listen({
        let queries = queries.clone();
        move |_| {
            queries.fetch_add(1, Ordering::SeqCst);
        }
    });
    let mut targets = Vec::new();
    for _ in 0..12 {
        targets.push(sample(&app).await);
    }
    let mixed: Vec<Value> = targets.iter().map(|id| json!({ "type": "sample", "id": id })).collect();
    let few = created(
        &app,
        LINKS,
        json!({ "title": "l", "lead": targets[0], "mixed": [mixed[0]] }),
    )
    .await;
    let many = created(
        &app,
        LINKS,
        json!({ "title": "l", "lead": targets[0], "many": targets, "mixed": mixed }),
    )
    .await;

    let cost = async |path: String| {
        let before = queries.load(Ordering::SeqCst);
        read(&app, path).await;

        queries.load(Ordering::SeqCst) - before
    };

    assert!(cost(format!("{LINKS}/{few}")).await > 0);
    assert_eq!(
        cost(format!("{LINKS}/{many}")).await,
        cost(format!("{LINKS}/{few}")).await
    );
    // A page of entries costs what one does.
    assert_eq!(
        cost(LINKS.to_owned() + "?perPage=2").await,
        cost(LINKS.to_owned() + "?perPage=1").await
    );
    // Stories name each other, so every level of the deepest read has references to follow.
    let one_story = cost("/api/mainstay/entries/story/1?depth=3".to_owned()).await;
    let every_story = cost("/api/mainstay/entries/story?depth=3".to_owned()).await;
    assert!(every_story <= one_story + 2, "{every_story} against {one_story}");

    Ok(())
}

#[laravel::test]
async fn a_list_longer_than_a_statement_binds_is_checked_read_and_held(app: Application) -> laravel::Result<()> {
    let lead = sample(&app).await;
    let link = created(&app, LINKS, json!({ "title": "l", "lead": lead })).await;
    let path = format!("{LINKS}/{link}");
    let missing: Vec<i64> = (0..MORE_THAN_A_STATEMENT_BINDS)
        .map(|index| 1_000_000 + index)
        .collect();

    let refused = app
        .patch(&path)
        .token(ADMIN)
        .json(json!({ "data": { "many": missing } }))
        .await;
    refused.assert_status(422);

    // As if every target had been trashed since: the read looks them all up and embeds none.
    db::table("link")
        .filter(col("id").eq(link))
        .update(values! { many: serde_json::to_string(&missing)? })
        .await?;
    assert_eq!(read(&app, path.clone()).await["many"], json!(missing));
    app.patch(&path)
        .token(ADMIN)
        .json(json!({ "data": { "many": missing } }))
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test]
async fn a_refused_write_leaves_the_entry_as_it_was(app: Application) -> laravel::Result<()> {
    let lead = sample(&app).await;
    let link = created(&app, LINKS, json!({ "title": "l", "lead": lead })).await;
    let before = read(&app, format!("{LINKS}/{link}?depth=0")).await;

    let refused = app
        .patch(format!("{LINKS}/{link}"))
        .token(ADMIN)
        .json(json!({ "data": { "title": "changed", "many": [lead, 999_999] } }))
        .await;
    refused.assert_status(422);
    assert!(refused.json()["errors"]["many"].is_array());
    assert_eq!(read(&app, format!("{LINKS}/{link}?depth=0")).await, before);

    Ok(())
}

#[laravel::test]
async fn a_create_cannot_name_the_entry_it_is_about_to_be(app: Application) -> laravel::Result<()> {
    let person = "/api/mainstay/entries/person";
    let first = created(&app, person, json!({ "title": "p", "rate": 1 })).await;

    create(&app, person, json!({ "title": "p", "rate": 1, "mentor": first + 1 }))
        .await
        .assert_status(422);

    Ok(())
}

#[laravel::test]
async fn a_localized_reference_is_held_only_in_the_locale_it_is_written_in(app: Application) -> laravel::Result<()> {
    let target = sample(&app).await;
    let put = async |data: Value, locale: &str| {
        app.put(BOARD)
            .token(ADMIN)
            .json(json!({ "data": data, "locale": locale }))
            .await
    };
    let picks = json!([{ "type": "sample", "id": target }]);
    put(json!({ "lead": target, "picks": picks }), "en").await.assert_ok();
    app.delete(format!("{SAMPLES}/{target}"))
        .token(ADMIN)
        .await
        .assert_status(204);

    put(json!({ "lead": target, "picks": picks }), "en").await.assert_ok();
    put(json!({ "lead": target }), "nl").await.assert_status(422);
    put(json!({ "picks": picks }), "nl").await.assert_ok();

    Ok(())
}
