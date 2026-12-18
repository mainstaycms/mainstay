//! Reads the body of a create or an update into the values to store, or says what is wrong with it. A value
//! stays as written until its field reads it, since a parsed number no longer tells
//! 5.0000000000000000001 from 5.

use std::collections::BTreeMap;

use laravel::validation::InvalidInput;
use serde_json::value::RawValue;
use serde_json::{Map, Value};

use super::change::{Adding, Change};
use super::content_type::ContentType;
use super::field::Field;
use super::paths::route::is_slug;
use super::refusal::Refusal;
use super::unique_json;
use super::value::{Rules, reread, stored_value_as, trimmed};

/// A create or an update as sent: its locale and its data, the values not yet read.
#[derive(Debug)]
pub struct Submission<'a> {
    /// Trimmed, and `None` where blank or absent, which asks for the default.
    pub locale: Option<String>,
    data: BTreeMap<String, &'a RawValue>,
}

impl<'a> Submission<'a> {
    pub fn parse(body: &'a [u8]) -> Result<Self, Refusal> {
        Self::from_members(members_of(body)?)
    }

    /// As [`Submission::parse`], for a body whose members are already apart.
    pub fn from_members(mut members: BTreeMap<String, &'a RawValue>) -> Result<Self, Refusal> {
        let data = members
            .remove("data")
            .and_then(|data| unique_json::members(data.get()).ok())
            .ok_or_else(|| Refusal::unprocessable("data must be a JSON object, naming each field once"))?;
        let locale = members.remove("locale").map_or(Ok(None), locale_of)?;

        Ok(Self { locale, data })
    }

    /// Values a draft holds, to be judged again as a write judges them.
    pub fn holding(data: BTreeMap<String, &'a RawValue>) -> Self {
        Self { locale: None, data }
    }

    /// What a draft's save gives, by field name: read and checked as an update reads it, except
    /// that `required` is not asked, so a field left empty is null and never zero. A required
    /// boolean has no empty state, and is `false`.
    ///
    /// # Errors
    ///
    /// As [`Submission::values_for`].
    pub fn draft_values(&self, content_type: &ContentType) -> laravel::Result<Map<String, Value>> {
        self.refuse_unknown_keys(content_type)?;

        let given = content_type
            .all_fields()
            .filter(|field| self.data.contains_key(field.name))
            .map(|field| Rules::Draft.of(field));
        let mut values = Map::new();
        let mut errors = InvalidInput::new();

        self.read(content_type, given, Rules::Draft, &mut values, &mut errors);

        finished(values, errors)
    }

    /// Every field of the type by name, as a create stores it.
    ///
    /// # Errors
    ///
    /// A key that is no field refuses the whole data before any value is read; otherwise every field
    /// at fault is named.
    pub fn values_for(&self, content_type: &ContentType) -> laravel::Result<Map<String, Value>> {
        self.refuse_unknown_keys(content_type)?;

        let mut values = Map::new();
        let mut errors = InvalidInput::new();

        self.read(
            content_type,
            content_type.all_fields(),
            Rules::Live,
            &mut values,
            &mut errors,
        );

        finished(values, errors)
    }

    /// What an update writes: the fields given, read as a create reads them, and where it adds a
    /// translation, the localized fields it leaves out as a create would store them; where it writes
    /// a global for the first time, the shared ones too.
    ///
    /// # Errors
    ///
    /// As [`Submission::values_for`]; what is added also needs its required fields.
    pub fn change_for(&self, content_type: &ContentType, adding: Adding) -> laravel::Result<Change> {
        self.refuse_unknown_keys(content_type)?;

        let mut errors = InvalidInput::new();
        let change = self.read_change(content_type, adding, &mut errors);

        if errors.is_empty() {
            Ok(change)
        } else {
            Err(errors.into())
        }
    }

    /// The change itself, its faults added to `errors`, so that several can be judged before any
    /// is refused. Keys that are no field are not looked at.
    pub fn read_change(&self, content_type: &ContentType, adding: Adding, errors: &mut InvalidInput) -> Change {
        let is_given = |field: &Field| self.data.contains_key(field.name);
        let is_added = |field: &Field| match adding {
            Adding::Nothing => false,
            Adding::Translation => field.is_localized,
            Adding::Record => true,
        };
        let mut given = Map::new();
        let mut left_out = Map::new();

        self.read(
            content_type,
            content_type.all_fields().filter(is_given),
            Rules::Live,
            &mut given,
            errors,
        );
        self.read(
            content_type,
            content_type
                .all_fields()
                .filter(|field| is_added(field) && !is_given(field)),
            Rules::Live,
            &mut left_out,
            errors,
        );

        let stored_among = |is_localized: bool| -> Map<String, Value> {
            content_type
                .all_fields()
                .filter(|field| field.is_localized == is_localized && is_added(field))
                .filter_map(|field| {
                    let value = given.get(field.name).or_else(|| left_out.get(field.name))?;

                    Some((field.name.to_owned(), value.clone()))
                })
                .collect()
        };
        let new_translation = (adding != Adding::Nothing).then(|| stored_among(true));
        let new_record = (adding == Adding::Record).then(|| stored_among(false));

        Change {
            given,
            new_translation,
            new_record,
        }
    }

