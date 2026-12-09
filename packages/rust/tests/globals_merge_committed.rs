//! Writes racing on the fields of one global, which a test inside a transaction can't show. One test to
//! a file: the tests of a file share the database of their own.

use laravel::db;
use laravel::task;
use laravel::testing::prelude::*;
use serde_json::Value;

mod committed;

use committed::app_on_a_database_of_its_own;

const BANNER: &str = "/api/mainstay/globals/banner";
const ADMIN: &str = "mst_FakeTestTokenAdmin000000000000000000000000000000";
const AT_ONCE: usize = 50;

async fn put(app: &Application, path: &str, body: Value) -> (u16, Value) {
    let answer = app.put(path).token(ADMIN).json(body).await;

    (answer.status().as_u16(), answer.json())
}

async fn read(app: &Application, path: &str, locale: &str) -> Value {
    let answer = app.get(format!("{path}?locale={locale}")).token(ADMIN).await;
    answer.assert_ok();

    answer.json()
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

async fn fresh(app: &Application) {
    for command in ["migrate:fresh", "mainstay:sync", "db:seed"] {
        app.command(command).await.assert_successful();
    }
}

#[laravel::test(app = app_on_a_database_of_its_own)]
async fn racing_first_writes_keep_the_fields_each_gave_and_do_not_reset_them_to_defaults(
    app: Application,
) -> laravel::Result<()> {
    fresh(&app).await;
    let changes = [
        json!({ "heading": "Hallo", "code": "c", "quantity": 2 }),
        json!({ "heading": "Hallo", "code": "c", "quantity": 2, "weight": 4 }),
        json!({ "heading": "Hallo", "code": "c", "quantity": 2, "rank": 7 }),
        json!({ "heading": "Hallo", "code": "c", "quantity": 2, "size": "l" }),
    ];

    let statuses = at_once(changes.len() * 3, {
        let app = app.clone();
        move |index| {
            let app = app.clone();
            let data = changes[index % changes.len()].clone();

            async move { put(&app, BANNER, json!({ "data": data, "locale": "nl" })).await.0 }
        }
    })
    .await;
    assert!(statuses.iter().all(|status| *status == 200), "{statuses:?}");
    assert_eq!(db::table("banner").count().await?, 1);
    let banner = read(&app, BANNER, "nl").await;
    // A first write that lost the race wrote only what it gave: it did not put a default over the others'.
    for (field, value) in [("weight", json!(4.0)), ("rank", json!(7)), ("size", json!("l"))] {
        assert_eq!(banner[field], value, "{field}");
    }

    // Different fields of a written global: every one is kept.
    let changes = [
        json!({ "score": 3.5 }),
        json!({ "checked": true }),
        json!({ "caption": "Cap" }),
        json!({ "code": "zz" }),
    ];
    let statuses = at_once(changes.len() * 3, {
        let app = app.clone();
        move |index| {
            let app = app.clone();
            let data = changes[index % changes.len()].clone();

            async move { put(&app, BANNER, json!({ "data": data, "locale": "nl" })).await.0 }
        }
    })
    .await;
    assert!(statuses.iter().all(|status| *status == 200), "{statuses:?}");
    let banner = read(&app, BANNER, "nl").await;
    for (field, value) in [
        ("score", json!(3.5)),
        ("checked", json!(true)),
        ("caption", json!("Cap")),
        ("code", json!("zz")),
    ] {
        assert_eq!(banner[field], value, "{field}");
    }

    Ok(())
}
