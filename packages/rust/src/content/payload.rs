use laravel::time::Timestamp;
use serde_json::{Map, Value, json};

use super::content_type::ContentType;
use super::readable::{Readable, studly_case};
use super::store::Entry;

/// The entry or global as the API serves it: every field is present, null where nothing is stored.
/// Only an entry has a `uri`.
pub fn entry_payload(entry: Entry, content_type: &ContentType, locale: &str) -> Value {
    let mut payload = Map::from_iter([
        ("id".to_owned(), json!(entry.id)),
        ("type".to_owned(), json!(content_type.handle)),
        ("locale".to_owned(), json!(locale)),
        ("createdAt".to_owned(), json!(moment(entry.created_at))),
        ("updatedAt".to_owned(), json!(moment(entry.updated_at))),
    ]);
    if !content_type.is_global() {
        payload.insert("uri".to_owned(), json!(entry.uri));
    }
    payload.extend(entry.fields);

    Value::Object(payload)
}

/// UTC to the second, the one spelling the contract allows.
pub fn moment(instant: Timestamp) -> String {
    instant.strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// The JSON Schema of the payload `entry_payload` and the embedding make for this reader: exactly its
/// keys, every one required, since a payload says nothing is there with null and never by leaving a
/// key out.
pub fn payload_schema(readable: Readable) -> Value {
    let content_type = readable.content_type;
    let moment = json!({ "type": "string", "format": "date-time" });
    let mut properties = Map::from_iter([
        ("id".to_owned(), json!({ "type": "integer" })),
        ("type".to_owned(), json!({ "const": content_type.handle })),
        ("locale".to_owned(), json!({ "type": "string" })),
        ("createdAt".to_owned(), moment.clone()),
        ("updatedAt".to_owned(), moment),
    ]);
    if !content_type.is_global() {
        properties.insert("uri".to_owned(), json!({ "type": ["string", "null"] }));
    }
    properties.extend(
        readable
            .fields()
            .map(|field| (field.name.to_owned(), field.payload_schema(readable.audience()))),
    );
    let required: Vec<&String> = properties.keys().collect();

    json!({
        "type": "object",
        "title": studly_case(content_type.handle),
        "properties": properties,
        "required": required,
        "additionalProperties": false,
    })
}
