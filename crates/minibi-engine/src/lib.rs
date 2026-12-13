//! Data engine for miniBI: reading, typing and aggregating data files.
//!
//! This crate holds all of miniBI's data logic and has no UI dependencies.

mod error;
mod source;
mod table;

pub use error::EngineError;
pub use source::SourceSpec;
pub use table::{Column, Preview, Table};

/// Number of data rows read for an import preview.
pub const PREVIEW_ROW_LIMIT: usize = 100;

/// Reads the header and up to `max_rows` data rows of a source.
///
/// Stops reading after `max_rows + 1` rows; it never reads the whole source.
/// Every value is returned as text, and an empty cell is an empty string.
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
/// use minibi_engine::{preview, SourceSpec};
///
/// let path = std::env::temp_dir().join("minibi_preview_doctest.csv");
/// std::fs::write(&path, "id,city\n1,Cairo\n2,Giza\n3,Aswan\n").unwrap();
///
/// let spec = SourceSpec::from_path(&path).unwrap();
/// let result = preview(&spec, 2).unwrap();
/// assert_eq!(result.table.columns[1].values, ["Cairo", "Giza"]);
/// assert!(result.truncated);
/// # std::fs::remove_file(&path).unwrap();
/// ```
pub fn preview(spec: &SourceSpec, max_rows: usize) -> Result<Preview, EngineError> {
    match spec {
        SourceSpec::Csv { path } => source::csv::preview_file(path, max_rows),
    }
}
