//! The fourteen tools: what each takes, what it lists to a caller, and the route's operation it calls.
//! A tool is a route by another name, so each arm below calls what the REST handler calls.

use std::collections::BTreeMap;
use std::sync::Arc;

use laravel::axum::body::Body;
use laravel::axum::http::header::CONTENT_TYPE;
use laravel::axum::http::{HeaderMap, HeaderValue};
use rmcp::model::{JsonObject, Tool, ToolAnnotations};
use serde_json::value::RawValue;
use serde_json::{Value, json};

use super::outcome::Outcome;
use crate::access::caller::Caller;
use crate::content::value::{trimmed, whole_number};
use crate::operations::entries::{self, Listing, Reading};
use crate::operations::{drafts, entry_types, globals, paths};

/// The JSON type an argument is sent as.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Integer,
    String,
    Object,
    Array,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Integer => "integer",
            Self::String => "string",
            Self::Object => "object",
            Self::Array => "array",
        }
    }

    /// Whether a JSON text is of this type, going by how it begins.
    fn holds(self, written: &str) -> bool {
        match (self, written.as_bytes().first()) {
            (Self::String, Some(b'"')) | (Self::Object, Some(b'{')) | (Self::Array, Some(b'[')) => true,
            (Self::Integer, Some(b'-' | b'0'..=b'9')) => whole_number(written).is_some(),
            _ => false,
        }
    }
}

/// Which types a `type` argument names, and so which handles it lists to a caller.
#[derive(Clone, Copy)]
enum Handles {
    Entries,
    Globals,
    Any,
}

struct Argument {
    name: &'static str,
    kind: Kind,
    is_required: bool,
    /// For a `type` argument that lists the handles it takes.
    handles: Option<Handles>,
}

const fn argument(name: &'static str, kind: Kind) -> Argument {
    Argument {
        name,
        kind,
        is_required: false,
        handles: None,
    }
}

impl Argument {
    const fn required(mut self) -> Self {
        self.is_required = true;
        self
    }

