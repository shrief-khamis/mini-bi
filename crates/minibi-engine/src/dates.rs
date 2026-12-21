//! Parsers for dates and timestamps as people write them, such as
//! `31/01/2024`, `1/31/2024 10:20 AM` or `31 Oct 2024`.
//!
//! The syntax is read here rather than with chrono's format patterns, which
//! also accept signs, padding and short years that would make inference guess
//! wrong. chrono still validates the calendar.
//!
//! Accepted dates, with days and months of one or two digits:
//!
//! - Two numbers and a year, separated by `/`, `-` or `.`. Only these depend on
//!   the [`DateOrder`].
//! - A four-digit year, a month and a day, separated by `/`, `-` or `.`. This
//!   includes ISO dates.
//! - A day, an English month name and a year, separated by `/`, `-`, `.` or one
//!   space.
//! - An English month name, a day, an optional comma and a year, separated by
//!   one space.
//!
//! Both separators of a date must be the same. Nothing is trimmed.

use chrono::{Month, NaiveDate, NaiveDateTime, NaiveTime};
use serde::{Deserialize, Serialize};

use crate::types::{nanoseconds, number};

/// Which number comes first in a date written as two numbers and a year, such
/// as `05/01/2024`.
///
/// Serialized and deserialized in camelCase (`"dayFirst"`, `"monthFirst"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DateOrder {
    /// The day, then the month: `05/01/2024` is 5 January.
    DayFirst,
    /// The month, then the day: `05/01/2024` is 1 May.
    MonthFirst,
}

impl DateOrder {
    /// The other order.
    pub(crate) fn other(self) -> Self {
        match self {
            Self::DayFirst => Self::MonthFirst,
            Self::MonthFirst => Self::DayFirst,
        }
    }
}

/// A value read from text, and whether reading it relied on the [`DateOrder`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Written<T> {
    /// The value read.
    pub value: T,
    /// `true` if the text has the form whose day and month depend on the
    /// order, even when both orders give the same date (`05/05/2024`).
    pub order_dependent: bool,
}

impl<T> Written<T> {
    /// Applies `f` to the value.
    pub(crate) fn map<U>(self, f: impl FnOnce(T) -> U) -> Written<U> {
        Written {
            value: f(self.value),
            order_dependent: self.order_dependent,
        }
    }
}

/// Parses a date in any form this module accepts, with nothing after it.
///
/// Years have four digits, or also two if `two_digit_years` is set: 70 to 99
/// are 1970 to 1999 and 00 to 69 are 2000 to 2069. A two-digit year is always
/// last.
pub(crate) fn parse_written_date(
    s: &str,
    order: DateOrder,
    two_digit_years: bool,
) -> Option<Written<NaiveDate>> {
    let (date, rest) = split_date(s, order, two_digit_years)?;
    rest.is_empty().then_some(date)
}

/// Parses a date as [`parse_written_date`] does, followed by one space or `T`
/// and a time. A date alone is read as its midnight.
///
/// The time is `H:MM` or `HH:MM`, then optionally `:SS`, a fraction of 1 to 9
/// digits after the seconds, and `AM` or `PM` in any letter case after at most
/// one space. UTC offsets are rejected.
pub(crate) fn parse_written_timestamp(
    s: &str,
    order: DateOrder,
    two_digit_years: bool,
) -> Option<Written<NaiveDateTime>> {
    let (date, rest) = split_date(s, order, two_digit_years)?;
    let time = if rest.is_empty() {
        NaiveTime::MIN
    } else {
        parse_time(rest.strip_prefix([' ', 'T'])?)?
    };
    Some(date.map(|date| date.and_time(time)))
}

/// Separators between the numbers of a date.
const NUMBER_SEPARATORS: [char; 3] = ['/', '-', '.'];

/// Reads the date at the start of `s` and returns it with the text after it.
///
/// What `s` starts with tells the forms apart, so only one is ever tried.
fn split_date(
    s: &str,
    order: DateOrder,
    two_digit_years: bool,
) -> Option<(Written<NaiveDate>, &str)> {
    match split_digits(s) {
        ("", _) => split_month_name_first(s, two_digit_years),
        (year, rest) if year.len() == 4 => split_year_first(year, rest),
        (first, rest) => split_year_last(first, rest, order, two_digit_years),
    }
}

