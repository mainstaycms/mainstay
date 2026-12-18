use app::access::token;
use app::content;
use laravel::db::{self, Json, col, values};
use laravel::stream::{self, StreamExt};
use laravel::testing::{TestResponse, prelude::*};
use serde_json::Value;

const MCP: &str = "/api/mainstay/mcp";
const ADMIN: &str = "mst_FakeTestTokenAdmin000000000000000000000000000000";
const VIEWER: &str = "mst_FakeTestTokenViewer00000000000000000000000000000";
const LARGEST_BODY: usize = 1024 * 1024;
const ACCEPT: &str = "application/json, text/event-stream";

async fn post(app: &Application, token: Option<&str>, body: impl Into<String>) -> TestResponse {
    let request = app
        .post(MCP)
        .header("content-type", "application/json")
        .header("accept", ACCEPT)
        .body(body.into());

    match token {
        Some(token) => request.token(token).await,
        None => request.await,
    }
}

fn call(name: &str, arguments: Value) -> String {
    json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": arguments } })
        .to_string()
}

async fn called(app: &Application, token: Option<&str>, name: &str, arguments: Value) -> Value {
    let response = post(app, token, call(name, arguments)).await;
    response.assert_ok();

    response.json()["result"].clone()
}

async fn rows(table: &str) -> laravel::Result<u64> {
    db::table(table).count().await
}

#[laravel::test]
async fn a_token_that_is_not_stored_is_refused_before_the_body_is_read_or_a_tool_run(
    app: Application,
) -> laravel::Result<()> {
    let create = call("create-entry", json!({ "type": "sample", "data": { "title": "T" } }));
    let bodies = [create, "{nope".to_owned(), String::new(), " ".repeat(3 * LARGEST_BODY)];

    for body in bodies {
        let response = post(&app, Some("mst_nope"), body).await;

        response.assert_status(401);
        assert_eq!(response.header("www-authenticate"), Some("Bearer"));
        assert_eq!(response.json().as_object().map(|members| members.len()), Some(1));
    }
    assert_eq!(rows("sample").await?, 0);

    Ok(())
}

#[laravel::test]
async fn a_message_that_is_no_single_request_is_answered_400_and_none_of_it_run(
    app: Application,
) -> laravel::Result<()> {
    let create = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": "create-entry", "arguments": { "type": "sample", "data": { "title": "T" } } } });
    let bodies = [
        (format!("[{create},{create}]"), -32600),
        ("5".to_owned(), -32600),
        (create.to_string().replace("2.0", "1.0"), -32600),
        (create.to_string().replace("\"id\":1", "\"id\":null"), -32600),
        ("{\"jsonrpc\":".to_owned(), -32700),
        (String::new(), -32700),
        (create.to_string().replace("create-entry", "\\ud800"), -32700),
    ];

    for (body, code) in bodies {
        let response = post(&app, Some(ADMIN), body.as_str()).await;

        response.assert_status(400);
        assert_eq!(response.json()["error"]["code"], code, "{body}");
    }
    assert_eq!(rows("sample").await?, 0);

    Ok(())
}

