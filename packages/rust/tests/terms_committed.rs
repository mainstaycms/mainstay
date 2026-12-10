//! Writes of terms fields from several connections at once, and against the trashing of a term,
//! which a test inside a transaction can't show. It builds a database of its own beside
//! `DATABASE_URL`'s.

use laravel::task;
use laravel::testing::prelude::*;
use serde_json::Value;

mod committed;

use committed::app_on_a_database_of_its_own;

const CARDS: &str = "/api/mainstay/entries/card";
const LABELS: &str = "/api/mainstay/entries/label";
const ADMIN: &str = "mst_FakeTestTokenAdmin000000000000000000000000000000";
const AT_ONCE: usize = 12;

async fn created(app: &Application, path: &str, data: Value) -> i64 {
    let response = app.post(path).token(ADMIN).json(json!({ "data": data })).await;
    response.assert_status(201);

    response.json()["id"].as_i64().expect("an id")
}

async fn patch(app: &Application, id: i64, data: Value) -> u16 {
    app.patch(format!("{CARDS}/{id}"))
        .token(ADMIN)
        .json(json!({ "data": data }))
        .await
        .status()
        .as_u16()
}

async fn labels_of(app: &Application, id: i64) -> Value {
    let response = app.get(format!("{CARDS}/{id}?depth=0")).token(ADMIN).await;
    response.assert_ok();

    response.json()["labels"].clone()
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
async fn racing_writes_of_terms_never_fail_and_keep_one_whole_list(app: Application) -> laravel::Result<()> {
    for command in ["migrate:fresh", "mainstay:sync", "db:seed"] {
        app.command(command).await.assert_successful();
    }

    let mut labels = Vec::new();
    for _ in 0..6 {
        labels.push(created(&app, LABELS, json!({ "title": "l" })).await);
    }
    let lists: Vec<Vec<i64>> = (0..labels.len())
        .map(|from| labels.iter().cycle().skip(from).take(from + 1).copied().collect())
        .collect();

    // One card: one of the lists given is kept, whole.
    let card = created(&app, CARDS, json!({ "title": "c", "labels": [labels[0]] })).await;
    let statuses = at_once(AT_ONCE * 3, {
        let (app, lists) = (app.clone(), lists.clone());
        move |index| {
            let (app, list) = (app.clone(), lists[index % lists.len()].clone());

            async move { patch(&app, card, json!({ "labels": list })).await }
        }
    })
    .await;
    assert!(statuses.iter().all(|status| *status == 200), "{statuses:?}");
    let kept: Vec<i64> = serde_json::from_value(labels_of(&app, card).await)?;
    assert!(lists.contains(&kept), "{kept:?}");

    // Cards side by side: their rows share a table and its indexes.
    let cards = at_once(AT_ONCE * 3, {
        let (app, lists) = (app.clone(), lists.clone());
        move |index| {
            let (app, lists) = (app.clone(), lists.clone());

            async move {
                let list = &lists[index % lists.len()];
                let card = created(&app, CARDS, json!({ "title": "c", "labels": list })).await;
                let next = &lists[(index + 1) % lists.len()];

                (card, patch(&app, card, json!({ "labels": next })).await, next.clone())
            }
        }
    })
    .await;
    for (card, status, list) in cards {
        assert_eq!(status, 200);
        assert_eq!(labels_of(&app, card).await, json!(list));
    }

    // Writes naming a term racing its trashing: stored, or refused.
    let doomed = created(&app, LABELS, json!({ "title": "l" })).await;
    let statuses = at_once(AT_ONCE * 2, {
        let app = app.clone();
        move |index| {
            let app = app.clone();

            async move {
                if index == AT_ONCE {
                    let trashed = app.delete(format!("{LABELS}/{doomed}")).token(ADMIN).await;

                    return trashed.status().as_u16();
                }

                app.post(CARDS)
                    .token(ADMIN)
                    .json(json!({ "data": { "title": "c", "labels": [doomed] } }))
                    .await
                    .status()
                    .as_u16()
            }
        }
    })
    .await;
    assert!(
        statuses.iter().all(|status| [201, 204, 422].contains(status)),
        "{statuses:?}"
    );

    Ok(())
}
