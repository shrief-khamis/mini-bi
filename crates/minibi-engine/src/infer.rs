//! Column type inference: picking a column's type from its text values and
//! converting the values to it.
//!
//! Independent of any source format, so every source can use it.

use crate::types::{ColumnData, parse_boolean, parse_float, parse_integer};

/// Infers the type of a column from its raw text values and converts them.
///
/// `raw` holds one entry per row, with `None` for an empty cell; callers must
/// not pass `Some("")`. Nulls are ignored when choosing the type.
///
/// Tries Boolean, then Integer, then Float, and picks the first type that
/// every non-null value parses as. Otherwise, and when every value is null or
/// there are no rows, the column is Text. Inference cannot fail.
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
    fn all_nulls_give_text() {
        assert_eq!(infer(&["", ""]), ColumnData::Text(vec![None, None]));
    }

    #[test]
    fn no_rows_give_text() {
        assert_eq!(infer(&[]), ColumnData::Text(Vec::new()));
    }
}
