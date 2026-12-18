//! `POST /mcp`: the MCP endpoint, which hands a message the contract allows to the SDK and answers the rest itself.
//!
//! In front of the SDK, in this order: who the caller is (a token that is not stored is a `401` before the
//! body is read), the body's size, that it is sent as JSON, what the body is (`envelope`) and the protocol
//! version it names. The SDK serves what is left, stateless and as JSON.

use std::sync::Arc;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use std::time::Duration;

use laravel::axum::body::Body;
use laravel::axum::http::{HeaderMap, HeaderName, HeaderValue, Method, Request, StatusCode, header};
use laravel::context::Context;
use laravel::http::{IntoResponse, Json, Response};
use rmcp::ServerHandler;
use rmcp::model::ProtocolVersion;
use rmcp::transport::streamable_http_server::session::never::NeverSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use serde_json::{Value, json};

use super::envelope::{self, MISMATCHED_HEADERS, Message, Refused, UNSUPPORTED_VERSION};
use super::server::{Carried, Server};
use super::tools::{self, Arguments};
use crate::access::caller::Caller;
use crate::content::refusal::UNLISTED_REQUEST_ID;
use crate::http::json_body::raw_body;

const REQUEST_ID_HEADER: HeaderName = HeaderName::from_static("x-request-id");
const PROTOCOL_VERSION_HEADER: &str = "mcp-protocol-version";
const METHOD_HEADER: &str = "mcp-method";
/// How many bodies are read at once; the next waits its turn, so that a flood of large bodies cannot
/// take the parse work of every thread.
const MOST_READ_AT_ONCE: usize = 64;
// ponytail: a waiting body polls for a place; a queue would wake it, but needs a dependency this crate lacks.
const WAIT_FOR_A_PLACE: Duration = Duration::from_millis(5);
/// What the SDK insists a client accepts. The answer is JSON whatever the client says it takes.
const SDK_ACCEPT: &str = "application/json, text/event-stream";
const INITIALIZE_VERSION: ProtocolVersion = ProtocolVersion::V_2025_11_25;
const SERVED_VERSIONS: [ProtocolVersion; 3] = [
    ProtocolVersion::V_2025_06_18,
    ProtocolVersion::V_2025_11_25,
    ProtocolVersion::V_2026_07_28,
];

static READING: AtomicUsize = AtomicUsize::new(0);

type Sdk = StreamableHttpService<Server, NeverSessionManager>;

/// Stateless, answering in JSON, and trusting the host the API already is served on: the SDK's check of `Host`
/// guards servers on a loopback address.
static SDK: LazyLock<Sdk> = LazyLock::new(|| {
    let config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .disable_allowed_hosts();

    StreamableHttpService::new(|| Ok(Server), Arc::new(NeverSessionManager::default()), config)
});

/// A place among the bodies being read, given back when dropped.
struct Place;

impl Place {
    fn take() -> Option<Self> {
        let taken = READING.fetch_add(1, Ordering::AcqRel);

        if taken < MOST_READ_AT_ONCE {
            return Some(Self);
        }

        READING.fetch_sub(1, Ordering::AcqRel);

        None
    }

    async fn wait() -> Self {
        loop {
            if let Some(place) = Self::take() {
                return place;
            }

            laravel::task::sleep(WAIT_FOR_A_PLACE).await;
        }
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        READING.fetch_sub(1, Ordering::AcqRel);
    }
}

// `Caller` stands first, so that a token that is not stored is refused before the body is read.
pub async fn post(caller: Caller, headers: HeaderMap, body: Body) -> laravel::Result<Response> {
    let place = Place::wait().await;
    let Some(bytes) = raw_body(&headers, body).await?.json() else {
        let refused = Refused::new(
            envelope::INVALID_REQUEST,
            Value::Null,
            "send the message as application/json",
        );

        return Ok(json_response(StatusCode::UNSUPPORTED_MEDIA_TYPE, &refused.body()));
    };
    let message = envelope::read(&bytes);

    drop(place);

    let request = match message {
        Ok(Message::Notification) => return Ok(StatusCode::ACCEPTED.into_response()),
        Ok(Message::Request(request)) => request,
        Err(refused) => return Ok(refusal(&refused)),
    };

    if let Some(refused) = unserved(&headers, &request) {
        return Ok(refusal(&refused));
    }

    if request.meta_version.is_some()
        && let Some(answer) = answered_here(&headers, &request)
    {
        return Ok(answer);
    }

    let call = request.call;
    let bytes = request.forwarded.map_or(bytes, String::into_bytes);

    if let Some(call) = &call
        && !tools::is_tool(&call.name)
    {
        let refused = envelope::Refused::new(
            envelope::INVALID_PARAMS,
            request.id,
            format!("there is no tool `{}`", call.name.escape_debug()),
        );

        return Ok(refusal(&refused));
    }

    let carried = Carried {
        caller: Arc::new(caller),
        context: Context::current().expect("a request is handled in its context"),
        arguments: Arc::new(Arguments(call.map(|call| call.arguments).unwrap_or_default())),
        is_unlisted: Arc::default(),
    };

    Ok(serve(headers, bytes, carried).await)
}

