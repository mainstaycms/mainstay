//! What the contract suite doesn't send of blocks: content stored around the app, one stored with an
//! id twice, the queries a content of many blocks costs, and nesting to the depth taken and past it.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use laravel::db::{self, col, values};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::Value;

const LANDINGS: &str = "/api/mainstay/entries/landing";
const DRAFTS: &str = "/api/mainstay/drafts";
const ADMIN: &str = "mst_FakeTestTokenAdmin000000000000000000000000000000";

fn doc(content: Value) -> Value {
    json!({ "type": "doc", "content": content })
}

fn block(kind: &str, data: Value) -> Value {
    json!({ "type": "block", "attrs": { "type": kind, "data": data } })
}

async fn created(app: &Application, slug: &str, content: &Value) -> i64 {
    let response = app
        .post(LANDINGS)
        .token(ADMIN)
        .json(json!({ "data": { "title": "t", "slug": slug, "content": content } }))
        .await;
    response.assert_status(201);

    response.json()["id"].as_i64().expect("an id")
}

async fn store_around_the_app(id: i64, content: &str) -> laravel::Result<()> {
    db::table("landing_locales")
        .filter(col("parent_id").eq(id))
        .update(values! { content: content.to_owned() })
        .await?;

    Ok(())
}

#[laravel::test]
async fn whatever_is_stored_is_read(app: Application) -> laravel::Result<()> {
    let id = created(&app, "a", &doc(json!([block("grid", json!({}))]))).await;
    let entry = format!("{LANDINGS}/{id}");
    let deep = "[".repeat(100_000);

    for stored in [
        "",
        "{not json",
        "null",
        "5",
        "[]",
        r#"{"type":"doc"}"#,
        r#"{"type":"doc","content":{}}"#,
        r#"{"type":"doc","content":[1,null,[],{"type":"block"},{"type":"block","attrs":[]},{"type":"block","attrs":{"type":5}}]}"#,
        r#"{"type":"doc","content":[{"type":"block","attrs":{"type":"hero","data":[]},"content":5}]}"#,
        r#"{"type":"doc","content":[{"type":"block","attrs":{"id":7,"type":"tile"}}]}"#,
        r#"{"type":"doc","content":[{"type":"block","attrs":{"type":"grid","data":{"columns":"3"}},"content":[{"type":"block","attrs":{"type":"tile","data":{"title":{},"span":2.5,"weight":"x","person":"1","refs":5,"sample":[1],"day":1,"at":false}}}]}]}"#,
        r#"{"type":"doc","content":[{"type":"block","attrs":{"type":"figure","data":{"photo":"11","attachment":1e400}}}]}"#,
        r#"{"type":"doc","content":[{"type":"block","attrs":{"type":"callout","data":{"body":"words"}}}]}"#,
        &deep,
    ] {
        store_around_the_app(id, stored).await?;

        for depth in [0, 3] {
            app.get(format!("{entry}?depth={depth}")).token(ADMIN).await.assert_ok();
        }
        app.get(LANDINGS).await.assert_ok();
    }

    Ok(())
}

/// Text a content may hold that is no document, as no write stores it.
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

fn callout(id: &str, data: Value) -> Value {
    json!({ "type": "block", "attrs": { "id": id, "type": "callout", "data": data } })
}