/// Reads `Oct 31, 2024`.
fn split_month_name_first(s: &str, two_digit_years: bool) -> Option<(Written<NaiveDate>, &str)> {
    let (month, rest) = split_month_name(s)?;
    let (day, rest) = split_digits(rest.strip_prefix(' ')?);
    let rest = rest.strip_prefix(',').unwrap_or(rest);
    let (year, rest) = split_digits(rest.strip_prefix(' ')?);
    let year = parse_year(year, two_digit_years)?;
    Some((written(year, month, short_number(day)?, false)?, rest))
}

/// Reads `2024/01/31`, given its year and the text after it.
fn split_year_first<'a>(year: &str, rest: &'a str) -> Option<(Written<NaiveDate>, &'a str)> {
    let separator = rest.chars().next()?;
    let (month, rest) = split_digits(rest.strip_prefix(NUMBER_SEPARATORS)?);
    let (day, rest) = split_digits(rest.strip_prefix(separator)?);
    let year = parse_year(year, false)?;
    let date = written(year, short_number(month)?, short_number(day)?, false)?;
    Some((date, rest))
}

/// Reads `31/01/2024` or `31 Oct 2024`, given its first number and the text
/// after it.
fn split_year_last<'a>(
    first: &str,
    rest: &'a str,
    order: DateOrder,
    two_digit_years: bool,
) -> Option<(Written<NaiveDate>, &'a str)> {
    let first = short_number(first)?;
    let separator = rest.chars().next()?;
    let rest = rest
        .strip_prefix(NUMBER_SEPARATORS)
        .or_else(|| rest.strip_prefix(' '))?;
    let (day, month, order_dependent, rest) = match split_digits(rest) {
        ("", _) => {
            let (month, rest) = split_month_name(rest)?;
            (first, month, false, rest)
        }
        // Spaces separate a date only around a month name.
        _ if separator == ' ' => return None,
        (second, rest) => {
            let second = short_number(second)?;
            let (day, month) = match order {
                DateOrder::DayFirst => (first, second),
                DateOrder::MonthFirst => (second, first),
            };
            (day, month, true, rest)
        }
    };
    let (year, rest) = split_digits(rest.strip_prefix(separator)?);
    let year = parse_year(year, two_digit_years)?;
    Some((written(year, month, day, order_dependent)?, rest))
}

/// Builds a date, or `None` if the calendar has no such day.
fn written(year: i32, month: u32, day: u32, order_dependent: bool) -> Option<Written<NaiveDate>> {
    Some(Written {
        value: NaiveDate::from_ymd_opt(year, month, day)?,
        order_dependent,
    })
}

/// Reads a whole time of day. See [`parse_written_timestamp`] for the syntax.
fn parse_time(s: &str) -> Option<NaiveTime> {
    let (clock, afternoon) = split_am_pm(s);
    let (hour, rest) = split_digits(clock);
    let (minute, rest) = split_two_digits(rest.strip_prefix(':')?)?;
    let (second, nano) = match rest.strip_prefix(':') {
        None if rest.is_empty() => (0, 0),
        None => return None,
        Some(rest) => {
            let (second, rest) = split_two_digits(rest)?;
            let nano = match rest.strip_prefix('.') {
                None if rest.is_empty() => 0,
                None => return None,
                Some(fraction) => nanoseconds(fraction.as_bytes())?,
            };
            (second, nano)
        }
    };
    let hour = match (short_number(hour)?, afternoon) {
        (hour, None) => hour,
        // 12 AM is midnight and 12 PM is noon.
        (hour @ 1..=12, Some(afternoon)) => hour % 12 + if afternoon { 12 } else { 0 },
        _ => return None,
    };
    NaiveTime::from_hms_nano_opt(hour, minute, second, nano)
}

