//! Errors returned by the engine.

use std::path::PathBuf;

/// Everything that can go wrong while reading a data source.
///
/// Messages are written to be shown to a user as-is.
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    /// The file does not exist.
    #[error("File not found: {}", path.display())]
    NotFound {
        /// Path that was looked up.
        path: PathBuf,
    },

    /// The file exists but could not be opened or read.
    #[error("Could not read {}: {source}", path.display())]
    Io {
        /// Path of the file being read.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },

    /// The file's extension does not match any supported format.
    #[error("Unsupported file format: {}. Only CSV files are supported.", path.display())]
    UnsupportedFormat {
        /// Path whose extension was rejected.
        path: PathBuf,
    },

    /// The file has no header row.
    #[error("The file is empty: {}", path.display())]
    EmptyFile {
        /// Path of the empty file.
        path: PathBuf,
    },

    /// The file is not valid CSV, for example a row has a different number
    /// of fields than the header.
    #[error("Invalid CSV{}: {message}", line_suffix(*line))]
    Parse {
        /// 1-based line number of the offending record, when known.
        line: Option<u64>,
        /// Description of the problem.
        message: String,
    },

    /// The file contains bytes that are not valid UTF-8.
    #[error("The file is not valid UTF-8{}", line_suffix(*line))]
    InvalidUtf8 {
        /// 1-based line number of the offending record, when known.
        line: Option<u64>,
    },

    /// A query asked for a column past the last one. The message counts
    /// columns from 1.
    #[error(
        "Column {} does not exist: the file has {}. It may have changed since it was imported.",
        index.saturating_add(1),
        columns(*column_count)
    )]
    ColumnNotFound {
        /// Position asked for, from 0.
        index: usize,
        /// Number of columns in the file.
        column_count: usize,
    },
}

/// Formats a number of columns, such as `"1 column"` or `"3 columns"`.
fn columns(count: usize) -> String {
    let noun = if count == 1 { "column" } else { "columns" };
    format!("{count} {noun}")
}

/// Formats an optional line number as `" at line N"`, or nothing.
fn line_suffix(line: Option<u64>) -> String {
    line.map(|n| format!(" at line {n}")).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_message_includes_line_when_known() {
        let err = EngineError::Parse {
            line: Some(3),
            message: "bad".into(),
        };
        assert_eq!(err.to_string(), "Invalid CSV at line 3: bad");
    }

    #[test]
    fn utf8_message_omits_line_when_unknown() {
        let err = EngineError::InvalidUtf8 { line: None };
        assert_eq!(err.to_string(), "The file is not valid UTF-8");
    }

    #[test]
    fn column_message_counts_from_one() {
        let message = |index, column_count| {
            EngineError::ColumnNotFound {
                index,
                column_count,
            }
            .to_string()
        };
        assert_eq!(
            message(4, 3),
            "Column 5 does not exist: the file has 3 columns. \
             It may have changed since it was imported."
        );
        assert!(message(1, 1).contains("the file has 1 column."));
        // Must not overflow: the position comes from outside the engine.
        assert!(message(usize::MAX, 1).starts_with("Column "));
    }
}
