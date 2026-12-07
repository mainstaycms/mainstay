use laravel::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};

use super::field::{FieldDeclaration, FieldKind};

const RESERVED_FIELD_NAMES: [&str; 15] = [
    "id",
    "type",
    "locale",
    "uri",
    "created_at",
    "updated_at",
    "deleted_at",
    "site_id",
    "parent_id",
    "owner_id",
    "published_by",
    "template",
    "missing",
    "title",
    "content",
];
const RESERVED_HANDLES: [&str; 13] = [
    "sites",
    "uris",
    "migrations",
    "agent_conversations",
    "agent_conversation_messages",
    "media",
    "login",
    "logout",
    "users",
    "roles",
    "account",
    "dashboard",
    "settings",
];
const RESERVED_HANDLE_PREFIX: &str = "mainstay_";
const RESERVED_HANDLE_SUFFIXES: [&str; 2] = ["_locales", "_entries"];

/// A content type as declared in the contract's type format. The implicit `title` is not listed.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct TypeDeclaration {
    pub handle: String,
    pub label: String,
    pub fields: Vec<FieldDeclaration>,
}

impl TypeDeclaration {
    pub fn validate(&self) -> Result<(), String> {
        validate_handle(&self.handle)?;

        for (position, field) in self.fields.iter().enumerate() {
            validate_field(field)?;

            if self.fields[..position].iter().any(|earlier| earlier.name == field.name) {
                return Err(format!("field `{}` is declared twice", field.name));
            }
        }

        Ok(())
    }

    /// `title` first, then the declared fields, which is the order of every payload.
    pub fn fields_with_title(&self) -> impl Iterator<Item = FieldDeclaration> {
        std::iter::once(FieldDeclaration::title()).chain(self.fields.iter().cloned())
    }

    pub fn description(&self) -> Value {
        json!({
            "handle": self.handle,
            "label": self.label,
            "shape": "entry",
            "routed": false,
            "public": true,
            "input": self.input_schema(),
        })
    }

    fn input_schema(&self) -> Value {
        let (properties, names): (serde_json::Map<String, Value>, Vec<String>) = self
            .fields_with_title()
            .map(|field| ((field.name.clone(), field.json_schema()), field.name))
            .unzip();

        json!({
            "type": "object",
            "title": studly_case(&self.handle),
            "properties": properties,
            "required": names,
            "additionalProperties": false,
        })
    }
}

fn studly_case(handle: &str) -> String {
    handle
        .split('_')
        .filter_map(|word| {
            let mut letters = word.chars();
            let first = letters.next()?;
            Some(first.to_uppercase().chain(letters).collect::<String>())
        })
        .collect()
}

fn validate_handle(handle: &str) -> Result<(), String> {
    let mut characters = handle.chars();
    let starts_with_letter = characters.next().is_some_and(|first| first.is_ascii_lowercase());
    let is_snake_case = characters.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');

    if !starts_with_letter || !is_snake_case {
        return Err(format!("handle `{handle}` is not lower snake_case"));
    }

    let is_reserved = RESERVED_HANDLES.contains(&handle)
        || handle.starts_with(RESERVED_HANDLE_PREFIX)
        || RESERVED_HANDLE_SUFFIXES.iter().any(|suffix| handle.ends_with(suffix));

    if is_reserved {
        return Err(format!("handle `{handle}` is reserved"));
    }

    Ok(())
}

fn validate_field(field: &FieldDeclaration) -> Result<(), String> {
    let name = &field.name;
    let mut characters = name.chars();
    let starts_with_letter = characters.next().is_some_and(|first| first.is_ascii_lowercase());
    let is_camel_case = characters.all(|c| c.is_ascii_alphanumeric());

    if !starts_with_letter || !is_camel_case {
        return Err(format!("field name `{name}` is not camelCase"));
    }

    if RESERVED_FIELD_NAMES.contains(&name.snake().as_str()) {
        return Err(format!("field name `{name}` is reserved"));
    }

    let has_options = field.options.as_ref().is_some_and(|options| !options.is_empty());

    match (field.kind == FieldKind::Select, has_options) {
        (true, false) => Err(format!("select field `{name}` lists no options")),
        (false, true) => Err(format!("field `{name}` is not a select but lists options")),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn declare(handle: &str, field_names: &[&str]) -> TypeDeclaration {
        let fields = field_names
            .iter()
            .map(|name| FieldDeclaration {
                name: (*name).to_owned(),
                kind: FieldKind::Text,
                required: false,
                options: None,
            })
            .collect();

        TypeDeclaration {
            handle: handle.to_owned(),
            label: "Label".to_owned(),
            fields,
        }
    }

    #[test]
    fn a_well_formed_declaration_is_valid() {
        assert_eq!(declare("blog_post", &["slug", "readingMinutes"]).validate(), Ok(()));
    }

    #[test]
    fn handles_must_be_snake_case_and_unreserved() {
        for handle in [
            "BlogPost",
            "1post",
            "",
            "sites",
            "agent_conversations",
            "agent_conversation_messages",
            "media",
            "login",
            "logout",
            "users",
            "roles",
            "account",
            "dashboard",
            "settings",
            "mainstay_x",
            "post_locales",
            "post_entries",
        ] {
            assert!(declare(handle, &[]).validate().is_err(), "{handle} should be refused");
        }
    }

    #[test]
    fn field_names_must_be_camel_case_and_unreserved() {
        for name in ["Slug", "read_time", "", "title", "content", "createdAt", "siteId", "id"] {
            assert!(declare("post", &[name]).validate().is_err(), "{name} should be refused");
        }
    }

    #[test]
    fn a_field_name_is_declared_once() {
        assert!(declare("post", &["slug", "slug"]).validate().is_err());
    }

    #[test]
    fn a_select_needs_options_and_nothing_else_has_them() {
        let mut select = declare("post", &["status"]);
        select.fields[0].kind = FieldKind::Select;
        assert!(select.validate().is_err());

        let mut text = declare("post", &["status"]);
        text.fields[0].options = Some(vec!["draft".to_owned()]);
        assert!(text.validate().is_err());
    }

    #[test]
    fn the_description_titles_the_input_in_studly_case_and_requires_every_property() {
        let description = declare("blog_post", &["slug"]).description();

        assert_eq!(description["input"]["title"], "BlogPost");
        assert_eq!(description["input"]["required"], json!(["title", "slug"]));
        assert_eq!(
            description["input"]["properties"]["slug"],
            json!({ "type": ["string", "null"], "maxLength": 255 })
        );
    }
}
