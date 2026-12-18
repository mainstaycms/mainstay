//! Reads the JSON-RPC message of a POST, before the SDK sees it: what the contract fixes about a body that
//! is no request, and the arguments of a tool call as the JSON text they were sent as.

use std::collections::BTreeMap;

use serde_json::value::RawValue;
use serde_json::{Value, json};

use crate::content::submission::holds_lone_surrogate;
use crate::content::unique_json::{deep, nests_deeper_than};

pub const PARSE_ERROR: i64 = -32700;
pub const INVALID_REQUEST: i64 = -32600;
pub const INVALID_PARAMS: i64 = -32602;
pub const MISMATCHED_HEADERS: i64 = -32020;
pub const UNSUPPORTED_VERSION: i64 = -32022;

/// How many arrays and objects one inside another a body may hold: as many as the Go app's SDK reads,
/// so that both apps take the same, and a document in `data` nests about 996 levels over MCP.
const MOST_NESTING: usize = 1000;
const JSONRPC_VERSION: &str = "2.0";
const TOOLS_CALL: &str = "tools/call";
/// Where a 2026-07-28 request names its version.
const VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";

type Members<'a> = BTreeMap<String, &'a RawValue>;

/// A body answered with a JSON-RPC error and a 400: the request's id where it could be read, else null.
#[derive(Debug, PartialEq)]
pub struct Refused {
    pub code: i64,
    pub id: Value,
    pub message: String,
    pub data: Option<Value>,
}

impl Refused {
    pub fn new(code: i64, id: Value, message: impl Into<String>) -> Box<Self> {
        Box::new(Self {
            code,
            id,
            message: message.into(),
            data: None,
        })
    }

    pub fn with_data(mut self: Box<Self>, data: Value) -> Box<Self> {
        self.data = Some(data);
        self
    }

    pub fn body(&self) -> Value {
        let mut error = json!({ "code": self.code, "message": self.message });

        if let Some(data) = &self.data {
            error["data"] = data.clone();
        }

        json!({ "jsonrpc": JSONRPC_VERSION, "id": self.id, "error": error })
    }
}

pub struct ToolCall {
    pub name: String,
    /// Each argument as the JSON text it was sent as, so a write reads it as REST reads a body.
    pub arguments: BTreeMap<String, Box<RawValue>>,
}

pub struct Request {
    pub id: Value,
    pub method: String,
    /// What the SDK is given in the body's place: a tool call without its arguments, which the tool reads
    /// from `call` as they were sent.
    pub forwarded: Option<String>,
    /// Set for `tools/call`.
    pub call: Option<ToolCall>,
    /// The protocol version `params._meta` names, as a 2026-07-28 request does.
    pub meta_version: Option<String>,
}

pub enum Message {
    Notification,
    Request(Request),
}

/// The one message a body holds, or why it is none.
pub fn read(bytes: &[u8]) -> Result<Message, Box<Refused>> {
    let unreadable = |message: &str| Refused::new(PARSE_ERROR, Value::Null, message);
    let text = std::str::from_utf8(bytes).map_err(|_| unreadable("the body is not UTF-8"))?;
    let not_a_request = |message: &str| Refused::new(INVALID_REQUEST, Value::Null, message);

    if nests_deeper_than(text, MOST_NESTING) {
        return Err(not_a_request("the message nests too deep"));
    }

    let whole: &RawValue = deep(text, MOST_NESTING).map_err(|_| unreadable("the body is not JSON"))?;

    if holds_lone_surrogate(whole.get()) {
        return Err(unreadable("the body holds a lone surrogate"));
    }

    let members: Members = match whole.get().as_bytes().first() {
        Some(b'{') => deep(whole.get(), MOST_NESTING).map_err(|_| unreadable("the body is not JSON"))?,
        Some(b'[') => return Err(not_a_request("a batch is not served: send one message")),
        _ => return Err(not_a_request("the body is not a JSON-RPC message")),
    };
    let id = readable_id(&members);
    let invalid = |message: &str| Refused::new(INVALID_REQUEST, id.clone().unwrap_or(Value::Null), message);

    if members.get("jsonrpc").map(|version| version.get()) != Some(&format!("\"{JSONRPC_VERSION}\"")[..]) {
        return Err(invalid("jsonrpc must be \"2.0\""));
    }

    let Some(method) = members.get("method").and_then(|method| string_of(method)) else {
        return Err(invalid("method must be a string"));
    };

    let id = match (members.get("id"), id) {
        (None, _) => return Ok(Message::Notification),
        (Some(_), Some(id)) => id,
        (Some(_), None) => return Err(not_a_request("id must be a string or an integer")),
    };

    request(id, method, members.get("params").copied()).map(Message::Request)
}

fn request(id: Value, method: String, params: Option<&RawValue>) -> Result<Request, Box<Refused>> {
    let invalid = |message: &str| Refused::new(INVALID_PARAMS, id.clone(), message);
    let params: Option<Members> = params
        .map(|params| deep(params.get(), MOST_NESTING).map_err(|_| invalid("params must be an object")))
        .transpose()?;
    let meta = params.as_ref().and_then(|params| params.get("_meta"));
    let meta_version = meta
        .and_then(|meta| deep::<Members>(meta.get(), MOST_NESTING).ok())
        .and_then(|meta| {
            meta.get(VERSION_KEY)
                .map(|version| string_of(version).unwrap_or_default())
        });
    let (call, forwarded) = match (&params, method == TOOLS_CALL) {
        (Some(params), true) => {
            let call = tool_call(params).map_err(invalid)?;

            (Some(call), Some(forward_call(&id, params)))
        }
        (None, true) => return Err(invalid("name the tool to call")),
        _ => (None, None),
    };

    Ok(Request {
        id,
        method,
        forwarded,
        call,
        meta_version,
    })
}

