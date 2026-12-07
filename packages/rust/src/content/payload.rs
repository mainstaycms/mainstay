use laravel::time::Timestamp;
use serde_json::{Map, Value, json};

use super::LOCALE;
use super::content_type::ContentType;
use super::store::Entry;

/// The entry as the API serves it: every declared field is present, null where nothing is stored.
pub fn entry_payload(entry: Entry, content_type: &ContentType) -> Value {
    let mut payload = Map::from_iter([
        ("id".to_owned(), json!(entry.id)),
        ("type".to_owned(), json!(content_type.handle)),
        ("locale".to_owned(), json!(LOCALE)),
        ("uri".to_owned(), Value::Null),
        ("createdAt".to_owned(), json!(moment(entry.created_at))),
        ("updatedAt".to_owned(), json!(moment(entry.updated_at))),
    ]);
    payload.extend(entry.fields);

    Value::Object(payload)
}

/// UTC to the second, the one spelling the contract allows.
pub fn moment(instant: Timestamp) -> String {
    instant.strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}
