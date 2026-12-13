use laravel::time::Timestamp;
use serde_json::{Map, Value, json};

use super::content_type::ContentType;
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