    fn refuse_unknown_keys(&self, content_type: &ContentType) -> Result<(), Refusal> {
        let is_field = |key: &str| content_type.all_fields().any(|field| field.name == key);

        match self.data.keys().find(|key| !is_field(key)) {
            Some(key) => Err(Refusal::unprocessable(format!(
                "there is no field `{}`",
                key.escape_debug()
            ))),
            None => Ok(()),
        }
    }

    /// Reads each field as sent, a field the data leaves out as a create would store it. A value
    /// that is a segment of the type's paths is held to being one.
    fn read(
        &self,
        content_type: &ContentType,
        fields: impl Iterator<Item = Field>,
        rules: Rules,
        values: &mut Map<String, Value>,
        errors: &mut InvalidInput,
    ) {
        for field in fields {
            let is_no_segment = |value: &Value| {
                content_type.is_in_path(field.name) && value.as_str().is_some_and(|text| !is_slug(text))
            };

            match stored_value_as(field, self.data.get(field.name).copied(), rules) {
                Ok(value) if is_no_segment(&value) => {
                    errors.add(field.name, "the value is not a lowercase slug");
                }
                Ok(value) => {
                    values.insert(field.name.to_owned(), value);
                }
                Err(problem) => {
                    errors.add(field.name, problem);
                }
            }
        }
    }
}

impl Submission<'_> {
    /// Whether a body names a locale to write in: a JSON object whose `locale` is not null, absent or
    /// blank. Whatever cannot be read as one names none, and is refused in its turn. `data` is not
    /// looked at.
    pub fn names_locale(body: &[u8]) -> bool {
        let Ok(members) = members_of(body) else { return false };

        match members.get("locale").map(|locale| reread::<Value>(locale)) {
            None | Some(Ok(Value::Null)) => false,
            Some(Ok(Value::String(locale))) => !trimmed(&locale).is_empty(),
            Some(_) => true,
        }
    }
}

/// The members of the body's object, each as written.
pub fn members_of(body: &[u8]) -> Result<BTreeMap<String, &RawValue>, Refusal> {
    let not_json = || Refusal::unprocessable("the body is not valid JSON");
    let text = std::str::from_utf8(body).map_err(|_| not_json())?;
    // Checks the syntax only, so a number no double holds is left for its field to refuse.
    let body: &RawValue = serde_json::from_str(text).map_err(|_| not_json())?;

    if holds_lone_surrogate(body.get()) {
        return Err(not_json());
    }

    unique_json::members(body.get())
        .map_err(|_| Refusal::unprocessable("the body must be a JSON object, naming each member once"))
}

fn finished(values: Map<String, Value>, errors: InvalidInput) -> laravel::Result<Map<String, Value>> {
    if errors.is_empty() {
        Ok(values)
    } else {
        Err(errors.into())
    }
}

fn locale_of(written: &RawValue) -> Result<Option<String>, Refusal> {
    match reread::<Value>(written) {
        Ok(Value::Null) => Ok(None),
        Ok(Value::String(locale)) => Ok(Some(trimmed(&locale).to_owned()).filter(|locale| !locale.is_empty())),
        _ => Err(Refusal::unprocessable("locale must be a string")),
    }
}

/// Whether a `\u` escape names half a surrogate pair without the other half. Such a string is no
/// text, and reading the syntax alone lets it by. `json` is well formed, so a backslash is only
/// ever the start of an escape.
pub fn holds_lone_surrogate(json: &str) -> bool {
    let mut escapes = json.split('\\').skip(1);

    while let Some(escape) = escapes.next() {
        match unicode_escape(escape) {
            // An escaped backslash splits into an empty piece and the text after it.
            None if escape.is_empty() => {
                escapes.next();
            }
            Some(0xD800..=0xDBFF) => {
                let is_followed_at_once = escape.len() == "uXXXX".len();
                let low = escapes.next().and_then(unicode_escape);

                if !is_followed_at_once || !matches!(low, Some(0xDC00..=0xDFFF)) {
                    return true;
                }
            }
            Some(0xDC00..=0xDFFF) => return true,
            _ => {}
        }
    }

    false
}

