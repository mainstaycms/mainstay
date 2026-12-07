use serde_json::{Map, Value, json};

use super::type_declaration::TypeDeclaration;
use crate::models::Entry;

pub const LOCALE: &str = "en";

/// The entry as the API serves it: every declared field is present, null where nothing is stored.
pub fn entry_payload(entry: &Entry, declaration: &TypeDeclaration) -> Value {
    let mut payload = Map::from_iter([
        ("id".to_owned(), json!(entry.entry_id)),
        ("type".to_owned(), json!(entry.entry_type)),
        ("locale".to_owned(), json!(LOCALE)),
        ("uri".to_owned(), Value::Null),
        ("createdAt".to_owned(), json!(entry.created_at.to_string())),
        ("updatedAt".to_owned(), json!(entry.updated_at.to_string())),
    ]);

    for field in declaration.fields_with_title() {
        let stored = entry.fields.get(&field.name).cloned().unwrap_or(Value::Null);
        payload.insert(field.name, stored);
    }

    Value::Object(payload)
}
