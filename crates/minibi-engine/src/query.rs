//! Declarative queries on a source, and the results sent to the frontend.
//!
//! A query describes data only: nothing here knows what the result is used for.

use serde::{Deserialize, Serialize};

use crate::table::{Column, Conflict};
use crate::types::{ColumnData, DataType};

/// Most conflicts listed in [`ResultColumn::conflict_examples`].
///
/// A whole file can hold very many conflicts, so only their count is complete.
/// A few examples are enough to show the user what kind of value did not fit.
pub const CONFLICT_EXAMPLE_LIMIT: usize = 5;

/// What to read from a source.
///
/// Deserialized from camelCase JSON, such as `{"columns": [2, 0]}`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Query {
    /// Positions of the columns to return, from 0, in the order wanted.
    ///
    /// Columns are identified by position rather than name because CSV headers
    /// can repeat. A position listed twice is returned twice.
    pub columns: Vec<usize>,
}

/// The answer to a [`Query`]. Serialized in camelCase.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryResult {
    /// The requested columns, in the order of [`Query::columns`].
    ///
    /// All have [`row_count`](Self::row_count) values, so the values at one
    /// index belong to the same row.
    pub columns: Vec<ResultColumn>,
    /// Number of data rows read, whether or not any column was requested.
    pub row_count: usize,
}

/// One column of a [`QueryResult`]. Serialized in camelCase.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultColumn {
    /// Column name, taken from the header row.
    pub name: String,
    /// Type of `values`.
    pub data_type: DataType,
    /// Values in row order, nulls included. See [`ColumnData`] for their JSON form.
    pub values: ColumnData,
    /// Number of cells that became null because they did not fit `data_type`.
    /// Empty cells are null too, but are not counted.
    pub conflict_count: usize,
    /// The first of those cells in row order, at most [`CONFLICT_EXAMPLE_LIMIT`].
    pub conflict_examples: Vec<Conflict>,
}

impl QueryResult {
    /// Builds the result from the columns read, each with all of its conflicts
    /// in row order.
    pub(crate) fn new(columns: Vec<(Column, Vec<Conflict>)>, row_count: usize) -> Self {
        debug_assert!(
            columns.iter().all(|(c, _)| c.data.len() == row_count),
            "every column must have one value per row"
        );
        let columns = columns
            .into_iter()
            .map(|(column, mut conflicts)| {
                let conflict_count = conflicts.len();
                conflicts.truncate(CONFLICT_EXAMPLE_LIMIT);
                ResultColumn {
                    name: column.name,
                    data_type: column.data.data_type(),
                    values: column.data,
                    conflict_count,
                    conflict_examples: conflicts,
                }
            })
            .collect();
        Self { columns, row_count }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use serde_json::json;

    #[test]
    fn query_deserializes_from_json() {
        let query: Query = serde_json::from_str(r#"{"columns": [2, 0, 2]}"#).unwrap();
        assert_eq!(query.columns, [2, 0, 2]);
        assert!(serde_json::from_str::<Query>(r#"{"columns": [-1]}"#).is_err());
        assert!(serde_json::from_str::<Query>("{}").is_err());
    }

    #[test]
    fn result_serializes_every_type_with_nulls() {
        let day = NaiveDate::from_ymd_opt(2024, 1, 31).unwrap();
        let cases = [
            (
                ColumnData::Boolean(vec![Some(true), None]),
                "boolean",
                json!([true, null]),
            ),
            (
                ColumnData::Integer(vec![Some(-7), None]),
                "integer",
                json!([-7, null]),
            ),
            (
                ColumnData::Float(vec![Some(7.0), None]),
                "float",
                json!([7.0, null]),
            ),
            (
                ColumnData::Date(vec![Some(day), None]),
                "date",
                json!(["2024-01-31", null]),
            ),
            (
                ColumnData::Timestamp(vec![day.and_hms_opt(10, 20, 30), None]),
                "timestamp",
                json!(["2024-01-31 10:20:30", null]),
            ),
            (
                ColumnData::Text(vec![Some("x".into()), None]),
                "text",
                json!(["x", null]),
            ),
        ];
        for (data, data_type, values) in cases {
            let column = Column {
                name: "a".into(),
                data,
            };
            let conflict = Conflict {
                row: 1,
                value: "N/A".into(),
            };
            let result = QueryResult::new(vec![(column, vec![conflict])], 2);
            assert_eq!(
                serde_json::to_value(result).unwrap(),
                json!({
                    "columns": [{
                        "name": "a",
                        "dataType": data_type,
                        "values": values,
                        "conflictCount": 1,
                        "conflictExamples": [{ "row": 1, "value": "N/A" }],
                    }],
                    "rowCount": 2,
                })
            );
        }
    }
}
