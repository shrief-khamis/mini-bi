//! Column data types, typed column storage, and the parsers that read text
//! values as those types.
//!
//! Values are parsed exactly as written: nothing is trimmed, so `" 1"` is not
//! an integer. An empty cell is null, which is stored as [`None`].

use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use serde::{Deserialize, Serialize, Serializer};

/// The type of a column's values.
///
/// Serialized and deserialized in camelCase (`"boolean"`, `"integer"`,
/// `"float"`, `"date"`, `"timestamp"`, `"text"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DataType {
    /// `true` or `false`.
    Boolean,
    /// A 64-bit signed integer.
    Integer,
    /// A finite 64-bit floating-point number.
    Float,
    /// A calendar date, without a time.
    Date,
    /// A date and time of day, without a time zone.
    ///
    /// Values written with a zero UTC offset (such as `Z`) keep their UTC clock
    /// reading. The column does not record that they were UTC.
    Timestamp,
    /// Any text.
    Text,
}

/// The values of one column, all of the same type, in row order.
///
/// `None` is a null value. A `Text` column never holds `Some("")`: an empty
/// cell is always `None`.
///
/// Serialized as a plain array, without the type: booleans and numbers as such,
/// text as strings, dates and timestamps as the strings
/// [`display`](Self::display) gives, and nulls as `null`. JavaScript reads JSON
/// numbers as 64-bit floats, so there integers beyond ±2^53 lose precision.
///
/// # Examples
///
/// ```
/// use minibi_engine::ColumnData;
///
/// let column = ColumnData::Float(vec![Some(10.5), None]);
/// assert_eq!(serde_json::to_string(&column).unwrap(), "[10.5,null]");
/// ```
#[derive(Debug, Clone, PartialEq)]
pub enum ColumnData {
    /// Boolean values.
    Boolean(Vec<Option<bool>>),
    /// Integer values.
    Integer(Vec<Option<i64>>),
    /// Floating-point values.
    Float(Vec<Option<f64>>),
    /// Calendar dates.
    Date(Vec<Option<NaiveDate>>),
    /// Dates with a time of day, without a time zone. See
    /// [`DataType::Timestamp`] for how UTC values are stored.
    Timestamp(Vec<Option<NaiveDateTime>>),
    /// Text values.
    Text(Vec<Option<String>>),
}

impl ColumnData {
    /// The type of the values this column holds.
    ///
    /// # Examples
    ///
    /// ```
    /// use minibi_engine::{ColumnData, DataType};
    ///
    /// assert_eq!(ColumnData::Integer(vec![Some(1), None]).data_type(), DataType::Integer);
    /// ```
    #[must_use]
    pub fn data_type(&self) -> DataType {
        match self {
            Self::Boolean(_) => DataType::Boolean,
            Self::Integer(_) => DataType::Integer,
            Self::Float(_) => DataType::Float,
            Self::Date(_) => DataType::Date,
            Self::Timestamp(_) => DataType::Timestamp,
            Self::Text(_) => DataType::Text,
        }
    }

    /// Number of values, nulls included.
    ///
    /// # Examples
    ///
    /// ```
    /// use minibi_engine::ColumnData;
    ///
    /// assert_eq!(ColumnData::Float(vec![Some(1.5), None]).len(), 2);
    /// ```
    #[must_use]
    pub fn len(&self) -> usize {
        match self {
            Self::Boolean(v) => v.len(),
            Self::Integer(v) => v.len(),
            Self::Float(v) => v.len(),
            Self::Date(v) => v.len(),
            Self::Timestamp(v) => v.len(),
            Self::Text(v) => v.len(),
        }
    }

