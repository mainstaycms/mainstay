use std::collections::HashMap;

use laravel::db::{Expr, expr};
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::Deserialize;
use serde_json::{Map, Value};

use super::content_type::ContentType;
use super::field::{Field, FieldKind, TEXT_MAX_LENGTH};

/// The entries every app serves for the contract suite (`contract/fixtures/seed.json`).
#[derive(Debug, Deserialize)]
pub struct SeedFile {
    types: Vec<Value>,
    pub entries: HashMap<String, Vec<SeedEntry>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeedEntry {
    pub id: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub fields: Map<String, Value>,
}

impl SeedFile {
    /// Reads the file and checks it against the declared types, which it must list as declared.
    pub fn parse(json: &str, types: &[ContentType]) -> Result<Self, String> {
        let seed: Self = serde_json::from_str(json).map_err(|error| error.to_string())?;

        seed.validate(types)?;

        Ok(seed)
    }

    fn validate(&self, types: &[ContentType]) -> Result<(), String> {
        let declared: Vec<Value> = types.iter().map(ContentType::contract_form).collect();

        if self.types != declared {
            return Err("its types are not the ones the app declares".to_owned());
        }

        for (handle, entries) in &self.entries {
            let content_type = types
                .iter()
                .find(|content_type| content_type.handle == handle)
                .ok_or_else(|| format!("entries of undeclared type `{handle}`"))?;

            entries.iter().try_for_each(|entry| entry.validate(content_type))?;
        }

        Ok(())
    }
}

impl SeedEntry {
    fn validate(&self, content_type: &ContentType) -> Result<(), String> {
        let describe = |problem: String| format!("{} {}: {problem}", content_type.handle, self.id);
        let is_declared = |name: &String| content_type.fields_with_title().any(|field| field.name == name);

        if let Some(name) = self.fields.keys().find(|name| !is_declared(name)) {
            return Err(describe(format!("field `{name}` is not declared")));
        }

        content_type
            .fields_with_title()
            .try_for_each(|field| self.column_value(field).map(drop).map_err(describe))
    }

    /// The value to store for a field, a null of the column's own type when the entry has none.
    pub fn column_value(&self, field: Field) -> Result<Expr, String> {
        let stored = self.fields.get(field.name).filter(|value| !value.is_null());

        if stored.is_none() && field.is_required {
            return Err(format!("no {}", field.name));
        }

        let invalid = || format!("{} holds a value its type can't", field.name);
        let string = |value: &Value| value.as_str().map(str::to_owned);

        Ok(match field.kind {
            FieldKind::Textarea => expr(read(stored, string).ok_or_else(invalid)?),
            FieldKind::Text => expr(
                read(stored, |value| {
                    string(value).filter(|text| text.chars().count() <= TEXT_MAX_LENGTH)
                })
                .ok_or_else(invalid)?,
            ),
            FieldKind::Select(options) => expr(
                read(stored, |value| {
                    string(value).filter(|text| options.contains(&text.as_str()))
                })
                .ok_or_else(invalid)?,
            ),
            FieldKind::Integer => expr(read(stored, Value::as_i64).ok_or_else(invalid)?),
            FieldKind::Number => expr(read(stored, Value::as_f64).ok_or_else(invalid)?),
            FieldKind::Boolean => expr(read(stored, Value::as_bool).ok_or_else(invalid)?),
            FieldKind::Date => expr(read(stored, |value| value.as_str()?.parse::<Date>().ok()).ok_or_else(invalid)?),
            FieldKind::Moment => {
                expr(read(stored, |value| value.as_str()?.parse::<Timestamp>().ok()).ok_or_else(invalid)?)
            }
        })
    }
}

/// `None` when a stored value doesn't convert, `Some(None)` when there is no value.
fn read<T>(stored: Option<&Value>, convert: impl FnOnce(&Value) -> Option<T>) -> Option<Option<T>> {
    match stored {
        Some(value) => convert(value).map(Some),
        None => Some(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TYPE: &str =
        r#"{"handle":"note","label":"Note","fields":[{"name":"text","type":"textarea","required":false}]}"#;

    fn note() -> Vec<ContentType> {
        vec![ContentType::new("note", "Note").fields([Field::textarea("text").optional()])]
    }

    fn parse(types: &str, handle: &str, entry_fields: &str) -> Result<SeedFile, String> {
        let json = format!(
            r#"{{"locale":"en","types":[{types}],"entries":{{"{handle}":[{{"id":1,"createdAt":"2026-01-01T09:00:00Z","updatedAt":"2026-01-01T09:00:00Z","fields":{entry_fields}}}]}}}}"#
        );

        SeedFile::parse(&json, &note())
    }

    #[test]
    fn a_seed_of_the_declared_types_and_fields_parses() {
        assert!(parse(TYPE, "note", r#"{"title":"Hi","text":"x"}"#).is_ok());
        assert!(parse(TYPE, "note", r#"{"title":"Hi"}"#).is_ok());
    }

    #[test]
    fn a_seed_listing_other_types_is_refused() {
        let other = TYPE.replace("textarea", "text");

        assert!(parse(&other, "note", r#"{"title":"Hi"}"#).is_err());
        assert!(parse("", "note", r#"{"title":"Hi"}"#).is_err());
    }

    #[test]
    fn an_entry_needs_its_required_fields_in_their_own_type() {
        for fields in [r#"{"text":"x"}"#, r#"{"title":null}"#, r#"{"title":1}"#] {
            assert!(parse(TYPE, "note", fields).is_err(), "{fields}");
        }
    }

    #[test]
    fn an_entry_may_not_carry_an_undeclared_field() {
        assert!(parse(TYPE, "note", r#"{"title":"Hi","extra":1}"#).is_err());
    }

    #[test]
    fn entries_of_an_undeclared_type_are_refused() {
        assert!(parse(TYPE, "ghost", r#"{"title":"Hi"}"#).is_err());
    }
}
