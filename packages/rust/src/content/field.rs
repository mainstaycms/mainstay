use serde_json::{Value, json};

pub const TITLE_FIELD_NAME: &str = "title";

pub const TEXT_MAX_LENGTH: usize = 255;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    Text,
    Textarea,
    Integer,
    Number,
    Boolean,
    Date,
    Moment,
    Select(&'static [&'static str]),
}

/// One field of a content type. It is required and shared by every locale unless said otherwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Field {
    pub name: &'static str,
    pub kind: FieldKind,
    pub is_required: bool,
    pub is_localized: bool,
    /// Shown only to a caller who may edit the type.
    pub is_internal: bool,
}

impl Field {
    pub fn text(name: &'static str) -> Self {
        Self::new(name, FieldKind::Text)
    }

    pub fn textarea(name: &'static str) -> Self {
        Self::new(name, FieldKind::Textarea)
    }

    pub fn integer(name: &'static str) -> Self {
        Self::new(name, FieldKind::Integer)
    }

    pub fn number(name: &'static str) -> Self {
        Self::new(name, FieldKind::Number)
    }

    pub fn boolean(name: &'static str) -> Self {
        Self::new(name, FieldKind::Boolean)
    }

    pub fn date(name: &'static str) -> Self {
        Self::new(name, FieldKind::Date)
    }

    pub fn moment(name: &'static str) -> Self {
        Self::new(name, FieldKind::Moment)
    }

    pub fn select(name: &'static str, options: &'static [&'static str]) -> Self {
        Self::new(name, FieldKind::Select(options))
    }

    /// The implicit first field of every type, translated per locale as PHP's is.
    pub fn title() -> Self {
        Self::text(TITLE_FIELD_NAME).localized()
    }

    pub fn optional(self) -> Self {
        Self {
            is_required: false,
            ..self
        }
    }

    pub fn localized(self) -> Self {
        Self {
            is_localized: true,
            ..self
        }
    }

    pub fn internal(self) -> Self {
        Self {
            is_internal: true,
            ..self
        }
    }

    fn new(name: &'static str, kind: FieldKind) -> Self {
        Self {
            name,
            kind,
            is_required: true,
            is_localized: false,
            is_internal: false,
        }
    }

    /// The field as the contract's type format writes it.
    pub fn contract_form(&self) -> Value {
        let mut form = json!({ "name": self.name, "type": self.kind.contract_name(), "required": self.is_required });

        if let FieldKind::Select(options) = self.kind {
            form["options"] = json!(options);
        }

        if self.is_localized {
            form["localized"] = json!(true);
        }

        if self.is_internal {
            form["internal"] = json!(true);
        }

        form
    }

    /// The JSON Schema fragment of this field's value, nullable when the field is optional.
    pub fn json_schema(&self) -> Value {
        let mut schema = self.kind.json_schema();

        if !self.is_required {
            allow_null(&mut schema);
        }

        schema
    }
}

impl FieldKind {
    fn contract_name(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Textarea => "textarea",
            Self::Integer => "integer",
            Self::Number => "number",
            Self::Boolean => "boolean",
            Self::Date => "date",
            Self::Moment => "moment",
            Self::Select(_) => "select",
        }
    }

    fn json_schema(self) -> Value {
        match self {
            Self::Text => json!({ "type": "string", "maxLength": TEXT_MAX_LENGTH }),
            Self::Textarea => json!({ "type": "string" }),
            Self::Integer => json!({ "type": "integer" }),
            Self::Number => json!({ "type": "number" }),
            Self::Boolean => json!({ "type": "boolean" }),
            Self::Date => json!({ "type": "string", "format": "date" }),
            Self::Moment => json!({ "type": "string", "format": "date-time" }),
            Self::Select(options) => json!({ "type": "string", "enum": options }),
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

    #[test]
    fn a_required_text_field_is_a_bounded_string() {
        let schema = Field::text("status").json_schema();

        assert_eq!(schema, json!({ "type": "string", "maxLength": 255 }));
    }

    #[test]
    fn an_optional_field_also_allows_null() {
        let schema = Field::integer("status").optional().json_schema();

        assert_eq!(schema, json!({ "type": ["integer", "null"] }));
    }

    #[test]
    fn an_optional_select_lists_null_among_its_options() {
        let schema = Field::select("status", &["draft", "live"]).optional().json_schema();

        assert_eq!(
            schema,
            json!({ "type": ["string", "null"], "enum": ["draft", "live", null] })
        );
    }
}
