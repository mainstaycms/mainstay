//! The two spellings a date or moment may be given in: `YYYY-MM-DD` and an RFC 3339 date-time.

use laravel::time::Timestamp;
use laravel::time::civil::{Date, DateTime, Time};
use laravel::time::tz::Offset;

/// An instant as a query compares it with stored moments, which are whole seconds.
#[derive(Debug, PartialEq)]
pub struct Instant {
    pub second: Timestamp,
    /// Whether the instant lies after `second` and before the next one, so no stored moment is it.
    pub is_after_second: bool,
}

/// MySQL's `DATE` range starts here.
const EARLIEST_YEAR: i16 = 1000;

impl Instant {
    /// The second a write stores, its fraction cut off. `None` past what a timestamp holds, which
    /// ends at 9999-12-30T22:00:00Z.
    pub fn stored_second(self) -> Option<Timestamp> {
        (self.second != Timestamp::MAX).then_some(self.second)
    }
}

struct Written {
    date: Date,
    time: Option<WrittenTime>,
}

struct WrittenTime {
    time: Time,
    has_fraction: bool,
    offset_seconds: i32,
}

/// The day as written: a date-time's time and offset are dropped, never applied.
pub fn parse_day(text: &str) -> Option<Date> {
    parse(text).map(|written| written.date)
}

/// A day alone is its midnight UTC.
pub fn parse_instant(text: &str) -> Option<Instant> {
    let written = parse(text)?;
    let Some(time) = written.time else {
        return Some(instant_of(written.date.to_datetime(Time::midnight()), 0, false));
    };

    Some(instant_of(
        written.date.to_datetime(time.time),
        time.offset_seconds,
        time.has_fraction,
    ))
}

fn instant_of(local: DateTime, offset_seconds: i32, has_fraction: bool) -> Instant {
    let offset = Offset::from_seconds(offset_seconds).expect("an offset under a day is in range");

    match offset.to_timestamp(local) {
        Ok(second) => Instant {
            second,
            is_after_second: has_fraction,
        },
        // Only the end of the year 9999 is past what a timestamp holds, so it is after every entry:
        // `is_after_second` lets none equal it.
        Err(_) => Instant {
            second: Timestamp::MAX,
            is_after_second: true,
        },
    }
}

fn parse(text: &str) -> Option<Written> {
    let (day, rest) = text.split_at_checked(10)?;

    if !is_shaped(day, "0000-00-00") {
        return None;
    }

    let year = number(&day[..4]).filter(|year| *year >= EARLIEST_YEAR)?;
    let date = Date::new(year, number(&day[5..7])?, number(&day[8..])?).ok()?;
    let time = match rest {
        "" => None,
        _ => Some(parse_time(rest.strip_prefix('T')?)?),
    };

    Some(Written { date, time })
}

fn parse_time(text: &str) -> Option<WrittenTime> {
    let (clock, rest) = text.split_at_checked(8)?;

    if !is_shaped(clock, "00:00:00") {
        return None;
    }

    let time = Time::new(number(&clock[..2])?, number(&clock[3..5])?, number(&clock[6..])?, 0).ok()?;
    let (fraction, zone) = match rest.strip_prefix('.') {
        Some(rest) => {
            let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
            let (fraction, zone) = rest.split_at(digits);
            (Some(fraction).filter(|fraction| !fraction.is_empty())?, zone)
        }
        None => ("", rest),
    };

    Some(WrittenTime {
        time,
        has_fraction: fraction.bytes().any(|digit| digit != b'0'),
        offset_seconds: parse_offset(zone)?,
    })
}

fn parse_offset(zone: &str) -> Option<i32> {
    if zone == "Z" {
        return Some(0);
    }

    let (sign, clock) = zone.split_at_checked(1)?;
    let sign = match sign {
        "+" => 1,
        "-" => -1,
        _ => return None,
    };

    if !is_shaped(clock, "00:00") {
        return None;
    }

    let hours: i32 = number(&clock[..2]).filter(|hours| *hours < 24)?;
    let minutes: i32 = number(&clock[3..]).filter(|minutes| *minutes < 60)?;

    Some(sign * (hours * 3600 + minutes * 60))
}

