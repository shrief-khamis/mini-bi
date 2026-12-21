//! Column type inference: picking a column's type from its text values and
//! converting the values to it.
//!
//! Independent of any source format, so every source can use it.

use crate::dates::{DateOrder, Written, parse_written_date, parse_written_timestamp};
use crate::table::DateOrderInfo;
use crate::types::{
    ColumnData, DataType, parse_boolean, parse_date, parse_float, parse_integer, parse_timestamp,
    parse_utc_timestamp,
};

/// Infers the type of a column from its raw text values and converts them.
///
/// Also returns the day and month order the values were read with, or `None` if
/// it makes no difference to them.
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
///
/// ISO dates are tried first, then the other written forms (see
/// [`crate::dates`]), but never two-digit years: `10-12-14` could be a code. If
/// the values all fit only one order, that is the one used. If they fit both,
/// day first is used and reported as ambiguous.
pub(crate) fn infer_column(raw: Vec<Option<String>>) -> (ColumnData, Option<DateOrderInfo>) {
    debug_assert!(
        !raw.iter().any(|cell| cell.as_deref() == Some("")),
        "empty cells must be passed as None"
    );
    match infer_non_text(&raw) {
        Some(inferred) => inferred,
        None => (ColumnData::Text(raw), None),
    }
}

/// The type [`infer_column`] picks for `raw`.
///
/// Only borrows the cells, for when their original text is still needed.
pub(crate) fn infer_type(raw: &[Option<String>]) -> DataType {
    infer_non_text(raw).map_or(DataType::Text, |(data, _)| data.data_type())
}

/// Tries every type but Text, in the order [`infer_column`] documents, and
/// converts the values to the first that fits. `None` means the column is Text.
///
/// Text is left to the callers because it is the only type that keeps the
/// original strings, so this can borrow them.
fn infer_non_text(raw: &[Option<String>]) -> Option<(ColumnData, Option<DateOrderInfo>)> {
    if raw.iter().all(Option::is_none) {
        return None;
    }
    if let Some(data) = infer_order_free(raw) {
        return Some((data, None));
    }
    // These also read ISO values, so a column can mix both. They reject UTC
    // offsets, so values with and without one still never mix.
    if let Some((values, date_order)) = convert_written(raw, parse_written_date) {
        return Some((ColumnData::Date(values), date_order));
    }
    let (values, date_order) = convert_written(raw, parse_written_timestamp)?;
    Some((ColumnData::Timestamp(values), date_order))
}

/// Tries every type but Text, with dates and timestamps in ISO format only, so
/// the order of day and month never matters.
fn infer_order_free(raw: &[Option<String>]) -> Option<ColumnData> {
    if let Some(values) = convert(raw, parse_boolean) {
        return Some(ColumnData::Boolean(values));
    }
    if let Some(values) = convert(raw, parse_integer) {
        return Some(ColumnData::Integer(values));
    }
    if let Some(values) = convert(raw, parse_float) {
        return Some(ColumnData::Float(values));
    }
    if let Some(values) = convert(raw, parse_date) {
        return Some(ColumnData::Date(values));
    }
    // Two separate attempts, so that a column never mixes values with and
    // without a UTC offset.
    if let Some(values) = convert(raw, parse_timestamp) {
        return Some(ColumnData::Timestamp(values));
    }
    convert(raw, parse_utc_timestamp).map(ColumnData::Timestamp)
}

/// Parses every non-null value with `parse`, keeping nulls in place.
///
/// Returns `None` as soon as one value fails to parse.
fn convert<T>(
    raw: &[Option<String>],
    mut parse: impl FnMut(&str) -> Option<T>,
) -> Option<Vec<Option<T>>> {
    raw.iter()
        .map(|cell| match cell {
            None => Some(None),
            Some(value) => parse(value).map(Some),
        })
        .collect()
}

