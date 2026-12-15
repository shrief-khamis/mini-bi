//! Column type inference: picking a column's type from its text values and
//! converting the values to it.
//!
//! Independent of any source format, so every source can use it.

use crate::types::{
    ColumnData, parse_boolean, parse_date, parse_float, parse_integer, parse_timestamp,
    parse_utc_timestamp,
};

/// Infers the type of a column from its raw text values and converts them.
///
/// `raw` holds one entry per row, with `None` for an empty cell; callers must
/// not pass `Some("")`. Nulls are ignored when choosing the type.
///
/// Tries Boolean, Integer, Float, Date, then Timestamp, and picks the first
/// type that every non-null value parses as. Otherwise, and when every value is
/// null or there are no rows, the column is Text. Inference cannot fail.
///
/// Dates mixed with timestamps give Timestamp, with the dates at midnight. A
/// Timestamp column has either no UTC offsets or a zero offset on every value:
/// a mix of the two, or any other offset, gives Text.
pub(crate) fn infer_column(raw: Vec<Option<String>>) -> ColumnData {
    debug_assert!(
        !raw.iter().any(|cell| cell.as_deref() == Some("")),
        "empty cells must be passed as None"
    );
    if raw.iter().all(Option::is_none) {
        return ColumnData::Text(raw);
    }
    if let Some(values) = convert(&raw, parse_boolean) {
        return ColumnData::Boolean(values);
    }
    if let Some(values) = convert(&raw, parse_integer) {
        return ColumnData::Integer(values);
    }
    if let Some(values) = convert(&raw, parse_float) {
        return ColumnData::Float(values);
    }
    if let Some(values) = convert(&raw, parse_date) {
        return ColumnData::Date(values);
    }
    // Two separate attempts, so that a column never mixes values with and
    // without a UTC offset.
    if let Some(values) = convert(&raw, parse_timestamp) {
        return ColumnData::Timestamp(values);
    }
    if let Some(values) = convert(&raw, parse_utc_timestamp) {
        return ColumnData::Timestamp(values);
    }
    ColumnData::Text(raw)
}

