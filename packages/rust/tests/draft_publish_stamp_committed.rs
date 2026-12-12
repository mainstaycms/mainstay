//! The stamps of a new entry a draft publishes in two locales, which only a publish kept waiting
//! between its two writes shows. One test to a file: the tests of a file share the database of
//! their own.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use laravel::db::{self, Values};
use laravel::task;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

mod committed;

use committed::app_on_a_database_of_its_own;

const API: &str = "/api/mainstay";
const ADMIN: &str = "mst_FakeTestTokenAdmin000000000000000000000000000000";

async fn id_of(app: &Application, path: &str, body: serde_json::Value) -> i64 {
    let answer = app.post(format!("{API}{path}")).token(ADMIN).json(body).await;
    assert!([200, 201].contains(&answer.status().as_u16()), "{}", answer.text());

    answer.json()["id"].as_i64().expect("an id")
}

#[laravel::test(app = app_on_a_database_of_its_own)]
async fn a_new_entry_published_in_two_locales_was_last_written_when_it_was_made(
    app: Application,
) -> laravel::Result<()> {
    for command in ["migrate:fresh", "mainstay:sync", "db:seed"] {
        app.command(command).await.assert_successful();
    }
    let label = id_of(&app, "/entries/label", json!({ "data": { "title": "l" } })).await;
    let card = json!({ "data": { "title": "before", "labels": [label] } });
    let next = id_of(&app, "/entries/card", card).await + 1;
    let draft = id_of(
        &app,
        "/drafts",
        json!({ "type": "card", "data": { "title": "en", "labels": [label] } }),
    )
    .await;
    id_of(
        &app,
        "/drafts",
        json!({ "type": "card", "draft": draft, "locale": "nl", "data": { "title": "nl" } }),
    )
    .await;

    // The new entry's term row, taken first and never committed, keeps the publish waiting between
    // its create and its second locale while the clock moves on.
    let held = Arc::new(AtomicBool::new(false));
    let holding = Arc::clone(&held);
    let holder = task::spawn(async move {
        db::default_connection()?
            .transaction(async |_| {
                let term = Values::new()
                    .set("term_id", label)
                    .set("entry_type", "card")
                    .set("entry_id", next)
                    .set("position", 0_i64);
                db::table("label_entries").insert(term).await?;
                holding.store(true, Ordering::SeqCst);
                task::sleep(1500.milliseconds()).await;

                laravel::Result::<()>::Err(laravel::Error::msg("rolled back"))
            })
            .await
    });
    wait_until_held(&held).await;
    let publisher = app.clone();
    let publish = task::spawn(async move {
        publisher
            .post(format!("{API}/drafts/{draft}/publish"))
            .token(ADMIN)
            .await
    });
    task::sleep(500.milliseconds()).await;
    app.travel(1.hour());

    assert!(holder.await.expect("the holder ran").is_err());
    let published = publish.await.expect("the publish ran");
    published.assert_ok();
    published.assert_json_path("id", next);
    let entry = published.json();
    assert_eq!(entry["updatedAt"], entry["createdAt"], "{entry}");

    Ok(())
}

async fn wait_until_held(held: &AtomicBool) {
    for _ in 0..1000 {
        if held.load(Ordering::SeqCst) {
            return;
        }
        task::sleep(10.milliseconds()).await;
    }
    panic!("the holder never took the row");
}