/// Splits off a final `AM` or `PM` and the space before it, if any. The flag
/// is `true` for PM, and `None` if neither is there.
fn split_am_pm(s: &str) -> (&str, Option<bool>) {
    let Some((clock, suffix)) = s
        .len()
        .checked_sub(2)
        .and_then(|start| s.split_at_checked(start))
    else {
        return (s, None);
    };
    let afternoon = if suffix.eq_ignore_ascii_case("AM") {
        false
    } else if suffix.eq_ignore_ascii_case("PM") {
        true
    } else {
        return (s, None);
    };
    (clock.strip_suffix(' ').unwrap_or(clock), Some(afternoon))
}

/// Reads the digits of a year: four, or two if `two_digit_years` is set.
fn parse_year(digits: &str, two_digit_years: bool) -> Option<i32> {
    let value = number(digits.as_bytes())?;
    let year = match digits.len() {
        4 => value,
        2 if two_digit_years && value >= 70 => 1900 + value,
        2 if two_digit_years => 2000 + value,
        _ => return None,
    };
    i32::try_from(year).ok()
}

/// Reads a day, month or hour: one or two digits.
fn short_number(digits: &str) -> Option<u32> {
    matches!(digits.len(), 1 | 2)
        .then(|| number(digits.as_bytes()))
        .flatten()
}

/// Splits `s` after its leading ASCII digits, which may be none.
fn split_digits(s: &str) -> (&str, &str) {
    let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    s.split_at(end)
}

/// Reads exactly two leading digits and returns them with the text after them.
fn split_two_digits(s: &str) -> Option<(u32, &str)> {
    let (digits, rest) = split_digits(s);
    (digits.len() == 2).then_some((number(digits.as_bytes())?, rest))
}

/// Reads the English month name, full or of three letters and in any letter
/// case, at the start of `s`. Returns its number with the text after it.
fn split_month_name(s: &str) -> Option<(u32, &str)> {
    let end = s
        .find(|c: char| !c.is_ascii_alphabetic())
        .unwrap_or(s.len());
    let (name, rest) = s.split_at(end);
    let month: Month = name.parse().ok()?;
    Some((month.number_from_month(), rest))
}

#[cfg(test)]
mod tests {
    use super::DateOrder::{DayFirst, MonthFirst};
    use super::*;

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    /// Asserts that `s` is `expected` in `order`, and whether the order mattered.
    #[track_caller]
    fn assert_date(s: &str, order: DateOrder, expected: NaiveDate, order_dependent: bool) {
        let expected = Written {
            value: expected,
            order_dependent,
        };
        for two_digit_years in [false, true] {
            assert_eq!(
                parse_written_date(s, order, two_digit_years),
                Some(expected),
                "{s:?} {order:?}"
            );
            assert_eq!(
                parse_written_timestamp(s, order, two_digit_years),
                Some(expected.map(|date| date.and_time(NaiveTime::MIN))),
                "{s:?} {order:?}"
            );
        }
    }

    /// Asserts that nothing reads `s`, whatever the order and year digits.
    #[track_caller]
    fn assert_rejected(s: &str) {
        for order in [DayFirst, MonthFirst] {
            for two_digit_years in [false, true] {
                assert_eq!(parse_written_date(s, order, two_digit_years), None, "{s:?}");
                assert_eq!(
                    parse_written_timestamp(s, order, two_digit_years),
                    None,
                    "{s:?}"
                );
            }
        }
    }

    #[test]
    fn numbers_with_the_year_last_follow_the_order() {
        for s in ["05/01/2024", "5/1/2024", "5-1-2024", "05.1.2024"] {
            assert_date(s, DayFirst, day(2024, 1, 5), true);
            assert_date(s, MonthFirst, day(2024, 5, 1), true);
        }
        assert_date("31/01/2024", DayFirst, day(2024, 1, 31), true);
        assert_eq!(parse_written_date("31/01/2024", MonthFirst, true), None);
        assert_date("1/31/2024", MonthFirst, day(2024, 1, 31), true);
        assert_eq!(parse_written_date("1/31/2024", DayFirst, true), None);
        // The order matters to the form, even when both readings agree.
        assert_date("05/05/2024", DayFirst, day(2024, 5, 5), true);
    }