fn unicode_escape(escape: &str) -> Option<u16> {
    let digits = escape.strip_prefix('u')?.get(..4)?;

    u16::from_str_radix(digits, 16).ok()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::content::field::Field;

    fn sample() -> ContentType {
        ContentType::new("sample", "Sample", "samples").fields([
            Field::integer("count").optional().min(-5),
            Field::number("score").optional().max(10),
            Field::moment("at").optional(),
            Field::date("day").optional(),
            Field::textarea("notes").optional(),
            Field::boolean("flag"),
        ])
    }

    /// The stored value of `field` when it is sent as written, `None` when it is refused.
    fn stored(field: &str, written: &str) -> Option<Value> {
        let body = format!(r#"{{"data":{{"title":"t","{field}":{written}}}}}"#);
        let values = Submission::parse(body.as_bytes())
            .expect("the body parses")
            .values_for(&sample());

        values.ok().map(|mut values| values[field].take())
    }

    #[test]
    fn an_integer_is_whole_as_written_and_within_32_bits() {
        for (written, value) in [("5.0", 5), ("50e-1", 5), ("-0.0", 0), ("2147483647", i32::MAX)] {
            assert_eq!(stored("count", written), Some(value.into()), "{written}");
        }
        for written in [
            "5.5",
            "5.0000000000000000001",
            "1e-400",
            "1e400",
            "2147483648",
            "9223372036854775808",
            "-6",
        ] {
            assert_eq!(stored("count", written), None, "{written}");
        }
    }

    #[test]
    fn a_number_is_the_nearest_finite_double_and_is_bounded_as_that_double() {
        for (written, value) in [
            ("-9007199254740993", -9_007_199_254_740_992.0),
            ("0.30000000000000004", 0.300_000_000_000_000_04),
            ("1e-400", 0.0),
            ("10.0000000000000000001", 10.0),
            ("-99999999999999999999", -1e20),
        ] {
            assert_eq!(stored("score", written), Some(json!(value)), "{written}");
        }
        for written in ["1e400", "-1e400", "10.5", r#""5""#, "true", "[]", "{}"] {
            assert_eq!(stored("score", written), None, "{written}");
        }
    }

    #[test]
    fn a_moment_is_cut_to_the_second_and_ends_where_timestamps_do() {
        for (written, value) in [
            ("2026-02-01T08:30:00.999Z", "2026-02-01T08:30:00Z"),
            ("1969-12-31T23:59:59.9Z", "1969-12-31T23:59:59Z"),
            ("9999-12-30T22:00:00Z", "9999-12-30T22:00:00Z"),
        ] {
            assert_eq!(stored("at", &format!("\"{written}\"")), Some(value.into()), "{written}");
        }
        for written in [
            "9999-12-31T23:59:59-23:00",
            "9999-12-31T23:59:59Z",
            "9999-12-30T22:00:01Z",
            "2026-02-01 08:30:00",
        ] {
            assert_eq!(stored("at", &format!("\"{written}\"")), None, "{written}");
        }
        assert_eq!(stored("day", r#""9999-12-31""#), Some("9999-12-31".into()));
    }

    #[test]
    fn strings_are_trimmed_blank_ones_are_null_and_nul_is_refused_inside() {
        assert_eq!(stored("notes", r#"" a \n b \t""#), Some("a \n b".into()));
        assert_eq!(stored("notes", r#""\u0000 ""#), Some(Value::Null));
        assert_eq!(stored("count", r#""  ""#), Some(Value::Null));
        assert_eq!(stored("flag", r#""""#), Some(false.into()));
        assert_eq!(stored("notes", r#""a\u0000b""#), None);
    }

    #[test]
    fn a_lone_surrogate_is_not_json_wherever_it_is() {
        let refused = |body: &str| Submission::parse(body.as_bytes()).is_err();

        for string in [
            r"\ud800",
            r"\udc00",
            r"\ud800x",
            r"\ud800x\udc00",
            r"\ud800\n",
            r"\ud800\ud800",
            r"\ud800\\udc00",
        ] {
            assert!(refused(&format!(r#"{{"data":{{"title":"{string}"}}}}"#)), "{string}");
            assert!(refused(&format!(r#"{{"data":{{}},"other":["{string}"]}}"#)), "{string}");
        }
        for string in [r"😀", r"\\ud800", r"\\😀", r"a\\", r"A\n"] {
            assert!(!refused(&format!(r#"{{"data":{{"title":"{string}"}}}}"#)), "{string}");
        }
    }

    #[test]
    fn a_body_of_another_shape_is_refused() {
        let deep = format!(r#"{{"data":{}"#, "[".repeat(500_000));

        for body in [
            "",
            "[]",
            "null",
            "{}",
            r#"{"data":[]}"#,
            r#"{"data":null}"#,
            r#"{"data":{}} {}"#,
            r#"{"data":{},"data":{}}"#,
            r#"{"data":{"title":"a","title":"b"}}"#,
            r#"{"data":{},"locale":5}"#,
            r#"{"data":{},"locale":["nl"]}"#,
            &deep,
        ] {
            assert!(Submission::parse(body.as_bytes()).is_err(), "{:.40}", body);
        }
        assert!(Submission::parse(b"{\"data\":{\"title\":\"\xff\"}}").is_err());
    }

    #[test]
    fn a_body_names_a_locale_only_when_it_is_an_object_that_does() {
        for body in [
            r#"{"data":{},"locale":"nl"}"#,
            r#"{"locale":" nl "}"#,
            r#"{"data":{},"locale":5}"#,
            r#"{"data":{},"locale":["nl"]}"#,
            r#"{"locale":"de"}"#,
        ] {
            assert!(Submission::names_locale(body.as_bytes()), "{body}");
        }
        for body in [
            "",
            "{not json",
            "[]",
            "null",
            "{}",
            r#"{"data":{}}"#,
            r#"{"data":{},"locale":null}"#,
            r#"{"data":{},"locale":" \t"}"#,
            r#"{"data":5,"locale":""}"#,
            r#"{"locale":"nl","locale":"nl"}"#,
            r#"{"locale":"\ud800"}"#,
        ] {
            assert!(!Submission::names_locale(body.as_bytes()), "{body}");
        }
        assert!(!Submission::names_locale(b"{\"locale\":\"n\xffl\"}"));

        let deep = format!(r#"{{"locale":"nl","x":{}{}}}"#, "[".repeat(600), "]".repeat(600));
        assert!(Submission::names_locale(deep.as_bytes()));
    }

    fn change_of(body: &str, adding: Adding) -> laravel::Result<Change> {
        let content_type = ContentType::new("memo", "Memo", "memos").fields([
            Field::text("tag").localized().default("none"),
            Field::integer("rank").optional(),
        ]);

        Submission::parse(body.as_bytes())
            .expect("the body parses")
            .change_for(&content_type, adding)
    }

    #[test]
    fn an_update_holds_the_fields_given_and_no_other() {
        let change = change_of(r#"{"data":{"rank":null}}"#, Adding::Nothing).expect("a change");

        assert_eq!(Value::Object(change.given), json!({ "rank": null }));
        assert!(change.new_translation.is_none());
    }

    #[test]
    fn a_translation_added_takes_what_is_given_then_the_defaults_and_needs_a_title() {
        let change = change_of(r#"{"data":{"title":"Hallo"}}"#, Adding::Translation).expect("a change");

        assert_eq!(
            Value::Object(change.new_translation.expect("a translation")),
            json!({ "title": "Hallo", "content": null, "tag": "none" })
        );
        assert!(change_of(r#"{"data":{"tag":"x"}}"#, Adding::Translation).is_err());
        assert!(change_of(r#"{"data":{"tag":"x"}}"#, Adding::Nothing).is_ok());
    }

    #[test]
    fn a_global_written_first_takes_every_field_and_one_written_in_a_locale_only_the_localized_ones() {
        let global = ContentType::global("banner", "Banner").fields([
            Field::text("heading").localized(),
            Field::text("code"),
            Field::integer("rank").optional().default(3),
        ]);
        let change = |body: &str, adding| {
            Submission::parse(body.as_bytes())
                .expect("the body parses")
                .change_for(&global, adding)
        };

        let first = change(r#"{"data":{"heading":"Hi","code":"c"}}"#, Adding::Record).expect("a change");
        assert_eq!(
            Value::Object(first.new_record.expect("a record")),
            json!({ "code": "c", "rank": 3 })
        );
        assert_eq!(
            Value::Object(first.new_translation.expect("a translation")),
            json!({ "heading": "Hi" })
        );
        assert!(change(r#"{"data":{"heading":"Hi"}}"#, Adding::Record).is_err());

        let another = change(r#"{"data":{"heading":"Hi"}}"#, Adding::Translation).expect("a change");
        assert!(another.new_record.is_none());
        assert!(another.new_translation.is_some());
    }

    #[test]
    fn a_value_nested_however_deep_is_a_fault_of_its_field() {
        let nested = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));

        assert_eq!(stored("notes", &nested), None);
    }
}