/// Parses every non-null value with `parse` in whichever order fits them all,
/// preferring day first, and reports the order if any value depends on it.
///
/// Returns `None` if neither order fits every value.
fn convert_written<T>(
    raw: &[Option<String>],
    parse: fn(&str, DateOrder, bool) -> Option<Written<T>>,
) -> Option<(Vec<Option<T>>, Option<DateOrderInfo>)> {
    let read = |order| {
        let mut order_dependent = false;
        let values = convert(raw, |s| {
            let written = parse(s, order, false)?;
            order_dependent |= written.order_dependent;
            Some(written.value)
        })?;
        Some((values, order_dependent))
    };
    let month_first = read(DateOrder::MonthFirst);
    let (values, order_dependent, order, ambiguous) = match (read(DateOrder::DayFirst), month_first)
    {
        (Some((values, dependent)), other) => {
            (values, dependent, DateOrder::DayFirst, other.is_some())
        }
        (None, Some((values, dependent))) => (values, dependent, DateOrder::MonthFirst, false),
        (None, None) => return None,
    };
    let date_order = order_dependent.then_some(DateOrderInfo { order, ambiguous });
    Some((values, date_order))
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
        infer_column(raw(values)).0
    }

    /// Asserts that `values` are inferred as `data`, read with `order` and
    /// whether that order is ambiguous, or with no order.
    #[track_caller]
    fn assert_inferred(values: &[&str], data: ColumnData, order: Option<(DateOrder, bool)>) {
        let order = order.map(|(order, ambiguous)| DateOrderInfo { order, ambiguous });
        assert_eq!(infer_column(raw(values)), (data, order), "{values:?}");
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
            &["2024-01-31", " 2024-01-31"],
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

    #[test]
    fn written_dates_use_the_only_order_that_fits() {
        assert_inferred(
            &["31/01/2024", "05/02/2024"],
            ColumnData::Date(vec![Some(date(2024, 1, 31)), Some(date(2024, 2, 5))]),
            Some((DateOrder::DayFirst, false)),
        );
        assert_inferred(
            &["1/31/2024", "2/5/2024"],
            ColumnData::Date(vec![Some(date(2024, 1, 31)), Some(date(2024, 2, 5))]),
            Some((DateOrder::MonthFirst, false)),
        );
    }

    #[test]
    fn written_dates_that_fit_both_orders_are_day_first_and_ambiguous() {
        assert_inferred(
            &["05/01/2024", "06/02/2024"],
            ColumnData::Date(vec![Some(date(2024, 1, 5)), Some(date(2024, 2, 6))]),
            Some((DateOrder::DayFirst, true)),
        );
        // Both readings agree here, but rows that were not read could differ.
        assert_inferred(
            &["05/05/2024"],
            ColumnData::Date(vec![Some(date(2024, 5, 5))]),
            Some((DateOrder::DayFirst, true)),
        );
    }

    #[test]
    fn written_dates_without_an_order() {
        assert_inferred(
            &["31 Oct 2024", "Oct 31, 2024"],
            ColumnData::Date(vec![Some(date(2024, 10, 31)); 2]),
            None,
        );
        for value in ["2024/01/31", "2024-1-31"] {
            assert_inferred(
                &[value],
                ColumnData::Date(vec![Some(date(2024, 1, 31))]),
                None,
            );
        }
    }

    #[test]
    fn written_and_iso_dates_mix() {
        assert_inferred(
            &["2024-01-31", "31/01/2024"],
            ColumnData::Date(vec![Some(date(2024, 1, 31)); 2]),
            Some((DateOrder::DayFirst, false)),
        );
        assert_inferred(
            &["2024-01-31T10:20:30", "31/01/2024"],
            ColumnData::Timestamp(vec![Some(at(10, 20, 30)), Some(at(0, 0, 0))]),
            Some((DateOrder::DayFirst, false)),
        );
    }

    #[test]
    fn written_timestamps() {
        assert_inferred(
            &["1/31/2024 10:20 AM", "1/31/2024 9:05 PM"],
            ColumnData::Timestamp(vec![Some(at(10, 20, 0)), Some(at(21, 5, 0))]),
            Some((DateOrder::MonthFirst, false)),
        );
        assert_inferred(
            &["31/01/2024", "31/01/2024 10:20"],
            ColumnData::Timestamp(vec![Some(at(0, 0, 0)), Some(at(10, 20, 0))]),
            Some((DateOrder::DayFirst, false)),
        );
    }

    #[test]
    fn nulls_in_written_columns_are_kept_in_place() {
        assert_inferred(
            &["", "1/31/2024", ""],
            ColumnData::Date(vec![None, Some(date(2024, 1, 31)), None]),
            Some((DateOrder::MonthFirst, false)),
        );
    }

    #[test]
    fn rejected_written_dates_give_text() {
        for values in [
            // No single order fits.
            &["31/01/2024", "01/31/2024"][..],
            // Offsets never mix with written forms.
            &["31/01/2024", "2024-01-31T10:20Z"],
            &["31/01/2024 10:20Z"],
            // Two-digit years.
            &["1/31/24", "31-Oct-24"],
            &["10-12-14"],
            &["31/02/2024"],
            &["31/01-2024"],
            &[" 31/01/2024"],
            &["31 Okt 2024"],
            &["1/31/2024 13:00 PM"],
            &["31/01/2024", "N/A"],
            &["1.2.3"],
        ] {
            assert_inferred(values, ColumnData::Text(raw(values)), None);
        }
    }

    #[test]
    fn iso_columns_have_no_order() {
        for values in [
            &["2024-01-31"][..],
            &["2024-01-31T10:20"],
            &["2024-01-31T10:20Z"],
            &["1.5"],
        ] {
            assert_eq!(infer_column(raw(values)).1, None, "{values:?}");
        }
    }

    #[test]
    fn infer_type_gives_the_type_without_the_values() {
        for (values, expected) in [
            (&["1", ""][..], DataType::Integer),
            (&["1/31/2024"], DataType::Date),
            (&["31/01/2024 10:20"], DataType::Timestamp),
            (&["1", "x"], DataType::Text),
            (&["", ""], DataType::Text),
            (&[], DataType::Text),
        ] {
            assert_eq!(infer_type(&raw(values)), expected, "{values:?}");
        }
    }
}
