//! Reads the body of a create into the values to store, or says what is wrong with it. A value
//! stays as written until its field reads it, since a parsed number no longer tells
//! 5.0000000000000000001 from 5.

use std::collections::BTreeMap;

use laravel::validation::InvalidInput;
use serde_json::value::RawValue;
use serde_json::{Map, Value};

use super::content_type::ContentType;
use super::refusal::Refusal;
use super::unique_json;
use super::value::{reread, stored_value, trimmed};

/// A create as sent: its locale and its data, the values not yet read.
#[derive(Debug)]
pub struct Submission<'a> {
    /// Trimmed, and `None` where blank or absent, which asks for the default.
    pub locale: Option<String>,
    data: BTreeMap<String, &'a RawValue>,
}

impl<'a> Submission<'a> {
    pub fn parse(body: &'a [u8]) -> Result<Self, Refusal> {
        let not_json = || Refusal::unprocessable("the body is not valid JSON");
        let text = std::str::from_utf8(body).map_err(|_| not_json())?;
        // Checks the syntax only, so a number no double holds is left for its field to refuse.
        let body: &RawValue = serde_json::from_str(text).map_err(|_| not_json())?;

        if holds_lone_surrogate(body.get()) {
            return Err(not_json());
        }

        let mut members = unique_json::members(body.get())
            .map_err(|_| Refusal::unprocessable("the body must be a JSON object, naming each member once"))?;
        let data = members
            .remove("data")
            .and_then(|data| unique_json::members(data.get()).ok())
            .ok_or_else(|| Refusal::unprocessable("data must be a JSON object, naming each field once"))?;
        let locale = members.remove("locale").map_or(Ok(None), locale_of)?;

        Ok(Self { locale, data })
    }

    /// Every field of the type by name, as it is to be stored.
    ///
    /// # Errors
    ///
    /// A key that is no field refuses the whole data before any value is read; otherwise every field
    /// at fault is named.
    pub fn values_for(&self, content_type: &ContentType) -> laravel::Result<Map<String, Value>> {
        let is_field = |key: &str| content_type.fields_with_title().any(|field| field.name == key);

        if let Some(key) = self.data.keys().find(|key| !is_field(key)) {
            let problem = format!("there is no field `{}`", key.escape_debug());

            return Err(Refusal::unprocessable(problem).into());
        }

        let mut values = Map::new();
        let mut errors = InvalidInput::new();

        for field in content_type.fields_with_title() {
            match stored_value(field, self.data.get(field.name).copied()) {
                Ok(value) => {
                    values.insert(field.name.to_owned(), value);
                }
                Err(problem) => {
                    errors.add(field.name, problem);
                }
            }
        }

        if !errors.is_empty() {
            return Err(errors.into());
        }

        Ok(values)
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
fn holds_lone_surrogate(json: &str) -> bool {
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
    fn a_value_nested_however_deep_is_a_fault_of_its_field() {
        let nested = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));

        assert_eq!(stored("notes", &nested), None);
    }
}
