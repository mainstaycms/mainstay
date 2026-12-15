use std::collections::{BTreeMap, HashMap};
use std::path::{Component, Path};

use laravel::db::{Expr, expr};
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::Deserialize;
use serde_json::value::to_raw_value;
use serde_json::{Map, Value};

use super::blocks::Block;
use super::content_type::ContentType;
use super::document;
use super::field::{Field, FieldKind, TEXT_MAX_LENGTH};
use super::media::{CENTRE, NewItem, Translated};
use super::value::stored_value;

/// The entries every app serves for the contract suite (`contract/fixtures/seed.json`).
#[derive(Debug, Deserialize)]
pub struct SeedFile {
    types: Vec<Value>,
    #[serde(default)]
    blocks: Vec<Value>,
    #[serde(default)]
    pub media: Vec<SeedMedia>,
    pub entries: HashMap<String, Vec<SeedEntry>>,
    #[serde(default)]
    pub roles: Vec<SeedRole>,
    #[serde(default)]
    pub users: Vec<SeedUser>,
    #[serde(default)]
    pub tokens: Vec<SeedToken>,
}

/// An item of the library, its file beside the seed file.
#[derive(Debug, Deserialize)]
pub struct SeedMedia {
    pub id: i64,
    pub file: String,
    pub name: String,
    pub visibility: Visibility,
    pub trashed: bool,
    pub focal: Option<(u32, u32)>,
    #[serde(default)]
    pub alt: Translated,
    #[serde(default)]
    pub title: Translated,
    #[serde(default)]
    pub description: Translated,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Visibility {
    Public,
    Restricted,
}

impl SeedMedia {
    pub fn to_new(&self, contents: Vec<u8>, trashed_at: Option<Timestamp>) -> NewItem {
        NewItem {
            id: self.id,
            contents,
            name: self.name.clone(),
            focal: self.focal.unwrap_or(CENTRE),
            alt: self.alt.clone(),
            title: self.title.clone(),
            description: self.description.clone(),
            is_restricted: self.visibility == Visibility::Restricted,
            trashed_at,
        }
    }

    /// The file is under the seed file's directory, and the focal point within the image.
    fn validate(&self) -> Result<(), String> {
        let is_inside = Path::new(&self.file)
            .components()
            .all(|component| matches!(component, Component::Normal(_)));
        let is_focal = self.focal.is_none_or(|(x, y)| x <= 100 && y <= 100);

        if !is_inside || !is_focal {
            return Err(format!("media {}: its file or focal point is not one", self.id));
        }

        Ok(())
    }
}

#[derive(Debug, Deserialize)]
pub struct SeedRole {
    pub name: String,
    pub capabilities: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct SeedUser {
    pub email: String,
    pub name: String,
    pub role: String,
    pub grants: Vec<String>,
    pub denials: Vec<String>,
}

/// A fixture's token, secret and all: these secrets are public, for the contract suite only.
#[derive(Debug, Deserialize)]
pub struct SeedToken {
    pub key: String,
    pub user: String,
    pub capabilities: Vec<String>,
    pub secret: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeedEntry {
    pub id: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    /// The values every locale shares.
    pub fields: Map<String, Value>,
    /// The localized values, by locale. The entry is written in exactly these.
    pub translations: BTreeMap<String, Map<String, Value>>,
}

impl SeedFile {
    /// Reads the file and checks it against the declared types and blocks, which it must list as
    /// declared, and the configured locales, the only ones an entry may be written in.
    pub fn parse(json: &str, types: &[ContentType], blocks: &[Block], locales: &[String]) -> Result<Self, String> {
        let seed: Self = serde_json::from_str(json).map_err(|error| error.to_string())?;

        let declared: Vec<Value> = blocks.iter().map(Block::contract_form).collect();

        if seed.blocks != declared {
            return Err("its blocks are not the ones the app declares".to_owned());
        }

        seed.validate(types, locales)?;

        Ok(seed)
    }