    #[test]
    fn year_first_is_always_year_month_day() {
        for order in [DayFirst, MonthFirst] {
            for s in [
                "2024/01/05",
                "2024-1-5",
                "2024.01.5",
                "2024-01-05",
                "2024/1/05",
            ] {
                assert_date(s, order, day(2024, 1, 5), false);
            }
        }
        for s in ["2024-13-01", "2024/31/01", "2024/01/32", "2024 01 31"] {
            assert_rejected(s);
        }
    }

    #[test]
    fn month_names_fix_the_month() {
        for order in [DayFirst, MonthFirst] {
            for s in [
                "31 Oct 2024",
                "31-Oct-2024",
                "31/oct/2024",
                "31.OCTOBER.2024",
                "31 October 2024",
                "Oct 31, 2024",
                "Oct 31 2024",
                "october 31 2024",
                "OCTOBER 31, 2024",
            ] {
                assert_date(s, order, day(2024, 10, 31), false);
            }
        }
        assert_date("5 Jan 2024", DayFirst, day(2024, 1, 5), false);
        assert_date("Jan 05, 2024", DayFirst, day(2024, 1, 5), false);
    }

    #[test]
    fn every_month_name_is_read() {
        let names = [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ];
        for (month, name) in (1..).zip(names) {
            for name in [name, &name[..3]] {
                let expected = day(2024, month, 2);
                assert_date(&format!("2 {name} 2024"), DayFirst, expected, false);
                assert_date(&format!("{name} 2, 2024"), DayFirst, expected, false);
            }
        }
    }

    #[test]
    fn other_syntax_is_rejected() {
        for s in [
            "",
            " ",
            "/",
            "31",
            "2024",
            "20240131",
            "1.5",
            "1.2.3",
            "2024-01",
            "01/2024",
            "Oct 2024",
            "Oct",
            // Mixed or repeated separators.
            "31/01-2024",
            "31-Oct/2024",
            "31 Oct-2024",
            "2024-01/31",
            "31//01/2024",
            "31  Oct 2024",
            "31 01 2024",
            "31,01,2024",
            "31_01_2024",
            // Month-first names take spaces only, and one optional comma.
            "Oct-31-2024",
            "Oct 31,2024",
            "Oct 31 , 2024",
            "Oct 31,, 2024",
            "Oct  31, 2024",
            "Oct, 31 2024",
            "31 Oct, 2024",
            // Padding, signs and extra digits.
            " 31/01/2024",
            "31/01/2024 ",
            "31/ 01/2024",
            "+31/01/2024",
            "31/01/-2024",
            "031/01/2024",
            "31/001/2024",
            "31/01/202",
            "31/01/12024",
            "12024/01/31",
            // Month names that are not English or not a known short form.
            "31 Okt 2024",
            "30 Sept 2024",
            "31 Octo 2024",
            "31Oct2024",
            "Thu, 31 Oct 2024",
            "31/01/2024x",
        ] {
            assert_rejected(s);
        }
    }

    #[test]
    fn the_calendar_is_checked() {
        assert_date("29/02/2024", DayFirst, day(2024, 2, 29), true);
        assert_date("29/02/2000", DayFirst, day(2000, 2, 29), true);
        for s in [
            "29/02/2023",
            "29/02/1900",
            "31/02/2024",
            "31 Apr 2024",
            "Feb 30, 2024",
            "2024/02/30",
            "0/1/2024",
            "1/0/2024",
            "13/13/2024",
            "32/1/2024",
        ] {
            assert_rejected(s);
        }
    }

    #[test]
    fn two_digit_years_are_read_only_when_allowed() {
        for (s, order, expected) in [
            ("1/31/24", MonthFirst, day(2024, 1, 31)),
            ("31.01.24", DayFirst, day(2024, 1, 31)),
            ("31-Oct-24", DayFirst, day(2024, 10, 31)),
            ("Oct 31, 24", DayFirst, day(2024, 10, 31)),
            // The two-digit year is last, never first.
            ("24-01-31", DayFirst, day(2031, 1, 24)),
            // The century boundary.
            ("01/01/69", DayFirst, day(2069, 1, 1)),
            ("01/01/70", DayFirst, day(1970, 1, 1)),
            ("01/01/99", DayFirst, day(1999, 1, 1)),
            ("01/01/00", DayFirst, day(2000, 1, 1)),
        ] {
            assert_eq!(parse_written_date(s, order, false), None, "{s:?}");
            assert_eq!(parse_written_timestamp(s, order, false), None, "{s:?}");
            let read = parse_written_date(s, order, true).map(|date| date.value);
            assert_eq!(read, Some(expected), "{s:?}");
        }
        assert_eq!(parse_written_date("24-01-31", MonthFirst, true), None);
        for s in ["1/1/4", "1/1/024", "24/Jan/1"] {
            assert_rejected(s);
        }
    }

