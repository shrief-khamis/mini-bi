//! Data engine for miniBI: reading, typing and aggregating data files.
//!
//! This crate holds all of miniBI's data logic and has no UI dependencies.

mod error;
mod infer;
mod source;
mod table;
mod types;

pub use error::EngineError;
pub use source::SourceSpec;
pub use table::{Column, Preview, PreviewColumn, Table};
pub use types::{ColumnData, DataType};

/// Number of data rows read for an import preview.
pub const PREVIEW_ROW_LIMIT: usize = 100;

/// Reads the header and up to `max_rows` data rows of a source.
///
/// Stops reading after `max_rows + 1` rows; it never reads the whole source.
/// Each column's type is inferred from the rows read (see [`DataType`]), and
/// its values are returned formatted as text. An empty cell is null (`None`).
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
/// use minibi_engine::{preview, DataType, SourceSpec};
///
/// let path = std::env::temp_dir().join("minibi_preview_doctest.csv");
/// std::fs::write(&path, "id,city\n1,Cairo\n2,\n3,Aswan\n").unwrap();
///
/// let spec = SourceSpec::from_path(&path).unwrap();
/// let result = preview(&spec, 2).unwrap();
/// assert_eq!(result.columns[0].data_type, DataType::Integer);
/// assert_eq!(result.columns[0].values, [Some("1".into()), Some("2".into())]);
/// assert_eq!(result.columns[1].data_type, DataType::Text);
/// assert_eq!(result.columns[1].values, [Some("Cairo".into()), None]);
/// assert!(result.truncated);
/// # std::fs::remove_file(&path).unwrap();
/// ```
pub fn preview(spec: &SourceSpec, max_rows: usize) -> Result<Preview, EngineError> {
    match spec {
        SourceSpec::Csv { path } => source::csv::preview_file(path, max_rows),
    }
}
