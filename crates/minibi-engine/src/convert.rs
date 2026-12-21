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
//! - Date also reads timestamps, unzoned or ISO with a zero offset, dropping the time.
//! - Timestamp reads dates as midnight, and mixes unzoned and zero-offset values.
//! - Date and Timestamp read every form in [`crate::dates`], two-digit years included.
//! - Text keeps every value exactly as written.

use chrono::{NaiveDate, NaiveDateTime};

use crate::dates::{DateOrder, Written, parse_written_timestamp};
use crate::table::{Conflict, DateOrderInfo};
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
/// For Date and Timestamp, day and month are read in the `chosen` order. If that
/// is `None`, the order that leaves fewer conflicts is used; on a tie, day first
/// is used and reported as ambiguous. The order is returned as `None` if it makes
/// no difference to the values. Other types ignore `chosen`.
///
/// This is the conversion for user-chosen types and orders. The preview uses it on the
/// rows it reads, and loading a whole source is meant to reuse it unchanged,
/// so that the preview and the loaded data agree.
pub(crate) fn convert_column(
    raw: &[Option<String>],
    to: DataType,
    chosen: Option<DateOrder>,
) -> (ColumnData, Vec<Conflict>, Option<DateOrderInfo>) {
    debug_assert!(
        !raw.iter().any(|cell| cell.as_deref() == Some("")),
        "empty cells must be passed as None"
    );
    let mut conflicts = Vec::new();
    let mut date_order = None;
    let data = match to {
        DataType::Boolean => ColumnData::Boolean(convert(raw, boolean, &mut conflicts)),
        DataType::Integer => ColumnData::Integer(convert(raw, integer, &mut conflicts)),
        DataType::Float => ColumnData::Float(convert(raw, float, &mut conflicts)),
        DataType::Date => {
            let values;
            (values, conflicts, date_order) = convert_dates(raw, date, chosen);
            ColumnData::Date(values)
        }
        DataType::Timestamp => {
            let values;
            (values, conflicts, date_order) = convert_dates(raw, timestamp, chosen);
            ColumnData::Timestamp(values)
        }
        // Every non-empty text is valid Text, so there are no conflicts.
        DataType::Text => ColumnData::Text(raw.to_vec()),
    };
    (data, conflicts, date_order)
}

/// Converts with `parse` in the `chosen` order, or in the one that fits better.
/// See [`convert_column`] for the rules and the results.
fn convert_dates<T>(
    raw: &[Option<String>],
    parse: fn(&str, DateOrder) -> Option<Written<T>>,
    chosen: Option<DateOrder>,
) -> (Vec<Option<T>>, Vec<Conflict>, Option<DateOrderInfo>) {
    let read = |order| {
        let mut conflicts = Vec::new();
        let mut order_dependent = false;
        let parse = |s: &str| {
            let written = parse(s, order)?;
            order_dependent |= written.order_dependent;
            Some(written.value)
        };
        let values = convert(raw, parse, &mut conflicts);
        (values, conflicts, order_dependent)
    };

    if let Some(order) = chosen {
        let (values, conflicts, mut order_dependent) = read(order);
        // If every value that depends on the order only fits the other one, the
        // order still matters: it is why they are conflicts. Without this, the
        // user could not see it to switch back.
        order_dependent = order_dependent
            || conflicts.iter().any(|conflict| {
                parse(&conflict.value, order.other()).is_some_and(|w| w.order_dependent)
            });
        let ambiguous = false;
        let date_order = order_dependent.then_some(DateOrderInfo { order, ambiguous });
        return (values, conflicts, date_order);
    }

    let day_first = read(DateOrder::DayFirst);
    let month_first = read(DateOrder::MonthFirst);
    let ambiguous = day_first.1.len() == month_first.1.len();
    let (order, (values, conflicts, order_dependent)) = if month_first.1.len() < day_first.1.len() {
        (DateOrder::MonthFirst, month_first)
    } else {
        (DateOrder::DayFirst, day_first)
    };
    let date_order = order_dependent.then_some(DateOrderInfo { order, ambiguous });
    (values, conflicts, date_order)
}