async fn serve(headers: HeaderMap, bytes: Vec<u8>, carried: Carried) -> Response {
    let mut request = Request::new(Body::from(bytes));
    *request.method_mut() = Method::POST;
    *request.headers_mut() = headers;
    request
        .headers_mut()
        .insert(header::ACCEPT, HeaderValue::from_static(SDK_ACCEPT));
    let is_unlisted = carried.is_unlisted.clone();
    request.extensions_mut().insert(carried);

    let mut response = SDK.handle(request).await.map(Body::new);

    if is_unlisted.load(Ordering::Relaxed) {
        response = same_for_every_unlisted_handle(response);
    }

    Response::from_http(response)
}

/// The answer to a handle nobody is listed carries one request id, and no length: the echoed JSON-RPC id is the only
/// thing in it that varies, and its digits would make the length vary with it.
fn same_for_every_unlisted_handle(
    response: laravel::axum::http::Response<Body>,
) -> laravel::axum::http::Response<Body> {
    let (mut parts, body) = response.into_parts();

    parts.headers.remove(header::CONTENT_LENGTH);
    parts
        .headers
        .insert(REQUEST_ID_HEADER, HeaderValue::from_static(UNLISTED_REQUEST_ID));

    laravel::axum::http::Response::from_parts(parts, Body::from_stream(body.into_data_stream()))
}

/// `ping` and `initialize` of a 2026-07-28 request, which the SDK does not answer as the contract asks:
/// `ping` an empty result and `initialize` as the initialize family's. Its headers are judged here, as the
/// SDK judges the headers of every other method.
fn answered_here(headers: &HeaderMap, request: &envelope::Request) -> Option<Response> {
    let result = match request.method.as_str() {
        "ping" => json!({}),
        "initialize" => serde_json::to_value(Server.get_info().with_protocol_version(INITIALIZE_VERSION)).ok()?,
        _ => return None,
    };
    let header_is = |name: &str, value: &str| {
        headers
            .get(name)
            .is_some_and(|sent| sent.as_bytes() == value.as_bytes())
    };
    let version = request.meta_version.as_deref().unwrap_or_default();

    if !version.is_empty() && !SERVED_VERSIONS.iter().any(|served| served.as_str() == version) {
        return Some(refusal(&not_served(request)));
    }

    if version.is_empty() || !header_is(PROTOCOL_VERSION_HEADER, version) || !header_is(METHOD_HEADER, &request.method)
    {
        let refused = Refused::new(
            MISMATCHED_HEADERS,
            request.id.clone(),
            "MCP-Protocol-Version and Mcp-Method must match the request",
        );

        return Some(refusal(&refused));
    }

    Some(json_response(
        StatusCode::OK,
        &json!({ "jsonrpc": "2.0", "id": request.id, "result": result }),
    ))
}

/// A protocol version in the header that is not served is refused as one in `_meta` is, unless the request
/// names its own, which the SDK judges against the header.
fn unserved(headers: &HeaderMap, request: &envelope::Request) -> Option<Box<Refused>> {
    let named = headers.get(PROTOCOL_VERSION_HEADER).filter(|named| !named.is_empty())?;

    if request.meta_version.is_some()
        || SERVED_VERSIONS
            .iter()
            .any(|version| version.as_str().as_bytes() == named.as_bytes())
    {
        return None;
    }

    Some(not_served(request))
}

fn not_served(request: &envelope::Request) -> Box<Refused> {
    let supported: Vec<&str> = SERVED_VERSIONS.iter().map(ProtocolVersion::as_str).collect();
    let refused = Refused::new(
        UNSUPPORTED_VERSION,
        request.id.clone(),
        "this protocol version is not served",
    );

    refused.with_data(json!({ "supported": supported }))
}

fn refusal(refused: &Refused) -> Response {
    json_response(StatusCode::BAD_REQUEST, &refused.body())
}

fn json_response(status: StatusCode, body: &Value) -> Response {
    (status, Json(body)).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_more_bodies_than_the_most_are_read_at_once_and_a_place_is_given_back() {
        let places: Vec<_> = (0..MOST_READ_AT_ONCE)
            .map(|_| Place::take().expect("a place"))
            .collect();

        assert!(Place::take().is_none());
        drop(places);
        assert!(Place::take().is_some());
    }
}
