use serde_json::{Value, json};

use super::content_type::ContentType;
use super::readable::Audience;
use super::relation::Relation;
use super::schema::{self, DOCUMENT, FILE, IMAGE};

pub const TITLE_FIELD_NAME: &str = "title";

pub const CONTENT_FIELD_NAME: &str = "content";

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
    Relation(Relation),
    /// A list of one taxonomy's terms: a list relation to it, kept in rows of its own.
    Terms(Relation),
    /// A ProseMirror document, stored as JSON (`document.rs`), holding the blocks named among its
    /// text where it names any (`blocks/`).
    RichText(&'static [&'static str]),
    /// The id of an image of the library, shown at these sizes: `[width]` or `[width, height]`.
    Image(&'static [(&'static str, &'static [u32])]),
    /// The id of a document of the library of one of these extensions, of any where none is named.
    File(&'static [&'static str]),
}

/// One field of a content type. It is required and shared by every locale unless said otherwise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Field {
    pub name: &'static str,
    pub kind: FieldKind,
    pub is_required: bool,
    pub is_localized: bool,
    /// Shown only to a caller who may edit the type.
    pub is_internal: bool,
    /// The least a create takes, on a number.
    pub minimum: Option<f64>,
    /// The most a create takes: a number's value, or a text's characters.
    pub maximum: Option<f64>,
    /// What a create stores where the field is left out.
    pub default: Option<DefaultValue>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DefaultValue {
    Text(&'static str),
    Integer(i32),
    Number(f64),
    Boolean(bool),
}

impl DefaultValue {
    pub fn to_json(self) -> Value {
        match self {
            Self::Text(text) => json!(text),
            Self::Integer(number) => json!(number),
            Self::Number(number) => json!(number),
            Self::Boolean(value) => json!(value),
        }
    }
}

impl From<&'static str> for DefaultValue {
    fn from(text: &'static str) -> Self {
        Self::Text(text)
    }
}

impl From<i32> for DefaultValue {
    fn from(number: i32) -> Self {
        Self::Integer(number)
    }
}

impl From<f64> for DefaultValue {
    fn from(number: f64) -> Self {
        Self::Number(number)
    }
}

impl From<bool> for DefaultValue {
    fn from(value: bool) -> Self {
        Self::Boolean(value)
    }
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

    pub fn rich_text(name: &'static str) -> Self {
        Self::new(name, FieldKind::RichText(&[]))
    }

    pub fn image(name: &'static str, sizes: &'static [(&'static str, &'static [u32])]) -> Self {
        Self::new(name, FieldKind::Image(sizes))
    }

