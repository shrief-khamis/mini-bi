//! In-memory tables: named columns of values.
//!
//! Every value is text for now; typed columns come later.

use serde::Serialize;

/// One named column of a table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Column {
    /// Column name, taken from the header row.
    pub name: String,
    /// Values in row order. An empty cell is an empty string.
    pub values: Vec<String>,
}

/// A table stored column by column. All columns have the same length.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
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
    /// use minibi_engine::{Column, Table};
    ///
    /// let table = Table {
    ///     columns: vec![Column { name: "id".into(), values: vec!["1".into(), "2".into()] }],
    /// };
    /// assert_eq!(table.row_count(), 2);
    /// assert_eq!(Table::default().row_count(), 0);
    /// ```
    #[must_use]
    pub fn row_count(&self) -> usize {
        self.columns.first().map_or(0, |c| c.values.len())
    }
}

/// The first rows of a source, as shown to the user before importing it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    /// Header and the rows that were read.
    pub table: Table,
    /// `true` if the source has more rows than `table` holds.
    pub truncated: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_serializes_to_contract_shape() {
        let preview = Preview {
            table: Table {
                columns: vec![
                    Column {
                        name: "id".into(),
                        values: vec!["1".into(), "2".into()],
                    },
                    Column {
                        name: "city".into(),
                        values: vec!["Cairo".into(), String::new()],
                    },
                ],
            },
            truncated: false,
        };
        let json = serde_json::to_value(&preview).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "table": {
                    "columns": [
                        { "name": "id", "values": ["1", "2"] },
                        { "name": "city", "values": ["Cairo", ""] }
                    ]
                },
                "truncated": false
            })
        );
    }
}
