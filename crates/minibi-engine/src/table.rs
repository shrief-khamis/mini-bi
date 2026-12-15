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

/// One column of a [`Preview`]: its name, type, and values formatted as text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewColumn {
    /// Column name, taken from the header row.
    pub name: String,
    /// Inferred type of the column.
    pub data_type: DataType,
    /// Values in row order, formatted by [`ColumnData::display`]. A null is `None`.
    pub values: Vec<Option<String>>,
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

impl Preview {
    /// Builds the preview of `table`, formatting every value for display.
    ///
    /// # Examples
    ///
    /// ```
    /// use minibi_engine::{Column, ColumnData, DataType, Preview, Table};
    ///
    /// let table = Table {
    ///     columns: vec![Column { name: "ok".into(), data: ColumnData::Boolean(vec![Some(true), None]) }],
    /// };
    /// let preview = Preview::new(&table, false);
    /// assert_eq!(preview.columns[0].data_type, DataType::Boolean);
    /// assert_eq!(preview.columns[0].values, [Some("true".into()), None]);
    /// ```
    #[must_use]
    pub fn new(table: &Table, truncated: bool) -> Self {
        let columns = table
            .columns
            .iter()
            .map(|column| PreviewColumn {
                name: column.name.clone(),
                data_type: column.data.data_type(),
                values: column.data.display(),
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
            ],
        };
        let json = serde_json::to_value(Preview::new(&table, false)).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "columns": [
                    { "name": "id", "dataType": "integer", "values": ["1", "2"] },
                    { "name": "amount", "dataType": "float", "values": ["10.5", null] },
                    { "name": "city", "dataType": "text", "values": ["Cairo", null] },
                    { "name": "active", "dataType": "boolean", "values": ["true", "false"] },
                    { "name": "day", "dataType": "date", "values": ["2024-01-31", null] },
                    { "name": "at", "dataType": "timestamp", "values": ["2024-01-31 10:20:30", null] }
                ],
                "truncated": false
            })
        );
    }
}
