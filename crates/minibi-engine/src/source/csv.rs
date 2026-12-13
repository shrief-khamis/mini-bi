//! CSV reading.
//!
//! The external `csv` crate is referred to as `::csv` here, because this
//! module has the same name.

use std::fs::File;
use std::io::{BufReader, ErrorKind as IoErrorKind, Read};
use std::path::Path;

use crate::error::EngineError;
use crate::table::{Column, Preview, Table};

/// Byte order mark that some tools (notably Excel) put at the start of UTF-8 files.
const BOM: char = '\u{feff}';

/// Why reading failed, before the file path is attached.
#[derive(Debug)]
pub(crate) enum ReadError {
    /// No header row.
    Empty,
    /// Error reported by the CSV parser.
    Csv(::csv::Error),
}

impl ReadError {
    /// Converts to an [`EngineError`], attaching the path being read.
    fn into_engine_error(self, path: &Path) -> EngineError {
        let err = match self {
            Self::Empty => {
                return EngineError::EmptyFile {
                    path: path.to_path_buf(),
                };
            }
            Self::Csv(err) => err,
        };
        let line = err.position().map(::csv::Position::line);
        let message = err.to_string();
        match err.into_kind() {
            ::csv::ErrorKind::Io(source) => EngineError::Io {
                path: path.to_path_buf(),
                source,
            },
            ::csv::ErrorKind::Utf8 { .. } => EngineError::InvalidUtf8 { line },
            _ => EngineError::Parse { line, message },
        }
    }
}

/// Opens `path` and reads its header and up to `max_rows` data rows.
pub(crate) fn preview_file(path: &Path, max_rows: usize) -> Result<Preview, EngineError> {
    let file = File::open(path).map_err(|source| {
        if source.kind() == IoErrorKind::NotFound {
            EngineError::NotFound {
                path: path.to_path_buf(),
            }
        } else {
            EngineError::Io {
                path: path.to_path_buf(),
                source,
            }
        }
    })?;
    read_preview(BufReader::new(file), max_rows).map_err(|e| e.into_engine_error(path))
}

/// Reads the header and up to `max_rows` data rows from comma-separated UTF-8 input.
///
/// Reads at most one record past `max_rows`, to find out whether there are more.
/// Rows with a different number of fields than the header are an error.
pub(crate) fn read_preview<R: Read>(input: R, max_rows: usize) -> Result<Preview, ReadError> {
    let mut reader = ::csv::ReaderBuilder::new()
        .delimiter(b',')
        .has_headers(true)
        .flexible(false)
        .from_reader(input);

    let headers = reader.headers().map_err(ReadError::Csv)?;
    if headers.is_empty() {
        return Err(ReadError::Empty);
    }
    let mut columns: Vec<Column> = headers
        .iter()
        .enumerate()
        .map(|(i, name)| Column {
            name: if i == 0 { name.trim_start_matches(BOM) } else { name }.to_owned(),
            values: Vec::new(),
        })
        .collect();

    let mut records = reader.records();
    let mut rows = 0;
    while rows < max_rows {
        let Some(record) = records.next() else { break };
        let record = record.map_err(ReadError::Csv)?;
        for (column, value) in columns.iter_mut().zip(record.iter()) {
            column.values.push(value.to_owned());
        }
        rows += 1;
    }
    // One record past the limit means the source was truncated. If that record
    // is malformed, report it rather than hiding it behind `truncated`.
    let truncated = match records.next() {
        Some(record) => {
            record.map_err(ReadError::Csv)?;
            true
        }
        None => false,
    };

    Ok(Preview {
        table: Table { columns },
        truncated,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(input: &str, max_rows: usize) -> Result<Preview, EngineError> {
        read_preview(input.as_bytes(), max_rows).map_err(|e| e.into_engine_error(Path::new("t.csv")))
    }

    fn names(p: &Preview) -> Vec<&str> {
        p.table.columns.iter().map(|c| c.name.as_str()).collect()
    }

    #[test]
    fn reads_header_and_rows() {
        let p = read("id,city\n1,Cairo\n2,\n", 10).unwrap();
        assert_eq!(names(&p), ["id", "city"]);
        assert_eq!(p.table.columns[0].values, ["1", "2"]);
        assert_eq!(p.table.columns[1].values, ["Cairo", ""]);
        assert!(!p.truncated);
    }

    #[test]
    fn header_only_gives_empty_columns() {
        let p = read("id,city\n", 10).unwrap();
        assert_eq!(names(&p), ["id", "city"]);
        assert_eq!(p.table.row_count(), 0);
        assert!(!p.truncated);
    }

    #[test]
    fn exactly_max_rows_is_not_truncated() {
        let p = read("a\n1\n2\n", 2).unwrap();
        assert_eq!(p.table.row_count(), 2);
        assert!(!p.truncated);
    }

    #[test]
    fn more_than_max_rows_is_truncated() {
        let p = read("a\n1\n2\n3\n4\n", 2).unwrap();
        assert_eq!(p.table.columns[0].values, ["1", "2"]);
        assert!(p.truncated);
    }

    #[test]
    fn rows_past_the_lookahead_are_not_read() {
        // Row 4 is malformed but lies beyond max_rows + 1, so it is never parsed.
        let p = read("a\n1\n2\n3\n4,extra\n", 2).unwrap();
        assert!(p.truncated);
    }

    #[test]
    fn empty_input_is_empty_file() {
        assert!(matches!(read("", 10), Err(EngineError::EmptyFile { .. })));
    }

    #[test]
    fn ragged_row_is_parse_error_with_line() {
        let err = read("a,b\n1,2\n3\n", 10).unwrap_err();
        assert!(
            matches!(err, EngineError::Parse { line: Some(3), .. }),
            "{err:?}"
        );
    }

    #[test]
    fn invalid_utf8_is_reported() {
        let input: &[u8] = b"a\n\xff\n";
        let err = read_preview(input, 10)
            .map_err(|e| e.into_engine_error(Path::new("t.csv")))
            .unwrap_err();
        assert!(
            matches!(err, EngineError::InvalidUtf8 { line: Some(2) }),
            "{err:?}"
        );
    }

    #[test]
    fn quoted_fields_keep_commas_and_newlines() {
        let p = read("name,note\n\"Doe, J\",\"two\nlines\"\n", 10).unwrap();
        assert_eq!(p.table.columns[0].values, ["Doe, J"]);
        assert_eq!(p.table.columns[1].values, ["two\nlines"]);
    }

    #[test]
    fn bom_is_stripped_from_first_header() {
        let p = read("\u{feff}id,city\n1,Cairo\n", 10).unwrap();
        assert_eq!(names(&p), ["id", "city"]);
    }

    #[test]
    fn missing_file_is_not_found() {
        let err = preview_file(Path::new("definitely/missing/file.csv"), 10).unwrap_err();
        assert!(matches!(err, EngineError::NotFound { .. }));
    }

    #[test]
    fn reads_fixture_file() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sample.csv");
        let p = preview_file(&path, 100).unwrap();
        assert_eq!(names(&p), ["id", "name", "amount"]);
        assert_eq!(p.table.row_count(), 3);
        assert!(!p.truncated);
    }
}
