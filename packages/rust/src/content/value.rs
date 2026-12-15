//! How a JSON value as written is read, for a `where` and for a write, and what a field stores
//! for one. A value is taken as written, since a parsed number no longer tells
//! 20.0000000000000000001 from 20.

use serde::Deserialize;
use serde_json::value::{RawValue, to_raw_value};
use serde_json::{Value, json};

use super::blocks;
use super::document;
use super::field::{Field, FieldKind};
use super::relation::read_id;
use super::temporal::{parse_day, parse_instant};

/// What the framework's `TrimStrings` strips from the ends of an input string.
pub fn trimmed(text: &str) -> &str {
    text.trim_matches(|character: char| character.is_whitespace() || character == '\0')
}

/// Reads one part of a JSON text that is already known to be well formed.
pub fn reread<'a, T: Deserialize<'a>>(written: &'a RawValue) -> Result<T, String> {
    serde_json::from_str(written.get()).map_err(|error| error.to_string())
}

/// The whole number a JSON number literal stands for, read from its digits: the nearest double
/// would take 20.0000000000000000001 for 20.
pub fn whole_number(written: &str) -> Option<i64> {
    let (mantissa, exponent) = written.split_once(['e', 'E']).unwrap_or((written, "0"));
    let unsigned = mantissa.strip_prefix('-').unwrap_or(mantissa);
    let (integral, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    let digits = [integral, fraction].concat();
    let digits = digits.trim_start_matches('0');

    // Zero whatever the exponent, even one too long to read.
    if digits.is_empty() {
        return Some(0);
    }

    let significant = digits.trim_end_matches('0');
    let trailing_zeros = (digits.len() - significant.len()) as i64;
    // Saturating: an exponent can be at either end of 64 bits.
    let zeros = exponent
        .parse::<i64>()
        .ok()?
        .saturating_add(trailing_zeros - fraction.len() as i64);

    // A negative count is a fraction; past 19 digits nothing fits 64 bits.
    let zeros = u32::try_from(zeros).ok()?;
    if significant.len() as u64 + u64::from(zeros) > 19 {
        return None;
    }

    let magnitude = significant.parse::<i128>().ok()? * 10_i128.pow(zeros);
    let signed = if mantissa.starts_with('-') {
        -magnitude
    } else {
        magnitude
    };

    i64::try_from(signed).ok()
}

pub fn not_a_date() -> String {
    "the value must be YYYY-MM-DD or an RFC 3339 date-time".to_owned()
}

/// Whether the field takes the value, which a declared default must.
pub fn takes(field: Field, value: &Value) -> bool {
    to_raw_value(value).is_ok_and(|written| stored_value(field, Some(&written)).is_ok_and(|stored| !stored.is_null()))
}

/// What a write asks of a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rules {
    Live,
    /// A draft's save, which does not ask `required`.
    Draft,
}

impl Rules {
    /// The field as these rules hold a value to it. A required boolean has no empty state.
    pub fn of(self, field: Field) -> Field {
        match (self, field.kind) {
            (Self::Live, _) | (Self::Draft, FieldKind::Boolean) => field,
            (Self::Draft, _) => field.optional(),
        }
    }
}

/// What the field stores for what a write that goes live sent, `None` being a field left out.
pub fn stored_value(field: Field, sent: Option<&RawValue>) -> Result<Value, String> {
    stored_value_as(field, sent, Rules::Live)
}