fn tool_call(params: &Members) -> Result<ToolCall, &'static str> {
    let name = params
        .get("name")
        .and_then(|name| string_of(name))
        .ok_or("name the tool to call as a string")?;
    let arguments = match params.get("arguments") {
        None => BTreeMap::new(),
        Some(arguments) => deep(arguments.get(), MOST_NESTING).map_err(|_| "arguments must be an object")?,
    };

    Ok(ToolCall { name, arguments })
}

fn forward_call(id: &Value, params: &Members) -> String {
    let members: Vec<String> = params
        .iter()
        .filter(|(name, _)| name.as_str() != "arguments")
        .map(|(name, written)| format!("{}:{}", Value::from(name.as_str()), written.get()))
        .collect();

    format!(
        r#"{{"jsonrpc":"{JSONRPC_VERSION}","id":{id},"method":"{TOOLS_CALL}","params":{{{}}}}}"#,
        members.join(",")
    )
}

/// The id of a message where it is a string or an integer.
fn readable_id(members: &Members) -> Option<Value> {
    let written = members.get("id")?.get();

    if written.starts_with('"') {
        return serde_json::from_str(written).ok();
    }

    // Parsed as text: `-0` is an integer, which a JSON number type would call a float.
    written.parse::<i64>().ok().map(Value::from)
}

fn string_of(written: &RawValue) -> Option<String> {
    serde_json::from_str(written.get()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refusal_of(body: &str) -> (i64, Value) {
        match read(body.as_bytes()) {
            Err(refused) => (refused.code, refused.id),
            Ok(_) => panic!("{body} was read"),
        }
    }

    #[test]
    fn a_body_that_is_no_json_is_a_parse_error() {
        for body in [
            "",
            "{\"jsonrpc\":",
            r#"{"jsonrpc":"2.0","id":1,"method":"ping","params":{"x":"\ud800"}}"#,
        ] {
            assert_eq!(refusal_of(body), (PARSE_ERROR, Value::Null), "{body}");
        }
    }

    #[test]
    fn json_that_is_no_object_is_an_invalid_request_with_no_id() {
        for body in [
            "5",
            "\"ping\"",
            "null",
            "true",
            "[]",
            r#"[{"jsonrpc":"2.0","id":1,"method":"ping"}]"#,
        ] {
            assert_eq!(refusal_of(body), (INVALID_REQUEST, Value::Null), "{body}");
        }
    }

    #[test]
    fn an_id_is_echoed_only_where_it_is_a_string_or_an_integer() {
        assert_eq!(refusal_of(r#"{"id":1,"method":"ping"}"#), (INVALID_REQUEST, json!(1)));
        assert_eq!(
            refusal_of(r#"{"jsonrpc":"1.0","id":"one","method":"ping"}"#),
            (INVALID_REQUEST, json!("one"))
        );
        assert_eq!(
            refusal_of(r#"{"jsonrpc":"2.0","id":2,"method":5}"#),
            (INVALID_REQUEST, json!(2))
        );

        for id in ["{}", "true", "null", "1.5", "[1]"] {
            let body = format!(r#"{{"jsonrpc":"2.0","id":{id},"method":"ping"}}"#);

            assert_eq!(refusal_of(&body), (INVALID_REQUEST, Value::Null), "{body}");
        }
    }

    #[test]
    fn a_message_without_an_id_is_a_notification_whatever_its_method() {
        for method in ["notifications/initialized", "nothing/known", "tools/call"] {
            let body = format!(r#"{{"jsonrpc":"2.0","method":"{method}"}}"#);

            assert!(matches!(read(body.as_bytes()), Ok(Message::Notification)), "{body}");
        }
    }

    #[test]
    fn params_and_a_tool_call_are_checked() {
        let params = |params: &str| format!(r#"{{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{params}}}"#);

        for bad in [
            "[1]",
            "5",
            "{}",
            r#"{"name":5}"#,
            r#"{"name":"x","arguments":[1]}"#,
            r#"{"name":"x","arguments":null}"#,
        ] {
            assert_eq!(refusal_of(&params(bad)), (INVALID_PARAMS, json!(7)), "{bad}");
        }
    }

    #[test]
    fn the_arguments_of_a_tool_call_keep_the_text_they_were_sent_as() {
        let body = br#"{"jsonrpc":"2.0","id":"a","method":"tools/call","params":{"name":"get-entry","arguments":{"id":5.0,"type":"x"}}}"#;
        let Ok(Message::Request(request)) = read(body) else {
            panic!("a request");
        };
        let call = request.call.expect("a call");

        assert_eq!(call.name, "get-entry");
        assert_eq!(call.arguments["id"].get(), "5.0");
        assert_eq!(
            request.forwarded.as_deref(),
            Some(r#"{"jsonrpc":"2.0","id":"a","method":"tools/call","params":{"name":"get-entry"}}"#)
        );
        assert!(request.meta_version.is_none());
    }

    #[test]
    fn a_version_in_meta_is_noticed() {
        let body = br#"{"jsonrpc":"2.0","id":1,"method":"ping","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28"}}}"#;

        assert!(
            matches!(read(body), Ok(Message::Request(request)) if request.meta_version.as_deref() == Some("2026-07-28"))
        );
    }
}