    /// `true` if the column has no values.
    ///
    /// # Examples
    ///
    /// ```
    /// use minibi_engine::ColumnData;
    ///
    /// assert!(ColumnData::Text(Vec::new()).is_empty());
    /// assert!(!ColumnData::Text(vec![None]).is_empty());
    /// ```
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The values formatted as text for display, nulls kept as `None`.
    ///
    /// Booleans are `"true"` or `"false"`, numbers use Rust's `Display`
    /// (so `7.0` is `"7"`), and text is unchanged. Dates look like
    /// `"2024-01-31"` and timestamps like `"2024-01-31 10:20:30"`, followed by
    /// a fraction of 3, 6 or 9 digits if it is not zero.
    ///
    /// # Examples
    ///
    /// ```
    /// use minibi_engine::ColumnData;
    ///
    /// let column = ColumnData::Float(vec![Some(10.5), Some(7.0), None]);
    /// assert_eq!(column.display(), [Some("10.5".into()), Some("7".into()), None]);
    /// ```
    #[must_use]
    pub fn display(&self) -> Vec<Option<String>> {
        fn format<T: ToString>(values: &[Option<T>]) -> Vec<Option<String>> {
            values
                .iter()
                .map(|value| value.as_ref().map(ToString::to_string))
                .collect()
        }
        match self {
            Self::Boolean(v) => format(v),
            Self::Integer(v) => format(v),
            Self::Float(v) => format(v),
            Self::Date(v) => format(v),
            Self::Timestamp(v) => format(v),
            Self::Text(v) => v.clone(),
        }
    }
}

impl Serialize for ColumnData {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Boolean(v) => v.serialize(serializer),
            Self::Integer(v) => v.serialize(serializer),
            Self::Float(v) => v.serialize(serializer),
            Self::Date(_) | Self::Timestamp(_) => self.display().serialize(serializer),
            Self::Text(v) => v.serialize(serializer),
        }
    }
}

/// Parses `true` or `false` in any letter case. Nothing else is a boolean.
pub(crate) fn parse_boolean(s: &str) -> Option<bool> {
    if s.eq_ignore_ascii_case("true") {
        Some(true)
    } else if s.eq_ignore_ascii_case("false") {
        Some(false)
    } else {
        None
    }
}

/// Parses an integer as [`str::parse::<i64>`] does, but rejects leading zeros
/// (`007`, `-07`, `00`) so that zip codes and IDs are never read as numbers.
pub(crate) fn parse_integer(s: &str) -> Option<i64> {
    if has_leading_zero(s) {
        return None;
    }
    s.parse().ok()
}

/// Parses a finite float as [`str::parse::<f64>`] does, with the same
/// leading-zero rule as [`parse_integer`] for the whole-number part.
///
/// An integer literal that does not fit `i64` is rejected rather than widened,
/// because that would silently lose precision.
pub(crate) fn parse_float(s: &str) -> Option<f64> {
    if is_integer_literal(s) {
        // Plain integers go through the integer parser, which applies the
        // leading-zero and overflow rules.
        // Converting to f64 can lose precision above 2^53; that is accepted.
        return parse_integer(s).map(|i| i as f64);
    }
    if has_leading_zero(s) {
        return None;
    }
    s.parse::<f64>().ok().filter(|f| f.is_finite())
}

/// Parses a date written exactly as `YYYY-MM-DD`. Impossible dates such as
/// `2024-02-30` are rejected.
pub(crate) fn parse_date(s: &str) -> Option<NaiveDate> {
    date_from_bytes(s.as_bytes())
}

/// Parses a timestamp without a UTC offset, or a bare date as its midnight.
///
/// A timestamp is a date as in [`parse_date`], one `T` or space, and a time
/// `HH:MM`, `HH:MM:SS` or `HH:MM:SS.f` with 1 to 9 fraction digits.
pub(crate) fn parse_timestamp(s: &str) -> Option<NaiveDateTime> {
    match parse_date(s) {
        Some(date) => Some(date.and_time(NaiveTime::MIN)),
        None => date_time_from_bytes(s.as_bytes()),
    }
}

