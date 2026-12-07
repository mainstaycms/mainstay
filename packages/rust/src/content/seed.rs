use std::collections::HashMap;

use laravel::time::Timestamp;
use serde::Deserialize;
use serde_json::{Map, Value};

use super::field::TITLE_FIELD_NAME;
use super::type_declaration::TypeDeclaration;

/// The types and entries every app serves for the contract suite (`contract/fixtures/seed.json`).
#[derive(Debug, Deserialize)]
pub struct SeedFile {
    pub types: Vec<TypeDeclaration>,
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
    pub fn parse(json: &str) -> Result<Self, String> {
        let seed: Self = serde_json::from_str(json).map_err(|error| error.to_string())?;

        seed.validate()?;

        Ok(seed)
    }

    fn validate(&self) -> Result<(), String> {
        for (position, declaration) in self.types.iter().enumerate() {
            declaration.validate()?;

            if self.types[..position]
                .iter()
                .any(|earlier| earlier.handle == declaration.handle)
            {
                return Err(format!("type `{}` is declared twice", declaration.handle));
            }
        }

        for (handle, entries) in &self.entries {
            let declaration = self
                .types
                .iter()
                .find(|declaration| &declaration.handle == handle)
                .ok_or_else(|| format!("entries of undeclared type `{handle}`"))?;

            entries.iter().try_for_each(|entry| entry.validate(declaration))?;
        }

        Ok(())
    }
}

impl SeedEntry {
    fn validate(&self, declaration: &TypeDeclaration) -> Result<(), String> {
        let describe = |problem: &str| format!("{} {}: {problem}", declaration.handle, self.id);

        if !self.fields.contains_key(TITLE_FIELD_NAME) {
            return Err(describe("no title"));
        }

        let declared = |name: &String| declaration.fields_with_title().any(|field| &field.name == name);

        match self.fields.keys().find(|name| !declared(name)) {
            Some(name) => Err(describe(&format!("field `{name}` is not declared"))),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TYPE: &str =
        r#"{"handle":"note","label":"Note","fields":[{"name":"text","type":"textarea","required":false}]}"#;

    fn seed(entry_fields: &str) -> String {
        format!(
            r#"{{"locale":"en","types":[{TYPE}],"entries":{{"note":[{{"id":1,"createdAt":"2026-01-01T09:00:00Z","updatedAt":"2026-01-01T09:00:00Z","fields":{entry_fields}}}]}}}}"#
        )
    }

    #[test]
    fn a_seed_of_declared_types_and_fields_parses() {
        assert!(SeedFile::parse(&seed(r#"{"title":"Hi","text":"x"}"#)).is_ok());
    }

    #[test]
    fn an_entry_needs_a_title() {
        assert!(SeedFile::parse(&seed(r#"{"text":"x"}"#)).is_err());
    }

    #[test]
    fn an_entry_may_not_carry_an_undeclared_field() {
        assert!(SeedFile::parse(&seed(r#"{"title":"Hi","extra":1}"#)).is_err());
    }

    #[test]
    fn entries_of_an_undeclared_type_are_refused() {
        let json = format!(r#"{{"types":[{TYPE}],"entries":{{"ghost":[]}}}}"#);

        assert!(SeedFile::parse(&json).is_err());
    }
}
