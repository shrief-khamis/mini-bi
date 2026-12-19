//! Converting a column's text values to a type the user chose.
//!
//! Unlike inference (see [`crate::infer`]), conversion cannot pick another
//! type when a value does not fit: the value becomes null and is reported as a
//! [`Conflict`]. The parsers here are therefore lenient, because the user chose
//! the type and a null loses more than a generous reading would:
//!
//! - For every type except Text, surrounding whitespace is ignored.
//! - Integer allows leading zeros (`007`) and a fraction of only zeros (`2.0`, `2.`).
//! - Float allows leading zeros and integers of any size, but not NaN or infinity.
//! - Boolean also reads `1` as true and `0` as false.
//! - Date also reads ISO timestamps, unzoned or with a zero offset, dropping the time.
//! - Timestamp reads ISO dates as midnight, and mixes unzoned and zero-offset values.
//! - Text keeps every value exactly as written.

use chrono::{NaiveDate, NaiveDateTime};

use crate::table::Conflict;
use crate::types::{
    ColumnData, DataType, is_integer_literal, parse_boolean, parse_timestamp, parse_utc_timestamp,
};

/// Converts a column's raw text values to `to`, recording every value that
/// does not fit.
///
/// `raw` holds one entry per row, with `None` for an empty cell; callers must
/// not pass `Some("")`. Nulls stay in place and are never conflicts. Every
/// other cell that converts to null is returned as a [`Conflict`], in row
/// order. A cell of only whitespace is a conflict for every type but Text.
///
/// This is the conversion for user-chosen types. The preview uses it on the
/// rows it reads, and loading a whole source is meant to reuse it unchanged,
/// so that the preview and the loaded data agree.
pub(crate) fn convert_column(raw: &[Option<String>], to: DataType) -> (ColumnData, Vec<Conflict>) {
    debug_assert!(
        !raw.iter().any(|cell| cell.as_deref() == Some("")),
        "empty cells must be passed as None"
    );
    let mut conflicts = Vec::new();
    let data = match to {
        DataType::Boolean => ColumnData::Boolean(convert(raw, boolean, &mut conflicts)),
        DataType::Integer => ColumnData::Integer(convert(raw, integer, &mut conflicts)),
        DataType::Float => ColumnData::Float(convert(raw, float, &mut conflicts)),
        DataType::Date => ColumnData::Date(convert(raw, date, &mut conflicts)),
        DataType::Timestamp => ColumnData::Timestamp(convert(raw, timestamp, &mut conflicts)),
        // Every non-empty text is valid Text, so there are no conflicts.
        DataType::Text => ColumnData::Text(raw.to_vec()),
    };
    (data, conflicts)
}

/// Parses every non-null value with `parse`, keeping nulls in place and
/// pushing a [`Conflict`] for each value that does not parse.
fn convert<T>(
    raw: &[Option<String>],
    parse: fn(&str) -> Option<T>,
    conflicts: &mut Vec<Conflict>,
) -> Vec<Option<T>> {
    raw.iter()
        .enumerate()
        .map(|(row, cell)| {
            let value = cell.as_deref()?;
            let parsed = parse(value);
            if parsed.is_none() {
                conflicts.push(Conflict {
                    row,
                    value: value.to_owned(),
                });
            }
            parsed
        })
        .collect()
}

/// `true`/`false` in any letter case, `1` or `0`.
fn boolean(s: &str) -> Option<bool> {
    match s.trim() {
        "1" => Some(true),
        "0" => Some(false),
        other => parse_boolean(other),
    }
}

/// An optional sign and digits, leading zeros allowed, optionally followed by
/// `.` and only zeros. Must fit `i64`.
///
/// The fraction is checked on the text, not through `f64`, so large values
/// stay exact.
fn integer(s: &str) -> Option<i64> {
    let s = s.trim();
    let whole = match s.split_once('.') {
        Some((whole, fraction)) if fraction.bytes().all(|b| b == b'0') => whole,
        Some(_) => return None,
        None => s,
    };
    if !is_integer_literal(whole) {
        return None;
    }
    whole.parse().ok()
}