#[laravel::test]
async fn what_is_no_document_or_no_block_reads_as_a_write_would_have_made_it(app: Application) -> laravel::Result<()> {
    let id = created(&app, "a", &doc(json!([block("grid", json!({}))]))).await;
    let entry = format!("{LANDINGS}/{id}");
    let path = "/api/mainstay/path?uri=/landing/a";

    for stored in NOT_DOCUMENTS {
        store_around_the_app(id, stored).await?;

        assert_eq!(app.get(&entry).await.json()["content"], Value::Null, "{stored}");
        assert_eq!(
            app.get(LANDINGS).await.json()["data"][0]["content"],
            Value::Null,
            "{stored}"
        );
        assert_eq!(app.get(path).await.json()["content"], Value::Null, "{stored}");
    }

    let kept = callout("kept", json!({ "body": null }));
    for (stored, answered) in [
        // A rich text field holding no document, and data that is no object.
        (doc(json!([callout("kept", json!({ "body": 42 }))])), doc(json!([kept]))),
        (
            doc(json!([callout("kept", json!({ "body": { "type": "paragraph" } }))])),
            doc(json!([kept])),
        ),
        (doc(json!([callout("kept", json!(5))])), doc(json!([kept]))),
        (doc(json!([callout("kept", json!("x"))])), doc(json!([kept]))),
        // A type with spaces around it names no block.
        (
            doc(json!([kept, { "type": "block", "attrs": { "id": "b", "type": " callout ", "data": {} } }])),
            doc(json!([kept])),
        ),
    ] {
        store_around_the_app(id, &stored.to_string()).await?;

        assert_eq!(app.get(&entry).await.json()["content"], answered, "{stored}");
    }

    // An id that is no string is a new one.
    store_around_the_app(
        id,
        &doc(json!([callout("x", json!({}))])).to_string().replace(r#""x""#, "5"),
    )
    .await?;
    let read = app.get(&entry).await.json();
    assert_eq!(
        read["content"]["content"][0]["attrs"]["id"].as_str().map(str::len),
        Some(26)
    );
    assert_eq!(read["content"]["content"][0]["attrs"]["data"], json!({ "body": null }));

    // A member named twice is the last, as everywhere.
    let twice = r#"{"type":"doc","content":[{"type":"block","attrs":{"id":"a","type":"callout","data":{"body":42}},"attrs":{"id":"kept","type":"callout","data":{"body":null,"undeclared":1}}}]}"#;
    store_around_the_app(id, twice).await?;
    assert_eq!(app.get(&entry).await.json()["content"], doc(json!([kept])));

    Ok(())
}

/// Columns in each other around `innermost`, with the ids and data they are stored with, as no write
/// stores them past the depth taken.
fn stored_columns(levels: usize, innermost: &str) -> String {
    let open: String = (0..levels)
        .map(|level| format!(r#"{{"type":"block","attrs":{{"id":"c{level}","type":"column","data":{{}}}},"content":["#))
        .collect();

    format!(
        r#"{{"type":"doc","content":[{open}{innermost}{}]}}"#,
        "]}".repeat(levels)
    )
}

/// The most columns around a block with data that a read answers: 10 000 arrays and objects.
const DEEPEST_STORED_COLUMNS: usize = 4997;
/// The most quotes in each other around a paragraph of text that a read answers.
const DEEPEST_STORED_QUOTES: usize = 4997;

#[laravel::test]
async fn content_stored_past_the_depth_taken_is_read_whole(app: Application) -> laravel::Result<()> {
    let id = created(&app, "a", &doc(json!([block("grid", json!({}))]))).await;
    let entry = format!("{LANDINGS}/{id}");
    let callout = r#"{"type":"block","attrs":{"id":"deepest","type":"callout","data":{"body":null}}}"#;

    for levels in [1023, DEEPEST_STORED_COLUMNS] {
        store_around_the_app(id, &stored_columns(levels, callout)).await?;

        let read = app.get(&entry).await;
        read.assert_ok();
        // An answer this deep is past what the test's own JSON reader takes.
        assert_eq!(read.text().matches(r#""type":"column""#).count(), levels);
        assert!(read.text().contains(r#""id":"deepest""#));
    }

    store_around_the_app(id, &stored_columns(DEEPEST_STORED_COLUMNS + 1, callout)).await?;
    app.get(&entry)
        .await
        .assert_ok()
        .assert_json_path("content", Value::Null);

    // At depth 3 a person who is their own mentor is embedded three times, each with their content.
    let quoted = format!(
        r#"{{"type":"doc","content":[{}{{"type":"paragraph","content":[{{"type":"text","text":"x"}}]}}{}]}}"#,
        r#"{"type":"blockquote","content":["#.repeat(DEEPEST_STORED_QUOTES),
        "]}".repeat(DEEPEST_STORED_QUOTES)
    );
    db::table("person")
        .filter(col("id").eq(1))
        .update(values! { mentor: 1 })
        .await?;
    db::table("person_locales")
        .filter(col("parent_id").eq(1))
        .update(values! { content: quoted })
        .await?;
    let tile = r#"{"type":"block","attrs":{"id":"deepest","type":"tile","data":{"title":"t","person":1}}}"#;
    store_around_the_app(id, &stored_columns(DEEPEST_STORED_COLUMNS, tile)).await?;

    let read = app.get(format!("{entry}?depth=3")).token(ADMIN).await;
    read.assert_ok();
    assert_eq!(
        read.text().matches(r#""type":"blockquote""#).count(),
        3 * DEEPEST_STORED_QUOTES
    );

    Ok(())
}

#[laravel::test]
async fn an_id_stored_twice_is_read_apart_and_no_write_keeps_it(app: Application) -> laravel::Result<()> {
    let id = created(&app, "a", &doc(json!([block("grid", json!({}))]))).await;
    let entry = format!("{LANDINGS}/{id}");
    let twice = json!({ "type": "block", "attrs": { "id": "same", "type": "hero", "data": { "headline": "h" } } });
    store_around_the_app(id, &doc(json!([twice, twice])).to_string()).await?;

    let read = app.get(&entry).await.assert_ok().json();
    let ids = [&read["content"]["content"][0], &read["content"]["content"][1]].map(|block| &block["attrs"]["id"]);
    assert_eq!(ids[0], "same");
    assert_ne!(ids[1], "same");

    let renamed = json!({ "data": { "title": "other" } });
    app.patch(&entry)
        .token(ADMIN)
        .json(renamed.clone())
        .await
        .assert_status(422)
        .assert_json_structure(json!({ "errors": ["content"] }));
    app.post(DRAFTS)
        .token(ADMIN)
        .json(json!({ "type": "landing", "entry": id, "data": { "title": "other" } }))
        .await
        .assert_status(422)
        .assert_json_structure(json!({ "errors": ["content"] }));

    // A content the draft holds does not stand in for the one stored.
    let holding =
        json!({ "type": "landing", "entry": id, "data": { "content": doc(json!([block("grid", json!({}))])) } });
    app.post(DRAFTS).token(ADMIN).json(holding).await.assert_ok();
    app.post(DRAFTS)
        .token(ADMIN)
        .json(json!({ "type": "landing", "entry": id, "data": { "title": "other" } }))
        .await
        .assert_status(422);

    app.patch(&entry)
        .token(ADMIN)
        .json(json!({ "data": { "content": read["content"] } }))
        .await
        .assert_ok()
        .assert_json_path("content", read["content"].clone());
    app.patch(&entry).token(ADMIN).json(renamed).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn a_blocks_data_may_be_none_and_its_marks_are_answered_back(app: Application) -> laravel::Result<()> {
    for (slug, data) in [("null", json!(null)), ("list", json!([])), ("blank", json!("  "))] {
        let mut grid = block("grid", data);
        grid["marks"] = json!([]);
        let id = created(&app, slug, &doc(json!([grid]))).await;
        let read = app.get(format!("{LANDINGS}/{id}")).await.assert_ok().json();
        assert_eq!(read["content"]["content"][0]["marks"], json!([]));
        assert_eq!(read["content"]["content"][0]["attrs"]["data"], json!({ "columns": 3 }));
    }

    Ok(())
}

#[laravel::test]
async fn a_content_whose_root_is_no_doc_is_refused(app: Application) -> laravel::Result<()> {
    let content = json!([block("grid", json!({}))]);

    for root in [
        json!({ "content": content }),
        json!({ "type": "Doc", "content": content }),
        json!({ "type": " doc ", "content": content }),
        json!({ "type": "paragraph", "content": content }),
    ] {
        app.post(LANDINGS)
            .token(ADMIN)
            .json(json!({ "data": { "title": "t", "slug": "root", "content": root } }))
            .await
            .assert_status(422)
            .assert_json_structure(json!({ "errors": ["content"] }));
    }

    Ok(())
}

/// A grid of tiles, each naming a person, a list of targets and a sample that are seeded.
fn tiles(count: usize) -> Value {
    let tile = block(
        "tile",
        json!({ "title": "t", "person": 1, "refs": [{ "type": "dossier", "id": 1 }] }),
    );
    let figure = block("figure", json!({ "photo": 11, "attachment": 21 }));
    let mut grid = block("grid", json!({}));
    grid["content"] = vec![tile; count].into();
    let mut content = vec![figure; count];
    content.push(grid);

    doc(content.into())
}

#[laravel::test]
async fn blocks_are_written_and_read_with_no_query_per_block(app: Application) -> laravel::Result<()> {
    let queries = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&queries);
    db::listen(move |_| {
        counted.fetch_add(1, Ordering::Relaxed);
    });
    let mut costs = Vec::new();

    for (slug, count) in [("few", 2), ("many", 500)] {
        let before = queries.load(Ordering::Relaxed);
        let id = created(&app, slug, &tiles(count)).await;
        let written = queries.load(Ordering::Relaxed) - before;
        let response = app.get(format!("{LANDINGS}/{id}?depth=3")).token(ADMIN).await;
        response.assert_ok();
        costs.push((written, queries.load(Ordering::Relaxed) - before - written));
    }

    assert!(costs[0].0 > 0 && costs[0].1 > 0);
    assert_eq!(costs[0], costs[1]);

    Ok(())
}

/// Columns in each other: as sent, without the ids and the data they are stored with.
fn columns(levels: usize) -> String {
    format!(
        r#"{{"type":"doc","content":[{}{{"type":"paragraph"}}{}]}}"#,
        r#"{"type":"block","attrs":{"type":"column"},"content":["#.repeat(levels),
        "]}".repeat(levels)
    )
}

async fn sent(app: &Application, content: &str) -> TestResponse {
    app.post(LANDINGS)
        .token(ADMIN)
        .header("content-type", "application/json")
        .body(format!(
            r#"{{"data":{{"title":"t","slug":"deep","content":{content}}}}}"#
        ))
        .await
}

#[laravel::test]
async fn blocks_nest_as_deep_as_a_document_does_and_past_it_are_refused(app: Application) -> laravel::Result<()> {
    for levels in [1023, 10_000] {
        sent(&app, &columns(levels)).await.assert_status(422);
    }
    // Sent without its data, the innermost column is as deep as is read, and stored one deeper.
    let open = r#"{"type":"block","attrs":{"type":"column"},"content":["#;
    let bare = format!(
        r#"{{"type":"doc","content":[{}{{"type":"block","attrs":{{"type":"column"}}}}{}]}}"#,
        open.repeat(1022),
        "]}".repeat(1022)
    );
    sent(&app, &bare).await.assert_status(422);

    // The deepest taken, then a draft of it and its publish.
    let created = sent(&app, &columns(1022)).await;
    created.assert_status(201);
    // An answer this deep is past what the test's own JSON reader takes.
    let id = created.text().split([':', ',']).nth(1).expect("an id").to_owned();
    app.get(format!("{LANDINGS}/{id}")).await.assert_ok();
    app.get(LANDINGS).await.assert_ok();
    let save = format!(
        r#"{{"type":"landing","entry":{id},"data":{{"content":{}}}}}"#,
        columns(1022)
    );
    let saved = app
        .post(DRAFTS)
        .token(ADMIN)
        .header("content-type", "application/json")
        .body(save)
        .await;
    saved.assert_ok();
    let draft = db::table("mainstay_drafts").value::<i64>("id").await?.expect("a draft");
    app.post(format!("{DRAFTS}/{draft}/publish"))
        .token(ADMIN)
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test]
async fn a_deep_target_embedded_deep_in_blocks_is_answered(app: Application) -> laravel::Result<()> {
    let quoted = format!(
        r#"{{"type":"doc","content":[{}{{"type":"paragraph"}}{}]}}"#,
        r#"{"type":"blockquote","content":["#.repeat(1021),
        "]}".repeat(1021)
    );
    db::table("person_locales")
        .filter(col("parent_id").eq(1))
        .update(values! { content: quoted })
        .await?;
    let tile = r#"{"type":"block","attrs":{"type":"tile","data":{"title":"t","person":1}}}"#;
    let content = columns(1018).replace(r#"{"type":"paragraph"}"#, tile);

    let created = sent(&app, &content).await;
    created.assert_status(201);
    let id = created.text().split([':', ',']).nth(1).expect("an id").to_owned();
    let read = app.get(format!("{LANDINGS}/{id}?depth=3")).token(ADMIN).await;
    read.assert_ok();
    assert!(read.text().contains(r#""type":"blockquote""#));

    Ok(())
}
