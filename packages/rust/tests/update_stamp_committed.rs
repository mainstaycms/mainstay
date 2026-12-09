//! The stamp of a write that waited for the entry's row, which only committed writes from two
//! connections show. One test to a file: the tests of a file share the database of their own.

use laravel::db::{self, Values};
use laravel::task;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};

mod committed;

use committed::app_on_a_database_of_its_own;

const SAMPLES: &str = "/api/mainstay/entries/sample";
const ADMIN: &str = "mst_FakeTestTokenAdmin000000000000000000000000000000";

async fn create_one(app: &Application) -> i64 {
    let created = app
        .post(SAMPLES)
        .token(ADMIN)
        .json(json!({ "data": { "title": "t", "code": "c", "quantity": 2 } }))
        .await;
    created.assert_status(201);

    created.json()["id"].as_i64().expect("an id")
}

async fn patch_rank(app: &Application, id: i64) -> u16 {
    app.patch(format!("{SAMPLES}/{id}"))
        .token(ADMIN)
        .json(json!({ "data": { "rank": 2 } }))
        .await
        .status()
        .as_u16()
}

#[laravel::test(app = app_on_a_database_of_its_own)]
async fn an_update_that_waited_for_the_row_is_not_stamped_before_the_writer_it_waited_for(
    app: Application,
) -> laravel::Result<()> {
    for command in ["migrate:fresh", "mainstay:sync", "db:seed"] {
        app.command(command).await.assert_successful();
    }
    let id = create_one(&app).await;
    let now = || Timestamp::from_second(laravel::now().timestamp().as_second());

    let holder = task::spawn(async move {
        db::default_connection()?
            .transaction(async |_| {
                let row = db::table("sample").filter(db::col("id").eq(id));
                row.clone().update(Values::new().set("updated_at", now()?)).await?;
                task::sleep(1500.milliseconds()).await;
                let stamp = now()?;
                row.update(Values::new().set("updated_at", stamp)).await?;

                laravel::Result::Ok(stamp)
            })
            .await
    });
    // Long enough for the holder to have taken the row, shorter than it holds it.
    task::sleep(300.milliseconds()).await;
    assert_eq!(patch_rank(&app, id).await, 200);
    let held_stamp = holder.await.expect("the holder ran")?;

    let updated_at: Timestamp = app.get(format!("{SAMPLES}/{id}")).token(ADMIN).await.json()["updatedAt"]
        .as_str()
        .expect("a stamp")
        .parse()?;
    assert!(
        updated_at >= held_stamp,
        "updatedAt went back from {held_stamp} to {updated_at}"
    );

    Ok(())
}
