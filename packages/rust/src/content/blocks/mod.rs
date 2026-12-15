//! Site blocks: what a site declares of each, and where the blocks and their fields are in the
//! content of a type that names them. `write.rs` takes such a content, `read.rs` answers a stored one.

mod read;
mod write;

use std::collections::HashSet;

use serde_json::{Value, json};

pub use read::read;
pub use write::write;

use super::content_type::{ContentType, is_snake_case, validate_field, validate_targets};
use super::field::{Field, FieldKind};
use super::value::trimmed;

/// The node type a block is in a document.
const BLOCK: &str = "block";
const LONGEST_ID: usize = 255;

/// A part of a page, with fields of its own. It holds nothing inside it until it says
/// [`Block::blocks`] or [`Block::text`].
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub handle: &'static str,
    pub declared_fields: Vec<Field>,
    /// The blocks it holds inside it, by handle.
    pub blocks: &'static [&'static str],
    /// Whether it also holds text among them.
    pub holds_text: bool,
}

impl Block {
    pub fn new(handle: &'static str) -> Self {
        Self {
            handle,
            declared_fields: Vec::new(),
            blocks: &[],
            holds_text: false,
        }
    }

    pub fn fields(mut self, fields: impl IntoIterator<Item = Field>) -> Self {
        self.declared_fields.extend(fields);
        self
    }

    pub fn blocks(mut self, handles: &'static [&'static str]) -> Self {
        self.blocks = handles;
        self
    }

    pub fn text(mut self) -> Self {
        self.holds_text = true;
        self
    }

    /// The block as the contract's seed writes it.
    pub fn contract_form(&self) -> Value {
        let fields: Vec<Value> = self.declared_fields.iter().map(Field::contract_form).collect();
        let mut form = json!({ "handle": self.handle, "fields": fields });

        if !self.blocks.is_empty() {
            form["blocks"] = json!(self.blocks);
        }

        if self.holds_text {
            form["text"] = json!(true);
        }

        form
    }

    fn validate(&self, types: &[ContentType]) -> Result<(), String> {
        let handle = self.handle;

        if !is_snake_case(handle) {
            return Err(format!("block handle `{handle}` is not lower snake_case"));
        }

        for (position, field) in self.declared_fields.iter().enumerate() {
            validate_field(field)?;

            let is_refused = field.name == "id"
                || field.is_localized
                || field.is_internal
                || matches!(field.kind, FieldKind::Terms(_))
                || self.declared_fields[..position]
                    .iter()
                    .any(|earlier| earlier.name == field.name);

            if is_refused {
                return Err(format!(
                    "block `{handle}` can't have the field `{}`: it is named `id` or twice, localized, internal or terms",
                    field.name
                ));
            }
        }

        validate_targets(handle, &self.declared_fields, types)
    }
}

/// Every block is declared once and well, and whatever names blocks names declared ones, each once.
/// A global and a taxonomy name none.
pub fn validate_all(blocks: &[Block], types: &[ContentType]) -> Result<(), String> {
    let are_named_once = |names: &[&str]| {
        names.iter().enumerate().all(|(position, name)| {
            blocks.iter().any(|block| block.handle == *name) && !names[..position].contains(name)
        })
    };

    for (position, block) in blocks.iter().enumerate() {
        block.validate(types)?;

        if blocks[..position].iter().any(|earlier| earlier.handle == block.handle) {
            return Err(format!("block `{}` is declared twice", block.handle));
        }

        if !are_named_once(block.blocks) {
            return Err(format!("block `{}` must name declared blocks, each once", block.handle));
        }
    }

    for content_type in types {
        let is_entry_type = !content_type.is_global() && !content_type.is_taxonomy();

        if !are_named_once(content_type.blocks) || (!is_entry_type && !content_type.blocks.is_empty()) {
            return Err(format!(
                "`{}` can't name these blocks: an entry type names declared blocks, each once",
                content_type.handle
            ));
        }
    }

    Ok(())
}

/// Whether the field is a content naming blocks.
pub fn holds_blocks(field: Field) -> bool {
    matches!(field.kind, FieldKind::RichText(blocks) if !blocks.is_empty())
}

fn named(handle: &str) -> Option<&'static Block> {
    super::blocks().iter().find(|block| block.handle == handle)
}

fn is_block(node: &Value) -> bool {
    node.get("type").and_then(Value::as_str) == Some(BLOCK)
}

/// The values a field's value consists of, each with its field: of a content naming blocks, every
/// field of every block in it; of any other, the value itself.
pub fn held(field: Field, value: &Value) -> Vec<(Field, &Value)> {
    if !holds_blocks(field) {
        return vec![(field, value)];
    }

    let mut found = Vec::new();
    collect(value, &mut found);

    found
}

