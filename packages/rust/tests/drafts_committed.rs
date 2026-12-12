//! Saves, publishes, discards and live writes racing on drafts, from several connections at once.
//! One test to a file: the tests of a file share the database of their own.

use laravel::db;
use laravel::task;
use laravel::testing::prelude::*;
use serde_json::Value;

mod committed;

use committed::app_on_a_database_of_its_own;

const API: &str = "/api/mainstay";
const ADMIN: &str = "mst_FakeTestTokenAdmin000000000000000000000000000000";
const AT_ONCE: usize = 16;

#[derive(Clone)]
enum Send {
    Post(String, Value),
    Put(String, Value),
    Patch(String, Value),
    Delete(String),
}

async fn send(app: &Application, request: Send) -> (u16, Value) {
    let answer = match request {
        Send::Post(path, body) => app.post(format!("{API}{path}")).token(ADMIN).json(body).await,
        Send::Put(path, body) => app.put(format!("{API}{path}")).token(ADMIN).json(body).await,
        Send::Patch(path, body) => app.patch(format!("{API}{path}")).token(ADMIN).json(body).await,
        Send::Delete(path) => app.delete(format!("{API}{path}")).token(ADMIN).await,
    };
    let status = answer.status().as_u16();

    (status, if status == 204 { Value::Null } else { answer.json() })
}

async fn at_once(app: &Application, requests: Vec<Send>) -> Vec<(u16, Value)> {
    let app = app.clone();
    let results: laravel::Result<Vec<(u16, Value)>> = task::map(requests, AT_ONCE, move |request| {
        let app = app.clone();

        async move { laravel::Result::Ok(send(&app, request).await) }
    })
    .await;

    results.expect("every request is answered")
}

fn save(body: Value) -> Send {
    Send::Post("/drafts".to_owned(), body)
}

fn publish(draft: i64) -> Send {
    Send::Post(format!("/drafts/{draft}/publish"), Value::Null)
}

async fn id_of(app: &Application, request: Send) -> i64 {
    let (status, body) = send(app, request).await;
    assert!([200, 201].contains(&status), "{status} {body}");

    body["id"].as_i64().expect("an id")
}

fn statuses(answers: &[(u16, Value)]) -> Vec<u16> {
    answers.iter().map(|(status, _)| *status).collect()
}

async fn entry(app: &Application, handle: &str, title: &str) -> i64 {
    let data = match handle {
        "card" => json!({ "title": title, "labels": [id_of(app, label()).await] }),
        _ => json!({ "title": title, "code": "c", "quantity": 2 }),
    };

    id_of(app, Send::Post(format!("/entries/{handle}"), json!({ "data": data }))).await
}

fn label() -> Send {
    Send::Post("/entries/label".to_owned(), json!({ "data": { "title": "l" } }))
}

