//! Reads the `where` query value into the tests an entry must pass, all of them. A key resolves
//! only to a column the caller may see, and a value only to one of that column's own type.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use laravel::db::Value;
use serde::Deserialize;
use serde_json::Value as Json;
use serde_json::value::RawValue;

use super::column::ListingColumn;
use super::field::FieldKind;
use super::readable::Readable;
use super::refusal::Refusal;
use super::temporal::{parse_day, parse_instant};
use super::unique_json;

// The contract's limits. They keep one request within the parameters and expression depth every
// database takes in a statement.
pub const LONGEST_WHERE_BYTES: usize = 16 * 1024;
/// One operator on one key is one condition.
pub const MOST_CONDITIONS: usize = 100;
/// Every single value and list element, nulls included.
pub const MOST_VALUES: usize = 1000;

/// What PHP's `trim` strips, which is what makes a stored text read as null.
const BLANK_CHARACTERS: [char; 6] = [' ', '\t', '\n', '\r', '\0', '\u{b}'];

#[derive(Debug)]
pub struct Filter {
    pub column: ListingColumn,
    pub test: Test,
}

#[derive(Debug, PartialEq)]
pub enum Test {
    Compare(Comparison, Value<'static>),
    IsNull,
    IsNotNull,
    In {
        values: Vec<Value<'static>>,
        or_null: bool,
    },
    /// Not null, and none of these.
    NotIn(Vec<Value<'static>>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Comparison {
    Equal,
    NotEqual,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
}

/// What a value as sent stands for on one column.
enum Operand {
    Null,
    Exactly(Value<'static>),
    /// Between this and the next value the column can store, so no entry holds it: a fraction of a
    /// second, or a whole number that no double is.
    JustAfter(Value<'static>),
}

/// `raw` is the query value, URL-decoded. Its ends are stripped as the framework strips `sort`'s.
pub fn parse_where(raw: Option<&str>, readable: Readable) -> Result<Vec<Filter>, Refusal> {
    let text = raw
        .unwrap_or_default()
        .trim_matches(|character: char| character.is_whitespace() || character == '\0');

    if text.is_empty() {
        return Ok(Vec::new());
    }

    let mut filters = Vec::new();
    let mut conditions = 0;
    let mut values = 0;

    for (name, condition) in members(text)? {
        let column = ListingColumn::named(&name, readable)
            .ok_or_else(|| Refusal::unprocessable(format!("cannot filter by `{}`", name.escape_debug())))?;

        for (operator, operand) in operators(&name, condition)? {
            conditions += 1;

            if conditions > MOST_CONDITIONS {
                return Err(Refusal::unprocessable(format!(
                    "where holds more than {MOST_CONDITIONS} conditions"
                )));
            }

            values += list(operand).map_or(1, |items| items.len());

            if values > MOST_VALUES {
                return Err(Refusal::unprocessable(format!(
                    "where holds more than {MOST_VALUES} values"
                )));
            }

            let test = test_of(column, &operator, operand)
                .map_err(|problem| Refusal::unprocessable(format!("where `{}`: {problem}", name.escape_debug())))?;
            filters.extend(test.map(|test| Filter { column, test }));
        }
    }

    Ok(filters)
}

/// Each condition stays as written: a parsed number no longer tells 20.0000000000000000001 from 20.
fn members(text: &str) -> Result<BTreeMap<String, &RawValue>, Refusal> {
    if text.len() > LONGEST_WHERE_BYTES {
        return Err(Refusal::unprocessable(format!(
            "where is longer than {LONGEST_WHERE_BYTES} bytes"
        )));
    }

    let invalid = |error| Refusal::unprocessable(format!("where is not valid JSON: {error}"));

    // Parsed whole first, which bounds the nesting and refuses a member named twice at any depth.
    if !unique_json::parse(text).map_err(invalid)?.is_object() {
        return Err(Refusal::unprocessable("where must be a JSON object"));
    }

    serde_json::from_str(text).map_err(invalid)
}

/// A condition that is a bare value is shorthand for `=`.
fn operators<'a>(name: &str, condition: &'a RawValue) -> Result<Vec<(String, &'a RawValue)>, Refusal> {
    let refused = |problem: String| Refusal::unprocessable(format!("where `{}`: {problem}", name.escape_debug()));

    match condition.get().as_bytes().first() {
        Some(b'[') => Err(refused("a list is written {\"in\": [...]}".to_owned())),
        Some(b'{') => {
            let operators: BTreeMap<String, &RawValue> = reread(condition).map_err(refused)?;

            if operators.is_empty() {
                return Err(refused("there is no operator".to_owned()));
            }

            Ok(operators.into_iter().collect())
        }
        _ => Ok(vec![("=".to_owned(), condition)]),
    }
}

/// Reads one part of a `where` that has already parsed whole.
fn reread<'a, T: Deserialize<'a>>(written: &'a RawValue) -> Result<T, String> {
    serde_json::from_str(written.get()).map_err(|error| error.to_string())
}

/// `None` for a test every entry passes.
fn test_of(column: ListingColumn, operator: &str, sent: &RawValue) -> Result<Option<Test>, String> {
    let comparison = match operator {
        "in" => return Ok(Some(one_of(column, sent)?)),
        "not_in" => return none_of(column, sent),
        "=" => Comparison::Equal,
        "!=" => Comparison::NotEqual,
        "<" => Comparison::Less,
        "<=" => Comparison::LessOrEqual,
        ">" => Comparison::Greater,
        ">=" => Comparison::GreaterOrEqual,
        _ => return Err(format!("there is no operator `{}`", operator.escape_debug())),
    };

    compared(column, comparison, sent).map(Some)
}

fn compared(column: ListingColumn, comparison: Comparison, sent: &RawValue) -> Result<Test, String> {
    use Comparison::{Equal, Greater, GreaterOrEqual, Less, LessOrEqual, NotEqual};

    let is_ordering = !matches!(comparison, Equal | NotEqual);
    let against_null = || "null can't be ordered against".to_owned();

    // Judged as sent: on a required field `null` would otherwise pass as the field's empty value.
    if is_ordering && sent.get() == "null" {
        return Err(against_null());
    }

    Ok(match (operand(column, sent)?, comparison) {
        (Operand::Null, Equal) => Test::IsNull,
        (Operand::Null, NotEqual) => Test::IsNotNull,
        (Operand::Null, _) => return Err(against_null()),
        (Operand::Exactly(value), _) => Test::Compare(comparison, value),
        (Operand::JustAfter(_), Equal) => Test::In {
            values: Vec::new(),
            or_null: false,
        },
        (Operand::JustAfter(_), NotEqual) => Test::IsNotNull,
        (Operand::JustAfter(below), Less | LessOrEqual) => Test::Compare(LessOrEqual, below),
        (Operand::JustAfter(below), Greater | GreaterOrEqual) => Test::Compare(Greater, below),
    })
}

fn one_of(column: ListingColumn, sent: &RawValue) -> Result<Test, String> {
    let mut values = Vec::new();
    let mut or_null = false;

    for item in list(sent)? {
        match operand(column, item)? {
            Operand::Null => or_null = true,
            Operand::Exactly(value) => values.push(value),
            Operand::JustAfter(_) => {}
        }
    }

    Ok(Test::In { values, or_null })
}

/// An empty list excludes nothing, null included; any other leaves null out.
fn none_of(column: ListingColumn, sent: &RawValue) -> Result<Option<Test>, String> {
    let items = list(sent)?;
    let mut values = Vec::new();

    for &item in &items {
        if let Operand::Exactly(value) = operand(column, item)? {
            values.push(value);
        }
    }

    Ok((!items.is_empty()).then_some(Test::NotIn(values)))
}

fn list(sent: &RawValue) -> Result<Vec<&RawValue>, String> {
    reread(sent).map_err(|_| "the operand must be a list".to_owned())
}

fn operand(column: ListingColumn, written: &RawValue) -> Result<Operand, String> {
    let exactly = |value| Ok(Operand::Exactly(value));

    match (column.kind(), &reread::<Json>(written)?) {
        (_, Json::Null) => Ok(column.empty_value().map_or(Operand::Null, Operand::Exactly)),
        (FieldKind::Integer, Json::Number(_)) => whole_number(written.get())
            .map(|number| Operand::Exactly(number.into()))
            .ok_or_else(|| "the value must be a whole number of at most 64 bits".to_owned()),
        (FieldKind::Number, Json::Number(number)) => {
            double_operand(number).ok_or_else(|| "the value is out of range".to_owned())
        }
        (FieldKind::Boolean, Json::Bool(value)) => exactly((*value).into()),
        (FieldKind::Text | FieldKind::Textarea | FieldKind::Select(_), Json::String(text)) => {
            text_operand(column, text)
        }
        (FieldKind::Date, Json::String(text)) => parse_day(text)
            .map(|day| Operand::Exactly(day.into()))
            .ok_or_else(not_a_date),
        (FieldKind::Moment, Json::String(text)) => {
            let instant = parse_instant(text).ok_or_else(not_a_date)?;
            let second = instant.second.into();

            Ok(if instant.is_after_second {
                Operand::JustAfter(second)
            } else {
                Operand::Exactly(second)
            })
        }
        _ => Err("the value is not of the field's type".to_owned()),
    }
}

fn not_a_date() -> String {
    "the value must be YYYY-MM-DD or an RFC 3339 date-time".to_owned()
}

/// The whole number a JSON number literal stands for, read from its digits: the nearest double
/// would take 20.0000000000000000001 for 20.
fn whole_number(written: &str) -> Option<i64> {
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

/// A number written with a point or exponent is the nearest double. A whole number is compared as
/// written, which past 2^53 can fall between two doubles.
fn double_operand(number: &serde_json::Number) -> Option<Operand> {
    let nearest = number.as_f64()?;
    let Some(whole) = number.as_i128() else {
        return Some(Operand::Exactly(nearest.into()));
    };

    // The cast is exact: the double nearest a 64-bit number is a whole number far inside i128.
    Some(match (nearest as i128).cmp(&whole) {
        Ordering::Equal => Operand::Exactly(nearest.into()),
        Ordering::Less => Operand::JustAfter(nearest.into()),
        Ordering::Greater => Operand::JustAfter(nearest.next_down().into()),
    })
}

/// A blank string means what a stored one reads as: null where the field is optional, and the
/// empty string on a required text.
fn text_operand(column: ListingColumn, text: &str) -> Result<Operand, String> {
    if text.chars().all(|character| BLANK_CHARACTERS.contains(&character)) {
        if column.is_nullable() {
            return Ok(Operand::Null);
        }

        if let Some(empty) = column.empty_value() {
            return Ok(Operand::Exactly(empty));
        }
    }

    // PostgreSQL stores no NUL and fails a query that binds one.
    if text.contains('\0') {
        return Err("the value holds a NUL character".to_owned());
    }

    Ok(Operand::Exactly(text.to_owned().into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::content_type::ContentType;
    use crate::content::field::Field;

    fn article() -> ContentType {
        ContentType::new("article", "Article", "articles").fields([
            Field::integer("views"),
            Field::number("rating").optional(),
            Field::boolean("featured"),
            Field::text("blurb").optional(),
            Field::textarea("body"),
            Field::date("publishedOn").optional(),
            Field::moment("publishedAt").optional(),
            Field::select("status", &["draft", "live"]),
            Field::integer("budget").internal(),
        ])
    }

    fn parse(text: &str) -> Result<Vec<Filter>, Refusal> {
        parse_where(Some(text), Readable::new(&article(), false))
    }

    fn tests_of(text: &str) -> Vec<Test> {
        parse(text)
            .expect("the where parses")
            .into_iter()
            .map(|filter| filter.test)
            .collect()
    }

    fn assert_refused(cases: &[&str]) {
        for text in cases {
            assert!(parse(text).is_err(), "where={text}");
        }
    }

    #[test]
    fn a_value_of_another_json_type_is_refused() {
        assert_refused(&[
            r#"{"views":"20"}"#,
            r#"{"views":true}"#,
            r#"{"id":"101"}"#,
            r#"{"id":true}"#,
            r#"{"rating":"1.5"}"#,
            r#"{"featured":0}"#,
            r#"{"featured":"no"}"#,
            r#"{"title":1}"#,
            r#"{"body":false}"#,
            r#"{"status":0}"#,
            r#"{"publishedOn":20260305}"#,
            r#"{"publishedAt":0}"#,
            r#"{"createdAt":true}"#,
            r#"{"views":{"in":[1,"2"]}}"#,
            r#"{"views":{"not_in":["2"]}}"#,
            r#"{"views":{"in":20}}"#,
            r#"{"views":{"in":null}}"#,
            r#"{"views":{"not_in":{"a":1}}}"#,
        ]);
    }

    #[test]
    fn a_date_in_another_form_is_refused() {
        assert_refused(&[
            r#"{"publishedOn":"2026-3-5"}"#,
            r#"{"publishedOn":"2026-02-30"}"#,
            r#"{"publishedOn":"tomorrow"}"#,
            r#"{"publishedOn":""}"#,
            r#"{"publishedAt":"2026-02-01 08:30:00"}"#,
            r#"{"publishedAt":"2026-02-01T08:30:00"}"#,
            r#"{"createdAt":"2026-02-01T08:30:00+25:00"}"#,
            r#"{"updatedAt":{"in":["0000-00-00"]}}"#,
        ]);
    }

    #[test]
    fn a_whole_number_is_taken_exactly_or_not_at_all() {
        assert_eq!(
            tests_of(r#"{"views":2e1}"#),
            [Test::Compare(Comparison::Equal, 20_i64.into())]
        );
        assert_eq!(
            tests_of(r#"{"id":9223372036854775807}"#),
            [Test::Compare(Comparison::Equal, i64::MAX.into())]
        );
        assert_refused(&[
            r#"{"views":10.5}"#,
            r#"{"views":{"<":10.5}}"#,
            r#"{"id":1.5}"#,
            r#"{"id":9223372036854775808}"#,
            r#"{"id":-9223372036854775809}"#,
            r#"{"views":1e19}"#,
            r#"{"views":1e400}"#,
            r#"{"rating":1e400}"#,
        ]);
    }

    #[test]
    fn the_number_as_written_decides_whether_it_is_whole() {
        for (written, whole) in [
            ("20.0", 20),
            ("2e1", 20),
            ("200e-1", 20),
            ("0.2E+2", 20),
            ("2000000000000000000000e-20", 20),
            ("-0.0", 0),
            ("0e0", 0),
            ("0e99999999999999999999", 0),
            ("-9223372036854775808.0", i64::MIN),
            ("92233720368547758070e-1", i64::MAX),
        ] {
            let equals = |number: i64| Test::Compare(Comparison::Equal, number.into());

            assert_eq!(
                tests_of(&format!(r#"{{"views":{written}}}"#)),
                [equals(whole)],
                "{written}"
            );
            assert_eq!(
                tests_of(&format!(r#"{{"id":{written}}}"#)),
                [equals(whole)],
                "{written}"
            );
        }

        let long_fraction = format!("20.{}1", "0".repeat(10_000));
        let long_exponent = format!("1e-{}", "9".repeat(10_000));
        for written in [
            "20.0000000000000000001",
            "101.000000000000000001",
            "1e-400",
            "-1e-400",
            "1e-99999",
            "1e-9223372036854775808",
            "9223372036854775808.0",
            &long_fraction,
            &long_exponent,
        ] {
            for operator in ["=", "!=", "<", "<=", ">", ">="] {
                assert_refused(&[&format!(r#"{{"views":{{"{operator}":{written}}}}}"#)]);
            }
            for operator in ["in", "not_in"] {
                assert_refused(&[&format!(r#"{{"id":{{"{operator}":[1,{written}]}}}}"#)]);
            }
        }

        assert_eq!(
            tests_of(r#"{"rating":1e-400}"#),
            [Test::Compare(Comparison::Equal, 0_f64.into())]
        );
    }

    #[test]
    fn a_whole_number_between_two_doubles_is_not_rounded() {
        let test_of = |operand: &str| tests_of(&format!(r#"{{"rating":{{"<":{operand}}}}}"#));
        let below = |double: f64| [Test::Compare(Comparison::LessOrEqual, double.into())];
        let exactly = |double: f64| [Test::Compare(Comparison::Less, double.into())];
        let two_to_53 = 9_007_199_254_740_992.0_f64;

        assert_eq!(test_of("9007199254740993"), below(two_to_53));
        assert_eq!(test_of("-9007199254740993"), below(-two_to_53 - 2.0));
        assert_eq!(
            test_of("18446744073709551615"),
            below(18_446_744_073_709_551_616.0_f64.next_down())
        );
        assert_eq!(test_of("-9223372036854775808"), exactly(-9_223_372_036_854_775_808.0));
        assert_eq!(test_of("9007199254740993.0"), exactly(two_to_53));
        assert_eq!(test_of("9007199254740993e0"), exactly(two_to_53));
        assert!(parse(r#"{"rating":{"in":[18446744073709551616,-99999999999999999999]}}"#).is_ok());
    }

    #[test]
    fn a_fraction_of_a_second_is_not_cut_off() {
        let second: Value = "2026-02-01T08:30:00Z"
            .parse::<laravel::time::Timestamp>()
            .expect("it parses")
            .into();
        let where_at = |operator: &str| {
            tests_of(&format!(
                r#"{{"publishedAt":{{"{operator}":"2026-02-01T08:30:00.5Z"}}}}"#
            ))
        };
        let nothing = Test::In {
            values: Vec::new(),
            or_null: false,
        };

        assert_eq!(where_at("="), [nothing]);
        assert_eq!(where_at("!="), [Test::IsNotNull]);
        for operator in ["<", "<="] {
            assert_eq!(
                where_at(operator),
                [Test::Compare(Comparison::LessOrEqual, second.clone())]
            );
        }
        for operator in [">", ">="] {
            assert_eq!(where_at(operator), [Test::Compare(Comparison::Greater, second.clone())]);
        }
        assert_eq!(
            tests_of(r#"{"publishedAt":{"not_in":["2026-02-01T08:30:00.5Z"]}}"#),
            [Test::NotIn(Vec::new())]
        );
    }

    #[test]
    fn a_blank_string_is_null_only_where_the_field_is_optional() {
        assert_eq!(tests_of(r#"{"blurb":" \t\u0000"}"#), [Test::IsNull]);
        assert_eq!(
            tests_of(r#"{"body":"\u000b"}"#),
            [Test::Compare(Comparison::Equal, String::new().into())]
        );
        assert_refused(&[
            r#"{"blurb":{"<":""}}"#,
            r#"{"blurb":"a\u0000b"}"#,
            r#"{"status":"\u0000"}"#,
        ]);
    }

    #[test]
    fn a_member_named_twice_is_refused() {
        assert_refused(&[
            r#"{"views":1,"views":2}"#,
            r#"{"views":{">":1,">":2}}"#,
            r#"{"views":1,"\u0076iews":2}"#,
        ]);
    }

    #[test]
    fn the_input_is_bounded() {
        let list = |count: usize| format!(r#"{{"id":{{"in":[{}]}}}}"#, vec!["null"; count].join(","));
        let long = |bytes: usize| format!(r#"{{"title":"{}"}}"#, "a".repeat(bytes - r#"{"title":""}"#.len()));

        assert!(parse(&list(MOST_VALUES)).is_ok());
        assert!(parse(&list(MOST_VALUES + 1)).is_err());
        // Single values count with the elements of lists.
        let beside_one = |count: usize| list(count).replacen('{', r#"{"views":1,"#, 1);
        assert!(parse(&beside_one(MOST_VALUES - 1)).is_ok());
        assert!(parse(&beside_one(MOST_VALUES)).is_err());
        assert!(parse(&format!(" {}\n", long(LONGEST_WHERE_BYTES))).is_ok());
        assert!(parse(&long(LONGEST_WHERE_BYTES + 1)).is_err());
        assert!(parse(&format!(r#"{{"id":{}1{}}}"#, "[".repeat(5000), "]".repeat(5000))).is_err());
        assert!(parse(&"[".repeat(LONGEST_WHERE_BYTES)).is_err());
        assert_refused(&["[]", r#"{"title":"a"} {}"#]);
        assert!(parse("{\"title\":\"\u{fffd}\"}").is_ok());
    }

    #[test]
    fn a_key_resolves_only_to_a_column_the_caller_may_see() {
        assert_refused(&[
            r#"{"budget":1}"#,
            r#"{"article.views":1}"#,
            r#"{"views\" or 1=1 --":1}"#,
            r#"{"published_on":null}"#,
        ]);
        assert!(parse_where(Some(r#"{"budget":1}"#), Readable::new(&article(), true)).is_ok());
    }

    #[test]
    fn conditions_are_counted() {
        let wide = ContentType::new("wide", "Wide", "wides").fields(
            (0..=MOST_CONDITIONS).map(|index| Field::integer(Box::leak(format!("field{index}").into_boxed_str()))),
        );
        let text = |count: usize| {
            let members: Vec<String> = (0..count).map(|index| format!(r#""field{index}":1"#)).collect();
            format!("{{{}}}", members.join(","))
        };

        assert!(parse_where(Some(&text(MOST_CONDITIONS)), Readable::new(&wide, false)).is_ok());
        assert!(parse_where(Some(&text(MOST_CONDITIONS + 1)), Readable::new(&wide, false)).is_err());
    }
}