    const fn of(mut self, handles: Handles) -> Self {
        self.handles = Some(handles);
        self
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Effect {
    Reads,
    Writes,
    Idempotent,
    Destroys,
}

struct Definition {
    name: &'static str,
    description: &'static str,
    effect: Effect,
    arguments: &'static [Argument],
}

static DEFINITIONS: [Definition; 14] = [
    Definition {
        name: "list-types",
        description: "List the types the caller may read, as GET /types.",
        effect: Effect::Reads,
        arguments: &[],
    },
    Definition {
        name: "describe-type",
        description: "Describe one type and its fields, as GET /types/{type}.",
        effect: Effect::Reads,
        arguments: &[argument("type", Kind::String).required().of(Handles::Any)],
    },
    Definition {
        name: "find-entries",
        description: "List the entries of a type, filtered, sorted and paged, as GET /entries/{type}.",
        effect: Effect::Reads,
        arguments: &[
            argument("type", Kind::String).required().of(Handles::Entries),
            argument("where", Kind::Object),
            argument("sort", Kind::Array),
            argument("page", Kind::Integer),
            argument("perPage", Kind::Integer),
            argument("locale", Kind::String),
            argument("depth", Kind::Integer),
        ],
    },
    Definition {
        name: "get-entry",
        description: "Read one entry by id, as GET /entries/{type}/{id}.",
        effect: Effect::Reads,
        arguments: &[
            argument("type", Kind::String).required().of(Handles::Entries),
            argument("id", Kind::Integer).required(),
            argument("locale", Kind::String),
            argument("depth", Kind::Integer),
        ],
    },
    Definition {
        name: "get-entry-by-path",
        description: "Read the entry at a path, as GET /path.",
        effect: Effect::Reads,
        arguments: &[
            argument("path", Kind::String).required(),
            argument("locale", Kind::String),
            argument("depth", Kind::Integer),
        ],
    },
    Definition {
        name: "get-global",
        description: "Read a global, as GET /globals/{type}.",
        effect: Effect::Reads,
        arguments: &[
            argument("type", Kind::String).required().of(Handles::Globals),
            argument("locale", Kind::String),
            argument("depth", Kind::Integer),
        ],
    },
    Definition {
        name: "get-draft",
        description: "Read a draft by its id, or the draft of an entry or global by type and entry, as GET /drafts.",
        effect: Effect::Reads,
        arguments: &[
            argument("id", Kind::Integer),
            argument("type", Kind::String),
            argument("entry", Kind::Integer),
            argument("locale", Kind::String),
        ],
    },
    Definition {
        name: "save-draft",
        description: "Save a draft of an entry, a new entry or a global, as POST /drafts. Needs the capability that route needs.",
        effect: Effect::Writes,
        arguments: &[
            argument("type", Kind::String).required().of(Handles::Any),
            argument("data", Kind::Object).required(),
            argument("entry", Kind::Integer),
            argument("draft", Kind::Integer),
            argument("locale", Kind::String),
        ],
    },
    Definition {
        name: "publish-draft",
        description: "Publish a draft, as POST /drafts/{id}/publish. Needs the capability that route needs.",
        effect: Effect::Writes,
        arguments: &[argument("id", Kind::Integer).required()],
    },
    Definition {
        name: "discard-draft",
        description: "Discard a draft, as DELETE /drafts/{id}. Needs the capability that route needs.",
        effect: Effect::Destroys,
        arguments: &[argument("id", Kind::Integer).required()],
    },
    Definition {
        name: "create-entry",
        description: "Create an entry, as POST /entries/{type}. Needs the capability that route needs.",
        effect: Effect::Writes,
        arguments: &[
            argument("type", Kind::String).required().of(Handles::Entries),
            argument("data", Kind::Object).required(),
            argument("locale", Kind::String),
        ],
    },
    Definition {
        name: "update-entry",
        description: "Update an entry, as PATCH /entries/{type}/{id}. Needs the capability that route needs.",
        effect: Effect::Idempotent,
        arguments: &[
            argument("type", Kind::String).required().of(Handles::Entries),
            argument("id", Kind::Integer).required(),
            argument("data", Kind::Object).required(),
            argument("locale", Kind::String),
        ],
    },
    Definition {
        name: "trash-entry",
        description: "Trash an entry, as DELETE /entries/{type}/{id}. Needs the capability that route needs.",
        effect: Effect::Destroys,
        arguments: &[
            argument("type", Kind::String).required().of(Handles::Entries),
            argument("id", Kind::Integer).required(),
        ],
    },
    Definition {
        name: "save-global",
        description: "Write a global, as PUT /globals/{type}. Needs the capability that route needs.",
        effect: Effect::Idempotent,
        arguments: &[
            argument("type", Kind::String).required().of(Handles::Globals),
            argument("data", Kind::Object).required(),
            argument("locale", Kind::String),
        ],
    },
];

pub fn is_tool(name: &str) -> bool {
    definition(name).is_some()
}

fn definition(name: &str) -> Option<&'static Definition> {
    DEFINITIONS.iter().find(|definition| definition.name == name)
}

/// Every tool to every caller, each `type` listing the handles that caller reads, as `/types` lists them.
pub fn listing(caller: &Caller) -> Vec<Tool> {
    DEFINITIONS.iter().map(|definition| tool(definition, caller)).collect()
}

fn tool(definition: &Definition, caller: &Caller) -> Tool {
    let properties: JsonObject = definition
        .arguments
        .iter()
        .map(|argument| (argument.name.to_owned(), property(argument, caller)))
        .collect();
    let required: Vec<&str> = definition
        .arguments
        .iter()
        .filter(|argument| argument.is_required)
        .map(|argument| argument.name)
        .collect();
    let mut schema = JsonObject::new();
    schema.insert("type".to_owned(), json!("object"));
    schema.insert("properties".to_owned(), Value::Object(properties));
    if !required.is_empty() {
        schema.insert("required".to_owned(), json!(required));
    }

    let annotations = match definition.effect {
        Effect::Reads => ToolAnnotations::new().read_only(true),
        Effect::Writes => ToolAnnotations::new().read_only(false).destructive(false),
        Effect::Idempotent => ToolAnnotations::new()
            .read_only(false)
            .destructive(false)
            .idempotent(true),
        Effect::Destroys => ToolAnnotations::new().read_only(false).destructive(true),
    };

    Tool::new(definition.name, definition.description, Arc::new(schema)).annotate(annotations)
}

fn property(argument: &Argument, caller: &Caller) -> Value {
    let mut property = json!({ "type": argument.kind.name() });

    if argument.kind == Kind::Array {
        property["items"] = json!({ "type": "string" });
    }

    let handles = argument.handles.map(|handles| handles_of(handles, caller));

    if let Some(handles) = handles.filter(|handles| !handles.is_empty()) {
        property["enum"] = json!(handles);
    }

    property
}

fn handles_of(handles: Handles, caller: &Caller) -> Vec<&'static str> {
    caller
        .readables()
        .map(|readable| readable.content_type)
        .filter(|content_type| match handles {
            Handles::Entries => !content_type.is_global(),
            Handles::Globals => content_type.is_global(),
            Handles::Any => true,
        })
        .map(|content_type| content_type.handle)
        .collect()
}

