//! A write that finds SQLite's one writer busy for longer than a connection waits for its turn. One
//! test to a file: the tests of a file share the database of their own.

use std::time::Duration;

use laravel::db::{self, col, values};
use laravel::task;
use laravel::testing::prelude::*;

mod committed;

use committed::app_with_a_short_wait_for_the_write_lock;

const SAMPLES: &str = "/api/mainstay/entries/sample";
const ADMIN: &str = "mst_FakeTestTokenAdmin000000000000000000000000000000";
const HELD: Duration = Duration::from_millis(600);

#[laravel::test(app = app_with_a_short_wait_for_the_write_lock)]
async fn a_create_outwaits_a_writer_that_holds_the_database_long(app: Application) -> laravel::Result<()> {
    for command in ["migrate:fresh", "mainstay:sync", "db:seed"] {
        app.command(command).await.assert_successful();
    }
    // Elsewhere a write of another row does not make a create wait.
    let connection = db::default_connection()?;
    if connection.driver() != db::Driver::Sqlite {
        return Ok(());
    }

    let holder = connection.transaction(async |_| {
        db::table("sample")
            .filter(col("id").eq(0))
            .update(values! { code: "held" })
            .await?;
        task::sleep(HELD).await;

        Ok(())
    });
    let create = async {
        // Long enough for the holder to have the lock, and far short of how long it keeps it.
        task::sleep(HELD / 6).await;
        let sample = json!({ "data": { "title": "t", "code": "c", "quantity": 2 } });

        app.post(SAMPLES).token(ADMIN).json(sample).await
    };

    let (held, created) = task::join!(holder, create);
    held?;
    created.assert_status(201);

    Ok(())
}
