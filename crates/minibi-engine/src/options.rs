//! Options the user picks when importing a source.

use serde::Deserialize;

use crate::dates::DateOrder;
use crate::types::DataType;

/// Choices that change how a source is read.
///
/// Deserialized from camelCase JSON, such as
/// `{"columnTypes": ["integer", null, "date"], "dateOrders": [null, null, "monthFirst"]}`.
///
/// # Examples
///
/// ```
/// use minibi_engine::{DataType, ImportOptions};
///
/// // Read the second column as Integer; infer every other column's type.
/// let options = ImportOptions {
///     column_types: vec![None, Some(DataType::Integer)],
///     ..ImportOptions::default()
/// };
/// assert_eq!(options.column_type(1), Some(DataType::Integer));
/// assert_eq!(options.column_type(0), None);
/// assert_eq!(options.column_type(5), None);
/// assert_eq!(ImportOptions::default().column_type(0), None);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportOptions {
    /// The type chosen for each column, by position: index `i` is column `i`.
    ///
    /// `None`, or an index past the end, means the column keeps its inferred
    /// type. Entries past the last column are ignored. Columns are matched by
    /// position rather than name because CSV headers can repeat.
    pub column_types: Vec<Option<DataType>>,
    /// The day and month order chosen for each column, by position as in
    /// [`column_types`](Self::column_types).
    ///
    /// `None`, or an index past the end, means the order is worked out from the
    /// column's values. Entries past the last column are ignored, and so is the
    /// order of a column that is not read as Date or Timestamp. Missing from
    /// JSON, no order is chosen.
    #[serde(default)]
    pub date_orders: Vec<Option<DateOrder>>,
}

impl ImportOptions {
    /// The type chosen for the column at `index`, or `None` to use the
    /// inferred type.
    ///
    /// # Examples
    ///
    /// ```
    /// use minibi_engine::{DataType, ImportOptions};
    ///
    /// let options = ImportOptions {
    ///     column_types: vec![Some(DataType::Text)],
    ///     ..ImportOptions::default()
    /// };
    /// assert_eq!(options.column_type(0), Some(DataType::Text));
    /// assert_eq!(options.column_type(1), None);
    /// ```
    #[must_use]
    pub fn column_type(&self, index: usize) -> Option<DataType> {
        self.column_types.get(index).copied().flatten()
    }

    /// The day and month order chosen for the column at `index`, or `None` to
    /// work it out from the column's values.
    ///
    /// # Examples
    ///
    /// ```
    /// use minibi_engine::{DateOrder, ImportOptions};
    ///
    /// let options = ImportOptions {
    ///     date_orders: vec![None, Some(DateOrder::MonthFirst)],
    ///     ..ImportOptions::default()
    /// };
    /// assert_eq!(options.date_order(1), Some(DateOrder::MonthFirst));
    /// assert_eq!(options.date_order(0), None);
    /// assert_eq!(options.date_order(2), None);
    /// ```
    #[must_use]
    pub fn date_order(&self, index: usize) -> Option<DateOrder> {
        self.date_orders.get(index).copied().flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deserializes_from_camel_case_json() {
        let options: ImportOptions =
            serde_json::from_str(r#"{"columnTypes": ["integer", null, "date"]}"#).unwrap();
        assert_eq!(
            options.column_types,
            [Some(DataType::Integer), None, Some(DataType::Date)]
        );
    }

    #[test]
    fn deserializes_every_type_name() {
        let options: ImportOptions = serde_json::from_str(
            r#"{"columnTypes": ["boolean", "integer", "float", "date", "timestamp", "text"]}"#,
        )
        .unwrap();
        assert_eq!(
            options.column_types,
            [
                Some(DataType::Boolean),
                Some(DataType::Integer),
                Some(DataType::Float),
                Some(DataType::Date),
                Some(DataType::Timestamp),
                Some(DataType::Text),
            ]
        );
    }

    #[test]
    fn unknown_type_is_an_error() {
        for json in [
            r#"{"columnTypes": ["decimal"]}"#,
            r#"{"columnTypes": ["Integer"]}"#,
        ] {
            assert!(
                serde_json::from_str::<ImportOptions>(json).is_err(),
                "{json}"
            );
        }
    }

    #[test]
    fn deserializes_date_orders() {
        let options: ImportOptions = serde_json::from_str(
            r#"{"columnTypes": [], "dateOrders": ["dayFirst", null, "monthFirst"]}"#,
        )
        .unwrap();
        assert_eq!(
            options.date_orders,
            [Some(DateOrder::DayFirst), None, Some(DateOrder::MonthFirst)]
        );
        let options: ImportOptions = serde_json::from_str(r#"{"columnTypes": []}"#).unwrap();
        assert!(options.date_orders.is_empty());
    }

    #[test]
    fn unknown_date_order_is_an_error() {
        for order in ["yearFirst", "DayFirst", ""] {
            let json = format!(r#"{{"columnTypes": [], "dateOrders": ["{order}"]}}"#);
            assert!(
                serde_json::from_str::<ImportOptions>(&json).is_err(),
                "{json}"
            );
        }
    }
}
