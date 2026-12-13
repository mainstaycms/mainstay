//! Writes racing for paths over several connections, committed, which a test inside a transaction
//! can't show. It builds a database of its own beside `DATABASE_URL`'s.

use laravel::db::{self, col};
use laravel::task;
use laravel::testing::prelude::*;
use serde_json::Value;

mod committed;

use committed::app_on_a_database_of_its_own;

const PAGES: &str = "/api/mainstay/entries/page";
const ADMIN: &str = "mst_FakeTestTokenAdmin000000000000000000000000000000";
const ROUNDS: usize = 10;
const WRITERS: usize = 16;

fn page(section: &str, slug: &str) -> Value {
    json!({ "data": { "title": "t", "section": section, "slug": slug } })
}

/// Every answer is `success` or the 422 of a path, and how many were `success`.
fn successes(answers: &[(u16, Value)], success: u16) -> usize {
    for (status, body) in answers {
        if *status != success {
            assert_eq!(*status, 422, "{body}");
            assert!(body["errors"]["slug"].is_array(), "{body}");
        }
    }

    answers.iter().filter(|(status, _)| *status == success).count()
}

#[laravel::test(app = app_on_a_database_of_its_own)]
async fn writes_racing_for_paths_leave_one_holder_each(app: Application) -> laravel::Result<()> {
    for command in ["migrate:fresh", "mainstay:sync", "db:seed"] {
        app.command(command).await.assert_successful();
    }
    let create = async |section: &str, slug: &str| {
        let answer = app.post(PAGES).token(ADMIN).json(page(section, slug)).await;

        laravel::Result::Ok((answer.status().as_u16(), answer.json()))
    };
    let patch = async |id: i64, data: Value| {
        let answer = app
            .patch(format!("{PAGES}/{id}"))
            .token(ADMIN)
            .json(json!({ "data": data }))
            .await;

        laravel::Result::Ok((answer.status().as_u16(), answer.json()))
    };

    for round in 0..ROUNDS {
        let section = format!("race{round}");
        let answers: laravel::Result<Vec<_>> = task::map(0..WRITERS, WRITERS, |_| create(&section, "one")).await;
        assert_eq!(successes(&answers?, 201), 1);
        assert_eq!(
            db::table("page")
                .filter(col("section").eq(section.as_str()))
                .count()
                .await?,
            1,
            "a refused create leaves no entry"
        );

        // Two entries translated, then each moved to the other's section and slug: paths taken in
        // two locales, and waited for in a circle.
        let (x, y) = (format!("x{round}"), format!("y{round}"));
        let mut ids = Vec::new();
        for (own, slug) in [(&x, "a"), (&y, "b")] {
            let (status, body) = create(own, slug).await?;
            assert_eq!(status, 201, "{body}");
            let id = body["id"].as_i64().expect("an id");
            let translated = app
                .patch(format!("{PAGES}/{id}"))
                .token(ADMIN)
                .json(json!({ "data": { "title": "t", "slug": slug }, "locale": "nl" }))
                .await;
            translated.assert_ok();
            ids.push(id);
        }
        let answers: laravel::Result<Vec<_>> = task::map(0..2, 2, |writer| {
            let (section, slug) = [(&y, "b"), (&x, "a")][writer];

            patch(ids[writer], json!({ "section": section, "slug": slug }))
        })
        .await;
        assert_eq!(successes(&answers?, 200), 0, "neither gives up its path first");

        // A trash of the holder, raced by those who want its path.
        let answers: laravel::Result<Vec<_>> = task::map(0..WRITERS, WRITERS, async |writer| {
            if writer == 0 {
                let trashed = app.delete(format!("{PAGES}/{}", ids[0])).token(ADMIN).await;
                trashed.assert_status(204);

                laravel::Result::Ok((201, Value::Null))
            } else {
                create(&x, "a").await
            }
        })
        .await;
        assert!(successes(&answers?, 201) <= 2);
    }

    // No path without its entry, and no entry without its paths.
    let paths = db::table("mainstay_paths").count().await?;
    let written = db::table("page_locales")
        .join("page", col("page.id").eq(col("page_locales.parent_id")))
        .filter(col("page.deleted_at").is_null())
        .count()
        .await?;
    assert_eq!(paths, written);

    Ok(())
}