/// Parses a timestamp directly followed by a zero UTC offset: `Z`, `+00:00` or
/// `+00`. The result is the UTC clock reading.
///
/// Other offsets are rejected, and so are bare dates and timestamps without an
/// offset: they can't be compared safely with UTC values.
pub(crate) fn parse_utc_timestamp(s: &str) -> Option<NaiveDateTime> {
    let unzoned = ["Z", "+00:00", "+00"]
        .iter()
        .find_map(|offset| s.strip_suffix(offset))?;
    date_time_from_bytes(unzoned.as_bytes())
}

/// Reads `YYYY-MM-DD`.
///
/// The format is checked here rather than by chrono, whose parsers also accept
/// padding, signs and single-digit months.
fn date_from_bytes(bytes: &[u8]) -> Option<NaiveDate> {
    let [y1, y2, y3, y4, b'-', m1, m2, b'-', d1, d2] = *bytes else {
        return None;
    };
    let year = i32::try_from(number(&[y1, y2, y3, y4])?).ok()?;
    NaiveDate::from_ymd_opt(year, number(&[m1, m2])?, number(&[d1, d2])?)
}

/// Reads a date, one `T` or space, and a time.
fn date_time_from_bytes(bytes: &[u8]) -> Option<NaiveDateTime> {
    let (date, rest) = bytes.split_at_checked(10)?;
    let [b'T' | b' ', time @ ..] = rest else {
        return None;
    };
    Some(date_from_bytes(date)?.and_time(time_from_bytes(time)?))
}

/// Reads `HH:MM`, `HH:MM:SS` or `HH:MM:SS.f` with 1 to 9 fraction digits.
fn time_from_bytes(bytes: &[u8]) -> Option<NaiveTime> {
    let [h1, h2, b':', m1, m2, rest @ ..] = bytes else {
        return None;
    };
    let (second, nano) = match rest {
        [] => (0, 0),
        [b':', s1, s2] => (number(&[*s1, *s2])?, 0),
        [b':', s1, s2, b'.', fraction @ ..] => (number(&[*s1, *s2])?, nanoseconds(fraction)?),
        _ => return None,
    };
    NaiveTime::from_hms_nano_opt(number(&[*h1, *h2])?, number(&[*m1, *m2])?, second, nano)
}

/// Reads the 1 to 9 digits after a decimal point of seconds as nanoseconds.
pub(crate) fn nanoseconds(fraction: &[u8]) -> Option<u32> {
    if !(1..=9).contains(&fraction.len()) {
        return None;
    }
    // Digits that are not written count as zeros: `.5` is 500_000_000 ns.
    (fraction.len()..9).try_fold(number(fraction)?, |nano, _| nano.checked_mul(10))
}

/// Reads ASCII digits as a number. `None` on any other byte or on overflow.
pub(crate) fn number(digits: &[u8]) -> Option<u32> {
    digits.iter().try_fold(0_u32, |value, byte| {
        if !byte.is_ascii_digit() {
            return None;
        }
        value.checked_mul(10)?.checked_add(u32::from(byte - b'0'))
    })
}

/// Splits off an optional leading `+` or `-`.
fn strip_sign(s: &str) -> &str {
    s.strip_prefix(['+', '-']).unwrap_or(s)
}

/// `true` if `s` is an optional sign followed by one or more ASCII digits.
pub(crate) fn is_integer_literal(s: &str) -> bool {
    let digits = strip_sign(s);
    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
}

