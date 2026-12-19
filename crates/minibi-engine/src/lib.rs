//! Data engine for miniBI: reading, typing and aggregating data files.
//!
//! This crate holds all of miniBI's data logic and has no UI dependencies.

mod convert;
mod error;
mod infer;
mod options;
mod source;
mod table;
mod types;

pub use error::EngineError;
pub use options::ImportOptions;
pub use source::SourceSpec;
pub use table::{Column, Conflict, Preview, PreviewColumn, Table};
pub use types::{ColumnData, DataType};

/// Number of data rows read for an import preview.
pub const PREVIEW_ROW_LIMIT: usize = 100;

/// Reads the header and up to `max_rows` data rows of a source.
///
/// Stops reading after `max_rows + 1` rows; it never reads the whole source.
/// Each column's type is inferred from the rows read (see [`DataType`]) and
/// reported as [`PreviewColumn::inferred_type`]. Its values are returned
/// formatted as text. An empty cell is null (`None`).
///
/// A column given a type in [`ImportOptions::column_types`] is instead read as
/// that type, from the original text of its cells. A cell that does not fit
/// becomes null and is listed in [`PreviewColumn::conflicts`] with its
/// original text; empty cells are never conflicts. Columns read as their
/// inferred type have no conflicts.
///
/// # Errors
///
/// - [`EngineError::NotFound`] if the file does not exist.
/// - [`EngineError::Io`] if it cannot be opened or read.
/// - [`EngineError::EmptyFile`] if it has no header row.
/// - [`EngineError::Parse`] if a row read has a different number of fields than the header.
/// - [`EngineError::InvalidUtf8`] if the bytes read are not valid UTF-8.
///
/// # Examples
///
/// ```
/// use minibi_engine::{preview, DataType, ImportOptions, SourceSpec};
///
/// let path = std::env::temp_dir().join("minibi_preview_doctest.csv");
/// std::fs::write(&path, "id,city\n1,Cairo\n2,\n3,Aswan\n").unwrap();
///
/// let spec = SourceSpec::from_path(&path).unwrap();
/// let result = preview(&spec, 2, &ImportOptions::default()).unwrap();
/// assert_eq!(result.columns[0].data_type, DataType::Integer);
/// assert_eq!(result.columns[0].values, [Some("1".into()), Some("2".into())]);
/// assert_eq!(result.columns[1].data_type, DataType::Text);
/// assert_eq!(result.columns[1].values, [Some("Cairo".into()), None]);
/// assert!(result.truncated);
/// # std::fs::remove_file(&path).unwrap();
/// ```
///
/// Choosing a type for a column:
///
/// ```
/// use minibi_engine::{preview, Conflict, DataType, ImportOptions, SourceSpec};
///
/// let path = std::env::temp_dir().join("minibi_preview_override_doctest.csv");
/// std::fs::write(&path, "zip,amount\n007,1.5\n012,N/A\n").unwrap();
///
/// let spec = SourceSpec::from_path(&path).unwrap();
/// let options = ImportOptions { column_types: vec![None, Some(DataType::Float)] };
/// let result = preview(&spec, 100, &options).unwrap();
///
/// let amount = &result.columns[1];
/// assert_eq!(amount.inferred_type, DataType::Text);
/// assert_eq!(amount.data_type, DataType::Float);
/// assert_eq!(amount.values, [Some("1.5".into()), None]);
/// assert_eq!(amount.conflicts, [Conflict { row: 1, value: "N/A".into() }]);
/// # std::fs::remove_file(&path).unwrap();
/// ```
pub fn preview(
    spec: &SourceSpec,
    max_rows: usize,
    options: &ImportOptions,
) -> Result<Preview, EngineError> {
    match spec {
        SourceSpec::Csv { path } => source::csv::preview_file(path, max_rows, options),
    }
}