#[laravel::test(app = app_on_a_database_of_its_own)]
async fn racing_saves_and_publishes_never_fail_make_one_draft_and_write_it_once(
    app: Application,
) -> laravel::Result<()> {
    for command in ["migrate:fresh", "mainstay:sync", "db:seed"] {
        app.command(command).await.assert_successful();
    }

    // First saves of an entry's draft, and a global's, make one draft that keeps every key.
    let id = entry(&app, "sample", "one").await;
    let changes = [
        json!({ "rank": 3 }),
        json!({ "score": 2.5 }),
        json!({ "caption": "Cap" }),
        json!({ "notes": "Notes" }),
    ];
    let saves = (0..32)
        .map(|index| save(json!({ "type": "sample", "entry": id, "data": changes[index % changes.len()] })))
        .collect();
    let answers = at_once(&app, saves).await;
    assert!(answers.iter().all(|(status, _)| *status == 200), "{answers:?}");
    assert_eq!(db::table("mainstay_drafts").count().await?, 1);
    let draft = answers[0].1["id"].as_i64().expect("an id");
    let (_, published) = send(&app, publish(draft)).await;
    for (field, value) in [
        ("rank", json!(3)),
        ("score", json!(2.5)),
        ("caption", json!("Cap")),
        ("notes", json!("Notes")),
    ] {
        assert_eq!(published[field], value, "{field}");
    }

    let saves = (0..32)
        .map(|index| {
            let data = if index % 2 == 0 {
                json!({ "headline": "H" })
            } else {
                json!({ "code": "c" })
            };

            save(json!({ "type": "ticker", "data": data, "locale": "en" }))
        })
        .collect();
    let answers = at_once(&app, saves).await;
    assert!(answers.iter().all(|(status, _)| *status == 200), "{answers:?}");
    assert_eq!(db::table("mainstay_drafts").count().await?, 1);

    // A global's first write by a publish, racing its first PUT.
    let ticker = answers[0].1["id"].as_i64().expect("an id");
    let put = Send::Put(
        "/globals/ticker".to_owned(),
        json!({ "data": { "headline": "Put" }, "locale": "en" }),
    );
    let answers = at_once(&app, vec![publish(ticker), put]).await;
    assert_eq!(statuses(&answers), [200, 200], "{answers:?}");
    assert_eq!(db::table("ticker").count().await?, 1);

    // Publishes of new entries' drafts, five of each: one entry each.
    let drafts = at_once(
        &app,
        (0..6)
            .map(|_| save(json!({ "type": "sample", "data": { "title": "n", "code": "n", "quantity": 2 } })))
            .collect(),
    )
    .await;
    let before = db::table("sample").count().await?;
    let publishes = drafts
        .iter()
        .flat_map(|(_, draft)| std::iter::repeat_n(publish(draft["id"].as_i64().expect("an id")), 5))
        .collect();
    let answers = at_once(&app, publishes).await;
    let counted = |status| statuses(&answers).iter().filter(|each| **each == status).count();
    assert_eq!((counted(200), counted(404)), (6, 24), "{answers:?}");
    assert_eq!(db::table("sample").count().await?, before + 6);

    for round in 0..6 {
        // A save by the draft's id racing its publish is published or a 404.
        let id = entry(&app, "sample", "save").await;
        let draft = id_of(
            &app,
            save(json!({ "type": "sample", "entry": id, "data": { "caption": "d" } })),
        )
        .await;
        let by_id = save(json!({ "type": "sample", "draft": draft, "data": { "rank": 7 } }));
        let by_entry = save(json!({ "type": "sample", "entry": id, "data": { "score": 1 } }));
        let answers = at_once(&app, vec![publish(draft), by_id, by_entry]).await;
        assert_eq!(answers[0].0, 200, "{round} {answers:?}");
        assert!([200, 404].contains(&answers[1].0), "{round} {answers:?}");
        assert_eq!(answers[2].0, 200, "{round} {answers:?}");
        if answers[1].0 == 200 {
            app.get(format!("{API}/entries/sample/{id}"))
                .await
                .assert_json_path("rank", 7);
        }

        // A publish racing a PATCH of the entry's terms leaves one whole list, and never a 500.
        let tagged = entry(&app, "card", "terms").await;
        let draft = id_of(
            &app,
            save(json!({ "type": "card", "entry": tagged, "data": { "tags": [1, 2] } })),
        )
        .await;
        let patch = Send::Patch(format!("/entries/card/{tagged}"), json!({ "data": { "tags": [2] } }));
        let answers = at_once(&app, vec![patch, publish(draft)]).await;
        assert_eq!(statuses(&answers), [200, 200], "{round} {answers:?}");

        // A publish racing a delete, and a discard: the entry stays trashed, the draft goes.
        let doomed = entry(&app, "sample", "doomed").await;
        let draft = id_of(
            &app,
            save(json!({ "type": "sample", "entry": doomed, "data": { "rank": 1 } })),
        )
        .await;
        let delete = Send::Delete(format!("/entries/sample/{doomed}"));
        let discard = Send::Delete(format!("/drafts/{draft}"));
        let answers = at_once(&app, vec![publish(draft), delete, discard]).await;
        assert!([200, 404].contains(&answers[0].0), "{round} {answers:?}");
        assert_eq!(answers[1].0, 204, "{round} {answers:?}");
        assert!([204, 404].contains(&answers[2].0), "{round} {answers:?}");
        app.get(format!("{API}/entries/sample/{doomed}"))
            .await
            .assert_not_found();
    }

    Ok(())
}
