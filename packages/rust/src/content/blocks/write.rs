//! A content naming blocks as a write takes it, which is untrusted: its text is held to the closed
//! schema and kept as sent, and each block to its place and its declaration, its attributes read as
//! values are. It is parsed once, so a deep one costs no more than a flat one of its size.

use std::collections::HashSet;
use std::fmt;

use laravel::str::ulid;
use serde::de::{Deserialize, Deserializer, Error, MapAccess, Visitor};
use serde_json::value::RawValue;
use serde_json::{Map, Value, json};

use super::{BLOCK, Block, LONGEST_ID, named};
use crate::content::document;
use crate::content::field::Field;
use crate::content::unique_json;
use crate::content::value::{Rules, reread, stored_value_as, trimmed};

/// A node as sent, its members in their order.
struct Node<'a> {
    members: Vec<(String, Member<'a>)>,
}

/// `content` is read as nodes, so it is walked without being parsed again; any other member is left
/// as written.
enum Member<'a> {
    Nodes(Vec<Node<'a>>),
    Written(&'a RawValue),
}

/// What a place takes: blocks of these handles, and whether text among them.
#[derive(Clone, Copy)]
struct Place {
    blocks: &'static [&'static str],
    holds_text: bool,
}

struct Writer {
    rules: Rules,
    /// The ids of the blocks written so far.
    ids: HashSet<String>,
}

/// The content to store, or why it is not one the type takes. `blocks` are those the type names.
pub fn write(written: &str, blocks: &'static [&'static str], rules: Rules) -> Result<Value, String> {
    let root: Node = unique_json::deep(written, unique_json::DEEPEST_DOCUMENT)
        .map_err(|_| "the content names a member twice, nests too deep or is no tree of nodes".to_owned())?;
    if root.kind().as_deref() != Some("doc") {
        return Err("a content is a `doc` node".to_owned());
    }

    let mut writer = Writer {
        rules,
        ids: HashSet::new(),
    };
    let mut document = Map::new();
    let mut is_holding = false;

    for (name, member) in root.members {
        let value = match member {
            Member::Nodes(nodes) => {
                is_holding = !nodes.is_empty();
                // A content holds text at its top level whatever it names.
                let top = Place {
                    blocks,
                    holds_text: true,
                };

                writer.nodes(nodes, top)?
            }
            Member::Written(written) => bare_member(&name, written)?,
        };
        document.insert(name, value);
    }

    if !is_holding {
        return Err("a `doc` node holds something".to_owned());
    }

    let document = Value::Object(document);

    // A block is stored with every field, which can be deeper than it was sent.
    if unique_json::nests_deeper_than(&document.to_string(), unique_json::DEEPEST_DOCUMENT) {
        return Err("the content nests too deep".to_owned());
    }

    Ok(document)
}

/// The members a `doc` or a block has beside what it holds, and `type`, which is read already.
fn bare_member(name: &str, written: &RawValue) -> Result<Value, String> {
    let value = reread::<Value>(written)?;
    let is_taken = match name {
        "type" => true,
        "attrs" => value.as_object().is_some_and(Map::is_empty),
        "marks" => value.as_array().is_some_and(Vec::is_empty),
        _ => false,
    };

    if is_taken {
        Ok(value)
    } else {
        Err(format!("a node here does not take `{}`", name.escape_debug()))
    }
}

impl Writer {
    fn nodes(&mut self, nodes: Vec<Node>, place: Place) -> Result<Value, String> {
        nodes
            .into_iter()
            .map(|node| {
                if node.kind().as_deref() == Some(BLOCK) {
                    self.block(node, place)
                } else if place.holds_text {
                    let mut text = node.into_value()?;
                    document::check_block_node(&mut text)?;

                    Ok(text)
                } else {
                    Err("a node that is no block is not taken here".to_owned())
                }
            })
            .collect::<Result<Vec<_>, _>>()
            .map(Value::Array)
    }

    fn block(&mut self, node: Node, place: Place) -> Result<Value, String> {
        let mut attributes = None;
        let mut content = Vec::new();
        let mut has_marks = false;

        for (name, member) in node.members {
            match member {
                Member::Nodes(nodes) => content = nodes,
                Member::Written(written) if name == "attrs" => attributes = Some(written),
                Member::Written(written) => {
                    bare_member(&name, written)?;
                    has_marks |= name == "marks";
                }
            }
        }

        let attributes = attributes.ok_or_else(|| "a block has `attrs`".to_owned())?;
        let mut attributes =
            unique_json::members(attributes.get()).map_err(|_| "a block's `attrs` is an object".to_owned())?;
        let (id, handle, data) = (
            attributes.remove("id"),
            attributes.remove("type"),
            attributes.remove("data"),
        );

        if !attributes.is_empty() {
            return Err("a block's `attrs` holds `id`, `type` and `data` alone".to_owned());
        }

        let block = handle
            .and_then(|handle| reread::<String>(handle).ok())
            .and_then(|handle| place.blocks.iter().find(|taken| **taken == trimmed(&handle)))
            .and_then(|handle| named(handle))
            .ok_or_else(|| "a block here has one of the types its place names".to_owned())?;
        let id = self.id(id)?;
        let data = self.data(block, data)?;
        let mut written = json!({ "type": BLOCK, "attrs": { "id": id, "type": block.handle, "data": data } });

        // `[]`, the one value taken, is answered as PHP answers it.
        if has_marks {
            written["marks"] = json!([]);
        }

        if !content.is_empty() {
            let inside = Place {
                blocks: block.blocks,
                holds_text: block.holds_text,
            };
            written["content"] = self.nodes(content, inside)?;
        }

        Ok(written)
    }