    fn validate(&self, types: &[ContentType], locales: &[String]) -> Result<(), String> {
        let declared: Vec<Value> = types.iter().map(ContentType::contract_form).collect();

        if self.types != declared {
            return Err("its types are not the ones the app declares".to_owned());
        }

        self.media.iter().try_for_each(SeedMedia::validate)?;

        for (handle, entries) in &self.entries {
            let content_type = types
                .iter()
                .find(|content_type| content_type.handle == handle)
                .ok_or_else(|| format!("entries of undeclared type `{handle}`"))?;

            if content_type.is_global() {
                return Err(format!(
                    "`{handle}` is a global, which is written over the API and not seeded"
                ));
            }

            entries
                .iter()
                .try_for_each(|entry| entry.validate(content_type, locales))?;
        }

        Ok(())
    }
}

impl SeedEntry {
    fn validate(&self, content_type: &ContentType, locales: &[String]) -> Result<(), String> {
        let describe = |problem: String| format!("{} {}: {problem}", content_type.handle, self.id);

        check_values(&self.fields, content_type, false).map_err(describe)?;

        for (locale, values) in &self.translations {
            if !locales.contains(locale) {
                return Err(describe(format!("`{}` is not a content locale", locale.escape_debug())));
            }

            check_values(values, content_type, true).map_err(|problem| describe(format!("{locale}: {problem}")))?;
        }

        Ok(())
    }
}

/// Checks the shared values, or one translation's, against the fields stored in that place.
fn check_values(values: &Map<String, Value>, content_type: &ContentType, is_localized: bool) -> Result<(), String> {
    let fields = || {
        content_type
            .all_fields()
            .filter(move |field| field.is_localized == is_localized)
    };

    if let Some(name) = values.keys().find(|name| !fields().any(|field| field.name == *name)) {
        let place = if is_localized { "localized" } else { "shared" };

        return Err(format!("`{name}` is not a {place} field"));
    }

    fields().try_for_each(|field| {
        // References and documents are held to the shape a write's are; whether targets are seeded
        // is the file's business, since they may name entries loaded later or each other.
        // A content naming blocks is stored as given: a read is held to what no write stores. So is a
        // value that is no document at all, which a read answers as null.
        let given = values.get(field.name).filter(|value| !value.is_null());
        let is_document = matches!(field.kind, FieldKind::RichText(named) if named.is_empty())
            && given.is_none_or(document::is_stored);

        if field.kind.relation().is_some() || is_document || field.kind.is_media() {
            let written = values.get(field.name).map(to_raw_value).transpose();
            let written = written.map_err(|error| error.to_string())?;

            stored_value(field, written.as_deref()).map_err(|problem| format!("{}: {problem}", field.name))?;
        }

        if field.is_column() {
            column_value(values, field)?;
        }

        Ok(())
    })
}

/// The value to store for a field, a null of the column's own type when there is none.
pub fn column_value(values: &Map<String, Value>, field: Field) -> Result<Expr, String> {
    // An empty list is stored as nothing, as a write stores it.
    let stored = values
        .get(field.name)
        .filter(|value| !value.is_null() && !value.as_array().is_some_and(Vec::is_empty));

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
        // A seeded id may name an item in the trash or none at all, so only its shape is checked.
        FieldKind::Integer | FieldKind::Image(_) | FieldKind::File(_) => {
            expr(read(stored, Value::as_i64).ok_or_else(invalid)?)
        }
        FieldKind::Number => expr(read(stored, Value::as_f64).ok_or_else(invalid)?),
        FieldKind::Boolean => expr(read(stored, Value::as_bool).ok_or_else(invalid)?),
        FieldKind::Date => expr(read(stored, |value| value.as_str()?.parse::<Date>().ok()).ok_or_else(invalid)?),
        FieldKind::Relation(relation) if relation.is_single_id() => {
            expr(read(stored, Value::as_i64).ok_or_else(invalid)?)
        }
        FieldKind::Relation(_) | FieldKind::RichText(_) => expr(stored.map(Value::to_string)),
        FieldKind::Terms(_) => return Err(format!("{} is kept in rows, not a column", field.name)),
        FieldKind::Moment => expr(read(stored, |value| value.as_str()?.parse::<Timestamp>().ok()).ok_or_else(invalid)?),
    })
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