    #[test]
    fn times_are_read_after_any_date() {
        for (time, (h, m, s, nano)) in [
            ("10:20", (10, 20, 0, 0)),
            ("9:05", (9, 5, 0, 0)),
            ("0:00", (0, 0, 0, 0)),
            ("23:59:59", (23, 59, 59, 0)),
            ("10:20:30.5", (10, 20, 30, 500_000_000)),
            ("10:20:30.123456789", (10, 20, 30, 123_456_789)),
            ("10:20 AM", (10, 20, 0, 0)),
            ("9:05 PM", (21, 5, 0, 0)),
            ("9:05pm", (21, 5, 0, 0)),
            ("09:05:07 Pm", (21, 5, 7, 0)),
            ("9:05:07.25 pM", (21, 5, 7, 250_000_000)),
            ("12:00 AM", (0, 0, 0, 0)),
            ("12:30 am", (0, 30, 0, 0)),
            ("12:00 PM", (12, 0, 0, 0)),
            ("1:00 AM", (1, 0, 0, 0)),
            ("11:59 PM", (23, 59, 0, 0)),
        ] {
            for (date, order_dependent) in [
                ("31/10/2024", true),
                ("2024-10-31", false),
                ("31 Oct 2024", false),
                ("Oct 31, 2024", false),
            ] {
                for separator in [' ', 'T'] {
                    let s_in = format!("{date}{separator}{time}");
                    assert_eq!(
                        parse_written_timestamp(&s_in, DayFirst, false),
                        Some(Written {
                            value: day(2024, 10, 31).and_hms_nano_opt(h, m, s, nano).unwrap(),
                            order_dependent,
                        }),
                        "{s_in:?}"
                    );
                    assert_eq!(parse_written_date(&s_in, DayFirst, false), None);
                }
            }
        }
    }

    #[test]
    fn bad_times_are_rejected() {
        for time in [
            "",
            "10",
            "10:2",
            "10:200",
            "100:20",
            ":20",
            "10:20:",
            "10:20:3",
            "10:20:30.",
            "10:20:30.1234567890",
            "10:20.5",
            "10:20:30,5",
            "24:00",
            "10:60",
            "10:20:60",
            "+1:20",
            " 10:20",
            "10:20 ",
            "AM",
            "10 AM",
            "0:20 AM",
            "13:00 PM",
            "00:20 PM",
            "10:20  AM",
            "10:20 AM ",
            "10:20 A",
            "10:20 XM",
            "10:20 A.M.",
            "10:20Z",
            "10:20+00:00",
            "10:20 AM Z",
            "10:20é",
            "10:2é",
            "1é:20",
            "10:20:30.é",
            "10:20 é",
            "é",
        ] {
            assert_rejected(&format!("31/01/2024 {time}"));
            assert_rejected(&format!("1/31/2024T{time}"));
        }
        for s in ["31/01/2024t10:20", "31/01/2024_10:20", "31/01/202410:20"] {
            assert_rejected(s);
        }
    }

    #[test]
    fn multi_byte_input_is_rejected_without_panicking() {
        for s in [
            "é",
            "é1/01/2024",
            "31é01é2024",
            "31/é/2024",
            "31/01/é",
            "31/01/202é",
            "31/01/2024é",
            "31/01/2024é10:20",
            "٣١/٠١/٢٠٢٤",
            "３１/01/2024",
            "31 Octé 2024",
            "31 août 2024",
            "Oct é, 2024",
            "Octé 31, 2024",
            "31\u{a0}Oct\u{a0}2024",
            "🙂",
        ] {
            assert_rejected(s);
        }
    }
}
