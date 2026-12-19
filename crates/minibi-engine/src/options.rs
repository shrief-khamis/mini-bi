//! Options the user picks when importing a source.

use serde::Deserialize;

use crate::types::DataType;

/// Choices that change how a source is read.
///
/// Deserialized from camelCase JSON, such as
/// `{"columnTypes": ["integer", null, "date"]}`.
///
/// # Examples
///
/// ```
/// use minibi_engine::{DataType, ImportOptions};
///
/// // Read the second column as Integer; infer every other column's type.
/// let options = ImportOptions { column_types: vec![None, Some(DataType::Integer)] };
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
    /// let options = ImportOptions { column_types: vec![Some(DataType::Text)] };
    /// assert_eq!(options.column_type(0), Some(DataType::Text));
    /// assert_eq!(options.column_type(1), None);
    /// ```
    #[must_use]
    pub fn column_type(&self, index: usize) -> Option<DataType> {
        self.column_types.get(index).copied().flatten()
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
}