/// Anything [`str::parse::<f64>`] reads as a finite number.
///
/// NaN, infinity and values too large for `f64` are rejected: they would
/// poison every sum or average they take part in.
fn float(s: &str) -> Option<f64> {
    s.trim().parse::<f64>().ok().filter(|f| f.is_finite())
}

/// An ISO date, or the date of an ISO timestamp that is unzoned or has a zero
/// UTC offset.
fn date(s: &str) -> Option<NaiveDate> {
    timestamp(s).map(|t| t.date())
}

/// An ISO timestamp, unzoned or with a zero UTC offset, or an ISO date as its
/// midnight. A zero-offset value keeps its UTC clock reading.
fn timestamp(s: &str) -> Option<NaiveDateTime> {
    let s = s.trim();
    parse_timestamp(s).or_else(|| parse_utc_timestamp(s))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a raw column, turning `""` into `None` as a source reader would.
    fn raw(values: &[&str]) -> Vec<Option<String>> {
        values
            .iter()
            .map(|v| (!v.is_empty()).then(|| (*v).to_owned()))
            .collect()
    }

    /// Converts `values` and asserts each one is a conflict (null).
    fn assert_all_conflict(values: &[&str], to: DataType) {
        let (data, conflicts) = convert_column(&raw(values), to);
        assert_eq!(data.display(), vec![None; values.len()], "{to:?}");
        let found: Vec<&str> = conflicts.iter().map(|c| c.value.as_str()).collect();
        assert_eq!(found, values, "{to:?}");
    }

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn at(h: u32, m: u32, s: u32) -> NaiveDateTime {
        day(2024, 1, 31).and_hms_opt(h, m, s).unwrap()
    }

    #[test]
    fn integer_accepts_leading_zeros_padding_signs_and_zero_fractions() {
        let (data, conflicts) = convert_column(
            &raw(&["007", " 42", "+5", "2.0", "2.", "-3.000", "-0"]),
            DataType::Integer,
        );
        assert_eq!(
            data,
            ColumnData::Integer(vec![
                Some(7),
                Some(42),
                Some(5),
                Some(2),
                Some(2),
                Some(-3),
                Some(0)
            ])
        );
        assert!(conflicts.is_empty());
    }

    #[test]
    fn integer_range_is_i64_and_stays_exact() {
        let (data, _) = convert_column(
            &raw(&[
                "9223372036854775807",
                "9223372036854775807.0",
                "-9223372036854775808",
            ]),
            DataType::Integer,
        );
        assert_eq!(
            data,
            ColumnData::Integer(vec![Some(i64::MAX), Some(i64::MAX), Some(i64::MIN)])
        );
    }

    #[test]
    fn integer_conflicts() {
        assert_all_conflict(
            &[
                "2.5",
                "1e3",
                "99999999999999999999",
                "9223372036854775808",
                "abc",
                "   ",
                ".0",
                "-.0",
                "2.0.0",
                "2.05",
                "1,5",
                "+",
                "٥",
                "2.é",
            ],
            DataType::Integer,
        );
    }

    #[test]
    fn float_accepts_leading_zeros_large_integers_and_padding() {
        let (data, conflicts) = convert_column(
            &raw(&["007.5", "99999999999999999999", " 1.5 ", "1e5", ".5", "-2"]),
            DataType::Float,
        );
        assert_eq!(
            data,
            ColumnData::Float(vec![
                Some(7.5),
                Some(1e20),
                Some(1.5),
                Some(1e5),
                Some(0.5),
                Some(-2.0)
            ])
        );
        assert!(conflicts.is_empty());
    }

    #[test]
    fn float_conflicts_include_nan_infinity_and_overflow() {
        assert_all_conflict(
            &[
                "NaN",
                "nan",
                "-inf",
                "+INF",
                "Infinity",
                "-infinity",
                "1e400",
                "-1e400",
                "1,5",
                "N/A",
                "  ",
                "１",
            ],
            DataType::Float,
        );
    }

    #[test]
    fn boolean_accepts_words_any_case_and_one_zero() {
        let (data, conflicts) = convert_column(
            &raw(&["TRUE", " false ", "1", "0", "True"]),
            DataType::Boolean,
        );
        assert_eq!(
            data,
            ColumnData::Boolean(vec![
                Some(true),
                Some(false),
                Some(true),
                Some(false),
                Some(true)
            ])
        );
        assert!(conflicts.is_empty());
    }

    #[test]
    fn boolean_conflicts() {
        assert_all_conflict(&["yes", "01", "t", "2", " ", "trué"], DataType::Boolean);
    }

    #[test]
    fn date_accepts_dates_and_drops_the_time_of_timestamps() {
        let (data, conflicts) = convert_column(
            &raw(&[
                "2024-01-31",
                "2024-01-31T10:20Z",
                "2024-01-31 10:20",
                " 2024-01-31 ",
                "2024-01-31T10:20:30+00:00",
            ]),
            DataType::Date,
        );
        assert_eq!(data, ColumnData::Date(vec![Some(day(2024, 1, 31)); 5]));
        assert!(conflicts.is_empty());
    }

    #[test]
    fn date_conflicts() {
        assert_all_conflict(
            &[
                "31/01/2024",
                "2024-01-31T10:20+02:00",
                "2024-02-30",
                "2024-01-31Z",
                "2024-01-3é",
                "é",
            ],
            DataType::Date,
        );
    }

    #[test]
    fn timestamp_mixes_dates_unzoned_and_zero_offset_values() {
        let (data, conflicts) = convert_column(
            &raw(&[
                "2024-01-31",
                "2024-01-31T10:20:30Z",
                "2024-01-31 10:20:30",
                " 2024-01-31T10:20+00 ",
            ]),
            DataType::Timestamp,
        );
        assert_eq!(
            data,
            ColumnData::Timestamp(vec![
                Some(at(0, 0, 0)),
                Some(at(10, 20, 30)),
                Some(at(10, 20, 30)),
                Some(at(10, 20, 0)),
            ])
        );
        assert!(conflicts.is_empty());
    }

    #[test]
    fn timestamp_conflicts() {
        assert_all_conflict(
            &[
                "2024-01-31T10:20+02:00",
                "31 Oct 2024",
                "10:20",
                "2024-01-31T10:20:30.é",
                "  ",
            ],
            DataType::Timestamp,
        );
    }

    #[test]
    fn text_keeps_values_exactly() {
        let values = raw(&[" 42 ", "007", "", "   ", "é"]);
        let (data, conflicts) = convert_column(&values, DataType::Text);
        assert_eq!(data, ColumnData::Text(values));
        assert!(conflicts.is_empty());
    }

    #[test]
    fn conflicts_record_row_and_original_text_and_nulls_stay_in_place() {
        let (data, conflicts) =
            convert_column(&raw(&["1", "", "N/A", " 2 ", "", "  "]), DataType::Integer);
        assert_eq!(
            data,
            ColumnData::Integer(vec![Some(1), None, None, Some(2), None, None])
        );
        assert_eq!(
            conflicts,
            [
                Conflict {
                    row: 2,
                    value: "N/A".into()
                },
                Conflict {
                    row: 5,
                    value: "  ".into()
                },
            ]
        );
    }

    #[test]
    fn empty_and_all_null_columns_have_no_conflicts() {
        for to in [
            DataType::Boolean,
            DataType::Integer,
            DataType::Float,
            DataType::Date,
            DataType::Timestamp,
            DataType::Text,
        ] {
            let (data, conflicts) = convert_column(&[], to);
            assert!(data.is_empty());
            assert_eq!(data.data_type(), to);
            assert!(conflicts.is_empty());

            let (data, conflicts) = convert_column(&[None, None], to);
            assert_eq!(data.display(), [None, None]);
            assert!(conflicts.is_empty());
        }
    }

    #[test]
    fn multi_byte_input_never_panics() {
        let values = raw(&[
            "é",
            "٥",
            "２０２４-01-31",
            "2024-01-31é",
            "1.é",
            "é.0",
            "\u{feff}1",
            "🙂",
            " é ",
            "\u{a0}1\u{a0}",
        ]);
        for to in [
            DataType::Boolean,
            DataType::Integer,
            DataType::Float,
            DataType::Date,
            DataType::Timestamp,
            DataType::Text,
        ] {
            let (data, _) = convert_column(&values, to);
            assert_eq!(data.len(), values.len());
        }
    }
}