/// What a call was sent: the arguments as the JSON text each was sent as.
pub struct Arguments(pub BTreeMap<String, Box<RawValue>>);

impl Arguments {
    /// An argument that is absent or null is not given.
    fn given(&self, name: &str) -> Option<&RawValue> {
        self.0
            .get(name)
            .map(|written| &**written)
            .filter(|written| written.get() != "null")
    }

    fn text(&self, name: &str) -> Option<String> {
        self.given(name)
            .and_then(|written| serde_json::from_str(written.get()).ok())
    }

    fn integer(&self, name: &str) -> Option<i64> {
        self.given(name).and_then(|written| whole_number(written.get()))
    }

    /// An integer as a query string spells it.
    fn integer_text(&self, name: &str) -> Option<String> {
        self.integer(name).map(|number| number.to_string())
    }

    /// An id as a route takes it: one nothing has is none.
    fn id(&self, name: &str) -> Option<i64> {
        self.integer(name).filter(|id| *id >= 0)
    }

    fn texts(&self, name: &str) -> Option<Vec<String>> {
        self.given(name)
            .and_then(|written| serde_json::from_str(written.get()).ok())
    }

    /// A line `<argument>: <message>` for each argument of another type than its schema says, or missing.
    fn faults(&self, definition: &Definition) -> Vec<String> {
        definition
            .arguments
            .iter()
            .filter_map(|argument| match self.given(argument.name) {
                None if argument.is_required => Some(format!("{}: is required.", argument.name)),
                None => None,
                Some(written) => (!argument.kind.holds(written.get()) || !self.has_texts(argument)).then(|| {
                    format!(
                        "{}: must be {} {}.",
                        argument.name,
                        article(argument.kind),
                        argument.kind.name()
                    )
                }),
            })
            .collect()
    }

    fn has_texts(&self, argument: &Argument) -> bool {
        argument.kind != Kind::Array || self.texts(argument.name).is_some()
    }

    /// The members of a body, each as sent, for the arguments named.
    fn body(&self, names: &[&str]) -> Body {
        let members: Vec<String> = names
            .iter()
            .filter_map(|name| self.given(name).map(|written| format!("\"{name}\":{}", written.get())))
            .collect();

        Body::from(format!("{{{}}}", members.join(",")))
    }
}

fn article(kind: Kind) -> &'static str {
    match kind {
        Kind::Integer | Kind::Array => "an",
        Kind::String | Kind::Object => "a",
    }
}

