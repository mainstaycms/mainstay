use laravel::db;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::Value;

const SAMPLES: &str = "/api/mainstay/entries/sample";
const ADMIN: &str = "mst_FakeTestTokenAdmin000000000000000000000000000000";
const WRITER: &str = "mst_FakeTestTokenWriter00000000000000000000000000000";
const WRITER_EDIT_ONLY: &str = "mst_FakeTestTokenWriterEditOnly000000000000000000000";
const WRITER_UNPUBLISHED: &str = "mst_FakeTestTokenWriterUnpublished000000000000000000";
const WRITER_DELETE_ONLY: &str = "mst_FakeTestTokenWriterDeleteOnly0000000000000000000";
const ADMIN_SAMPLES: &str = "mst_FakeTestTokenAdminSamples00000000000000000000000";
const VIEWER: &str = "mst_FakeTestTokenViewer00000000000000000000000000000";
const LARGEST_BODY: usize = 1024 * 1024;
const PAST_64_BITS: [&str; 3] = [
    "9223372036854775808",
    "18446744073709551616",
    "99999999999999999999999999",
];

async fn create_as(app: &Application, token: &str) -> i64 {
    let created = app
        .post(SAMPLES)
        .token(token)
        .json(json!({ "data": { "title": "t", "code": "c", "quantity": 2, "caption": "kept", "rank": 1 } }))
        .await;
    created.assert_status(201);

    created.json()["id"].as_i64().expect("an id")
}

async fn patch(app: &Application, id: impl std::fmt::Display, token: &str, body: Value) -> TestResponse {
    app.patch(format!("{SAMPLES}/{id}")).token(token).json(body).await
}

async fn read(app: &Application, id: i64, locale: &str) -> TestResponse {
    app.get(format!("{SAMPLES}/{id}?locale={locale}")).token(ADMIN).await
}

#[laravel::test]
async fn who_may_update_is_decided_before_the_body_is_looked_at(app: Application) -> laravel::Result<()> {
    let id = create_as(&app, ADMIN).await;
    let bodies = [String::new(), "{not json".to_owned(), " ".repeat(3 * LARGEST_BODY)];

    for body in &bodies {
        for (secret, status) in [
            (None, 401),
            (Some("mst_nope"), 401),
            (Some(VIEWER), 403),
            (Some(WRITER_EDIT_ONLY), 403),
            (Some(WRITER_UNPUBLISHED), 403),
            (Some(WRITER_DELETE_ONLY), 403),
        ] {
            let request = app
                .patch(format!("{SAMPLES}/{id}"))
                .header("content-type", "text/plain")
                .body(body.clone());
            let response = match secret {
                Some(secret) => request.token(secret).await,
                None => request.await,
            };

            response.assert_status(status);
            assert_eq!(response.header("www-authenticate"), (status == 401).then_some("Bearer"));
        }
    }
    // The body is judged once the caller may update: past 1 MiB is a 413, and not before.
    app.patch(format!("{SAMPLES}/{id}"))
        .token(ADMIN)
        .header("content-type", "text/plain")
        .body(" ".repeat(2 * LARGEST_BODY))
        .await
        .assert_status(413);

    Ok(())
}