    pub fn file(name: &'static str, accept: &'static [&'static str]) -> Self {
        Self::new(name, FieldKind::File(accept))
    }

    /// One target of the entry types named.
    pub fn relation(name: &'static str, to: &'static [&'static str]) -> Self {
        Self::new(name, FieldKind::Relation(Relation { to, is_many: false }))
    }

    /// A list of targets of the entry types named.
    pub fn relation_list(name: &'static str, to: &'static [&'static str]) -> Self {
        Self::new(name, FieldKind::Relation(Relation { to, is_many: true }))
    }

    /// A list of the terms of one taxonomy.
    pub fn terms(name: &'static str, of: &'static str) -> Self {
        // Declarations are made once, as the app boots.
        let to = vec![of].leak();

        Self::new(name, FieldKind::Terms(Relation { to, is_many: true }))
    }

    /// The implicit first field of every type, translated per locale as PHP's is.
    pub fn title() -> Self {
        Self::text(TITLE_FIELD_NAME).localized()
    }

    /// The implicit second field of every entry type, holding the blocks the type names.
    pub fn content(blocks: &'static [&'static str]) -> Self {
        Self::new(CONTENT_FIELD_NAME, FieldKind::RichText(blocks))
            .optional()
            .localized()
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

    pub fn min(self, minimum: impl Into<f64>) -> Self {
        Self {
            minimum: Some(minimum.into()),
            ..self
        }
    }

    pub fn max(self, maximum: impl Into<f64>) -> Self {
        Self {
            maximum: Some(maximum.into()),
            ..self
        }
    }

    pub fn default(self, value: impl Into<DefaultValue>) -> Self {
        Self {
            default: Some(value.into()),
            ..self
        }
    }

    /// Whether its value is a column of the type's tables, as every field's but a terms field's is.
    pub fn is_column(&self) -> bool {
        !matches!(self.kind, FieldKind::Terms(_))
    }

    /// The most characters a text holds.
    pub fn max_characters(&self) -> usize {
        self.maximum.map_or(TEXT_MAX_LENGTH, |maximum| maximum as usize)
    }

    fn new(name: &'static str, kind: FieldKind) -> Self {
        Self {
            name,
            kind,
            is_required: true,
            is_localized: false,
            is_internal: false,
            minimum: None,
            maximum: None,
            default: None,
        }
    }

    /// The field as the contract's type format writes it.
    pub fn contract_form(&self) -> Value {
        let mut form = json!({ "name": self.name, "type": self.kind.contract_name(), "required": self.is_required });

        if let FieldKind::Select(options) = self.kind {
            form["options"] = json!(options);
        }

        match self.kind {
            FieldKind::Relation(relation) => {
                form["to"] = json!(relation.to);
                form["many"] = json!(relation.is_many);
            }
            FieldKind::Terms(terms) => form["of"] = json!(terms.to[0]),
            FieldKind::Image(sizes) => {
                form["sizes"] = sizes
                    .iter()
                    .map(|(name, dimensions)| ((*name).to_owned(), json!(dimensions)))
                    .collect::<serde_json::Map<String, Value>>()
                    .into();
            }
            FieldKind::File(accept) if !accept.is_empty() => form["accept"] = json!(accept),
            _ => {}
        }

        if self.is_localized {
            form["localized"] = json!(true);
        }

        if self.is_internal {
            form["internal"] = json!(true);
        }

        if let Some(minimum) = self.minimum {
            form["min"] = bound(minimum);
        }

        if let Some(maximum) = self.maximum {
            form["max"] = bound(maximum);
        }

        if let Some(default) = self.default {
            form["default"] = default.to_json();
        }

        form
    }

    /// The JSON Schema fragment of what a write may give this field, `input` in a type's description;
    /// nullable when the field is optional.
    pub fn input_schema(&self, audience: Audience) -> Value {
        let mut schema = self.kind.json_schema(audience);

        // A relation says for itself which of its forms take null.
        if self.kind.relation().is_some() {
            return schema;
        }

        match self.kind {
            FieldKind::Text => schema["maxLength"] = json!(self.max_characters()),
            FieldKind::Integer | FieldKind::Number => {
                if let Some(minimum) = self.minimum {
                    schema["minimum"] = bound(minimum);
                }
                if let Some(maximum) = self.maximum {
                    schema["maximum"] = bound(maximum);
                }
            }
            _ => {}
        }

        // As PHP's: no item chosen is null, required or not.
        if !self.is_required || self.kind.is_media() {
            allow_null(&mut schema);
        }

        schema
    }

    /// The JSON Schema fragment of what a read hands out for this field: what `input_schema` takes,
    /// beside the payloads of the targets and the media a read puts in place of their ids.
    pub fn payload_schema(&self, audience: Audience) -> Value {
        match self.kind {
            FieldKind::Relation(relation) | FieldKind::Terms(relation) => {
                relation_schema(relation, audience, Embeds::Readable)
            }
            // A stored value that is no document reads as null, a required field's too.
            FieldKind::RichText(_) => json!({ "anyOf": [schema::reference_to(DOCUMENT), { "type": "null" }] }),
            FieldKind::Image(_) => json!({ "anyOf": [schema::reference_to(IMAGE), self.input_schema(audience)] }),
            FieldKind::File(_) => json!({ "anyOf": [schema::reference_to(FILE), self.input_schema(audience)] }),
            _ => self.input_schema(audience),
        }
    }
}

impl FieldKind {
    /// What the field points at, where it holds references to entries: a relation, or terms.
    pub fn relation(self) -> Option<Relation> {
        match self {
            Self::Relation(relation) | Self::Terms(relation) => Some(relation),
            _ => None,
        }
    }

    /// Whether it holds an item of the media library.
    pub fn is_media(self) -> bool {
        matches!(self, Self::Image(_) | Self::File(_))
    }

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
            Self::Relation(_) => "relation",
            Self::Terms(_) => "terms",
            Self::RichText(_) => "richText",
            Self::Image(_) => "image",
            Self::File(_) => "file",
        }
    }

    fn json_schema(self, audience: Audience) -> Value {
        match self {
            Self::Text | Self::Textarea => json!({ "type": "string" }),
            Self::Integer | Self::Image(_) | Self::File(_) => json!({ "type": "integer" }),
            Self::Number => json!({ "type": "number" }),
            Self::Boolean => json!({ "type": "boolean" }),
            Self::Date => json!({ "type": "string", "format": "date" }),
            Self::Moment => json!({ "type": "string", "format": "date-time" }),
            Self::Select(options) => json!({ "type": "string", "enum": options }),
            Self::RichText(_) => document_schema(json!({ "type": "array" })),
            Self::Relation(relation) | Self::Terms(relation) => relation_schema(relation, audience, Embeds::Nothing),
        }
    }
}

/// The root of a rich text document, its nodes described by `nodes`: the contract's to describe.
pub fn document_schema(nodes: Value) -> Value {
    json!({
        "type": "object",
        "properties": { "type": { "const": "doc" }, "content": nodes },
        "required": ["type", "content"],
    })
}

/// What a relation's schema holds beside the references.
#[derive(Clone, Copy)]
enum Embeds {
    Nothing,
    /// The payloads of the targets the caller may read.
    Readable,
}

fn relation_schema(relation: Relation, audience: Audience, embeds: Embeds) -> Value {
    let reference = reference_schema(relation, audience);
    let payloads: Vec<Value> = match embeds {
        Embeds::Nothing => Vec::new(),
        Embeds::Readable => readable_targets(relation, audience)
            .map(|target| schema::reference_to(target.handle))
            .collect(),
    };
    let mut forms = vec![reference];
    forms.extend(payloads);
    let is_reference_alone = forms.len() == 1;

    if relation.is_many {
        let item = if is_reference_alone {
            forms.remove(0)
        } else {
            json!({ "anyOf": forms })
        };

        return json!({ "type": "array", "items": item });
    }

    if is_reference_alone {
        let mut reference = forms.remove(0);
        allow_null(&mut reference);
        return reference;
    }

    forms.push(json!({ "type": "null" }));
    json!({ "anyOf": forms })
}

/// How a reference is written: the target's id, or its type and id where there are several types.
/// The types are named only to a caller who may read every one, since naming them tells it of the
/// others; to anyone else the type is any string.
fn reference_schema(relation: Relation, audience: Audience) -> Value {
    if relation.to.len() == 1 {
        return json!({ "type": "integer" });
    }

    let names_every_target = readable_targets(relation, audience).count() == relation.to.len();
    let type_of_reference = if names_every_target {
        json!({ "enum": relation.to })
    } else {
        json!({ "type": "string" })
    };

    json!({
        "type": "object",
        "properties": { "type": type_of_reference, "id": { "type": "integer" } },
        "required": ["type", "id"],
        "additionalProperties": false,
    })
}

fn readable_targets(relation: Relation, audience: Audience) -> impl Iterator<Item = &'static ContentType> {
    relation
        .to
        .iter()
        .filter_map(|handle| super::types().iter().find(|declared| declared.handle == *handle))
        .filter(move |target| audience.reads(target))
}