/// Parses every non-null value with `parse`, keeping nulls in place and
/// pushing a [`Conflict`] for each value that does not parse.
fn convert<T>(
    raw: &[Option<String>],
    mut parse: impl FnMut(&str) -> Option<T>,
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

/// A date, or the date of a timestamp, in any form [`timestamp`] reads.
fn date(s: &str, order: DateOrder) -> Option<Written<NaiveDate>> {
    timestamp(s, order).map(|written| written.map(|t| t.date()))
}

/// An ISO timestamp, unzoned or with a zero UTC offset, or any form in
/// [`crate::dates`]. A date is read as its midnight. A zero-offset value keeps
/// its UTC clock reading.
fn timestamp(s: &str, order: DateOrder) -> Option<Written<NaiveDateTime>> {
    let s = s.trim();
    match parse_timestamp(s).or_else(|| parse_utc_timestamp(s)) {
        Some(value) => Some(Written {
            value,
            order_dependent: false,
        }),
        None => parse_written_timestamp(s, order, true),
    }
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

    /// Converts to `to` with no order chosen, leaving out the order used.
    fn convert_to(raw: &[Option<String>], to: DataType) -> (ColumnData, Vec<Conflict>) {
        let (data, conflicts, _) = convert_column(raw, to, None);
        (data, conflicts)
    }

    /// Converts `values` and asserts each one is a conflict (null).
    fn assert_all_conflict(values: &[&str], to: DataType) {
        let (data, conflicts) = convert_to(&raw(values), to);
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
        let (data, conflicts) = convert_to(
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
        let (data, _) = convert_to(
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
        let (data, conflicts) = convert_to(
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
        let (data, conflicts) = convert_to(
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
        let (data, conflicts) = convert_to(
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
        let (data, conflicts) = convert_to(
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
        let (data, conflicts) = convert_to(&values, DataType::Text);
        assert_eq!(data, ColumnData::Text(values));
        assert!(conflicts.is_empty());
    }

    #[test]
    fn conflicts_record_row_and_original_text_and_nulls_stay_in_place() {
        let (data, conflicts) =
            convert_to(&raw(&["1", "", "N/A", " 2 ", "", "  "]), DataType::Integer);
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
            let (data, conflicts) = convert_to(&[], to);
            assert!(data.is_empty());
            assert_eq!(data.data_type(), to);
            assert!(conflicts.is_empty());

            let (data, conflicts) = convert_to(&[None, None], to);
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
            let (data, _) = convert_to(&values, to);
            assert_eq!(data.len(), values.len());
        }
    }

    /// Converts `values` in the `chosen` order and asserts the values as
    /// displayed, the rows in conflict, and the order used with whether it is
    /// ambiguous.
    #[track_caller]
    fn assert_converted(
        values: &[&str],
        to: DataType,
        chosen: Option<DateOrder>,
        displayed: &[Option<&str>],
        order: Option<(DateOrder, bool)>,
    ) {
        let raw = raw(values);
        let (data, conflicts, date_order) = convert_column(&raw, to, chosen);
        let expected: Vec<_> = displayed.iter().map(|v| v.map(str::to_owned)).collect();
        assert_eq!(data.data_type(), to);
        assert_eq!(data.display(), expected, "{values:?}");
        let lost: Vec<usize> = (0..raw.len())
            .filter(|&row| raw[row].is_some() && expected[row].is_none())
            .collect();
        let rows: Vec<usize> = conflicts.iter().map(|c| c.row).collect();
        assert_eq!(rows, lost, "{values:?}");
        let order = order.map(|(order, ambiguous)| DateOrderInfo { order, ambiguous });
        assert_eq!(date_order, order, "{values:?}");
    }

    #[test]
    fn the_order_with_fewer_conflicts_wins() {
        assert_converted(
            &["31/01/2024", "", "N/A"],
            DataType::Date,
            None,
            &[Some("2024-01-31"), None, None],
            Some((DateOrder::DayFirst, false)),
        );
        assert_converted(
            &["31/01/2024", "01/31/2024", "02/28/2024"],
            DataType::Date,
            None,
            &[None, Some("2024-01-31"), Some("2024-02-28")],
            Some((DateOrder::MonthFirst, false)),
        );
    }

    #[test]
    fn a_tie_between_orders_is_day_first_and_ambiguous() {
        assert_converted(
            &["05/01/2024", "N/A"],
            DataType::Date,
            None,
            &[Some("2024-01-05"), None],
            Some((DateOrder::DayFirst, true)),
        );
        // Each order loses one value.
        assert_converted(
            &["31/01/2024", "01/31/2024"],
            DataType::Date,
            None,
            &[Some("2024-01-31"), None],
            Some((DateOrder::DayFirst, true)),
        );
    }

    #[test]
    fn a_chosen_order_is_used_as_is() {
        assert_converted(
            &["05/01/2024", "31/01/2024"],
            DataType::Date,
            Some(DateOrder::MonthFirst),
            &[Some("2024-05-01"), None],
            Some((DateOrder::MonthFirst, false)),
        );
        assert_converted(
            &["05/01/2024"],
            DataType::Timestamp,
            Some(DateOrder::DayFirst),
            &[Some("2024-01-05 00:00:00")],
            Some((DateOrder::DayFirst, false)),
        );
    }

    #[test]
    fn a_chosen_order_that_fits_no_value_is_still_reported() {
        assert_converted(
            &["31/01/2024", "30/01/2024"],
            DataType::Date,
            Some(DateOrder::MonthFirst),
            &[None, None],
            Some((DateOrder::MonthFirst, false)),
        );
    }

    #[test]
    fn no_order_is_reported_when_it_makes_no_difference() {
        for chosen in [None, Some(DateOrder::MonthFirst)] {
            assert_converted(
                &["2024-01-31", "31 Jan 2024", "2024/1/31", "N/A"],
                DataType::Date,
                chosen,
                &[
                    Some("2024-01-31"),
                    Some("2024-01-31"),
                    Some("2024-01-31"),
                    None,
                ],
                None,
            );
            assert_converted(&["N/A", ""], DataType::Date, chosen, &[None, None], None);
            assert_converted(
                &["05/01/2024"],
                DataType::Text,
                chosen,
                &[Some("05/01/2024")],
                None,
            );
        }
    }

    #[test]
    fn two_digit_years_are_read() {
        assert_converted(
            &["1/31/24"],
            DataType::Date,
            None,
            &[Some("2024-01-31")],
            Some((DateOrder::MonthFirst, false)),
        );
        // A two-digit year is always last.
        assert_converted(
            &["24-01-31"],
            DataType::Date,
            None,
            &[Some("2031-01-24")],
            Some((DateOrder::DayFirst, false)),
        );
    }

    #[test]
    fn written_timestamps_convert_to_both_types() {
        let values = ["31/01/2024 10:20", " 31/1/24 9:05 pm ", "2024-01-31T10:20Z"];
        assert_converted(
            &values,
            DataType::Date,
            None,
            &[Some("2024-01-31"); 3],
            Some((DateOrder::DayFirst, false)),
        );
        assert_converted(
            &values,
            DataType::Timestamp,
            None,
            &[
                Some("2024-01-31 10:20:00"),
                Some("2024-01-31 21:05:00"),
                Some("2024-01-31 10:20:00"),
            ],
            Some((DateOrder::DayFirst, false)),
        );
        // No offset is read on written forms.
        assert_converted(
            &["31/01/2024 10:20Z"],
            DataType::Timestamp,
            None,
            &[None],
            None,
        );
    }
}
