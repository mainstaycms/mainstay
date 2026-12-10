//! What the contract suite can't see or doesn't send of terms: the queries a read makes, lists
//! longer than one statement writes, and the rows behind a list.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use laravel::db::{self, col, values};
use laravel::testing::prelude::*;
use serde_json::Value;

const CARDS: &str = "/api/mainstay/entries/card";
const LABELS: &str = "/api/mainstay/entries/label";
const ADMIN: &str = "mst_FakeTestTokenAdmin000000000000000000000000000000";
/// Past the rows of one insert, and past the ids one query binds.
const MANY_TERMS: i64 = 12_000;
const FIRST_ID: i64 = 1_000;

async fn created(app: &Application, path: &str, data: Value) -> i64 {
    let response = app.post(path).token(ADMIN).json(json!({ "data": data })).await;
    response.assert_status(201);

    response.json()["id"].as_i64().expect("an id")
}

async fn read(app: &Application, path: String) -> Value {
    let response = app.get(path).token(ADMIN).await;
    response.assert_ok();

    response.json()
}

async fn rows_of(card: i64) -> laravel::Result<u64> {
    db::table("label_entries")
        .filter(col("entry_type").eq("card"))
        .filter(col("entry_id").eq(card))
        .count()
        .await
}

#[laravel::test]
async fn a_read_makes_no_more_queries_for_many_terms_or_entries_than_for_one(app: Application) -> laravel::Result<()> {
    let queries = Arc::new(AtomicUsize::new(0));
    db::listen({
        let queries = queries.clone();
        move |_| {
            queries.fetch_add(1, Ordering::SeqCst);
        }
    });
    let mut labels = Vec::new();
    for _ in 0..8 {
        labels.push(created(&app, LABELS, json!({ "title": "l" })).await);
    }
    let few = created(&app, CARDS, json!({ "title": "c", "labels": [labels[0]] })).await;
    let many = created(
        &app,
        CARDS,
        json!({ "title": "c", "labels": labels, "tags": [1, 2, 3] }),
    )
    .await;

    let cost = async |path: String| {
        let before = queries.load(Ordering::SeqCst);
        read(&app, path).await;

        queries.load(Ordering::SeqCst) - before
    };

    assert_eq!(
        cost(format!("{CARDS}/{many}")).await,
        cost(format!("{CARDS}/{few}")).await + 1,
        "one more for the tags the other holds none of"
    );
    assert_eq!(
        cost(CARDS.to_owned() + "?perPage=2&depth=0").await,
        cost(CARDS.to_owned() + "?perPage=1&depth=0").await
    );

    Ok(())
}

#[laravel::test]
async fn a_list_longer_than_a_statement_takes_is_written_read_and_filtered_on(app: Application) -> laravel::Result<()> {
    let ids: Vec<i64> = (FIRST_ID..FIRST_ID + MANY_TERMS).rev().collect();
    for chunk in ids.chunks(1_000) {
        let rows: Vec<_> = chunk
            .iter()
            .map(|id| {
                values! {
                    id: *id,
                    created_at: laravel::now().timestamp(),
                    updated_at: laravel::now().timestamp(),
                }
            })
            .collect();
        db::table("label").insert(rows).await?;
    }

    let card = created(&app, CARDS, json!({ "title": "c", "labels": ids })).await;
    let path = format!("{CARDS}/{card}?depth=0");
    assert_eq!(read(&app, path.clone()).await["labels"], json!(ids));

    let turned: Vec<i64> = ids.iter().rev().copied().collect();
    app.patch(format!("{CARDS}/{card}"))
        .token(ADMIN)
        .json(json!({ "data": { "labels": turned } }))
        .await
        .assert_ok();
    assert_eq!(read(&app, path).await["labels"], json!(turned));
    assert_eq!(rows_of(card).await?, MANY_TERMS as u64);

    let holding = format!("{CARDS}?depth=0&where=%7B%22labels%22:{FIRST_ID}%7D");
    assert_eq!(read(&app, holding).await["meta"]["total"], 1);

    Ok(())
}

#[laravel::test]
async fn a_huge_id_is_a_term_that_is_not_there_and_matches_nothing(app: Application) -> laravel::Result<()> {
    app.post(CARDS)
        .token(ADMIN)
        .json(json!({ "data": { "title": "c", "labels": [i64::MAX] } }))
        .await
        .assert_status(422);
    let holding = format!("{CARDS}?where=%7B%22labels%22:{}%7D", i64::MAX);
    assert_eq!(read(&app, holding).await["meta"]["total"], 0);
    app.get(format!("{CARDS}?where=%7B%22labels%22:9223372036854775808%7D"))
        .await
        .assert_status(422);

    Ok(())
}

#[laravel::test]
async fn where_on_terms_finds_no_trashed_term_and_takes_no_other_operator(app: Application) -> laravel::Result<()> {
    let label = created(&app, LABELS, json!({ "title": "l" })).await;
    created(&app, CARDS, json!({ "title": "c", "labels": [label] })).await;
    let holding = format!("{CARDS}?where=%7B%22labels%22:{label}%7D");
    assert_eq!(read(&app, holding.clone()).await["meta"]["total"], 1);

    app.get(format!("{CARDS}?where=%7B%22labels%22:%7B%22!=%22:{label}%7D%7D"))
        .await
        .assert_status(422)
        .assert_json_path_where("message", |message: String| !message.is_empty());

    app.delete(format!("{LABELS}/{label}"))
        .token(ADMIN)
        .await
        .assert_status(204);
    assert_eq!(read(&app, holding).await["meta"]["total"], 0);

    Ok(())
}