/// As [`stored_value`], under the rules given, which the fields of blocks are held to as well.
pub fn stored_value_as(field: Field, sent: Option<&RawValue>, rules: Rules) -> Result<Value, String> {
    let Some(written) = sent else {
        return match field.default {
            Some(default) => {
                let written = to_raw_value(&default.to_json()).map_err(|error| error.to_string())?;

                stored_value_as(field, Some(&written), rules)
            }
            None => no_value(field),
        };
    };

    if let Some(relation) = field.kind.relation() {
        return match relation.read(written)? {
            Value::Null => no_value(field),
            references => Ok(references),
        };
    }

    // An item's id, written as a relation's is.
    if field.kind.is_media() {
        return match written.get().as_bytes().first() {
            Some(b'n') => no_value(field),
            Some(b'"') if reread::<String>(written).is_ok_and(|text| trimmed(&text).is_empty()) => no_value(field),
            _ => read_id(written).map(Value::from),
        };
    }

    // A document is taken as written: nothing in it is trimmed. A blank string in its place is not.
    if let FieldKind::RichText(named) = field.kind {
        return match written.get().as_bytes().first() {
            Some(b'{') if named.is_empty() => document::read(written.get()),
            Some(b'{') => blocks::write(written.get(), named, rules),
            Some(b'n') => no_value(field),
            Some(b'"') if reread::<String>(written).is_ok_and(|text| trimmed(&text).is_empty()) => no_value(field),
            _ => Err(wrong_type()),
        };
    }

    // A list or an object is refused unread, however deep it goes.
    if written.get().starts_with(['[', '{']) {
        return Err(wrong_type());
    }

    let value: Value = reread(written).map_err(|_| "the number is out of range".to_owned())?;

    match (field.kind, value) {
        (_, Value::Null) => no_value(field),
        (kind, Value::String(text)) => match trimmed(&text) {
            "" => no_value(field),
            text => string_value(field, kind, text),
        },
        (FieldKind::Integer, Value::Number(_)) => integer_value(field, written.get()),
        // A whole number no double holds is rounded half to even, as the column would hold it.
        (FieldKind::Number, Value::Number(number)) => {
            let nearest = number.as_f64().ok_or_else(|| "the number is out of range".to_owned())?;

            within_bounds(field, nearest).map(|()| json!(nearest))
        }
        (FieldKind::Boolean, Value::Bool(value)) => Ok(value.into()),
        _ => Err(wrong_type()),
    }
}

/// A field with nothing to hold. A required boolean is a checkbox, which is never unanswered.
fn no_value(field: Field) -> Result<Value, String> {
    match (field.is_required, field.kind) {
        (false, _) => Ok(Value::Null),
        (true, FieldKind::Boolean) => Ok(false.into()),
        (true, _) => Err("a value is required".to_owned()),
    }
}

fn string_value(field: Field, kind: FieldKind, text: &str) -> Result<Value, String> {
    // PostgreSQL stores no NUL.
    if text.contains('\0') {
        return Err("the value holds a NUL character".to_owned());
    }

    match kind {
        FieldKind::Text if text.chars().count() > field.max_characters() => Err(format!(
            "the value is longer than {} characters",
            field.max_characters()
        )),
        FieldKind::Text | FieldKind::Textarea => Ok(text.into()),
        FieldKind::Select(options) if options.contains(&text) => Ok(text.into()),
        FieldKind::Select(_) => Err("the value is not one of the options".to_owned()),
        FieldKind::Date => parse_day(text).map(|day| day.to_string().into()).ok_or_else(not_a_date),
        FieldKind::Moment => {
            let second = parse_instant(text).ok_or_else(not_a_date)?.stored_second();

            second
                .map(|second| second.to_string().into())
                .ok_or_else(|| "the moment is past the last that can be stored".to_owned())
        }
        FieldKind::Integer
        | FieldKind::Number
        | FieldKind::Boolean
        | FieldKind::Relation(_)
        | FieldKind::Terms(_)
        | FieldKind::RichText(_)
        | FieldKind::Image(_)
        | FieldKind::File(_) => Err(wrong_type()),
    }
}

/// An integer is held to 32 bits, as the PHP package's column holds it, so that content moves
/// between the apps.
fn integer_value(field: Field, written: &str) -> Result<Value, String> {
    let number = whole_number(written)
        .and_then(|number| i32::try_from(number).ok())
        .ok_or_else(|| "the value must be a whole number of at most 32 bits".to_owned())?;

    within_bounds(field, number.into()).map(|()| number.into())
}

fn within_bounds(field: Field, number: f64) -> Result<(), String> {
    if let Some(minimum) = field.minimum.filter(|minimum| number < *minimum) {
        return Err(format!("the value must be at least {minimum}"));
    }

    if let Some(maximum) = field.maximum.filter(|maximum| number > *maximum) {
        return Err(format!("the value must be at most {maximum}"));
    }

    Ok(())
}

fn wrong_type() -> String {
    "the value is not of the field's type".to_owned()
}
