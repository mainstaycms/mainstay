//! Writes to one entry from several connections at once, which a test inside a transaction can't
//! show. It builds a database of its own beside `DATABASE_URL`'s.

use std::collections::HashSet;

use laravel::db;
use laravel::task;
use laravel::testing::prelude::*;
use serde_json::Value;

mod committed;

use committed::app_on_a_database_of_its_own;

const SAMPLES: &str = "/api/mainstay/entries/sample";
const ADMIN: &str = "mst_FakeTestTokenAdmin000000000000000000000000000000";
const AT_ONCE: usize = 12;

async fn create(app: &Application) -> laravel::Result<i64> {
    let created = app
        .post(SAMPLES)
        .token(ADMIN)
        .json(json!({ "data": { "title": "t", "code": "c", "quantity": 2 } }))
        .await;
    created.assert_status(201);

    Ok(created.json()["id"].as_i64().expect("an id"))
}

async fn patch(app: &Application, id: i64, body: Value) -> u16 {
    app.patch(format!("{SAMPLES}/{id}"))
        .token(ADMIN)
        .json(body)
        .await
        .status()
        .as_u16()
}

async fn trash(app: &Application, id: i64) -> u16 {
    app.delete(format!("{SAMPLES}/{id}"))
        .token(ADMIN)
        .await
        .status()
        .as_u16()
}

async fn read(app: &Application, id: i64, locale: &str) -> laravel::testing::TestResponse {
    app.get(format!("{SAMPLES}/{id}?locale={locale}")).token(ADMIN).await
}

async fn at_once<T: Send + 'static, Fut: Future<Output = T> + Send + 'static>(
    count: usize,
    run: impl Fn(usize) -> Fut + Send + Sync + Clone + 'static,
) -> Vec<T> {
    let results: laravel::Result<Vec<T>> = task::map(0..count, AT_ONCE, move |index| {
        let run = run.clone();

        async move { laravel::Result::Ok(run(index).await) }
    })
    .await;

    results.expect("every request is answered")
}

#[laravel::test(app = app_on_a_database_of_its_own)]
async fn racing_writes_to_one_entry_never_fail_and_keep_what_each_wrote(app: Application) -> laravel::Result<()> {
    for command in ["migrate:fresh", "mainstay:sync", "db:seed"] {
        app.command(command).await.assert_successful();
    }

    // Different fields: every one survives.
    let id = create(&app).await?;
    let changes = [
        json!({ "rank": 7 }),
        json!({ "score": 3.5 }),
        json!({ "checked": true }),
        json!({ "at": "2026-01-01T00:00:00Z" }),
        json!({ "secret": "mine" }),
        json!({ "quantity": 9 }),
        json!({ "code": "zz" }),
        json!({ "tone": "cool" }),
        json!({ "caption": "Cap" }),
        json!({ "notes": "Notes" }),
        json!({ "size": "l" }),
        json!({ "weight": 4 }),
    ];
    let statuses = at_once(changes.len() * 3, {
        let app = app.clone();
        let changes = changes.clone();
        move |index| {
            let app = app.clone();
            let data = changes[index % changes.len()].clone();

            async move { patch(&app, id, json!({ "data": data })).await }
        }
    })
    .await;
    assert!(statuses.iter().all(|status| *status == 200), "{statuses:?}");
    let entry = read(&app, id, "en").await.json();
    for (field, value) in [
        ("rank", json!(7)),
        ("score", json!(3.5)),
        ("checked", json!(true)),
        ("at", json!("2026-01-01T00:00:00Z")),
        ("secret", json!("mine")),
        ("quantity", json!(9)),
        ("code", json!("zz")),
        ("tone", json!("cool")),
        ("caption", json!("Cap")),
        ("notes", json!("Notes")),
        ("size", json!("l")),
        ("weight", json!(4.0)),
    ] {
        assert_eq!(entry[field], value, "{field}");
    }

    // One translation added by many at once: written once, and each request answered.
    let statuses = at_once(AT_ONCE, {
        let app = app.clone();
        move |index| {
            let app = app.clone();

            async move {
                let title = format!("Titel {index}");
                patch(
                    &app,
                    id,
                    json!({ "data": { "title": title, "caption": title }, "locale": "nl" }),
                )
                .await
            }
        }
    })
    .await;
    assert!(statuses.iter().all(|status| *status == 200), "{statuses:?}");
    assert_eq!(
        db::table("sample_locales")
            .filter(db::col("parent_id").eq(id))
            .count()
            .await?,
        2
    );
    let dutch = read(&app, id, "nl").await.json();
    assert_eq!(dutch["title"], dutch["caption"]);

    // Deletes racing one another, and updates racing a delete: never a 500, never revived.
    let doomed = create(&app).await?;
    patch(&app, doomed, json!({ "data": { "title": "Hallo" }, "locale": "nl" })).await;
    let statuses = at_once(AT_ONCE * 2, {
        let app = app.clone();
        move |index| {
            let app = app.clone();

            async move {
                match index % 3 {
                    0 => (true, trash(&app, doomed).await),
                    1 => (false, patch(&app, doomed, json!({ "data": { "rank": index } })).await),
                    _ => (
                        false,
                        patch(&app, doomed, json!({ "data": { "title": "x" }, "locale": "nl" })).await,
                    ),
                }
            }
        }
    })
    .await;
    let trashes: Vec<u16> = statuses
        .iter()
        .filter(|(is_trash, _)| *is_trash)
        .map(|(_, status)| *status)
        .collect();
    assert!(
        trashes.contains(&204) && trashes.iter().all(|status| [204, 404].contains(status)),
        "{trashes:?}"
    );
    assert!(
        statuses.iter().all(|(_, status)| [200, 204, 404].contains(status)),
        "{statuses:?}"
    );
    for locale in ["en", "nl"] {
        read(&app, doomed, locale).await.assert_not_found();
    }
    assert_eq!(patch(&app, doomed, json!({ "data": { "rank": 1 } })).await, 404);

    // Ids taken in parallel are all new, and a trashed highest id is not taken again.
    let ids = at_once(AT_ONCE * 2, {
        let app = app.clone();
        move |_| {
            let app = app.clone();

            async move { create(&app).await.expect("a create") }
        }
    })
    .await;
    assert_eq!(ids.iter().collect::<HashSet<_>>().len(), ids.len());
    let highest = *ids.iter().max().expect("an id");
    assert_eq!(trash(&app, highest).await, 204);
    let next = create(&app).await?;
    assert!(next > highest, "{next} {highest}");
    assert!(!ids.contains(&next) && next != doomed);

    Ok(())
}