/// `true` if the whole-number part of `s` (after the sign, before any `.`,
/// `e` or `E`) has more than one character and starts with `0`.
fn has_leading_zero(s: &str) -> bool {
    let unsigned = strip_sign(s);
    let whole = unsigned
        .find(['.', 'e', 'E'])
        .map_or(unsigned, |end| &unsigned[..end]);
    whole.len() > 1 && whole.starts_with('0')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    /// A time on 2024-01-31.
    fn at(h: u32, m: u32, s: u32, nano: u32) -> NaiveDateTime {
        date(2024, 1, 31).and_hms_nano_opt(h, m, s, nano).unwrap()
    }

    #[test]
    fn boolean_accepts_any_letter_case() {
        for s in ["true", "TRUE", "True", "tRuE"] {
            assert_eq!(parse_boolean(s), Some(true), "{s:?}");
        }
        for s in ["false", "FALSE", "False"] {
            assert_eq!(parse_boolean(s), Some(false), "{s:?}");
        }
    }

    #[test]
    fn boolean_rejects_other_values() {
        for s in [" true", "true ", "yes", "1", "0", "t", ""] {
            assert_eq!(parse_boolean(s), None, "{s:?}");
        }
    }

    #[test]
    fn integer_accepts_signs_and_zero() {
        assert_eq!(parse_integer("42"), Some(42));
        assert_eq!(parse_integer("+5"), Some(5));
        assert_eq!(parse_integer("-12"), Some(-12));
        assert_eq!(parse_integer("0"), Some(0));
        assert_eq!(parse_integer("-0"), Some(0));
        assert_eq!(parse_integer("+0"), Some(0));
    }

    #[test]
    fn integer_rejects_leading_zeros() {
        for s in ["007", "-07", "+07", "00"] {
            assert_eq!(parse_integer(s), None, "{s:?}");
        }
    }

    #[test]
    fn integer_range_is_i64() {
        assert_eq!(parse_integer(&i64::MAX.to_string()), Some(i64::MAX));
        assert_eq!(parse_integer(&i64::MIN.to_string()), Some(i64::MIN));
        assert_eq!(parse_integer("9223372036854775808"), None);
    }

    #[test]
    fn integer_rejects_non_integers() {
        for s in [
            "1.0", " 1", "1 ", "", "+", "-", "1_000", "0x1F", "1,5", "1e3",
        ] {
            assert_eq!(parse_integer(s), None, "{s:?}");
        }
    }

    #[test]
    fn float_accepts_rust_float_syntax() {
        assert_eq!(parse_float("1e5"), Some(1e5));
        assert_eq!(parse_float("1E-3"), Some(1e-3));
        assert_eq!(parse_float(".5"), Some(0.5));
        assert_eq!(parse_float("1."), Some(1.0));
        assert_eq!(parse_float("-2.5"), Some(-2.5));
        assert_eq!(parse_float("0.5"), Some(0.5));
        assert_eq!(parse_float("-0.5"), Some(-0.5));
        assert_eq!(parse_float("0e3"), Some(0.0));
    }

    #[test]
    fn float_accepts_plain_integers() {
        assert_eq!(parse_float("7"), Some(7.0));
        assert_eq!(parse_float("-0"), Some(0.0));
    }

    #[test]
    fn float_rejects_non_finite() {
        for s in [
            "inf", "INF", "-inf", "infinity", "Infinity", "NaN", "nan", "1e400",
        ] {
            assert_eq!(parse_float(s), None, "{s:?}");
        }
    }

    #[test]
    fn float_rejects_leading_zeros() {
        for s in ["007.5", "00.5", "-07.5", "007", "01e3"] {
            assert_eq!(parse_float(s), None, "{s:?}");
        }
    }

    #[test]
    fn float_rejects_oversized_integer_literal() {
        assert_eq!(parse_float("99999999999999999999"), None);
        assert_eq!(parse_float("-9223372036854775809"), None);
    }

    #[test]
    fn float_rejects_padding_and_other_syntax() {
        for s in [" 1.5", "1.5 ", "", "1,5", "1_000.0", "."] {
            assert_eq!(parse_float(s), None, "{s:?}");
        }
    }

    #[test]
    fn date_accepts_iso_dates() {
        assert_eq!(parse_date("2024-01-31"), Some(date(2024, 1, 31)));
        assert_eq!(parse_date("1969-12-31"), Some(date(1969, 12, 31)));
        assert_eq!(parse_date("9999-12-31"), Some(date(9999, 12, 31)));
    }

    #[test]
    fn date_checks_the_calendar() {
        assert_eq!(parse_date("2024-02-29"), Some(date(2024, 2, 29)));
        assert_eq!(parse_date("2000-02-29"), Some(date(2000, 2, 29)));
        for s in [
            "2023-02-29",
            "1900-02-29",
            "2024-02-30",
            "2024-04-31",
            "2024-13-01",
            "2024-00-10",
            "2024-01-00",
            "0000-00-00",
        ] {
            assert_eq!(parse_date(s), None, "{s:?}");
        }
    }

    /// Values that no temporal parser accepts.
    const NOT_TEMPORAL: &[&str] = &[
        "",
        "2024",
        "20240131",
        "2024-01",
        "2024-W05-3",
        "2024-1-5",
        "24-01-31",
        "12024-01-31",
        " 2024-01-31",
        "2024-01-31 ",
        "+2024-01-31",
        "-2024-01-31",
        "2024-+1-31",
        "31/01/2024",
        "2024/01/31",
        "10:20",
        // Multi-byte characters, including ones that straddle the fixed offsets.
        "２０２４-01-31",
        "2024-01-3é",
        "2024-01-é",
        "é",
        "2024-01-31é10:20",
        "2024-01-3é10:20",
        "2024-01-31T1é:20",
        "2024-01-31T10:20é",
        "2024-01-31T10:20:30.é",
        "2024-01-31T10:20:30é",
        "2024-01-31T10:20:30.٥",
    ];

    #[test]
    fn temporal_parsers_reject_other_syntax() {
        for s in NOT_TEMPORAL {
            assert_eq!(parse_date(s), None, "{s:?}");
            assert_eq!(parse_timestamp(s), None, "{s:?}");
            assert_eq!(parse_utc_timestamp(s), None, "{s:?}");
            let zoned = format!("{s}Z");
            assert_eq!(parse_utc_timestamp(&zoned), None, "{zoned:?}");
        }
    }

    #[test]
    fn date_rejects_timestamps() {
        for s in ["2024-01-31T10:20", "2024-01-31 00:00:00", "2024-01-31Z"] {
            assert_eq!(parse_date(s), None, "{s:?}");
        }
    }

    #[test]
    fn timestamp_accepts_both_separators_and_optional_seconds() {
        for (s, expected) in [
            ("2024-01-31T10:20", at(10, 20, 0, 0)),
            ("2024-01-31 10:20", at(10, 20, 0, 0)),
            ("2024-01-31T10:20:30", at(10, 20, 30, 0)),
            ("2024-01-31 10:20:30", at(10, 20, 30, 0)),
            ("2024-01-31 00:00", at(0, 0, 0, 0)),
            ("2024-01-31T23:59:59", at(23, 59, 59, 0)),
        ] {
            assert_eq!(parse_timestamp(s), Some(expected), "{s:?}");
        }
    }

    #[test]
    fn timestamp_reads_bare_dates_as_midnight() {
        assert_eq!(parse_timestamp("2024-01-31"), Some(at(0, 0, 0, 0)));
    }

    #[test]
    fn timestamp_scales_the_fraction_by_its_digits() {
        for (fraction, nano) in [
            ("5", 500_000_000),
            ("05", 50_000_000),
            ("123", 123_000_000),
            ("000000001", 1),
            ("123456789", 123_456_789),
            ("999999999", 999_999_999),
        ] {
            let s = format!("2024-01-31T10:20:30.{fraction}");
            assert_eq!(parse_timestamp(&s), Some(at(10, 20, 30, nano)), "{s:?}");
        }
    }

    /// Dates followed by something that is not a valid time.
    const BAD_TIMES: &[&str] = &[
        "2024-01-31T",
        "2024-01-31T10",
        "2024-01-31T10:2",
        "2024-01-31T1:20",
        "2024-01-31T10:20:",
        "2024-01-31T10:20:3",
        "2024-01-31T10:20:30.",
        "2024-01-31T10:20:30.1234567890",
        "2024-01-31T10:20:30,5",
        "2024-01-31T10:20.5",
        "2024-01-31T1020",
        "2024-01-31T24:00",
        "2024-01-31T10:60",
        "2024-01-31T10:20:60",
        "2024-01-31t10:20",
        "2024-01-31  10:20",
        "2024-01-31_10:20",
        "2024-01-31 10:20 ",
        "2024-01-31T+1:20",
        "2024-02-30T10:20",
    ];

    #[test]
    fn timestamps_reject_bad_times() {
        for s in BAD_TIMES {
            assert_eq!(parse_timestamp(s), None, "{s:?}");
            let zoned = format!("{s}Z");
            assert_eq!(parse_utc_timestamp(&zoned), None, "{zoned:?}");
        }
    }

    #[test]
    fn utc_timestamp_accepts_each_zero_offset() {
        for offset in ["Z", "+00:00", "+00"] {
            for (time, expected) in [
                ("T10:20", at(10, 20, 0, 0)),
                (" 10:20:30", at(10, 20, 30, 0)),
                ("T10:20:30.5", at(10, 20, 30, 500_000_000)),
            ] {
                let s = format!("2024-01-31{time}{offset}");
                assert_eq!(parse_utc_timestamp(&s), Some(expected), "{s:?}");
                assert_eq!(parse_timestamp(&s), None, "{s:?}");
            }
        }
    }

    #[test]
    fn utc_timestamp_rejects_other_offsets() {
        for offset in [
            "", "z", "-00:00", "-00", "+0000", "+0", "+00:0", " Z", " +00:00", "ZZ", "+00:00Z",
            "+02:00", "-05:00", "+02", "+00:30", " UTC",
        ] {
            let s = format!("2024-01-31T10:20:30{offset}");
            assert_eq!(parse_utc_timestamp(&s), None, "{s:?}");
        }
    }

    #[test]
    fn utc_timestamp_rejects_bare_dates() {
        for s in [
            "2024-01-31",
            "2024-01-31Z",
            "2024-01-31+00",
            "2024-01-31+00:00",
        ] {
            assert_eq!(parse_utc_timestamp(s), None, "{s:?}");
        }
    }

    #[test]
    fn display_formats_dates_and_timestamps() {
        assert_eq!(
            ColumnData::Date(vec![Some(date(2024, 1, 31)), None]).display(),
            [Some("2024-01-31".into()), None]
        );
        assert_eq!(
            ColumnData::Timestamp(vec![
                Some(at(0, 0, 0, 0)),
                None,
                Some(at(10, 20, 30, 0)),
                Some(at(10, 20, 30, 500_000_000)),
                Some(at(10, 20, 30, 123_456_000)),
                Some(at(10, 20, 30, 1)),
            ])
            .display(),
            [
                Some("2024-01-31 00:00:00".into()),
                None,
                Some("2024-01-31 10:20:30".into()),
                Some("2024-01-31 10:20:30.500".into()),
                Some("2024-01-31 10:20:30.123456".into()),
                Some("2024-01-31 10:20:30.000000001".into()),
            ]
        );
    }

    #[test]
    fn display_formats_each_type() {
        assert_eq!(
            ColumnData::Boolean(vec![Some(true), Some(false), None]).display(),
            [Some("true".into()), Some("false".into()), None]
        );
        assert_eq!(
            ColumnData::Integer(vec![Some(-3), None]).display(),
            [Some("-3".into()), None]
        );
        assert_eq!(
            ColumnData::Float(vec![Some(7.0), Some(10.5), None]).display(),
            [Some("7".into()), Some("10.5".into()), None]
        );
        assert_eq!(
            ColumnData::Text(vec![Some("Cairo".into()), None]).display(),
            [Some("Cairo".into()), None]
        );
    }
}