/// Parses every non-null value with `parse`, keeping nulls in place.
///
/// Returns `None` as soon as one value fails to parse.
fn convert<T>(raw: &[Option<String>], parse: fn(&str) -> Option<T>) -> Option<Vec<Option<T>>> {
    raw.iter()
        .map(|cell| match cell {
            None => Some(None),
            Some(value) => parse(value).map(Some),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{NaiveDate, NaiveDateTime};

    /// Builds a raw column, turning `""` into `None` as a source reader would.
    fn raw(values: &[&str]) -> Vec<Option<String>> {
        values
            .iter()
            .map(|v| (!v.is_empty()).then(|| (*v).to_owned()))
            .collect()
    }

    fn infer(values: &[&str]) -> ColumnData {
        infer_column(raw(values))
    }

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    /// A time on 2024-01-31.
    fn at(h: u32, m: u32, s: u32) -> NaiveDateTime {
        date(2024, 1, 31).and_hms_opt(h, m, s).unwrap()
    }

    #[test]
    fn booleans_in_any_case() {
        assert_eq!(
            infer(&["TRUE", "false", "True"]),
            ColumnData::Boolean(vec![Some(true), Some(false), Some(true)])
        );
    }

    #[test]
    fn integers() {
        assert_eq!(
            infer(&["1", "+5", "-0"]),
            ColumnData::Integer(vec![Some(1), Some(5), Some(0)])
        );
    }

    #[test]
    fn integers_and_floats_give_float() {
        assert_eq!(
            infer(&["1", "2.5"]),
            ColumnData::Float(vec![Some(1.0), Some(2.5)])
        );
    }

    #[test]
    fn floats() {
        assert_eq!(
            infer(&["0.5", ".5", "1.", "1e5"]),
            ColumnData::Float(vec![Some(0.5), Some(0.5), Some(1.0), Some(1e5)])
        );
    }

    #[test]
    fn booleans_mixed_with_numbers_give_text() {
        assert_eq!(infer(&["true", "1"]), ColumnData::Text(raw(&["true", "1"])));
    }

    #[test]
    fn rejected_numbers_give_text() {
        for values in [
            &["1", "007"][..],
            &["1", "-07"],
            &["1.5", "007.5"],
            &["1", "inf"],
            &["1", "NaN"],
            &["1", "Infinity"],
            &["1", "1e400"],
            &["1.5", "99999999999999999999"],
            &["1", "1_000"],
            &["1", "0x1F"],
            &["1", "1,5"],
        ] {
            assert_eq!(infer(values), ColumnData::Text(raw(values)), "{values:?}");
        }
    }

    #[test]
    fn padded_values_give_text() {
        assert_eq!(infer(&["1", " 2"]), ColumnData::Text(raw(&["1", " 2"])));
        assert_eq!(
            infer(&["1.5", "42 "]),
            ColumnData::Text(raw(&["1.5", "42 "]))
        );
        assert_eq!(infer(&[" true"]), ColumnData::Text(raw(&[" true"])));
    }

    #[test]
    fn whitespace_only_cell_is_text_not_null() {
        assert_eq!(infer(&["1", "   "]), ColumnData::Text(raw(&["1", "   "])));
    }

    #[test]
    fn nulls_are_ignored_and_kept_in_place() {
        assert_eq!(
            infer(&["", "1", "", "2", ""]),
            ColumnData::Integer(vec![None, Some(1), None, Some(2), None])
        );
        assert_eq!(
            infer(&["true", ""]),
            ColumnData::Boolean(vec![Some(true), None])
        );
        assert_eq!(
            infer(&["", "1.5"]),
            ColumnData::Float(vec![None, Some(1.5)])
        );
    }

    #[test]
    fn dates() {
        assert_eq!(
            infer(&["2024-01-31", "2024-02-29"]),
            ColumnData::Date(vec![Some(date(2024, 1, 31)), Some(date(2024, 2, 29))])
        );
    }

    #[test]
    fn timestamps_in_mixed_syntax() {
        assert_eq!(
            infer(&["2024-01-31T10:20:30", "2024-01-31 10:20"]),
            ColumnData::Timestamp(vec![Some(at(10, 20, 30)), Some(at(10, 20, 0))])
        );
    }

    #[test]
    fn dates_and_timestamps_give_timestamp_in_any_order() {
        assert_eq!(
            infer(&["2024-01-31", "2024-01-31 10:20"]),
            ColumnData::Timestamp(vec![Some(at(0, 0, 0)), Some(at(10, 20, 0))])
        );
        assert_eq!(
            infer(&["2024-01-31 10:20", "2024-01-31"]),
            ColumnData::Timestamp(vec![Some(at(10, 20, 0)), Some(at(0, 0, 0))])
        );
    }

    #[test]
    fn utc_timestamps_keep_their_clock_time() {
        assert_eq!(
            infer(&[
                "2024-01-31T10:20:30Z",
                "2024-01-31 10:20:30+00",
                "2024-01-31T23:59+00:00",
            ]),
            ColumnData::Timestamp(vec![
                Some(at(10, 20, 30)),
                Some(at(10, 20, 30)),
                Some(at(23, 59, 0)),
            ])
        );
    }

    #[test]
    fn rejected_temporal_values_give_text() {
        for values in [
            // With and without a UTC offset.
            &["2024-01-31T10:20:30Z", "2024-01-31T10:20:30"][..],
            &["2024-01-31T10:20:30", "2024-01-31T10:20:30Z"],
            &["2024-01-31", "2024-01-31T10:20:30Z"],
            &["2024-01-31T10:20:30Z", "2024-01-31"],
            // Offsets other than zero.
            &["2024-01-31T10:20:30+02:00"],
            &["2024-01-31T10:20:30Z", "2024-01-31T10:20:30+02:00"],
            // Impossible dates and times.
            &["2024-01-31", "2024-02-30"],
            &["2023-02-29"],
            &["2024-13-01"],
            &["0000-00-00"],
            &["2024-01-31T24:00"],
            &["2024-01-31T10:20:60"],
            // Other syntax.
            &["2024-1-5"],
            &["2024-01-31", " 2024-01-31"],
            &["31/01/2024"],
            &["2024/01/31"],
            &["2024-01"],
            &["2024-W05-3"],
            &["10:20"],
            &["2024-01-31T10:20:30."],
            &["2024-01-31T10:20:30.1234567890"],
            // Mixed with another type.
            &["2024-01-31", "5"],
            &["2024-01-31", "true"],
            &["2024-01-31", "", "n/a"],
        ] {
            assert_eq!(infer(values), ColumnData::Text(raw(values)), "{values:?}");
        }
    }

    #[test]
    fn digit_only_dates_stay_integers() {
        assert_eq!(
            infer(&["2024", "20240131"]),
            ColumnData::Integer(vec![Some(2024), Some(20_240_131)])
        );
    }

    #[test]
    fn nulls_in_temporal_columns_are_kept_in_place() {
        assert_eq!(
            infer(&["", "2024-01-31", ""]),
            ColumnData::Date(vec![None, Some(date(2024, 1, 31)), None])
        );
        assert_eq!(
            infer(&["2024-01-31", "", "2024-01-31T10:20"]),
            ColumnData::Timestamp(vec![Some(at(0, 0, 0)), None, Some(at(10, 20, 0))])
        );
        assert_eq!(
            infer(&["", "2024-01-31T10:20Z"]),
            ColumnData::Timestamp(vec![None, Some(at(10, 20, 0))])
        );
    }

    #[test]
    fn all_nulls_give_text() {
        assert_eq!(infer(&["", ""]), ColumnData::Text(vec![None, None]));
    }

    #[test]
    fn no_rows_give_text() {
        assert_eq!(infer(&[]), ColumnData::Text(Vec::new()));
    }
}
