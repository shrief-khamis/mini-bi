//! Column data types, typed column storage, and the parsers that read text
//! values as those types.
//!
//! Values are parsed exactly as written: nothing is trimmed, so `" 1"` is not
//! an integer. An empty cell is null, which is stored as [`None`].

use serde::Serialize;

/// The type of a column's values.
///
/// Serialized in camelCase (`"boolean"`, `"integer"`, `"float"`, `"text"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DataType {
    /// `true` or `false`.
    Boolean,
    /// A 64-bit signed integer.
    Integer,
    /// A finite 64-bit floating-point number.
    Float,
    /// Any text.
    Text,
}

/// The values of one column, all of the same type, in row order.
///
/// `None` is a null value. A `Text` column never holds `Some("")`: an empty
/// cell is always `None`.
#[derive(Debug, Clone, PartialEq)]
pub enum ColumnData {
    /// Boolean values.
    Boolean(Vec<Option<bool>>),
    /// Integer values.
    Integer(Vec<Option<i64>>),
    /// Floating-point values.
    Float(Vec<Option<f64>>),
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
    /// (so `7.0` is `"7"`), and text is unchanged.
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
            Self::Text(v) => v.clone(),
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

/// Splits off an optional leading `+` or `-`.
fn strip_sign(s: &str) -> &str {
    s.strip_prefix(['+', '-']).unwrap_or(s)
}

/// `true` if `s` is an optional sign followed by one or more ASCII digits.
fn is_integer_literal(s: &str) -> bool {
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
