//! The stamp of a write that waited for the global's record, which only committed writes from two
//! connections show. One test to a file: the tests of a file share the database of their own.

use laravel::db::{self, Values};
use laravel::task;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use serde_json::Value;

mod committed;

use committed::app_on_a_database_of_its_own;

const BANNER: &str = "/api/mainstay/globals/banner";
const ADMIN: &str = "mst_FakeTestTokenAdmin000000000000000000000000000000";

async fn put(app: &Application, path: &str, body: Value) -> (u16, Value) {
    let answer = app.put(path).token(ADMIN).json(body).await;

    (answer.status().as_u16(), answer.json())
}

async fn read(app: &Application, path: &str, locale: &str) -> Value {
    let answer = app.get(format!("{path}?locale={locale}")).token(ADMIN).await;
    answer.assert_ok();

    answer.json()
}

async fn fresh(app: &Application) {
    for command in ["migrate:fresh", "mainstay:sync", "db:seed"] {
        app.command(command).await.assert_successful();
    }
}

#[laravel::test(app = app_on_a_database_of_its_own)]
async fn a_write_that_waited_for_the_record_is_not_stamped_before_the_writer_it_waited_for(
    app: Application,
) -> laravel::Result<()> {
    fresh(&app).await;
    put(
        &app,
        BANNER,
        json!({ "data": { "heading": "Hallo", "code": "c", "quantity": 2 }, "locale": "nl" }),
    )
    .await;
    let now = || Timestamp::from_second(laravel::now().timestamp().as_second());

    let holder = task::spawn(async move {
        db::default_connection()?
            .transaction(async |_| {
                let record = db::table("banner").filter(db::col("site_id").eq(1));
                record.clone().update(Values::new().set("updated_at", now()?)).await?;
                task::sleep(1500.milliseconds()).await;
                let stamp = now()?;
                record.update(Values::new().set("updated_at", stamp)).await?;

                laravel::Result::Ok(stamp)
            })
            .await
    });
    // Long enough for the holder to have taken the row, shorter than it holds it.
    task::sleep(300.milliseconds()).await;
    assert_eq!(
        put(&app, BANNER, json!({ "data": { "rank": 2 }, "locale": "nl" }))
            .await
            .0,
        200
    );
    let held_stamp = holder.await.expect("the holder ran")?;

    let updated_at: Timestamp = read(&app, BANNER, "nl").await["updatedAt"]
        .as_str()
        .expect("a stamp")
        .parse()?;
    assert!(
        updated_at >= held_stamp,
        "updatedAt went back from {held_stamp} to {updated_at}"
    );

    Ok(())
}
