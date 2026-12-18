//! What a tool hands back: the route's body, nothing where the route answers 204, or why it refused. A
//! refusal is a result the model reads, never a status.

use laravel::validation::InvalidInput;

use crate::content::refusal::Refusal;
use rmcp::model::{CallToolResult, ContentBlock};
use serde_json::Value;

const DONE: &str = "Done.";
const NOT_DONE: &str = "The server could not do that.";
/// The statuses a route refuses with, which a tool tells its caller as REST does.
const REFUSALS: [u16; 5] = [401, 403, 404, 413, 422];

pub enum Outcome {
    Payload(Value),
    Done,
    Refused(String),
    /// A handle nobody is listed, refused as every such handle is.
    Unlisted(String),
}

impl Outcome {
    pub fn payload(result: laravel::Result<Value>) -> Self {
        result.map_or_else(Self::from_error, Self::Payload)
    }

    pub fn done(result: laravel::Result<()>) -> Self {
        result.map_or_else(Self::from_error, |()| Self::Done)
    }

    /// A save, which is `None` where the route answers 204.
    pub fn saved(result: laravel::Result<Option<Value>>) -> Self {
        result.map_or_else(Self::from_error, |saved| saved.map_or(Self::Done, Self::Payload))
    }

    /// What went wrong that no route would refuse with is reported, and told to the caller as no more than that.
    pub fn from_error(error: laravel::Error) -> Self {
        if let Some(invalid) = error.downcast_ref::<InvalidInput>() {
            return Self::Refused(field_lines(invalid));
        }

        if let Some(unlisted @ Refusal::Unlisted) = error.downcast_ref::<Refusal>() {
            return Self::Unlisted(unlisted.to_string());
        }

        if REFUSALS.contains(&error.status().as_u16()) {
            let message = error.chain().last().map(ToString::to_string).unwrap_or_default();

            return Self::Refused(message).or_blank();
        }

        laravel::report(error);

        Self::Refused(NOT_DONE.to_owned())
    }

    pub fn failed() -> Self {
        Self::Refused(NOT_DONE.to_owned())
    }

    fn or_blank(self) -> Self {
        match self {
            Self::Refused(message) if message.trim().is_empty() => Self::Refused("This was refused.".to_owned()),
            other => other,
        }
    }

    pub fn into_result(self) -> CallToolResult {
        match self {
            Self::Payload(payload) => CallToolResult::structured(payload),
            Self::Done => CallToolResult::success(vec![ContentBlock::text(DONE)]),
            Self::Refused(message) | Self::Unlisted(message) => {
                CallToolResult::error(vec![ContentBlock::text(message)])
            }
        }
    }
}

/// A line `<key>: <message>` for each key the route's 422 names in `errors`.
fn field_lines(invalid: &InvalidInput) -> String {
    invalid
        .errors()
        .iter()
        .map(|(key, messages)| format!("{key}: {}", messages.first().map_or("is invalid.", String::as_str)))
        .collect::<Vec<_>>()
        .join("\n")
}