/// Whether `text` has a digit wherever `shape` has a `0`, and `shape`'s own character elsewhere.
fn is_shaped(text: &str, shape: &str) -> bool {
    text.len() == shape.len()
        && text.bytes().zip(shape.bytes()).all(|(given, expected)| match expected {
            b'0' => given.is_ascii_digit(),
            _ => given == expected,
        })
}

fn number<T: std::str::FromStr>(digits: &str) -> Option<T> {
    digits.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn instant(text: &str) -> Option<(String, bool)> {
        parse_instant(text).map(|instant| (instant.second.to_string(), instant.is_after_second))
    }

    #[test]
    fn a_day_or_a_date_time_names_an_instant() {
        for (text, second, is_after_second) in [
            ("2026-02-01", "2026-02-01T00:00:00Z", false),
            ("2026-02-01T08:30:00Z", "2026-02-01T08:30:00Z", false),
            ("2026-02-01T09:30:00+01:00", "2026-02-01T08:30:00Z", false),
            ("2026-02-01T07:00:00-01:30", "2026-02-01T08:30:00Z", false),
            ("2026-02-01T08:30:00.000Z", "2026-02-01T08:30:00Z", false),
            ("2026-02-01T08:30:00.5Z", "2026-02-01T08:30:00Z", true),
            (
                "2026-02-01T08:30:00.00000000000000000001Z",
                "2026-02-01T08:30:00Z",
                true,
            ),
            ("1969-12-31T23:59:59.5Z", "1969-12-31T23:59:59Z", true),
        ] {
            assert_eq!(instant(text), Some((second.to_owned(), is_after_second)), "{text}");
        }
    }

    #[test]
    fn a_date_time_is_the_day_it_is_written_with() {
        for text in ["2026-03-05", "2026-03-05T23:30:00-05:00", "2026-03-05T00:30:00.9+02:00"] {
            assert_eq!(parse_day(text), Some(Date::constant(2026, 3, 5)), "{text}");
        }
    }

    #[test]
    fn an_instant_past_the_last_timestamp_is_after_every_entry() {
        let last = parse_instant("9999-12-31T23:59:59-23:00").expect("it parses");

        assert_eq!(last.second, Timestamp::MAX);
        assert!(last.is_after_second);
    }

    #[test]
    fn an_offset_may_reach_back_before_the_year_1000() {
        assert_eq!(
            instant("1000-01-01T00:00:00+23:00"),
            Some(("0999-12-31T01:00:00Z".to_owned(), false))
        );
    }

    #[test]
    fn nothing_else_is_a_date() {
        for text in [
            "",
            "tomorrow",
            "2026",
            "2026-3-5",
            "2026-02-30",
            "2026-13-01",
            "0000-00-00",
            "0000-01-01",
            "0999-12-31",
            "0999-12-31T23:59:59-23:00",
            "2026/03/05",
            "+2026-03-05",
            "-026-03-05",
            "2026-03-05 ",
            "2026-03-05Z",
            "2026-03-05T",
            "2026-02-01 08:30:00",
            "2026-02-01 08:30:00Z",
            "2026-02-01T08:30:00",
            "2026-02-01T08:30Z",
            "2026-02-01T24:00:00Z",
            "2026-02-01T08:60:00Z",
            "2026-02-01T08:30:60Z",
            "2026-02-01T08:30:00.Z",
            "2026-02-01T08:30:00,5Z",
            "2026-02-01t08:30:00Z",
            "2026-02-01T08:30:00z",
            "2026-02-01T08:30:00+25:00",
            "2026-02-01T08:30:00+24:00",
            "2026-02-01T08:30:00+01:60",
            "2026-02-01T08:30:00+0100",
            "2026-02-01T08:30:00+01",
            "2026-02-01T08:30:00Zjunk",
            "2026-02-0é",
            "2026-02-01T08:30:0é",
        ] {
            assert_eq!(parse_day(text), None, "{text}");
            assert_eq!(parse_instant(text), None, "{text}");
        }
    }
}
