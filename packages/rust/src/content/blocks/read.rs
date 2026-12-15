//! A stored content naming blocks as a read answers it: each block's data as its declaration has it
//! now, and what no write would store left out. It takes whatever is stored and never fails.

use std::collections::HashSet;

use laravel::str::ulid;
use serde_json::{Map, Value, json};

use super::{BLOCK, LONGEST_ID, is_block, named};
use crate::content::document;
use crate::content::field::{Field, FieldKind};
use crate::content::value::trimmed;

/// `blocks` are those the type names. Null where the stored value is no document.
pub fn read(stored: Value, blocks: &[&str]) -> Value {
    if !document::is_stored(&stored) {
        return Value::Null;
    }
    let Value::Object(mut document) = stored else {
        return Value::Null;
    };
    let Some(Value::Array(nodes)) = document.get_mut("content") else {
        return Value::Null;
    };

    *nodes = read_nodes(std::mem::take(nodes), blocks, true, &mut HashSet::new());

    Value::Object(document)
}

fn read_nodes(nodes: Vec<Value>, blocks: &[&str], holds_text: bool, ids: &mut HashSet<String>) -> Vec<Value> {
    nodes
        .into_iter()
        .filter_map(|node| {
            if is_block(&node) {
                read_block(node, blocks, ids)
            } else {
                holds_text.then_some(node)
            }
        })
        .collect()
}

fn read_block(mut node: Value, blocks: &[&str], ids: &mut HashSet<String>) -> Option<Value> {
    let attributes = &node["attrs"];
    let handle = attributes["type"].as_str()?;
    let block = blocks.contains(&handle).then(|| named(handle)).flatten()?;
    // One no write stores, or stored twice, gets a new one.
    let stored = attributes["id"]
        .as_str()
        .map(trimmed)
        .filter(|id| !id.is_empty() && id.chars().count() <= LONGEST_ID);
    let id = match stored {
        Some(id) if ids.insert(id.to_owned()) => id.to_owned(),
        _ => ulid().to_string(),
    };
    let data: Map<String, Value> = block
        .declared_fields
        .iter()
        .map(|field| {
            let stored = attributes["data"].get(field.name);

            (field.name.to_owned(), field_value(*field, stored))
        })
        .collect();
    let mut read = json!({ "type": BLOCK, "attrs": { "id": id, "type": block.handle, "data": data } });

    if node["marks"].as_array().is_some_and(Vec::is_empty) {
        read["marks"] = json!([]);
    }

    if let Some(Value::Array(content)) = node.get_mut("content").map(Value::take) {
        let inside = read_nodes(content, block.blocks, block.holds_text, ids);

        if !inside.is_empty() {
            read["content"] = inside.into();
        }
    }

    Some(read)
}

/// What is stored where it is of the field's type; the field's default, else nothing, where the block
/// was stored without it. A stored value is held to no constraint a declaration may since have gained.
fn field_value(field: Field, stored: Option<&Value>) -> Value {
    let is_list = field.kind.relation().is_some_and(|relation| relation.is_many);
    let is_checkbox = field.kind == FieldKind::Boolean && field.is_required;
    let nothing = || match () {
        () if is_list => json!([]),
        () if is_checkbox => false.into(),
        () => Value::Null,
    };

    match stored {
        Some(Value::Null) => nothing(),
        Some(value) if is_of_kind(field.kind, value) => match (field.kind, value.as_f64()) {
            // Written as a double, so read as one.
            (FieldKind::Number, Some(number)) => json!(number),
            _ => value.clone(),
        },
        _ => field
            .default
            .map_or_else(nothing, |default| field_value(field, Some(&default.to_json()))),
    }
}

fn is_of_kind(kind: FieldKind, value: &Value) -> bool {
    match kind {
        FieldKind::Text | FieldKind::Textarea | FieldKind::Select(_) | FieldKind::Date | FieldKind::Moment => {
            value.is_string()
        }
        FieldKind::Integer | FieldKind::Image(_) | FieldKind::File(_) => value.is_i64(),
        FieldKind::Number => value.is_number(),
        FieldKind::Boolean => value.is_boolean(),
        FieldKind::RichText(_) => document::is_stored(value),
        FieldKind::Relation(relation) | FieldKind::Terms(relation) => match () {
            () if relation.is_many => value.is_array(),
            () if relation.is_single_id() => value.is_i64(),
            () => value.is_object(),
        },
    }
}
