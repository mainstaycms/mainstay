//! A publish of an entry's draft waits for the entry before it reads which locales the entry has,
//! which only a writer holding the entry from another connection shows. One test to a file: the
//! tests of a file share the database of their own.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use laravel::db::{self, Values, col};
use laravel::task;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};

mod committed;

use committed::app_on_a_database_of_its_own;

const API: &str = "/api/mainstay";
const ADMIN: &str = "mst_FakeTestTokenAdmin000000000000000000000000000000";

#[laravel::test(app = app_on_a_database_of_its_own)]
async fn a_translation_added_while_a_publish_waited_is_updated_not_added_again(
    app: Application,
) -> laravel::Result<()> {
    for command in ["migrate:fresh", "mainstay:sync", "db:seed"] {
        app.command(command).await.assert_successful();
    }
    let created = app
        .post(format!("{API}/entries/sample"))
        .token(ADMIN)
        .json(json!({ "data": { "title": "t", "code": "c", "quantity": 2 } }))
        .await;
    created.assert_status(201);
    let id = created.json()["id"].as_i64().expect("an id");
    // Adds the translation, with only an optional field in it.
    let saved = app
        .post(format!("{API}/drafts"))
        .token(ADMIN)
        .json(json!({ "type": "sample", "entry": id, "locale": "nl", "data": { "caption": "drafted" } }))
        .await;
    saved.assert_ok();
    let draft = saved.json()["id"].as_i64().expect("an id");

    let now = || Timestamp::from_second(laravel::now().timestamp().as_second());
    let held = Arc::new(AtomicBool::new(false));
    let holding = Arc::clone(&held);
    let holder = task::spawn(async move {
        db::default_connection()?
            .transaction(async |_| {
                db::table("sample")
                    .filter(col("id").eq(id))
                    .update(Values::new().set("updated_at", now()?))
                    .await?;
                let translation = Values::new()
                    .set("parent_id", id)
                    .set("locale", "nl")
                    .set("title", "live")
                    .set("motto", "hallo");
                db::table("sample_locales").insert(translation).await?;
                holding.store(true, Ordering::SeqCst);
                task::sleep(1500.milliseconds()).await;

                laravel::Result::Ok(())
            })
            .await
    });
    wait_until_held(&held).await;
    let published = app.post(format!("{API}/drafts/{draft}/publish")).token(ADMIN).await;
    holder.await.expect("the holder ran")?;

    published.assert_ok();
    let read = app
        .get(format!("{API}/entries/sample/{id}?locale=nl"))
        .token(ADMIN)
        .await;
    read.assert_json_path("title", "live");
    read.assert_json_path("caption", "drafted");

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
