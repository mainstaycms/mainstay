//! What a relation field points at, and the shape of its references: as a write gives them, and as
//! they are stored and read at depth 0. A reference is the target's id where the field has one
//! target type, and `{"type", "id"}` where it has several.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use serde_json::value::RawValue;
use serde_json::{Value, json};

use super::unique_json;
use super::value::{reread, trimmed, whole_number};

/// An entry by its type and id.
pub type Target = (&'static str, i64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Relation {
    /// The entry types it points at.
    pub to: &'static [&'static str],
    /// Whether it holds a list of targets.
    pub is_many: bool,
}

impl Relation {
    /// Whether it is stored as the one target's id, which is what `where` compares.
    pub fn is_single_id(self) -> bool {
        !self.is_many && self.only_type().is_some()
    }

    /// The references given, in the form they are stored; null where none is chosen.
    pub fn read(self, written: &RawValue) -> Result<Value, String> {
        match written.get().as_bytes().first() {
            Some(b'n') => Ok(Value::Null),
            Some(b'"') if reread::<String>(written).is_ok_and(|text| trimmed(&text).is_empty()) => Ok(Value::Null),
            Some(b'[') if self.is_many => self.read_list(written),
            _ if self.is_many => Err("the value must be a list of references".to_owned()),
            _ => self.read_one(written),
        }
    }

    /// The targets a stored value names, in its order.
    pub fn targets(self, stored: &Value) -> impl Iterator<Item = Target> {
        let references = match stored {
            Value::Array(references) => references.as_slice(),
            one => std::slice::from_ref(one),
        };

        references.iter().filter_map(move |reference| self.target(reference))
    }

    /// What one stored reference names, `None` for null and for a type the field no longer names.
    pub fn target(self, reference: &Value) -> Option<Target> {
        let (handle, id) = match reference {
            Value::Object(members) => (members.get("type")?.as_str()?, members.get("id")?),
            id => (self.only_type()?, id),
        };
        let handle = self.to.iter().find(|to| **to == handle)?;

        Some((handle, id.as_i64()?))
    }

    fn only_type(self) -> Option<&'static str> {
        match self.to {
            [only] => Some(only),
            _ => None,
        }
    }

    fn read_list(self, written: &RawValue) -> Result<Value, String> {
        let items: Vec<&RawValue> = reread(written)?;
        let mut named = HashSet::new();
        let mut references = Vec::with_capacity(items.len());

        for item in items {
            let reference = self.read_one(item)?;

            if !named.insert(self.target(&reference)) {
                return Err("an entry is named twice".to_owned());
            }

            references.push(reference);
        }

        Ok(if references.is_empty() {
            Value::Null
        } else {
            references.into()
        })
    }

    fn read_one(self, written: &RawValue) -> Result<Value, String> {
        if self.only_type().is_some() {
            return read_id(written).map(Value::from);
        }

        let shape = || {
            format!(
                "a reference is an object of `type` and `id`, with `type` one of {}",
                self.to.join(", ")
            )
        };
        let mut members = unique_json::members(written.get()).map_err(|_| shape())?;
        let (Some(handle), Some(id), true) = (members.remove("type"), members.remove("id"), members.is_empty()) else {
            return Err(shape());
        };
        let handle = reread::<String>(handle)
            .ok()
            .and_then(|handle| self.to.iter().find(|to| **to == trimmed(&handle)))
            .ok_or_else(shape)?;

        Ok(json!({ "type": handle, "id": read_id(id)? }))
    }
}

/// An id as written: a whole number of at least 1.
pub fn read_id(written: &RawValue) -> Result<i64, String> {
    let written = written.get();

    written
        .starts_with(|first: char| first == '-' || first.is_ascii_digit())
        .then(|| whole_number(written))
        .flatten()
        .filter(|id| *id >= 1)
        .ok_or_else(|| "an id is a whole number of at least 1".to_owned())
}

/// The ids named, each once, by their type.
pub fn ids_by_type(targets: impl IntoIterator<Item = Target>) -> BTreeMap<&'static str, Vec<i64>> {
    let mut ids: BTreeMap<&'static str, BTreeSet<i64>> = BTreeMap::new();

    for (handle, id) in targets {
        ids.entry(handle).or_default().insert(id);
    }

    ids.into_iter()
        .map(|(handle, ids)| (handle, ids.into_iter().collect()))
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::value::to_raw_value;

    use super::*;

    const ONE: Relation = Relation {
        to: &["person"],
        is_many: false,
    };
    const ANY: Relation = Relation {
        to: &["person", "story"],
        is_many: true,
    };

    fn read(relation: Relation, written: &str) -> Result<Value, String> {
        let written: Box<RawValue> = serde_json::from_str(written).expect("JSON");

        relation.read(&written)
    }

    #[test]
    fn a_reference_is_read_as_written_into_its_stored_form() {
        for written in ["5", "5.0", "50e-1"] {
            assert_eq!(read(ONE, written), Ok(json!(5)), "{written}");
        }
        assert_eq!(read(ONE, r#"" \t""#), Ok(Value::Null));
        assert_eq!(read(ANY, "[]"), Ok(Value::Null));
        assert_eq!(
            read(ANY, r#"[{"id":2.0,"type":" story "},{"type":"person","id":2}]"#),
            Ok(json!([{ "type": "story", "id": 2 }, { "type": "person", "id": 2 }]))
        );
    }

    #[test]
    fn anything_else_is_refused() {
        for written in [
            "0",
            "-1",
            "5.5",
            "5.0000000000000000001",
            "9223372036854775808",
            "true",
            r#""5""#,
            "[]",
            "{}",
        ] {
            assert!(read(ONE, written).is_err(), "{written}");
        }
        for written in [
            "1",
            "{}",
            "[null]",
            "[1]",
            r#"[{"type":"person"}]"#,
            r#"[{"type":"Person","id":1}]"#,
            r#"[{"type":"person","id":"1"}]"#,
            r#"[{"type":"person","id":1,"x":1}]"#,
            r#"[{"type":"person","type":"person","id":1}]"#,
            r#"[{"type":"person","id":1},{"id":1.0,"type":"person"}]"#,
        ] {
            assert!(read(ANY, written).is_err(), "{written}");
        }
        let deep = to_raw_value(&[[[[[1]]]]]).expect("JSON");
        assert!(ANY.read(&deep).is_err());
    }

    #[test]
    fn a_stored_value_names_its_targets_in_order() {
        let stored = json!([{ "type": "story", "id": 2 }, { "type": "gone", "id": 1 }, { "type": "person", "id": 2 }]);

        assert_eq!(ANY.targets(&stored).collect::<Vec<_>>(), [("story", 2), ("person", 2)]);
        assert_eq!(ONE.targets(&json!(3)).collect::<Vec<_>>(), [("person", 3)]);
        assert_eq!(ONE.targets(&Value::Null).count(), 0);
    }
}