fn collect<'a>(node: &'a Value, found: &mut Vec<(Field, &'a Value)>) {
    for child in node.get("content").and_then(Value::as_array).into_iter().flatten() {
        if !is_block(child) {
            continue;
        }

        let attributes = &child["attrs"];

        if let Some(block) = attributes["type"].as_str().and_then(named) {
            found.extend(
                block
                    .declared_fields
                    .iter()
                    .filter_map(|field| Some((*field, attributes["data"].get(field.name)?))),
            );
            collect(child, found);
        }
    }
}

/// [`held`], to be changed in place.
pub fn held_mut(field: Field, value: &mut Value) -> Vec<(Field, &mut Value)> {
    if !holds_blocks(field) {
        return vec![(field, value)];
    }

    let mut found = Vec::new();
    collect_mut(value, &mut found);

    found
}

fn collect_mut<'a>(node: &'a mut Value, found: &mut Vec<(Field, &'a mut Value)>) {
    if let Some(content) = node.get_mut("content") {
        collect_children_mut(content, found);
    }
}

fn collect_children_mut<'a>(content: &'a mut Value, found: &mut Vec<(Field, &'a mut Value)>) {
    for child in content.as_array_mut().into_iter().flatten() {
        if !is_block(child) {
            continue;
        }

        let Some(block) = child["attrs"]["type"].as_str().and_then(named) else {
            continue;
        };
        let Value::Object(members) = child else { continue };

        // The data and what the block holds inside it are apart, so both can be borrowed at once.
        for (name, member) in members.iter_mut() {
            match name.as_str() {
                "attrs" => {
                    let data = member.get_mut("data").and_then(Value::as_object_mut);

                    for (name, value) in data.into_iter().flatten() {
                        if let Some(field) = block.declared_fields.iter().find(|field| field.name == name) {
                            found.push((*field, value));
                        }
                    }
                }
                "content" => collect_children_mut(member, found),
                _ => {}
            }
        }
    }
}

/// Whether two blocks of a stored content, at any depth, hold one id, which no write stores now.
pub fn repeats_an_id(document: &Value) -> bool {
    fn repeats<'a>(node: &'a Value, seen: &mut HashSet<&'a str>) -> bool {
        node.get("content")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|child| is_block(child))
            .any(|block| {
                let id = block["attrs"]["id"].as_str().map(trimmed).filter(|id| !id.is_empty());

                id.is_some_and(|id| !seen.insert(id)) || repeats(block, seen)
            })
    }

    repeats(document, &mut HashSet::new())
}

#[cfg(test)]
mod tests {
    use super::super::value::Rules;
    use super::*;

    const LISTED: &[&str] = &["hero", "grid", "column", "callout"];

    fn written(content: &str) -> Result<Value, String> {
        write(content, LISTED, Rules::Live)
    }

    #[test]
    fn text_keeps_its_members_in_their_order_and_a_block_is_built_from_what_it_is() {
        let sent = r#"{"content":[{"content":[{"text":" a ","type":"text"}],"type":"paragraph"},{"marks":[],"attrs":{"data":{},"type":" grid ","id":" g "},"type":"block","content":[]}],"type":"doc"}"#;

        assert_eq!(
            written(sent).expect("a content").to_string(),
            r#"{"content":[{"content":[{"text":" a ","type":"text"}],"type":"paragraph"},{"type":"block","attrs":{"id":"g","type":"grid","data":{"columns":3}},"marks":[]}],"type":"doc"}"#
        );
    }

    #[test]
    fn a_member_named_twice_is_refused_wherever_it_is() {
        for content in [
            r#"{"type":"doc","type":"doc","content":[{"type":"paragraph"}]}"#,
            r#"{"type":"doc","content":[{"type":"paragraph"}],"content":[{"type":"paragraph"}]}"#,
            r#"{"type":"doc","content":[{"type":"block","attrs":{"type":"grid","type":"grid"}}]}"#,
            r#"{"type":"doc","content":[{"type":"block","attrs":{"type":"grid","data":{"columns":1,"columns":2}}}]}"#,
            r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"a","text":"b"}]}]}"#,
        ] {
            assert!(written(content).is_err(), "{content}");
        }
    }

    #[test]
    fn a_read_is_what_the_write_stored() {
        let stored = written(
            r#"{"type":"doc","content":[{"type":"block","attrs":{"type":"column"},"content":[{"type":"horizontal_rule"},{"type":"block","attrs":{"type":"callout","data":{"body":null}}}]},{"type":"block","attrs":{"type":"hero","data":{"headline":"h"}}}]}"#,
        )
        .expect("a content");

        assert_eq!(read(stored.clone(), LISTED), stored);
    }
}
