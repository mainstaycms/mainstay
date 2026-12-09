//! What a test inside a transaction can't show: writes committed over several connections at once,
//! and a half-done one rolled back. It builds a database of its own beside `DATABASE_URL`'s.

use std::collections::HashSet;

use laravel::db;
use laravel::task;
use laravel::testing::prelude::*;

mod committed;

use committed::app_on_a_database_of_its_own;

const SCRAPS: &str = "/api/mainstay/entries/scrap";
const ADMIN: &str = "mst_FakeTestTokenAdmin000000000000000000000000000000";
const CREATES: usize = 40;
const AT_ONCE: usize = 8;

#[laravel::test(app = app_on_a_database_of_its_own)]
async fn creates_commit_whole_or_not_at_all(app: Application) -> laravel::Result<()> {
    for command in ["migrate:fresh", "mainstay:sync", "db:seed"] {
        app.command(command).await.assert_successful();
    }
    let create = || {
        app.post(SCRAPS)
            .token(ADMIN)
            .json(json!({ "data": { "title": "At once" } }))
    };

    let ids: laravel::Result<Vec<i64>> = task::map(0..CREATES, AT_ONCE, |_| async {
        let created = create().await;
        created.assert_status(201);
        laravel::Result::Ok(created.json()["id"].as_i64().expect("an id"))
    })
    .await;
    let ids = ids?;

    assert_eq!(ids.iter().collect::<HashSet<_>>().len(), CREATES);
    assert_eq!(db::table("scrap").count().await?, CREATES as u64);
    assert_eq!(db::table("scrap_locales").count().await?, CREATES as u64);

    // With the translation's table gone, the entry's own row is written and then the write fails.
    db::query!("DROP TABLE scrap_locales").statement().await?;
    create().await.assert_status(500);
    assert_eq!(db::table("scrap").count().await?, CREATES as u64);

    Ok(())
}
