use laravel::prelude::*;
use serde_json::{Value, json};

use super::field::{Field, FieldKind, TEXT_MAX_LENGTH};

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
// MySQL refuses identifiers past 64 characters, and a handle's longest index name adds 15...
const LONGEST_HANDLE: usize = 48;
const LONGEST_COLUMN: usize = 63;

/// A content type. The implicit `title` is not among its declared fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentType {
    pub handle: &'static str,
    pub label: &'static str,
    pub declared_fields: Vec<Field>,
}

impl ContentType {
    pub fn new(handle: &'static str, label: &'static str) -> Self {
        Self {
            handle,
            label,
            declared_fields: Vec::new(),
        }
    }

    pub fn fields(mut self, fields: impl IntoIterator<Item = Field>) -> Self {
        self.declared_fields.extend(fields);
        self
    }

    /// `title` first, then the declared fields, which is the order of every payload.
    pub fn fields_with_title(&self) -> impl Iterator<Item = Field> {
        std::iter::once(Field::title()).chain(self.declared_fields.iter().copied())
    }

    pub fn validate(&self) -> Result<(), String> {
        validate_handle(self.handle)?;

        for (position, field) in self.declared_fields.iter().enumerate() {
            validate_field(field)?;

            let is_taken = self.declared_fields[..position]
                .iter()
                .any(|earlier| earlier.name.snake() == field.name.snake());

            if is_taken {
                return Err(format!("field `{}` is stored in a column already taken", field.name));
            }
        }

        Ok(())
    }

    /// The type as the contract's type format writes it.
    pub fn contract_form(&self) -> Value {
        let fields: Vec<Value> = self.declared_fields.iter().map(Field::contract_form).collect();

        json!({ "handle": self.handle, "label": self.label, "fields": fields })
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
        let (properties, names): (serde_json::Map<String, Value>, Vec<&str>) = self
            .fields_with_title()
            .map(|field| ((field.name.to_owned(), field.json_schema()), field.name))
            .unzip();

        json!({
            "type": "object",
            "title": studly_case(self.handle),
            "properties": properties,
            "required": names,
            "additionalProperties": false,
        })
    }
}

pub fn validate_all(types: &[ContentType]) -> Result<(), String> {
    for (position, content_type) in types.iter().enumerate() {
        content_type.validate()?;

        if types[..position]
            .iter()
            .any(|earlier| earlier.handle == content_type.handle)
        {
            return Err(format!("type `{}` is declared twice", content_type.handle));
        }
    }

    Ok(())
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

    if handle.len() > LONGEST_HANDLE {
        return Err(format!("handle `{handle}` is longer than {LONGEST_HANDLE} characters"));
    }

    let is_reserved = RESERVED_HANDLES.contains(&handle)
        || handle.starts_with(RESERVED_HANDLE_PREFIX)
        || RESERVED_HANDLE_SUFFIXES.iter().any(|suffix| handle.ends_with(suffix));

    if is_reserved {
        return Err(format!("handle `{handle}` is reserved"));
    }

    Ok(())
}

fn validate_field(field: &Field) -> Result<(), String> {
    let name = field.name;
    let mut characters = name.chars();
    let starts_with_letter = characters.next().is_some_and(|first| first.is_ascii_lowercase());
    let is_camel_case = characters.all(|c| c.is_ascii_alphanumeric());

    if !starts_with_letter || !is_camel_case {
        return Err(format!("field name `{name}` is not camelCase"));
    }

    if RESERVED_FIELD_NAMES.contains(&name.snake().as_str()) {
        return Err(format!("field name `{name}` is reserved"));
    }

    if name.snake().len() > LONGEST_COLUMN {
        return Err(format!("field name `{name}` is too long for a column"));
    }

    if field.kind == FieldKind::Select(&[]) {
        return Err(format!("select field `{name}` lists no options"));
    }

    if let FieldKind::Select(options) = field.kind
        && options.iter().any(|option| option.chars().count() > TEXT_MAX_LENGTH)
    {
        return Err(format!(
            "select field `{name}` has an option longer than {TEXT_MAX_LENGTH} characters"
        ));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn declare(handle: &'static str, field_names: &[&'static str]) -> ContentType {
        ContentType::new(handle, "Label").fields(field_names.iter().map(|name| Field::text(name).optional()))
    }

    #[test]
    fn a_well_formed_declaration_is_valid() {
        assert_eq!(declare("blog_post", &["slug", "readingMinutes"]).validate(), Ok(()));
    }

    #[test]
    fn the_sites_own_declarations_are_valid() {
        assert_eq!(validate_all(&crate::content_types::declare()), Ok(()));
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
            "a_handle_far_too_long_to_name_the_indexes_of_its_tables",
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
    fn a_field_and_a_type_are_declared_once() {
        assert!(declare("post", &["slug", "slug"]).validate().is_err());
        assert!(validate_all(&[declare("post", &[]), declare("post", &[])]).is_err());
    }

    #[test]
    fn a_select_needs_options() {
        let select = ContentType::new("post", "Post").fields([Field::select("status", &[])]);

        assert!(select.validate().is_err());
    }

    #[test]
    fn a_select_option_must_fit_its_column() {
        let select = |length| {
            let option: &'static str = "é".repeat(length).leak();

            ContentType::new("post", "Post").fields([Field::select("status", vec![option].leak())])
        };

        assert_eq!(select(255).validate(), Ok(()));
        assert!(select(256).validate().is_err());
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