    /// The id given, stripped, or a new one where it is left out or blank; no two blocks share one.
    fn id(&mut self, written: Option<&RawValue>) -> Result<String, String> {
        let given = match written.map(reread::<Value>).transpose()? {
            None | Some(Value::Null) => String::new(),
            Some(Value::String(id)) => trimmed(&id).to_owned(),
            Some(_) => return Err("a block's id is a string".to_owned()),
        };

        if given.chars().count() > LONGEST_ID {
            return Err(format!("a block's id is at most {LONGEST_ID} characters"));
        }

        let id = if given.is_empty() { ulid().to_string() } else { given };

        if !self.ids.insert(id.clone()) {
            return Err("two blocks of one content have one id".to_owned());
        }

        Ok(id)
    }

    /// Every field of the block, each written as an entry's is on a create.
    fn data(&self, block: &Block, written: Option<&RawValue>) -> Result<Map<String, Value>, String> {
        // PHP reads `null`, `[]` and a blank string as no data.
        let is_nothing = |written: &RawValue| match reread::<Value>(written) {
            Ok(Value::Null) => true,
            Ok(Value::Array(items)) => items.is_empty(),
            Ok(Value::String(text)) => trimmed(&text).is_empty(),
            _ => false,
        };
        let given = written
            .filter(|written| !is_nothing(written))
            .map(|written| unique_json::members(written.get()))
            .transpose()
            .map_err(|_| "a block's `data` is an object".to_owned())?
            .unwrap_or_default();
        let is_field = |key: &str| block.declared_fields.iter().any(|field| field.name == key);

        if let Some(key) = given.keys().find(|key| !is_field(key)) {
            return Err(format!(
                "block `{}` has no field `{}`",
                block.handle,
                key.escape_debug()
            ));
        }

        block
            .declared_fields
            .iter()
            .map(|field| {
                let value = self
                    .value(*field, given.get(field.name).copied())
                    .map_err(|problem| format!("{}.{}: {problem}", block.handle, field.name))?;

                Ok((field.name.to_owned(), value))
            })
            .collect()
    }

    fn value(&self, field: Field, sent: Option<&RawValue>) -> Result<Value, String> {
        let value = stored_value_as(self.rules.of(field), sent, self.rules)?;
        // Stored as it reads, so a draft that changes nothing compares equal.
        let is_empty_list = value.is_null() && field.kind.relation().is_some_and(|relation| relation.is_many);

        Ok(if is_empty_list { json!([]) } else { value })
    }
}

impl Node<'_> {
    fn member(&self, name: &str) -> Option<&RawValue> {
        self.members.iter().find_map(|(member, value)| match value {
            Member::Written(written) if member == name => Some(*written),
            _ => None,
        })
    }

    fn kind(&self) -> Option<String> {
        self.member("type").and_then(|written| reread(written).ok())
    }

    /// A node of text as the value a document's is checked as.
    fn into_value(self) -> Result<Value, String> {
        let mut object = Map::new();

        for (name, member) in self.members {
            let value = match member {
                Member::Nodes(nodes) => {
                    let values: Result<Vec<_>, _> = nodes.into_iter().map(Node::into_value).collect();

                    values?.into()
                }
                Member::Written(written) => document::parse(written.get())?,
            };
            object.insert(name, value);
        }

        Ok(object.into())
    }
}

impl<'de> Deserialize<'de> for Node<'de> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(NodeVisitor)
    }
}

struct NodeVisitor;

impl<'de> Visitor<'de> for NodeVisitor {
    type Value = Node<'de>;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("a node")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut members: A) -> Result<Self::Value, A::Error> {
        let mut node = Node { members: Vec::new() };
        let mut names = HashSet::new();

        while let Some(name) = members.next_key::<String>()? {
            if !names.insert(name.clone()) {
                return Err(A::Error::custom("a member is named twice"));
            }

            let member = if name == "content" {
                Member::Nodes(members.next_value()?)
            } else {
                Member::Written(members.next_value()?)
            };
            node.members.push((name, member));
        }

        Ok(node)
    }
}
