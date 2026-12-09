//! First writes and added locales racing on one global, from several connections at once. One test to
//! a file: the tests of a file share the database of their own.

use std::collections::HashSet;

use laravel::db;
use laravel::task;
use laravel::testing::prelude::*;
use serde_json::Value;

mod committed;

use committed::app_on_a_database_of_its_own;

const BANNER: &str = "/api/mainstay/globals/banner";
const VAULT: &str = "/api/mainstay/globals/vault";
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
async fn racing_first_writes_make_one_record_and_racing_adds_of_a_locale_write_it_once(
    app: Application,
) -> laravel::Result<()> {
    fresh(&app).await;

    // First writes, in both locales: every one answered, one record, one id, each locale written once.
    let answers = at_once(AT_ONCE, {
        let app = app.clone();
        move |index| {
            let app = app.clone();
            let locale = ["en", "nl"][index % 2];

            async move {
                put(
                    &app,
                    VAULT,
                    json!({ "data": { "text": format!("t{index}") }, "locale": locale }),
                )
                .await
            }
        }
    })
    .await;
    assert!(answers.iter().all(|(status, _)| *status == 200), "{answers:?}");
    let ids: HashSet<_> = answers.iter().map(|(_, body)| body["id"].as_i64()).collect();
    assert_eq!(ids.len(), 1);
    assert_eq!(db::table("vault").count().await?, 1);
    assert_eq!(db::table("vault_locales").count().await?, 2);
    for locale in ["en", "nl"] {
        let vault = read(&app, VAULT, locale).await;
        assert_eq!(vault["id"].as_i64(), *ids.iter().next().expect("an id"));
        assert!(vault["text"].as_str().is_some_and(|text| text.starts_with('t')));
    }

    // One locale added by many at once: written once, every request answered, one of the values kept.
    let first = put(
        &app,
        BANNER,
        json!({ "data": { "heading": "Hallo", "code": "c", "quantity": 2 }, "locale": "nl" }),
    )
    .await;
    assert_eq!(first.0, 200);
    let statuses = at_once(AT_ONCE, {
        let app = app.clone();
        move |index| {
            let app = app.clone();

            async move {
                put(
                    &app,
                    BANNER,
                    json!({ "data": { "heading": format!("H{index}") }, "locale": "en" }),
                )
                .await
                .0
            }
        }
    })
    .await;
    assert!(statuses.iter().all(|status| *status == 200), "{statuses:?}");
    assert_eq!(db::table("banner_locales").count().await?, 2);
    assert!(
        read(&app, BANNER, "en").await["heading"]
            .as_str()
            .is_some_and(|heading| heading.starts_with('H'))
    );

    Ok(())
}