/// A whole bound is written without a point, as the seed file writes it.
fn bound(number: f64) -> Value {
    if number.fract() == 0.0 {
        json!(number as i64)
    } else {
        json!(number)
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
        let schema = Field::text("status").input_schema(Audience::Token);

        assert_eq!(schema, json!({ "type": "string", "maxLength": 255 }));
    }

    #[test]
    fn constraints_are_described_and_written_to_the_contract_form() {
        let score = Field::number("score").min(-1.5).max(10).default(2.5);

        assert_eq!(
            score.input_schema(Audience::Token),
            json!({ "type": "number", "minimum": -1.5, "maximum": 10 })
        );
        assert_eq!(
            score.contract_form(),
            json!({ "name": "score", "type": "number", "required": true, "min": -1.5, "max": 10, "default": 2.5 })
        );
        assert_eq!(
            Field::text("code").max(8).input_schema(Audience::Token),
            json!({ "type": "string", "maxLength": 8 })
        );
    }

    #[test]
    fn an_optional_field_also_allows_null() {
        let schema = Field::integer("status").optional().input_schema(Audience::Token);

        assert_eq!(schema, json!({ "type": ["integer", "null"] }));
    }

    #[test]
    fn an_optional_select_lists_null_among_its_options() {
        let schema = Field::select("status", &["draft", "live"])
            .optional()
            .input_schema(Audience::Token);

        assert_eq!(
            schema,
            json!({ "type": ["string", "null"], "enum": ["draft", "live", null] })
        );
    }
}