fn json_headers() -> HeaderMap {
    HeaderMap::from_iter([(CONTENT_TYPE, HeaderValue::from_static("application/json"))])
}

/// Runs the tool the way its route runs: the same operation, for the same caller. The name is one `is_tool` knows.
pub async fn call(caller: &Caller, name: &str, arguments: &Arguments, locales: &[String]) -> Outcome {
    let definition = definition(name).expect("a tool that exists");
    let faults = arguments.faults(definition);

    if !faults.is_empty() {
        return Outcome::Refused(faults.join("\n"));
    }

    run(caller, name, arguments, locales).await
}

async fn run(caller: &Caller, name: &str, arguments: &Arguments, locales: &[String]) -> Outcome {
    let text = |name| arguments.text(name);
    // A query string's values are stripped, and a blank one is not given, before a route reads them.
    let stripped = |name| {
        text(name)
            .map(|sent| trimmed(&sent).to_owned())
            .filter(|sent| !sent.is_empty())
    };
    let handle = text("type").unwrap_or_default();
    let locale = stripped("locale");
    let depth = arguments.integer_text("depth");
    let read = || Reading {
        locale: locale.as_deref(),
        depth: depth.as_deref(),
    };

    match name {
        "list-types" => Outcome::payload(Ok(json!({ "types": entry_types::index(caller)["data"] }))),
        "describe-type" => Outcome::payload(entry_types::show(caller, &handle)),
        "find-entries" => {
            let sort = arguments.texts("sort").map(|keys| keys.join(","));
            let page = arguments.integer_text("page");
            let per_page = arguments.integer_text("perPage");
            let listing = Listing {
                sort: sort.as_deref(),
                page: page.as_deref(),
                per_page: per_page.as_deref(),
                locale: locale.as_deref(),
                depth: depth.as_deref(),
                filter: Ok(arguments.given("where").map(|written| written.get().to_owned())),
            };

            Outcome::payload(entries::index(caller, &handle, locales, listing).await)
        }
        "get-entry" => Outcome::payload(entries::show(caller, &handle, arguments.id("id"), locales, read()).await),
        "get-entry-by-path" => Outcome::payload(paths::show(caller, text("path"), locales, read()).await),
        "get-global" => Outcome::payload(globals::show(caller, &handle, locales, read()).await),
        "get-draft" => {
            let draft = match arguments.given("id") {
                Some(_) => drafts::show(caller, arguments.id("id"), locale.as_deref(), locales).await,
                None => {
                    let entry = arguments.integer_text("entry");
                    let handle = stripped("type");

                    drafts::index(caller, handle.as_deref(), entry.as_deref(), locale.as_deref(), locales).await
                }
            };

            Outcome::payload(draft)
        }
        "save-draft" => {
            let body = arguments.body(&["type", "data", "entry", "draft", "locale"]);

            Outcome::saved(drafts::store(caller, locales, &json_headers(), body).await)
        }
        "publish-draft" => Outcome::payload(drafts::publish(caller, arguments.id("id"), locales).await),
        "discard-draft" => Outcome::done(drafts::destroy(caller, arguments.id("id")).await),
        "create-entry" => {
            let body = arguments.body(&["data", "locale"]);

            Outcome::payload(entries::store(caller, &handle, locales, &json_headers(), body).await)
        }
        "update-entry" => {
            let body = arguments.body(&["data", "locale"]);
            let updated = entries::update(caller, &handle, arguments.id("id"), locales, &json_headers(), body).await;

            Outcome::payload(updated)
        }
        "trash-entry" => Outcome::done(entries::destroy(caller, &handle, arguments.id("id")).await),
        "save-global" => {
            let body = arguments.body(&["data", "locale"]);

            Outcome::payload(globals::update(caller, &handle, locales, &json_headers(), body).await)
        }
        other => unreachable!("`{other}` is no tool"),
    }
}
