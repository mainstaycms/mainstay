use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::Value;

const SAMPLES: &str = "/api/mainstay/entries/sample";
const ADMIN: &str = "mst_FakeTestTokenAdmin000000000000000000000000000000";
const VIEWER: &str = "mst_FakeTestTokenViewer00000000000000000000000000000";
const MINIMAL: &str = r#""title":"t","code":"c","quantity":2"#;
const LARGEST_BODY: usize = 1024 * 1024;
const LARGEST_TEXTAREA_EVERY_APP_TAKES: usize = 65_535;

async fn send(app: &Application, body: impl Into<Vec<u8>>) -> TestResponse {
    app.post(SAMPLES)
        .token(ADMIN)
        .header("content-type", "application/json")
        .body(body.into())
        .await
}

/// A create of the minimal sample with these members of `data` added, written as they are sent.
async fn create(app: &Application, members: &str) -> TestResponse {
    send(app, format!(r#"{{"data":{{{MINIMAL},{members}}}}}"#)).await
}

async fn total(app: &Application) -> u64 {
    let listing = app.get(format!("{SAMPLES}?perPage=1")).await;

    listing.json()["meta"]["total"].as_u64().expect("a total")
}

/// The field as a later read answers it, which must be what the create answered.
async fn stored(app: &Application, members: &str, field: &str) -> Value {
    let created = create(app, members).await;
    created.assert_status(201);
    let id = created.json()["id"].as_i64().expect("an id");
    let read = app.get(format!("{SAMPLES}/{id}")).token(ADMIN).await;

    assert_eq!(read.json(), created.json(), "{members}");

    read.json()[field].clone()
}

#[laravel::test]
async fn who_may_create_is_decided_before_the_body_is_looked_at(app: Application) -> laravel::Result<()> {
    let bodies = [String::new(), "{not json".to_owned(), " ".repeat(3 * LARGEST_BODY)];

    for body in &bodies {
        for (secret, status) in [(None, 401), (Some("mst_nope"), 401), (Some(VIEWER), 403)] {
            for content_type in [
                "application/json",
                "application/x-www-form-urlencoded",
                "multipart/form-data",
            ] {
                let request = app
                    .post(SAMPLES)
                    .header("content-type", content_type)
                    .body(body.clone());
                let response = match secret {
                    Some(secret) => request.token(secret).await,
                    None => request.await,
                };

                response.assert_status(status);
                assert_eq!(
                    response.header("www-authenticate"),
                    (status == 401).then_some("Bearer"),
                    "{content_type}"
                );
            }
        }
    }
    app.post("/api/mainstay/entries/nope")
        .body("{not json")
        .await
        .assert_not_found();
    assert_eq!(total(&app).await, 0);

    Ok(())
}

#[laravel::test]
async fn only_a_json_body_is_read(app: Application) -> laravel::Result<()> {
    let body = format!(r#"{{"data":{{{MINIMAL}}}}}"#);

    for (content_type, body) in [
        ("text/json", body.clone()),
        ("application/vnd.api+json", body.clone()),
        ("application/x-www-form-urlencoded", "_method=DELETE".to_owned()),
        ("application/x-www-form-urlencoded", "data%5Btitle%5D=t&%ff".to_owned()),
        ("multipart/form-data; boundary=x", "--x\r\nbroken".to_owned()),
    ] {
        app.post(SAMPLES)
            .token(ADMIN)
            .header("content-type", content_type)
            .header("accept", "text/html")
            .body(body)
            .await
            .assert_unprocessable()
            .assert_header("content-type", "application/json");
    }
    app.post(format!("{SAMPLES}?_method=PUT"))
        .token(ADMIN)
        .header("content-type", "APPLICATION/JSON ; charset=latin1")
        .header("x-http-method-override", "DELETE")
        .body(body)
        .await
        .assert_status(201);
    assert_eq!(total(&app).await, 1);

    Ok(())
}

#[laravel::test]
async fn the_parameters_of_the_content_type_are_ignored(app: Application) -> laravel::Result<()> {
    for content_type in ["application/json; a=1; a=2", "APPLICATION/JSON ; =;"] {
        app.post(SAMPLES)
            .token(ADMIN)
            .header("content-type", content_type)
            .body(format!(r#"{{"data":{{{MINIMAL}}}}}"#))
            .await
            .assert_status(201);
    }

    Ok(())
}

#[laravel::test]
async fn an_explicit_null_does_not_take_the_default(app: Application) -> laravel::Result<()> {
    assert_eq!(stored(&app, r#""tone":null"#, "tone").await, Value::Null);
    create(&app, r#""weight":null"#).await.assert_unprocessable();

    Ok(())
}

#[laravel::test]
async fn a_body_past_1_mib_is_too_large_and_writes_nothing(app: Application) -> laravel::Result<()> {
    let padded = |bytes: usize| {
        let body = format!(r#"{{"data":{{{MINIMAL}}}}}"#);

        format!("{body}{}", " ".repeat(bytes - body.len()))
    };

    for bytes in [LARGEST_BODY + 1, 2 * LARGEST_BODY + 1, 9 * LARGEST_BODY] {
        let response = send(&app, padded(bytes)).await;
        response
            .assert_status(413)
            .assert_json_path_where("message", |message: String| !message.is_empty());
    }
    assert_eq!(total(&app).await, 0);

    send(&app, padded(LARGEST_BODY)).await.assert_status(201);

    Ok(())
}

#[laravel::test]
async fn a_value_the_column_cannot_hold_is_a_fault_of_its_field(app: Application) -> laravel::Result<()> {
    for (field, written) in [
        ("title", r#""a\u0000b""#),
        ("notes", r#""a\u0000b""#),
        ("rank", "5.0000000000000000001"),
        ("rank", "1e-400"),
        ("rank", "1e400"),
        ("rank", "2147483648"),
        ("rank", "-2147483649"),
        ("rank", "9223372036854775808"),
        ("weight", "1e400"),
        ("weight", "-1e400"),
        ("score", "1e400"),
        ("at", r#""9999-12-31T23:59:59-23:00""#),
        ("at", r#""9999-12-31T23:59:59Z""#),
        ("day", r#""10000-01-01""#),
        ("day", r#""0999-12-31""#),
    ] {
        // `title` is among the minimal members, and a member named twice is refused.
        let members = match field {
            "title" => format!(r#""code":"c","quantity":2,"title":{written}"#),
            _ => format!(r#"{MINIMAL},"{field}":{written}"#),
        };
        let response = send(&app, format!(r#"{{"data":{{{members}}}}}"#)).await;

        response.assert_unprocessable();
        let errors = response.json()["errors"].clone();
        let faults: Vec<&String> = errors.as_object().expect("errors by field").keys().collect();
        assert_eq!(faults, [field], "{written}");
    }
    for body in [
        r#"{"data":{"title":"\ud800","code":"c","quantity":2}}"#.as_bytes(),
        br#"{"data":{"title":"t","code":"c","quantity":2},"other":"\udc00"}"#,
        b"{\"data\":{\"title\":\"\xff\",\"code\":\"c\",\"quantity\":2}}",
    ] {
        send(&app, body).await.assert_unprocessable();
    }
    send(&app, format!(r#"{{"data":{}"#, "[".repeat(LARGEST_BODY - 8)))
        .await
        .assert_unprocessable();
    create(&app, r#""bo\u0000gus":1"#).await.assert_unprocessable();
    assert_eq!(total(&app).await, 0);

    Ok(())
}

#[laravel::test]
async fn a_double_is_stored_exactly(app: Application) -> laravel::Result<()> {
    for (written, double) in [
        ("0.30000000000000004", 0.300_000_000_000_000_04),
        ("1.2345678901234567", 1.234_567_890_123_456_7),
        ("0.40159101448507484", 0.401_591_014_485_074_84),
        ("9007199254740993", 9_007_199_254_740_992.0),
        ("-9007199254740995", -9_007_199_254_740_996.0),
        ("18446744073709551615", 18_446_744_073_709_551_616.0),
        ("123456789012345678901234567890", 1.234_567_890_123_456_8e29),
        ("1.7976931348623157e308", f64::MAX),
        ("-1.7976931348623157e308", f64::MIN),
        ("2.2250738585072014e-308", f64::MIN_POSITIVE),
        ("5e-324", 5e-324),
        ("1e-400", 0.0),
    ] {
        let weight = stored(&app, &format!(r#""weight":{written}"#), "weight").await;

        assert_eq!(weight.as_f64(), Some(double), "{written}");
    }

    Ok(())
}

#[laravel::test]
async fn strings_are_stored_as_sent_but_for_their_ends(app: Application) -> laravel::Result<()> {
    let text = "  '; DROP TABLE sample; -- \\ \" % _ ? $1 é 😀\r\n\u{1}end \u{a0}";
    let notes = stored(&app, &format!(r#""notes":{}"#, json!(text)), "notes").await;
    assert_eq!(notes, text.trim());

    for bytes in [LARGEST_TEXTAREA_EVERY_APP_TAKES, 300_000] {
        let long = format!("{}{}", "é".repeat(bytes / 2), "x".repeat(bytes % 2));
        let notes = stored(&app, &format!(r#""notes":"{long}""#), "notes").await;
        assert_eq!(notes, long, "{bytes} bytes");
    }

    let widest = "😀".repeat(255);
    let caption = stored(&app, &format!(r#""caption":"{widest}""#), "caption").await;
    assert_eq!(caption, widest);

    Ok(())
}

#[laravel::test]
async fn the_ends_of_the_ranges_are_stored(app: Application) -> laravel::Result<()> {
    for (field, written, read) in [
        ("rank", "-2147483648", json!(i32::MIN)),
        ("rank", "2147483647", json!(i32::MAX)),
        ("day", r#""1000-01-01""#, json!("1000-01-01")),
        ("day", r#""9999-12-31""#, json!("9999-12-31")),
        ("at", r#""1000-01-01T00:00:00+23:00""#, json!("0999-12-31T01:00:00Z")),
        ("at", r#""9999-12-30T22:00:00.9Z""#, json!("9999-12-30T22:00:00Z")),
        ("at", r#""1969-12-31T23:59:59.9Z""#, json!("1969-12-31T23:59:59Z")),
        ("at", r#""2040-01-01""#, json!("2040-01-01T00:00:00Z")),
    ] {
        assert_eq!(
            stored(&app, &format!(r#""{field}":{written}"#), field).await,
            read,
            "{written}"
        );
    }

    Ok(())
}

#[laravel::test]
async fn an_entry_created_beside_seeded_ids_gets_one_of_its_own(app: Application) -> laravel::Result<()> {
    let created = app
        .post("/api/mainstay/entries/article")
        .token(ADMIN)
        .json(json!({ "data": { "title": "New", "slug": "new", "views": 1, "status": "live" } }))
        .await;

    created.assert_status(201);
    assert!(created.json()["id"].as_i64() > Some(127), "{}", created.json()["id"]);

    Ok(())
}