    const TYPE: &str = r#"{"handle":"note","label":"Note","plural":"notes","public":false,"fields":[{"name":"text","type":"textarea","required":false}]}"#;

    fn note() -> Vec<ContentType> {
        vec![ContentType::new("note", "Note", "notes").fields([Field::textarea("text").optional()])]
    }

    fn parse(types: &str, handle: &str, fields: &str, translations: &str) -> Result<SeedFile, String> {
        let json = format!(
            r#"{{"types":[{types}],"entries":{{"{handle}":[{{"id":1,"createdAt":"2026-01-01T09:00:00Z","updatedAt":"2026-01-01T09:00:00Z","fields":{fields},"translations":{translations}}}]}}}}"#
        );

        SeedFile::parse(&json, &note(), &[], &["en".to_owned(), "nl".to_owned()])
    }

    const HI: &str = r#"{"en":{"title":"Hi"}}"#;

    const ESSAY: &str = r#"{"handle":"essay","label":"Essay","plural":"essays","public":true,"fields":[{"name":"lede","type":"richText","required":true}]}"#;

    #[test]
    fn a_seed_of_the_declared_types_and_fields_parses() {
        assert!(
            parse(
                TYPE,
                "note",
                r#"{"text":"x"}"#,
                r#"{"en":{"title":"Hi"},"nl":{"title":"Hoi"}}"#
            )
            .is_ok()
        );
        assert!(parse(TYPE, "note", "{}", r#"{"nl":{"title":"Hoi"}}"#).is_ok());
    }

    #[test]
    fn a_seed_listing_other_types_is_refused() {
        let other = TYPE.replace("textarea", "text");

        assert!(parse(&other, "note", "{}", HI).is_err());
        assert!(parse("", "note", "{}", HI).is_err());
    }

    #[test]
    fn a_translation_needs_its_required_fields_in_their_own_type() {
        for translation in [r#"{}"#, r#"{"title":null}"#, r#"{"title":1}"#] {
            let translations = format!(r#"{{"en":{{"title":"Hi"}},"nl":{translation}}}"#);

            assert!(parse(TYPE, "note", "{}", &translations).is_err(), "{translation}");
        }
    }

    #[test]
    fn a_value_belongs_where_its_field_is_stored() {
        assert!(parse(TYPE, "note", r#"{"title":"Hi"}"#, HI).is_err());
        assert!(parse(TYPE, "note", "{}", r#"{"en":{"title":"Hi","text":"x"}}"#).is_err());
        assert!(parse(TYPE, "note", r#"{"extra":1}"#, HI).is_err());
    }

    #[test]
    fn a_shared_document_is_held_to_the_schema_and_a_value_that_is_no_document_is_stored_as_given() {
        let essay = || {
            vec![
                ContentType::new("essay", "Essay", "essays")
                    .public()
                    .fields([Field::rich_text("lede")]),
            ]
        };
        let parse = |lede: &str| {
            let json = format!(
                r#"{{"types":[{ESSAY}],"entries":{{"essay":[{{"id":1,"createdAt":"2026-01-01T09:00:00Z","updatedAt":"2026-01-01T09:00:00Z","fields":{{"lede":{lede}}},"translations":{HI}}}]}}}}"#
            );

            SeedFile::parse(&json, &essay(), &[], &["en".to_owned()])
        };

        for lede in ["42", r#""x""#, "{}", r#"{"type":"doc"}"#] {
            assert!(parse(lede).is_ok(), "{lede}");
        }
        for lede in ["null", r#"{"type":"doc","content":[{"type":"image"}]}"#] {
            assert!(parse(lede).is_err(), "{lede}");
        }
    }

    #[test]
    fn a_translation_in_an_unconfigured_locale_is_refused() {
        assert!(parse(TYPE, "note", "{}", r#"{"de":{"title":"Hallo"}}"#).is_err());
    }

    #[test]
    fn entries_of_an_undeclared_type_are_refused() {
        assert!(parse(TYPE, "ghost", "{}", HI).is_err());
    }
}
