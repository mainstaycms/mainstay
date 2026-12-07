use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const TITLE_FIELD_NAME: &str = "title";

const TEXT_MAX_LENGTH: u32 = 255;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FieldKind {
    Text,
    Textarea,
    Integer,
    Number,
    Boolean,
    Date,
    Moment,
    Select,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FieldDeclaration {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: FieldKind,
    pub required: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<String>>,
}

impl FieldDeclaration {
    pub fn title() -> Self {
        Self {
            name: TITLE_FIELD_NAME.to_owned(),
            kind: FieldKind::Text,
            required: true,
            options: None,
        }
    }

    /// The JSON Schema fragment of this field's value, nullable when the field is optional.
    pub fn json_schema(&self) -> Value {
        let mut schema = self.kind.json_schema(self.options.as_deref());

        if !self.required {
            allow_null(&mut schema);
        }

        schema
    }
}

impl FieldKind {
    fn json_schema(self, options: Option<&[String]>) -> Value {
        match self {
            Self::Text => json!({ "type": "string", "maxLength": TEXT_MAX_LENGTH }),
            Self::Textarea => json!({ "type": "string" }),
            Self::Integer => json!({ "type": "integer" }),
            Self::Number => json!({ "type": "number" }),
            Self::Boolean => json!({ "type": "boolean" }),
            Self::Date => json!({ "type": "string", "format": "date" }),
            Self::Moment => json!({ "type": "string", "format": "date-time" }),
            Self::Select => json!({ "type": "string", "enum": options.unwrap_or_default() }),
        }
    }
}

fn allow_null(schema: &mut Value) {
    schema["type"] = json!([schema["type"], "null"]);

    if let Some(Value::Array(options)) = schema.get_mut("enum") {
        options.push(Value::Null);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn declaration(kind: FieldKind, required: bool, options: Option<Vec<&str>>) -> FieldDeclaration {
        FieldDeclaration {
            name: "status".to_owned(),
            kind,
            required,
            options: options.map(|names| names.into_iter().map(str::to_owned).collect()),
        }
    }

    #[test]
    fn a_required_text_field_is_a_bounded_string() {
        let schema = declaration(FieldKind::Text, true, None).json_schema();

        assert_eq!(schema, json!({ "type": "string", "maxLength": 255 }));
    }

    #[test]
    fn an_optional_field_also_allows_null() {
        let schema = declaration(FieldKind::Integer, false, None).json_schema();

        assert_eq!(schema, json!({ "type": ["integer", "null"] }));
    }

    #[test]
    fn an_optional_select_lists_null_among_its_options() {
        let schema = declaration(FieldKind::Select, false, Some(vec!["draft", "live"])).json_schema();

        assert_eq!(
            schema,
            json!({ "type": ["string", "null"], "enum": ["draft", "live", null] })
        );
    }
}
