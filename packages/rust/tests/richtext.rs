//! What the contract suite doesn't send of documents: a full page of the largest ones, sorted, one
//! stored around the app, and ones nested to the depth taken and past it.

use laravel::db::{self, col, values};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::Value;

const ESSAYS: &str = "/api/mainstay/entries/essay";
const NOTICE: &str = "/api/mainstay/globals/notice";
const PEOPLE: &str = "/api/mainstay/entries/person";
const TAGS: &str = "/api/mainstay/entries/tag";
const DRAFTS: &str = "/api/mainstay/drafts";
const ADMIN: &str = "mst_FakeTestTokenAdmin000000000000000000000000000000";

fn document(text: &str) -> Value {
    json!({ "type": "doc", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": text }] }] })
}

async fn created(app: &Application, title: &str, lede: &Value) -> i64 {
    let response = app
        .post(ESSAYS)
        .token(ADMIN)
        .json(json!({ "data": { "title": title, "lede": lede, "content": lede } }))
        .await;
    response.assert_status(201);

    response.json()["id"].as_i64().expect("an id")
}

#[laravel::test]
async fn a_sorted_page_of_large_documents_is_listed(app: Application) -> laravel::Result<()> {
    let large = document(&"x".repeat(500_000));
    for title in 0..20 {
        created(&app, &format!("t{title:02}"), &large).await;
    }

    for sort in ["", "title", "-updatedAt"] {
        let response = app.get(format!("{ESSAYS}?perPage=100&sort={sort}")).await;
        response.assert_ok();
        // Beside the essay the seed holds.
        let listed = response.json()["data"].as_array().cloned().expect("a page");
        let written: Vec<&Value> = listed.iter().filter(|essay| essay["id"] != 1).collect();
        assert_eq!((listed.len(), written.len()), (21, 20), "sort={sort}");
        assert_eq!(written[0]["content"], large, "sort={sort}");
    }

    Ok(())
}

#[laravel::test]
async fn a_document_stored_around_the_app_is_answered_as_stored(app: Application) -> laravel::Result<()> {
    let id = created(&app, "t", &document("x")).await;
    let stored = json!({ "type": "doc", "content": [{ "type": "image" }] });
    db::table("essay")
        .filter(col("id").eq(id))
        .update(values! { lede: stored.to_string() })
        .await?;

    app.get(format!("{ESSAYS}/{id}"))
        .await
        .assert_ok()
        .assert_json_path("lede", stored);

    Ok(())
}

const PARAGRAPH: &str = r#"{"content":[{"text":"x","type":"text"}],"type":"paragraph"}"#;
/// The most quotes, and lists, that fit in each other.
const DEEPEST_QUOTES: usize = 1021;
const DEEPEST_LISTS: usize = 510;

fn nested(open: &str, close: &str, levels: usize) -> String {
    format!(
        r#"{{"content":[{}{PARAGRAPH}{}],"type":"doc"}}"#,
        open.repeat(levels),
        close.repeat(levels)
    )
}

fn quoted(levels: usize) -> String {
    nested(r#"{"content":["#, r#"],"type":"blockquote"}"#, levels)
}

fn listed(levels: usize) -> String {
    let open = format!(r#"{{"content":[{{"content":[{PARAGRAPH},"#);

    nested(&open, r#"],"type":"list_item"}],"type":"bullet_list"}"#, levels)
}

async fn sent(app: &Application, method: &str, path: &str, body: String) -> TestResponse {
    let request = match method {
        "POST" => app.post(path),
        "PATCH" => app.patch(path),
        _ => app.put(path),
    };

    request
        .token(ADMIN)
        .header("content-type", "application/json")
        .body(body)
        .await
}

fn assert_answers(response: &TestResponse, status: u16, field: &str, document: &str) {
    response.assert_status(status);
    assert!(response.text().contains(&format!(r#""{field}":{document}"#)));
}

/// Text a rich text column may hold that is no document, as no write stores it.
const NOT_DOCUMENTS: [&str; 10] = [
    "42",
    r#""x""#,
    "[]",
    "{not json",
    "",
    "{}",
    r#"{"a":1}"#,
    r#"{"type":"paragraph","content":[]}"#,
    r#"{"type":"doc"}"#,
    r#"{"type":"doc","content":5}"#,
];

async fn created_in(app: &Application, path: &str, data: Value) -> i64 {
    let response = app.post(path).token(ADMIN).json(json!({ "data": data })).await;
    response.assert_status(201);

    response.json()["id"].as_i64().expect("an id")
}

#[laravel::test]
async fn a_stored_value_that_is_no_document_reads_as_null_wherever_it_is_read(app: Application) -> laravel::Result<()> {
    let lede = document("x");
    let id = created(&app, "t", &lede).await;
    let other = created(&app, "u", &lede).await;
    let mentor = created_in(&app, PEOPLE, json!({ "title": "m", "rate": 1 })).await;
    let pupil = created_in(&app, PEOPLE, json!({ "title": "p", "rate": 1, "mentor": mentor })).await;
    let tag = created_in(&app, TAGS, json!({ "title": "t" })).await;
    let notice = json!({ "data": { "body": lede }, "locale": "en" });
    app.put(NOTICE).token(ADMIN).json(notice).await.assert_ok();
    let saved = app
        .post(DRAFTS)
        .token(ADMIN)
        .json(json!({ "type": "essay", "entry": id, "data": { "lede": document("y") } }))
        .await;
    saved.assert_ok();
    let draft = saved.json()["id"].as_i64().expect("an id");

    for stored in NOT_DOCUMENTS {
        db::table("essay")
            .filter(col("id").eq(id))
            .update(values! { lede: stored.to_owned() })
            .await?;
        for (table, parent) in [("essay_locales", id), ("person_locales", mentor), ("tag_locales", tag)] {
            db::table(table)
                .filter(col("parent_id").eq(parent))
                .update(values! { content: stored.to_owned() })
                .await?;
        }
        db::table("notice_locales")
            .update(values! { body: stored.to_owned() })
            .await?;
        let held = serde_json::from_str(stored).unwrap_or_else(|_| Value::String(stored.to_owned()));
        let changes = json!({ "fields": { "lede": held }, "locales": {} }).to_string();
        db::table("mainstay_drafts")
            .filter(col("id").eq(draft))
            .update(values! { changes: changes })
            .await?;

        let entry = app.get(format!("{ESSAYS}/{id}")).await;
        entry.assert_ok();
        assert_eq!(
            (&entry.json()["lede"], &entry.json()["content"]),
            (&Value::Null, &Value::Null),
            "{stored}"
        );
        let listed = app.get(ESSAYS).await.assert_ok().json();
        let ledes: Vec<&Value> = listed["data"]
            .as_array()
            .expect("a page")
            .iter()
            .filter(|essay| [id, other].contains(&essay["id"].as_i64().expect("an id")))
            .map(|essay| &essay["lede"])
            .collect();
        assert_eq!(ledes, [&Value::Null, &lede], "{stored}");
        let embedding = app.get(format!("{PEOPLE}/{pupil}?depth=1")).token(ADMIN).await;
        assert_eq!(embedding.json()["mentor"]["content"], Value::Null, "{stored}");
        assert_eq!(
            app.get(format!("{TAGS}/{tag}")).await.json()["content"],
            Value::Null,
            "{stored}"
        );
        assert_eq!(app.get(NOTICE).await.json()["body"], Value::Null, "{stored}");
        let drafted = app.get(format!("{DRAFTS}/{draft}?locale=en")).token(ADMIN).await;
        drafted.assert_ok();
        assert_eq!(drafted.json()["entry"]["lede"], Value::Null, "{stored}");
    }

    app.get(format!("{ESSAYS}/{other}"))
        .await
        .assert_ok()
        .assert_json_path("lede", lede);

    Ok(())
}

/// The most quotes in each other a read answers of a document stored around the app.
const DEEPEST_STORED_QUOTES: usize = 4997;

#[laravel::test]
async fn a_document_stored_past_the_depth_taken_is_read(app: Application) -> laravel::Result<()> {
    let id = created(&app, "t", &document("x")).await;
    let entry = format!("{ESSAYS}/{id}");
    let past_what_is_taken = quoted(DEEPEST_QUOTES + 1);
    let deepest_read = quoted(DEEPEST_STORED_QUOTES);
    let past_what_is_read = quoted(DEEPEST_STORED_QUOTES + 1);

    for (stored, answered) in [
        (past_what_is_taken.as_str(), past_what_is_taken.as_str()),
        (deepest_read.as_str(), deepest_read.as_str()),
        (past_what_is_read.as_str(), "null"),
        ("{not json", "null"),
        ("42", "null"),
        (r#""x""#, "null"),
    ] {
        db::table("essay")
            .filter(col("id").eq(id))
            .update(values! { lede: stored.to_owned() })
            .await?;

        assert_answers(&app.get(&entry).await, 200, "lede", answered);
    }

    Ok(())
}

#[laravel::test]
async fn a_document_nested_to_the_depth_taken_is_written_and_read(app: Application) -> laravel::Result<()> {
    // 252 quotes and 126 lists are as deep as PHP reads.
    for document in [quoted(252), listed(126), quoted(DEEPEST_QUOTES), listed(DEEPEST_LISTS)] {
        let body = format!(r#"{{"data":{{"title":"t","lede":{document},"content":{document}}}}}"#);

        let created = sent(&app, "POST", ESSAYS, body.clone()).await;
        assert_answers(&created, 201, "content", &document);

        // An answer this deep is past what the test's own JSON reader takes.
        let id = created.text().split([':', ',']).nth(1).expect("an id").to_owned();
        let entry = format!("{ESSAYS}/{id}");
        assert_answers(&sent(&app, "PATCH", &entry, body).await, 200, "lede", &document);
        assert_answers(&app.get(&entry).await, 200, "lede", &document);
        assert_answers(&app.get(format!("{ESSAYS}?sort=-id")).await, 200, "content", &document);

        // A global written for the first time is told its locale.
        let notice = format!(r#"{{"data":{{"body":{document}}},"locale":"en"}}"#);
        assert_answers(&sent(&app, "PUT", NOTICE, notice).await, 200, "body", &document);
        assert_answers(&app.get(NOTICE).await, 200, "body", &document);
    }

    Ok(())
}

#[laravel::test]
async fn a_body_nested_past_the_depth_taken_is_refused(app: Application) -> laravel::Result<()> {
    let id = created(&app, "t", &document("x")).await;
    let entry = format!("{ESSAYS}/{id}");
    // Written first: a write that names no locale to an unwritten global is a 404.
    let notice = r#"{"data":{},"locale":"en"}"#.to_owned();
    sent(&app, "PUT", NOTICE, notice).await.assert_ok();
    // Just under the 1 MiB a body may be.
    let brackets = "[".repeat(1_000_000);
    let closed = format!("{}{}", "[".repeat(500_000), "]".repeat(500_000));
    let documents = [
        quoted(DEEPEST_QUOTES + 1),
        listed(DEEPEST_LISTS + 1),
        quoted(20_000),
        format!(r#"{{"type":"doc","content":{closed}}}"#),
    ];
    let mut bodies = vec![
        brackets.clone(),
        r#"{"a":"#.repeat(200_000),
        format!(r#"{{"data":{brackets}"#),
    ];
    for field in ["lede", "body", "title"] {
        bodies.push(format!(r#"{{"data":{{"{field}":{closed}}}}}"#));
        bodies.push(format!(r#"{{"data":{{"{field}":{brackets}}}}}"#));
    }
    for document in &documents {
        bodies.push(format!(r#"{{"data":{{"title":"t","lede":{document}}}}}"#));
        bodies.push(format!(r#"{{"data":{{"body":{document}}}}}"#));
    }

    for body in bodies {
        for (method, path) in [("POST", ESSAYS), ("PATCH", entry.as_str()), ("PUT", NOTICE)] {
            let response = sent(&app, method, path, body.clone()).await;
            assert_eq!(response.status(), 422, "{method} {:.60}", body);
        }
    }

    Ok(())
}
