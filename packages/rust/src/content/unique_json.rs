//! JSON that refuses a member named twice, where `serde_json` would keep the last and drop the rest.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use serde::de::{Deserialize, Deserializer, Error, MapAccess, SeqAccess, Visitor};
use serde_json::value::RawValue;
use serde_json::{Map, Value};

/// The most arrays and objects, one inside another, that a rich text document holds: far past the
/// 512 PHP reads, which is 252 quotes. Every walk of a [`Value`] recurses, so a thread needs the
/// stack for this many, `app::THREAD_STACK_BYTES`.
pub const DEEPEST_DOCUMENT: usize = 2048;

/// The most a stored document is read to, past [`DEEPEST_DOCUMENT`]: a database edited by hand may
/// hold what no write stores, and a read answers it; deeper reads as null. Parsing one takes most of
/// the stack, so `app::THREAD_STACK_BYTES` is sized for this.
pub const DEEPEST_STORED: usize = 10_000;

/// Nesting is bounded by `serde_json`'s own recursion limit.
pub fn parse(text: &str) -> serde_json::Result<Value> {
    serde_json::from_str::<Unique>(text).map(|unique| unique.0)
}

/// The arrays and objects a draft wraps a document in: its own, `locales` and one locale's.
const DRAFT_WRAPPERS: usize = 3;

/// A draft as stored, which holds documents of the depth taken.
pub fn stored_draft<'a, T: Deserialize<'a>>(text: &'a str) -> serde_json::Result<T> {
    deep(text, DEEPEST_DOCUMENT + DRAFT_WRAPPERS)
}

/// As [`parse`], for a document, which may nest [`DEEPEST_DOCUMENT`] deep.
pub fn parse_document(text: &str) -> serde_json::Result<Value> {
    deep::<Unique>(text, DEEPEST_DOCUMENT).map(|unique| unique.0)
}

/// A document as stored: held to [`DEEPEST_STORED`], and nothing else asked of it.
pub fn stored_document(text: &str) -> serde_json::Result<Value> {
    deep(text, DEEPEST_STORED)
}

pub(super) fn deep<'a, T: Deserialize<'a>>(text: &'a str, most: usize) -> serde_json::Result<T> {
    // Counted before parsing, as nothing else stops the parser from overflowing the stack.
    if nests_deeper_than(text, most) {
        return Err(serde_json::Error::custom("nests too deep"));
    }

    let mut deserializer = serde_json::Deserializer::from_str(text);
    deserializer.disable_recursion_limit();
    let value = T::deserialize(&mut deserializer)?;
    deserializer.end()?;

    Ok(value)
}

/// Whether more than `most` arrays and objects are ever open at once. On a text that is no JSON it
/// counts as the parser does, up to where the parser gives up.
pub(super) fn nests_deeper_than(json: &str, most: usize) -> bool {
    let mut open = 0_usize;
    let mut is_in_string = false;
    let mut is_escaped = false;

    json.bytes().any(|byte| {
        if is_in_string {
            is_in_string = is_escaped || byte != b'"';
            is_escaped = !is_escaped && byte == b'\\';
        } else {
            match byte {
                b'"' => is_in_string = true,
                b'[' | b'{' => open += 1,
                b']' | b'}' => open = open.saturating_sub(1),
                _ => {}
            }
        }

        open > most
    })
}

/// The members of one object, each value as written. Only this object's own names are checked.
pub fn members(text: &str) -> serde_json::Result<BTreeMap<String, &RawValue>> {
    serde_json::from_str::<Members>(text).map(|members| members.0)
}

struct Members<'a>(BTreeMap<String, &'a RawValue>);

impl<'de> Deserialize<'de> for Members<'de> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(MembersVisitor).map(Members)
    }
}

struct MembersVisitor;

impl<'de> Visitor<'de> for MembersVisitor {
    type Value = BTreeMap<String, &'de RawValue>;

    fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        formatter.write_str("a JSON object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut members: A) -> Result<Self::Value, A::Error> {
        let mut object = BTreeMap::new();

        while let Some((name, value)) = members.next_entry::<String, &'de RawValue>()? {
            match object.entry(name) {
                Entry::Vacant(vacant) => vacant.insert(value),
                Entry::Occupied(_) => return Err(A::Error::custom("a member is named twice")),
            };
        }

        Ok(object)
    }
}

struct Unique(Value);

impl<'de> Deserialize<'de> for Unique {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(UniqueVisitor).map(Unique)
    }
}

struct UniqueVisitor;

impl<'de> Visitor<'de> for UniqueVisitor {
    type Value = Value;

    fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        formatter.write_str("a JSON value")
    }

    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_bool<E>(self, value: bool) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_i64<E>(self, value: i64) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_u64<E>(self, value: u64) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_f64<E>(self, value: f64) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_str<E>(self, value: &str) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Value, A::Error> {
        let mut array = Vec::new();

        while let Some(Unique(item)) = items.next_element()? {
            array.push(item);
        }

        Ok(Value::Array(array))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut members: A) -> Result<Value, A::Error> {
        let mut object = Map::new();

        while let Some((name, Unique(value))) = members.next_entry::<String, Unique>()? {
            if object.insert(name, value).is_some() {
                return Err(A::Error::custom("a member is named twice"));
            }
        }

        Ok(Value::Object(object))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lists(depth: usize) -> String {
        format!("{}{}", "[".repeat(depth), "]".repeat(depth))
    }

    #[test]
    fn a_document_is_parsed_to_the_depth_taken_and_no_deeper() {
        assert!(parse_document(&lists(DEEPEST_DOCUMENT)).is_ok());
        assert!(parse_document(&lists(DEEPEST_DOCUMENT + 1)).is_err());
        assert!(stored_document(&lists(DEEPEST_STORED)).is_ok());
        for text in [
            lists(DEEPEST_STORED + 1),
            "[".repeat(1 << 20),
            "{\"a\":".repeat(1 << 18),
        ] {
            assert!(parse_document(&text).is_err());
            assert!(stored_document(&text).is_err());
        }
    }

    #[test]
    fn a_bracket_in_a_string_opens_nothing() {
        assert!(!nests_deeper_than(r#"["[[{{", "\"[[", "\\", []]"#, 2));
        assert!(nests_deeper_than(r#"["\\", [[]]]"#, 2));
    }

    /// The server's threads have this much, whatever the test's own has.
    #[test]
    fn the_deepest_document_fits_the_stack_of_a_server_thread() {
        let walked = || {
            let (open, close) = (r#"{"a":"#.repeat(DEEPEST_DOCUMENT), "}".repeat(DEEPEST_DOCUMENT));
            let text = format!("{open}1{close}");
            let document = parse_document(&text).expect("a document");

            assert_eq!(document.clone().to_string(), text);
            assert!(stored_document(&text).expect("a document") == document);
        };

        std::thread::Builder::new()
            .stack_size(crate::THREAD_STACK_BYTES)
            .spawn(walked)
            .expect("a thread")
            .join()
            .expect("no panic");
    }
    #[test]
    fn a_double_is_read_as_the_one_nearest_what_was_written() {
        let written = "0.40159101448507484";

        let read = super::parse(written).expect("a number").as_f64();

        assert_eq!(read, written.parse().ok());
    }
}
