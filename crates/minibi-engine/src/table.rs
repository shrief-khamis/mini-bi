//! In-memory tables of typed columns, and the preview sent to the frontend.

use serde::Serialize;

use crate::types::{ColumnData, DataType};

/// One named, typed column of a table.
#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    /// Column name, taken from the header row.
    pub name: String,
    /// Values in row order. A null is `None`.
    pub data: ColumnData,
}

/// A table stored column by column. All columns have the same length.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Table {
    /// Columns in source order.
    pub columns: Vec<Column>,
}

impl Table {
    /// Number of rows, which is the length of every column.
    ///
    /// # Examples
    ///
    /// ```
    /// use minibi_engine::{Column, ColumnData, Table};
    ///
    /// let table = Table {
    ///     columns: vec![Column { name: "id".into(), data: ColumnData::Integer(vec![Some(1), None]) }],
    /// };
    /// assert_eq!(table.row_count(), 2);
    /// assert_eq!(Table::default().row_count(), 0);
    /// ```
    #[must_use]
    pub fn row_count(&self) -> usize {
        self.columns.first().map_or(0, |c| c.data.len())
    }
}

/// A cell that had text in the source but did not fit the type chosen for
/// its column, and so became null.
///
/// Serialized in camelCase as `{"row": 2, "value": "N/A"}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Conflict {
    /// Index of the data row, from 0, not counting the header.
    pub row: usize,
    /// The cell's original text, exactly as in the source.
    pub value: String,
}

/// One column of a [`Preview`]: its name, types, values formatted as text, and
/// the cells that did not fit its type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewColumn {
    /// Column name, taken from the header row.
    pub name: String,
    /// Type in effect: the one chosen in [`ImportOptions`](crate::ImportOptions)
    /// if any, otherwise [`inferred_type`](Self::inferred_type).
    pub data_type: DataType,
    /// Type inferred from the values read, whatever type was chosen.
    pub inferred_type: DataType,
    /// Values in row order, formatted by [`ColumnData::display`]. A null is `None`.
    pub values: Vec<Option<String>>,
    /// Cells that became null because they did not fit `data_type`, in row
    /// order. Always empty when the inferred type is in effect.
    pub conflicts: Vec<Conflict>,
}

/// The first rows of a source, as shown to the user before importing it.
///
/// This is what crosses to the frontend, so values are already formatted as text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    /// Columns in source order, holding the rows that were read.
    pub columns: Vec<PreviewColumn>,
    /// `true` if the source has more rows than `columns` holds.
    pub truncated: bool,
}

/// How a column of a read table got its type: the type inference picked, and
/// the cells lost converting to the type in effect.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ColumnTyping {
    /// Type inferred from the values read.
    pub inferred_type: DataType,
    /// Cells that became null converting to the column's type.
    pub conflicts: Vec<Conflict>,
}

impl Preview {
    /// Builds the preview of `table`, formatting every value for display.
    ///
    /// `typing` has one entry per column of `table`, in the same order.
    pub(crate) fn new(table: &Table, typing: Vec<ColumnTyping>, truncated: bool) -> Self {
        debug_assert_eq!(table.columns.len(), typing.len(), "one typing per column");
        let columns = table
            .columns
            .iter()
            .zip(typing)
            .map(|(column, typing)| PreviewColumn {
                name: column.name.clone(),
                data_type: column.data.data_type(),
                inferred_type: typing.inferred_type,
                values: column.data.display(),
                conflicts: typing.conflicts,
            })
            .collect();
        Self { columns, truncated }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    #[test]
    fn preview_serializes_to_contract_shape() {
        let day = NaiveDate::from_ymd_opt(2024, 1, 31).unwrap();
        let table = Table {
            columns: vec![
                Column {
                    name: "id".into(),
                    data: ColumnData::Integer(vec![Some(1), Some(2)]),
                },
                Column {
                    name: "amount".into(),
                    data: ColumnData::Float(vec![Some(10.5), None]),
                },
                Column {
                    name: "city".into(),
                    data: ColumnData::Text(vec![Some("Cairo".into()), None]),
                },
                Column {
                    name: "active".into(),
                    data: ColumnData::Boolean(vec![Some(true), Some(false)]),
                },
                Column {
                    name: "day".into(),
                    data: ColumnData::Date(vec![Some(day), None]),
                },
                Column {
                    name: "at".into(),
                    data: ColumnData::Timestamp(vec![day.and_hms_opt(10, 20, 30), None]),
                },
                Column {
                    name: "zip".into(),
                    data: ColumnData::Integer(vec![Some(7), None]),
                },
            ],
        };
        let inferred = |data_type| ColumnTyping {
            inferred_type: data_type,
            conflicts: Vec::new(),
        };
        let typing = vec![
            inferred(DataType::Integer),
            inferred(DataType::Float),
            inferred(DataType::Text),
            inferred(DataType::Boolean),
            inferred(DataType::Date),
            inferred(DataType::Timestamp),
            // Overridden: inferred as Text, read as Integer with one conflict.
            ColumnTyping {
                inferred_type: DataType::Text,
                conflicts: vec![Conflict {
                    row: 1,
                    value: "N/A".into(),
                }],
            },
        ];
        let json = serde_json::to_value(Preview::new(&table, typing, false)).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "columns": [
                    { "name": "id", "dataType": "integer", "inferredType": "integer", "values": ["1", "2"], "conflicts": [] },
                    { "name": "amount", "dataType": "float", "inferredType": "float", "values": ["10.5", null], "conflicts": [] },
                    { "name": "city", "dataType": "text", "inferredType": "text", "values": ["Cairo", null], "conflicts": [] },
                    { "name": "active", "dataType": "boolean", "inferredType": "boolean", "values": ["true", "false"], "conflicts": [] },
                    { "name": "day", "dataType": "date", "inferredType": "date", "values": ["2024-01-31", null], "conflicts": [] },
                    { "name": "at", "dataType": "timestamp", "inferredType": "timestamp", "values": ["2024-01-31 10:20:30", null], "conflicts": [] },
                    {
                        "name": "zip",
                        "dataType": "integer",
                        "inferredType": "text",
                        "values": ["7", null],
                        "conflicts": [{ "row": 1, "value": "N/A" }]
                    }
                ],
                "truncated": false
            })
        );
    }
}