#[laravel::test]
async fn nothing_a_client_sends_is_a_5xx_or_an_internal_error(app: Application) -> laravel::Result<()> {
    let deep = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
    let wide = format!("[{}]", "1,".repeat(LARGEST_BODY / 4) + "1");
    let bodies = [
        call("get-entry", json!({ "type": "article", "id": 1 })).replace("\"id\":1", "\"id\":1e400"),
        call("find-entries", json!({ "type": "article" })).replace("\"article\"}", &format!("\"article\",\"where\":{deep}}}")),
        call("find-entries", json!({ "type": "article" })).replace("\"article\"}", &format!("\"article\",\"sort\":{wide}}}")),
        call("get-entry", json!({ "type": "article", "id": "5" })),
        call("get-entry", json!({ "type": ["article"], "id": 1.5 })),
        call("create-entry", json!({ "type": "sample", "data": null })),
        call("create-entry", json!({ "type": "sample", "data": [] })),
        call("save-draft", json!({ "type": "sample", "data": {}, "entry": 1 })).replace("\"entry\":1", "\"entry\":99999999999999999999999"),
        call("get-draft", json!({})),
        call("get-draft", json!({ "id": -1 })),
        call("get-draft", json!({ "type": "article", "entry": -5 })),
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":5}}"#.to_owned(),
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28"}}}"#
            .to_owned(),
        r#"{"jsonrpc":"2.0","id":1,"method":"server/discover","params":{"_meta":5}}"#.to_owned(),
        r#"{"jsonrpc":"2.0","id":{"a":1},"method":"ping"}"#.to_owned(),
        format!(r#"{{"jsonrpc":"2.0","id":1,"method":"{}"}}"#, "m".repeat(LARGEST_BODY / 2)),
    ];

    for body in bodies {
        for token in [None, Some(VIEWER), Some(ADMIN)] {
            let response = post(&app, token, body.as_str()).await;
            let status = response.status();

            assert!(status.as_u16() < 500, "{status} for {}", &body[..body.len().min(80)]);
            assert!(!response.text().contains("-32603"));
        }
    }
    assert_eq!(rows("sample").await?, 0);

    Ok(())
}

#[laravel::test]
async fn a_body_past_1_mib_is_a_413_and_nothing_is_run(app: Application) -> laravel::Result<()> {
    let start = call("create-entry", json!({ "type": "sample", "data": { "title": "T" } }));
    let padded = format!("{}{}}}", &start[..start.len() - 1], " ".repeat(LARGEST_BODY));

    post(&app, Some(ADMIN), padded).await.assert_status(413);
    assert_eq!(rows("sample").await?, 0);

    Ok(())
}

#[laravel::test]
async fn no_answer_carries_a_session_and_a_notification_is_202_with_no_body(app: Application) -> laravel::Result<()> {
    let response = post(&app, None, r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#).await;
    response.assert_ok();
    assert_eq!(response.header("mcp-session-id"), None);
    assert_eq!(response.header("content-type"), Some("application/json"));

    let notification = post(&app, None, r#"{"jsonrpc":"2.0","method":"notifications/anything"}"#).await;
    notification.assert_status(202);
    assert_eq!(notification.text(), "");

    app.get(MCP).await.assert_status(405);

    Ok(())
}

#[laravel::test]
async fn the_listing_names_no_type_nobody_may_read(app: Application) -> laravel::Result<()> {
    let listing = post(&app, None, r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#)
        .await
        .text();

    for private in ["memo", "vault", "dossier"] {
        assert!(!listing.contains(&format!("\"{private}\"")), "{private}");
    }
    assert!(listing.contains("\"article\""));

    Ok(())
}

#[laravel::test]
async fn a_tool_hands_a_caller_what_its_route_does_and_refuses_what_it_refuses(
    app: Application,
) -> laravel::Result<()> {
    for (token, path, tool, arguments) in [
        (None, "/entries/memo", "find-entries", json!({ "type": "memo" })),
        (None, "/types/vault", "describe-type", json!({ "type": "vault" })),
        (None, "/globals/vault", "get-global", json!({ "type": "vault" })),
        (
            Some(VIEWER),
            "/entries/article/1",
            "get-entry",
            json!({ "type": "article", "id": 1 }),
        ),
        (Some(ADMIN), "/entries/memo", "find-entries", json!({ "type": "memo" })),
    ] {
        let rest = match token {
            Some(token) => app.get(format!("/api/mainstay{path}")).token(token).await,
            None => app.get(format!("/api/mainstay{path}")).await,
        };
        let result = called(&app, token, tool, arguments).await;

        if rest.status() == 200 {
            assert_eq!(result["structuredContent"], rest.json(), "{path}");
        } else {
            assert_eq!(result["isError"], true, "{path}");
            assert!(result.get("structuredContent").is_none(), "{path}");
        }
    }

    Ok(())
}

#[laravel::test]
async fn a_write_over_mcp_strips_its_strings_as_rest_does(app: Application) -> laravel::Result<()> {
    let spaced = json!({ "title": "  Spaced  ", "code": " c ", "quantity": 2 });
    let over_mcp = called(
        &app,
        Some(ADMIN),
        "create-entry",
        json!({ "type": "sample", "data": spaced }),
    )
    .await;
    let over_rest = app
        .post("/api/mainstay/entries/sample")
        .token(ADMIN)
        .json(json!({ "data": spaced }))
        .await;

    over_rest.assert_status(201);
    assert_eq!(over_mcp["structuredContent"]["title"], "Spaced");
    assert_eq!(over_mcp["structuredContent"]["code"], over_rest.json()["code"]);

    Ok(())
}

#[laravel::test]
async fn a_caller_who_may_not_write_is_refused_by_the_tool_as_by_its_route(app: Application) -> laravel::Result<()> {
    for token in [None, Some(VIEWER)] {
        let result = called(
            &app,
            token,
            "create-entry",
            json!({ "type": "sample", "data": { "title": "T" } }),
        )
        .await;

        assert_eq!(result["isError"], true);
    }
    assert_eq!(rows("sample").await?, 0);

    Ok(())
}

fn modern(method: &str) -> (String, [(&'static str, String); 2]) {
    let body = json!({ "jsonrpc": "2.0", "id": 3, "method": method, "params": { "_meta": {
        "io.modelcontextprotocol/protocolVersion": "2026-07-28", "io.modelcontextprotocol/clientCapabilities": {} } } });

    (
        body.to_string(),
        [
            ("mcp-protocol-version", "2026-07-28".to_owned()),
            ("mcp-method", method.to_owned()),
        ],
    )
}

#[laravel::test]
async fn ping_and_initialize_are_answered_to_a_2026_07_28_request_as_to_the_initialize_family(
    app: Application,
) -> laravel::Result<()> {
    for method in ["ping", "initialize"] {
        let (body, headers) = modern(method);
        let mut request = app
            .post(MCP)
            .header("content-type", "application/json")
            .header("accept", ACCEPT);

        for (name, value) in &headers {
            request = request.header(name, value);
        }
        let response = request.body(body).await;

        response.assert_ok();
        assert_eq!(response.json()["id"], 3, "{method}");
        assert!(response.json()["result"].is_object(), "{method}");
    }

    let (body, _) = modern("initialize");
    let answered = post(&app, None, body).await;

    answered.assert_status(400);
    assert_eq!(answered.json()["error"]["code"], -32020);

    Ok(())
}

#[laravel::test]
async fn a_body_not_sent_as_json_is_a_415_in_json_rpc_and_an_accept_that_asks_for_less_is_served(
    app: Application,
) -> laravel::Result<()> {
    let ping = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
    let refused = app.post(MCP).header("content-type", "text/plain").body(ping).await;

    refused.assert_status(415);
    assert_eq!(refused.json()["error"]["code"], -32600);

    for accept in ["application/json", "*/*", "text/html"] {
        let served = app
            .post(MCP)
            .header("content-type", "application/json")
            .header("accept", accept)
            .body(ping)
            .await;

        served.assert_ok();
        assert_eq!(served.header("content-type"), Some("application/json"), "{accept}");
    }

    Ok(())
}

#[laravel::test]
async fn an_id_written_minus_zero_is_an_integer_and_one_with_a_fraction_or_past_int64_is_not(
    app: Application,
) -> laravel::Result<()> {
    let ping = |id: &str| format!(r#"{{"jsonrpc":"2.0","id":{id},"method":"ping"}}"#);

    post(&app, None, ping("-0")).await.assert_ok();
    for id in ["5.0", "1e2", "9223372036854775808", "-9223372036854775809"] {
        let response = post(&app, None, ping(id)).await;

        response.assert_status(400);
        assert_eq!(response.json()["error"]["code"], -32600, "{id}");
    }

    Ok(())
}

#[laravel::test]
async fn a_body_nests_to_1000_levels_and_no_deeper_and_a_flood_of_bodies_is_all_served(
    app: Application,
) -> laravel::Result<()> {
    let nested = |levels: usize| {
        format!(
            r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"find-entries","arguments":{{"type":"sample","where":{}{}}}}}}}"#,
            "[".repeat(levels - 3),
            "]".repeat(levels - 3)
        )
    };

    let taken = post(&app, None, nested(1000)).await;

    taken.assert_ok();
    assert_eq!(taken.json()["result"]["isError"], true);

    let deeper = post(&app, None, nested(1001)).await;

    deeper.assert_status(400);
    assert_eq!(deeper.json()["error"]["code"], -32600);

    let padded = format!(
        r#"{{"jsonrpc":"2.0","id":1,"method":"ping","params":{{"x":"{}"}}}}"#,
        "a".repeat(LARGEST_BODY - 60)
    );
    let statuses: Vec<TestResponse> = stream::iter(0..100)
        .map(|_| post(&app, None, padded.clone()))
        .buffer_unordered(100)
        .collect()
        .await;

    assert!(statuses.iter().all(|response| response.status() == 200));

    Ok(())
}

#[laravel::test]
async fn a_locale_argument_is_stripped_and_a_blank_one_is_not_given_as_a_query_string_is(
    app: Application,
) -> laravel::Result<()> {
    for locale in [" en ", "", "  "] {
        let result = called(
            &app,
            None,
            "find-entries",
            json!({ "type": "article", "locale": locale }),
        )
        .await;
        let rest = app
            .get(format!(
                "/api/mainstay/entries/article?locale={}",
                locale.replace(' ', "%20")
            ))
            .await;

        rest.assert_ok();
        assert_eq!(result["structuredContent"], rest.json(), "{locale:?}");
    }

    Ok(())
}

#[laravel::test]
async fn a_2026_07_28_ping_naming_a_version_not_served_is_refused_with_32022(app: Application) -> laravel::Result<()> {
    let body = json!({ "jsonrpc": "2.0", "id": 3, "method": "ping", "params": { "_meta": {
        "io.modelcontextprotocol/protocolVersion": "1999-01-01", "io.modelcontextprotocol/clientCapabilities": {} } } });
    let response = app
        .post(MCP)
        .header("content-type", "application/json")
        .header("mcp-protocol-version", "1999-01-01")
        .header("mcp-method", "ping")
        .body(body.to_string())
        .await;

    response.assert_status(400);
    assert_eq!(response.json()["error"]["code"], -32022);

    Ok(())
}

const API: &str = "/api/mainstay";

async fn minted(email: &str, capabilities: &[&str]) -> laravel::Result<String> {
    let capabilities = capabilities.iter().map(|name| (*name).to_owned()).collect();

    token::issue(email, "test", capabilities, content::types()).await
}

/// The route's answer to one request, as a caller sends it.
async fn rest(app: &Application, method: &str, path: &str, token: Option<&str>, body: Value) -> TestResponse {
    let url = format!("{API}{path}");
    let request = match method {
        "POST" => app.post(url),
        "PATCH" => app.patch(url),
        "PUT" => app.put(url),
        "DELETE" => app.delete(url),
        _ => app.get(url),
    };
    let request = if body.is_null() { request } else { request.json(body) };

    match token {
        Some(token) => request.token(token).await,
        None => request.await,
    }
}

/// A tool's answer holds what the route's does: its body where the route answers one, a refusal where it refuses.
fn assert_as_route(label: &str, result: &Value, route: &TestResponse, compare_bodies: bool) {
    let status = route.status().as_u16();

    if status >= 400 {
        assert_eq!(result["isError"], true, "{label}: the route answered {status}");
        assert!(result.get("structuredContent").is_none(), "{label}");
    } else if status == 204 {
        assert_ne!(result["isError"], true, "{label}: {result}");
        assert!(result.get("structuredContent").is_none(), "{label}");
    } else {
        assert_ne!(
            result["isError"], true,
            "{label}: the route answered {status}, the tool {result}"
        );

        if compare_bodies {
            let body = route.json();
            let wanted = if label.contains("list-types") {
                json!({ "types": body["data"] })
            } else {
                body
            };

            assert_eq!(result["structuredContent"], wanted, "{label}");
        } else {
            let keys = |body: &Value| {
                body.as_object()
                    .map(|members| members.keys().cloned().collect::<Vec<_>>())
            };

            assert_eq!(keys(&result["structuredContent"]), keys(&route.json()), "{label}");
        }
    }
}

#[laravel::test]
async fn every_tool_answers_every_class_of_caller_what_its_route_answers(app: Application) -> laravel::Result<()> {
    let editor = minted(
        "admin@example.test",
        &["edit_samples", "publish_samples", "delete_samples"],
    )
    .await?;
    let drafter = minted("admin@example.test", &["edit_samples"]).await?;
    let nothing = minted("admin@example.test", &[]).await?;
    let callers: [(&str, Option<&str>); 7] = [
        ("nobody", None),
        ("viewer", Some(VIEWER)),
        ("admin", Some(ADMIN)),
        ("editor", Some(&editor)),
        ("drafter", Some(&drafter)),
        ("nothing", Some(&nothing)),
        ("stranger", Some("mst_nope")),
    ];
    let sample = json!({ "title": "T", "code": "c", "quantity": 2 });
    let entry = rest(&app, "POST", "/entries/sample", Some(ADMIN), json!({ "data": sample }))
        .await
        .json()["id"]
        .clone();

    for (who, token) in callers {
        let reads = vec![
            ("list-types", json!({}), "/types".to_owned()),
            ("describe-type", json!({ "type": "memo" }), "/types/memo".to_owned()),
            ("find-entries", json!({ "type": "memo" }), "/entries/memo".to_owned()),
            (
                "find-entries",
                json!({ "type": "sample", "depth": 0 }),
                "/entries/sample?depth=0".to_owned(),
            ),
            (
                "get-entry",
                json!({ "type": "article", "id": 1 }),
                "/entries/article/1".to_owned(),
            ),
            (
                "get-entry",
                json!({ "type": "memo", "id": 1, "depth": 2 }),
                "/entries/memo/1?depth=2".to_owned(),
            ),
            (
                "get-entry-by-path",
                json!({ "path": "/nowhere" }),
                "/path?uri=%2Fnowhere".to_owned(),
            ),
            ("get-global", json!({ "type": "vault" }), "/globals/vault".to_owned()),
            ("get-global", json!({ "type": "ticker" }), "/globals/ticker".to_owned()),
            (
                "get-draft",
                json!({ "type": "sample", "entry": entry }),
                format!("/drafts?type=sample&entry={entry}"),
            ),
        ];

        for (tool, arguments, path) in reads {
            let route = rest(&app, "GET", &path, token, Value::Null).await;

            if token == Some("mst_nope") {
                route.assert_status(401);
                post(&app, token, call(tool, arguments)).await.assert_status(401);
                continue;
            }
            let result = called(&app, token, tool, arguments).await;

            assert_as_route(&format!("{who} {tool} {path}"), &result, &route, true);
        }
        if token == Some("mst_nope") {
            continue;
        }

        let draft = json!({ "type": "sample", "entry": entry, "data": { "caption": "x" } });
        let writes = [
            ("save-draft", draft.clone(), "POST", "/drafts".to_owned(), draft.clone()),
            (
                "create-entry",
                json!({ "type": "sample", "data": sample }),
                "POST",
                "/entries/sample".to_owned(),
                json!({ "data": sample }),
            ),
            (
                "update-entry",
                json!({ "type": "sample", "id": entry, "data": { "caption": "u" } }),
                "PATCH",
                format!("/entries/sample/{entry}"),
                json!({ "data": { "caption": "u" } }),
            ),
            (
                "save-global",
                json!({ "type": "ticker", "data": { "headline": "h" } }),
                "PUT",
                "/globals/ticker".to_owned(),
                json!({ "data": { "headline": "h" } }),
            ),
        ];

        for (tool, arguments, method, path, body) in writes {
            let route = rest(&app, method, &path, token, body).await;
            let result = called(&app, token, tool, arguments).await;

            assert_as_route(&format!("{who} {tool}"), &result, &route, false);
        }

        let drafted = rest(
            &app,
            "POST",
            "/drafts",
            Some(ADMIN),
            json!({ "type": "sample", "entry": entry, "data": { "caption": format!("{who}-1") } }),
        )
        .await
        .json()["id"]
            .clone();
        let route = rest(&app, "POST", &format!("/drafts/{drafted}/publish"), token, Value::Null).await;
        let drafted = rest(
            &app,
            "POST",
            "/drafts",
            Some(ADMIN),
            json!({ "type": "sample", "entry": entry, "data": { "caption": format!("{who}-2") } }),
        )
        .await
        .json()["id"]
            .clone();
        let result = called(&app, token, "publish-draft", json!({ "id": drafted })).await;
        assert_as_route(&format!("{who} publish-draft"), &result, &route, false);

        let drafted = rest(
            &app,
            "POST",
            "/drafts",
            Some(ADMIN),
            json!({ "type": "sample", "entry": entry, "data": { "caption": format!("{who}-3") } }),
        )
        .await
        .json()["id"]
            .clone();
        let route = rest(&app, "DELETE", &format!("/drafts/{drafted}"), token, Value::Null).await;
        let again = rest(
            &app,
            "POST",
            "/drafts",
            Some(ADMIN),
            json!({ "type": "sample", "entry": entry, "data": { "caption": format!("{who}-4") } }),
        )
        .await
        .json()["id"]
            .clone();
        let result = called(&app, token, "discard-draft", json!({ "id": again })).await;
        assert_as_route(&format!("{who} discard-draft"), &result, &route, false);

        let doomed = rest(&app, "POST", "/entries/sample", Some(ADMIN), json!({ "data": sample }))
            .await
            .json()["id"]
            .clone();
        let route = rest(&app, "DELETE", &format!("/entries/sample/{doomed}"), token, Value::Null).await;
        let other = rest(&app, "POST", "/entries/sample", Some(ADMIN), json!({ "data": sample }))
            .await
            .json()["id"]
            .clone();
        let result = called(&app, token, "trash-entry", json!({ "type": "sample", "id": other })).await;
        assert_as_route(&format!("{who} trash-entry"), &result, &route, false);
    }

    Ok(())
}

#[laravel::test]
async fn a_token_revoked_or_changed_is_judged_afresh_by_the_next_message(app: Application) -> laravel::Result<()> {
    let secret = minted("admin@example.test", &["*"]).await?;
    let create = call(
        "create-entry",
        json!({ "type": "sample", "data": { "title": "T", "code": "c", "quantity": 2 } }),
    );
    let listing = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;

    assert_eq!(
        post(&app, Some(&secret), create.clone()).await.json()["result"]["isError"],
        false
    );
    assert!(post(&app, Some(&secret), listing).await.text().contains("\"memo\""));

    db::table("mainstay_tokens")
        .filter(col("token").eq(token::hash(secret.as_bytes())))
        .update(values! { capabilities: Json(vec!["edit_memos".to_owned()]) })
        .await?;

    assert_eq!(
        post(&app, Some(&secret), create).await.json()["result"]["isError"],
        true
    );

    db::table("mainstay_tokens")
        .filter(col("token").eq(token::hash(secret.as_bytes())))
        .delete()
        .await?;

    post(&app, Some(&secret), listing).await.assert_status(401);
    assert_eq!(rows("sample").await?, 1);

    Ok(())
}

/// Each tool taking a type, with what could be judged before whether nobody reads the type.
const NAMING_A_TYPE: [(&str, &str); 10] = [
    ("describe-type", "{}"),
    (
        "find-entries",
        r#"{"locale":"de","depth":9,"sort":["nope"],"where":{"nope":1},"perPage":0}"#,
    ),
    ("get-entry", r#"{"id":1,"locale":"de","depth":9}"#),
    ("get-global", r#"{"locale":"de","depth":9}"#),
    ("get-draft", r#"{"entry":1,"locale":"de"}"#),
    (
        "save-draft",
        r#"{"entry":1,"draft":1,"data":{"title":"x"},"locale":"de"}"#,
    ),
    ("create-entry", r#"{"data":{"title":"x"},"locale":"de"}"#),
    ("update-entry", r#"{"id":1,"data":{"title":"x"}}"#),
    ("trash-entry", r#"{"id":1}"#),
    ("save-global", r#"{"data":{"title":"x"},"locale":"en"}"#),
];

/// The whole HTTP answer but for the moment it was given at and the id it echoes.
async fn whole_answer(
    app: &Application,
    token: Option<&str>,
    tool: &str,
    arguments: Value,
) -> (u16, Vec<(String, String)>, Value) {
    let response = post(app, token, call(tool, arguments)).await;
    let mut headers: Vec<(String, String)> = response
        .headers()
        .iter()
        .filter(|(name, _)| *name != "date")
        .map(|(name, value)| (name.to_string(), String::from_utf8_lossy(value.as_bytes()).into_owned()))
        .collect();
    headers.sort();
    let mut body = response.json();
    body.as_object_mut().expect("a JSON-RPC answer").remove("id");

    (response.status().as_u16(), headers, body)
}

#[laravel::test]
async fn nobody_is_answered_a_private_type_as_a_type_that_is_not_there(app: Application) -> laravel::Result<()> {
    let private: Vec<&str> = content::types()
        .iter()
        .filter(|content_type| !content_type.is_public)
        .map(|content_type| content_type.handle)
        .collect();
    assert!(!private.is_empty());

    for (tool, arguments) in NAMING_A_TYPE {
        let with_type = |handle: &str| {
            let mut arguments: Value = serde_json::from_str(arguments).expect("arguments");
            arguments["type"] = json!(handle);
            arguments
        };
        let none = whole_answer(&app, None, tool, with_type("nothing")).await;

        assert_eq!(none.0, 200, "{tool}");
        assert_eq!(none.2["result"]["isError"], true, "{tool}");

        for handle in &private {
            assert_eq!(
                whole_answer(&app, None, tool, with_type(handle)).await,
                none,
                "{tool} {handle}"
            );
        }
    }

    Ok(())
}

#[laravel::test]
async fn a_token_is_still_told_which_handles_are_not_there(app: Application) -> laravel::Result<()> {
    let missing = called(&app, Some(ADMIN), "describe-type", json!({ "type": "nothing" })).await;
    let refused = called(
        &app,
        Some(VIEWER),
        "create-entry",
        json!({ "type": "memo", "data": {} }),
    )
    .await;

    assert_eq!(missing["isError"], true);
    assert!(
        missing["content"][0]["text"]
            .as_str()
            .unwrap_or_default()
            .contains("no type")
    );
    assert_eq!(refused["isError"], true);
    assert!(
        refused["content"][0]["text"]
            .as_str()
            .unwrap_or_default()
            .contains("may not")
    );

    Ok(())
}