#[laravel::test]
async fn an_entry_is_judged_before_the_caller_and_a_token_always_learns_a_404(app: Application) -> laravel::Result<()> {
    let id = create_as(&app, ADMIN).await;
    let missing = [format!("{}", id + 1000), "0".to_owned()]
        .into_iter()
        .chain(PAST_64_BITS.map(str::to_owned));

    for missing in missing {
        patch(&app, &missing, VIEWER, json!({ "data": {} }))
            .await
            .assert_not_found();
        app.delete(format!("{SAMPLES}/{missing}"))
            .token(VIEWER)
            .await
            .assert_not_found();
        app.delete(format!("{SAMPLES}/{missing}")).await.assert_not_found();
        app.patch(format!("{SAMPLES}/{missing}")).await.assert_not_found();
        app.delete(format!("/api/mainstay/entries/scrap/{missing}"))
            .await
            .assert_status(401);
    }
    // An entry of another type's id is no entry here.
    patch(&app, 101, ADMIN, json!({ "data": {} })).await.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn an_entry_that_is_not_the_accounts_own_needs_the_others_verb(app: Application) -> laravel::Result<()> {
    let admins = create_as(&app, ADMIN).await;
    let writers = create_as(&app, WRITER).await;
    let body = json!({ "data": { "rank": 9 } });

    // The same account through another token shares the entry.
    let own_through_another_token = create_as(&app, ADMIN_SAMPLES).await;
    patch(&app, own_through_another_token, ADMIN_SAMPLES, body.clone())
        .await
        .assert_ok();
    patch(&app, own_through_another_token, ADMIN, body.clone())
        .await
        .assert_ok();
    // A token without the others verb, another account's entry.
    patch(&app, writers, ADMIN_SAMPLES, body.clone())
        .await
        .assert_forbidden();
    app.delete(format!("{SAMPLES}/{writers}"))
        .token(ADMIN_SAMPLES)
        .await
        .assert_forbidden();
    // An account without the others verb.
    patch(&app, admins, WRITER, body.clone()).await.assert_forbidden();
    app.delete(format!("{SAMPLES}/{admins}"))
        .token(WRITER)
        .await
        .assert_forbidden();
    // Its own, with delete alone.
    app.delete(format!("{SAMPLES}/{writers}"))
        .token(WRITER_DELETE_ONLY)
        .await
        .assert_status(204);
    // A seeded entry has no owner, so it is another's to every account.
    app.patch("/api/mainstay/entries/article/101")
        .token(ADMIN)
        .json(json!({ "data": { "views": 5 } }))
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test]
async fn an_update_writes_the_fields_given_and_keeps_the_rest(app: Application) -> laravel::Result<()> {
    let id = create_as(&app, ADMIN).await;
    let before = read(&app, id, "en").await.json();

    let updated = patch(&app, id, ADMIN, json!({ "data": { "rank": 5, "motto": null } })).await;
    updated.assert_ok();

    let mut expected = before.clone();
    expected["rank"] = json!(5);
    expected["motto"] = Value::Null;
    expected["updatedAt"] = updated.json()["updatedAt"].clone();
    assert_eq!(updated.json(), expected);
    assert_eq!(read(&app, id, "en").await.json(), expected);
    // The default is not put back for a stored null.
    assert_eq!(updated.json()["caption"], "kept");

    Ok(())
}

#[laravel::test]
async fn a_translation_added_takes_the_defaults_and_is_written_once(app: Application) -> laravel::Result<()> {
    let id = create_as(&app, ADMIN).await;

    patch(&app, id, ADMIN, json!({ "data": { "caption": "x" }, "locale": "nl" }))
        .await
        .assert_unprocessable();
    assert_eq!(
        db::table("sample_locales")
            .filter(db::col("parent_id").eq(id))
            .count()
            .await?,
        1
    );

    let added = patch(&app, id, ADMIN, json!({ "data": { "title": "Hallo" }, "locale": "nl" })).await;
    added
        .assert_ok()
        .assert_json_path("locale", "nl")
        .assert_json_path("motto", "hello");
    patch(
        &app,
        id,
        ADMIN,
        json!({ "data": { "caption": "Bijschrift" }, "locale": "nl" }),
    )
    .await
    .assert_ok()
    .assert_json_path("title", "Hallo");
    assert_eq!(
        db::table("sample_locales")
            .filter(db::col("parent_id").eq(id))
            .count()
            .await?,
        2
    );

    Ok(())
}

#[laravel::test]
async fn a_refused_update_writes_nothing(app: Application) -> laravel::Result<()> {
    let id = create_as(&app, ADMIN).await;
    let snapshot = || async {
        (
            db::table("sample_locales")
                .filter(db::col("parent_id").eq(id))
                .count()
                .await
                .expect("a count"),
            read(&app, id, "en").await.json(),
            read(&app, id, "nl").await.status(),
        )
    };
    let before = snapshot().await;

    for body in [
        json!({ "data": { "rank": 7, "quantity": 99 } }),
        json!({ "data": { "rank": 7, "bogus": 1 } }),
        json!({ "data": { "rank": 7 }, "locale": "nl" }),
        json!({ "data": { "rank": 7 }, "locale": "de" }),
        json!({ "data": [] }),
    ] {
        assert!(!patch(&app, id, ADMIN, body).await.status().is_success());
        assert_eq!(snapshot().await, before);
    }
    app.patch(format!("{SAMPLES}/{id}"))
        .token(ADMIN)
        .body(r#"{"data":{"rank":7},"data":{}}"#)
        .header("content-type", "application/json")
        .await
        .assert_unprocessable();
    assert_eq!(snapshot().await, before);

    Ok(())
}

#[laravel::test]
async fn a_trashed_entry_is_gone_everywhere_and_keeps_its_id_taken(app: Application) -> laravel::Result<()> {
    let first = create_as(&app, ADMIN).await;
    let highest = create_as(&app, ADMIN).await;
    patch(
        &app,
        highest,
        ADMIN,
        json!({ "data": { "title": "Hallo" }, "locale": "nl" }),
    )
    .await
    .assert_ok();

    app.delete(format!("{SAMPLES}/{highest}?locale=nl"))
        .token(ADMIN)
        .await
        .assert_status(204);

    for locale in ["en", "nl"] {
        read(&app, highest, locale).await.assert_not_found();
    }
    app.delete(format!("{SAMPLES}/{highest}"))
        .token(ADMIN)
        .await
        .assert_not_found();
    patch(&app, highest, ADMIN, json!({ "data": { "rank": 1 } }))
        .await
        .assert_not_found();
    patch(
        &app,
        highest,
        ADMIN,
        json!({ "data": { "title": "x" }, "locale": "nl" }),
    )
    .await
    .assert_not_found();
    app.get(format!("{SAMPLES}?perPage=100&where=%7B%22id%22%3A{highest}%7D"))
        .await
        .assert_ok()
        .assert_json_path("meta.total", 0);

    // The highest id is trashed, and the next entry still takes a new one.
    let next = create_as(&app, ADMIN).await;
    assert!(next > highest && highest > first, "{first} {highest} {next}");
    assert_eq!(db::table("sample").filter(db::col("id").eq(highest)).count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn a_delete_reads_no_body_and_no_query(app: Application) -> laravel::Result<()> {
    let id = create_as(&app, ADMIN).await;

    app.delete(format!("{SAMPLES}/{id}?locale=de"))
        .token(ADMIN)
        .header("content-type", "application/json")
        .body(" ".repeat(3 * LARGEST_BODY))
        .await
        .assert_status(204);

    Ok(())
}

#[laravel::test]
async fn an_update_naming_no_locale_of_an_entry_not_in_the_default_one_is_a_404_before_the_caller_is_judged(
    app: Application,
) -> laravel::Result<()> {
    let created = app
        .post(SAMPLES)
        .token(ADMIN)
        .json(json!({ "data": { "title": "Hallo", "code": "c", "quantity": 2 }, "locale": "nl" }))
        .await;
    created.assert_status(201);
    let dutch_only = created.json()["id"].as_i64().expect("an id");
    let default = create_as(&app, ADMIN).await;
    let unreadable = [
        "",
        "{not json",
        "[]",
        "{}",
        r#"{"data":5}"#,
        r#"{"data":{},"locale":" "}"#,
    ];

    for body in unreadable.iter().chain(&[r#"{"data":{"title":"x"}}"#]) {
        for token in [VIEWER, WRITER_EDIT_ONLY, ADMIN] {
            app.patch(format!("{SAMPLES}/{dutch_only}"))
                .token(token)
                .header("content-type", "application/json")
                .body(*body)
                .await
                .assert_not_found();
        }
    }
    // As text/plain, past 1 MiB, or sent by nobody on a public type, it is the same 404.
    for request in [
        app.patch(format!("{SAMPLES}/{dutch_only}"))
            .token(VIEWER)
            .header("content-type", "text/plain")
            .body(r#"{"data":{"title":"x"}}"#),
        app.patch(format!("{SAMPLES}/{dutch_only}"))
            .token(VIEWER)
            .header("content-type", "application/json")
            .body(" ".repeat(2 * LARGEST_BODY)),
        app.patch(format!("{SAMPLES}/{dutch_only}"))
            .header("content-type", "application/json")
            .body(r#"{"data":{}}"#),
    ] {
        request.await.assert_not_found();
    }
    // A locale named, even a bad one, is not that 404, and the rights are judged.
    for locale in [r#""de""#, "5"] {
        let body = format!(r#"{{"data":{{"title":"x"}},"locale":{locale}}}"#);
        let answer = app
            .patch(format!("{SAMPLES}/{dutch_only}"))
            .token(VIEWER)
            .header("content-type", "application/json")
            .body(body)
            .await;
        assert_ne!(answer.status().as_u16(), 404, "{locale}");
    }
    // An entry written in the default locale is left to the caller's rights.
    for body in ["{not json", r#"{"data":{"title":"x"}}"#] {
        app.patch(format!("{SAMPLES}/{default}"))
            .token(VIEWER)
            .header("content-type", "application/json")
            .body(body)
            .await
            .assert_forbidden();
    }

    Ok(())
}
