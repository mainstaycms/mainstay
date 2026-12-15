//! `GET /schema`: the JSON Schema of every payload a caller may be handed. Each type's definition
//! comes from the fields it declares (`payload::payload_schema`), the same declarations
//! `/types` describes, so the two cannot drift; what no type owns (a document, an image, a file) is
//! defined here.
//!
//! What a document says depends only on which types the caller may read and which of them it sees
//! the internal fields of, so it is built once for each such class of caller and kept.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use serde_json::{Map, Value, json};

use super::field::document_schema;
use super::media::{PUBLIC, RESTRICTED};
use super::payload::payload_schema;
use super::readable::{Audience, Readable};

const DIALECT: &str = "https://json-schema.org/draft/2020-12/schema";

// Capitalised, which no type's handle is, so a definition never takes a type's name.
pub const DOCUMENT: &str = "Document";
pub const IMAGE: &str = "Image";
pub const FILE: &str = "File";
const NODE: &str = "Node";
const IMAGE_COPY: &str = "ImageCopy";

/// Who is told the same: whom they may read, and of which type they see the internal fields.
type Class = (Audience, Vec<(&'static str, bool)>);

/// Classes kept at most. The count a site can reach is bounded by its declared types, not by its tokens, but
/// that is two to the power of them, so past this a document is built for the request and not kept.
const MOST_CLASSES_KEPT: usize = 64;

static DOCUMENTS: LazyLock<Mutex<HashMap<Class, Arc<Value>>>> = LazyLock::new(Mutex::default);

/// A reference to a definition of the document.
pub fn reference_to(name: &str) -> Value {
    json!({ "$ref": format!("#/$defs/{name}") })
}

/// The document for a caller of this audience who reads these types, in declaration order.
pub fn document(audience: Audience, readables: &[Readable]) -> Arc<Value> {
    let class = (
        audience,
        readables
            .iter()
            .map(|readable| (readable.content_type.handle, readable.shows_internal()))
            .collect(),
    );
    let mut documents = DOCUMENTS.lock().unwrap_or_else(PoisonError::into_inner);

    if let Some(kept) = documents.get(&class) {
        return Arc::clone(kept);
    }

    let built = Arc::new(build(readables));
    if documents.len() < MOST_CLASSES_KEPT {
        documents.insert(class, Arc::clone(&built));
    }

    built
}

/// How many classes are kept.
pub fn classes_kept() -> usize {
    DOCUMENTS.lock().unwrap_or_else(PoisonError::into_inner).len()
}

fn build(readables: &[Readable]) -> Value {
    let mut definitions: Map<String, Value> = readables
        .iter()
        .map(|readable| (readable.content_type.handle.to_owned(), payload_schema(*readable)))
        .collect();
    definitions.extend(shared_definitions());

    json!({ "$schema": DIALECT, "$defs": definitions })
}

/// What every document holds, whatever the caller reads.
fn shared_definitions() -> [(String, Value); 5] {
    let nullable_text = json!({ "type": ["string", "null"] });
    let text = json!({ "type": "string" });
    let whole = json!({ "type": "integer" });

    [
        (
            DOCUMENT.to_owned(),
            document_schema(json!({ "type": "array", "items": reference_to(NODE) })),
        ),
        (
            NODE.to_owned(),
            json!({ "type": "object", "properties": { "type": text }, "required": ["type"] }),
        ),
        (
            IMAGE.to_owned(),
            json!({
                "type": "object",
                "properties": {
                    "id": whole,
                    "alt": nullable_text,
                    "focal": { "type": "array", "items": whole },
                    "sizes": { "type": "object", "additionalProperties": reference_to(IMAGE_COPY) },
                },
                "required": ["id", "alt", "focal", "sizes"],
                "additionalProperties": false,
            }),
        ),
        (
            IMAGE_COPY.to_owned(),
            json!({
                "type": "object",
                "properties": { "src": text, "avif": text, "webp": text, "width": whole, "height": whole },
                "required": ["src", "avif", "webp", "width", "height"],
                "additionalProperties": false,
            }),
        ),
        (
            FILE.to_owned(),
            json!({
                "type": "object",
                "properties": {
                    "id": whole,
                    "name": text,
                    "type": text,
                    "bytes": whole,
                    "title": nullable_text,
                    "description": nullable_text,
                    "visibility": { "enum": [PUBLIC, RESTRICTED] },
                    "url": text,
                },
                "required": ["id", "name", "type", "bytes", "title", "description", "visibility", "url"],
                "additionalProperties": false,
            }),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::types;

    #[test]
    fn however_many_classes_are_asked_for_only_a_few_are_kept_and_each_caller_is_told_its_own() {
        let declared = types();
        let some = &declared[..declared.len().min(8)];

        for mask in 0..(1_usize << some.len()) {
            let readables: Vec<Readable> = some
                .iter()
                .enumerate()
                .map(|(index, content_type)| Readable::new(content_type, mask & (1 << index) != 0))
                .collect();

            assert_eq!(*document(Audience::Token, &readables), build(&readables), "mask {mask}");
        }

        assert!(classes_kept() <= MOST_CLASSES_KEPT);
    }
}
