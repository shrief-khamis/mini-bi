//! CSV reading.
//!
//! The external `csv` crate is referred to as `::csv` here, because this
//! module has the same name.

use std::fs::File;
use std::io::{BufReader, ErrorKind as IoErrorKind, Read};
use std::path::Path;

use crate::convert::convert_column;
use crate::error::EngineError;
use crate::infer::infer_column;
use crate::options::ImportOptions;
use crate::table::{Column, ColumnTyping, Preview, Table};
use crate::types::{ColumnData, DataType};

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

/// Opens `path` and reads its header and up to `max_rows` data rows, inferring
/// column types and applying the types chosen in `options`.
pub(crate) fn preview_file(
    path: &Path,
    max_rows: usize,
    options: &ImportOptions,
) -> Result<Preview, EngineError> {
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
    let (table, typing, truncated) = read_table(BufReader::new(file), max_rows, options)
        .map_err(|e| e.into_engine_error(path))?;
    Ok(Preview::new(&table, typing, truncated))
}

/// Reads the header and up to `max_rows` data rows from comma-separated UTF-8 input.
///
/// Returns the table, how each column was typed, and whether the input has
/// more rows. An empty cell is null.
///
/// Every column's type is inferred from the rows read. A column with a type
/// chosen in `options` is then converted to that type from its original text
/// (see [`convert_column`]); the others keep the inferred type and have no
/// conflicts.
///
/// Reads at most one record past `max_rows`, to find out whether there are more.
/// Rows with a different number of fields than the header are an error.
pub(crate) fn read_table<R: Read>(
    input: R,
    max_rows: usize,
    options: &ImportOptions,
) -> Result<(Table, Vec<ColumnTyping>, bool), ReadError> {
    let mut reader = ::csv::ReaderBuilder::new()
        .delimiter(b',')
        .has_headers(true)
        .flexible(false)
        .from_reader(input);

    let headers = reader.headers().map_err(ReadError::Csv)?;
    if headers.is_empty() {
        return Err(ReadError::Empty);
    }
    let names: Vec<String> = headers
        .iter()
        .enumerate()
        .map(|(i, name)| {
            if i == 0 {
                name.trim_start_matches(BOM)
            } else {
                name
            }
            .to_owned()
        })
        .collect();
    let mut raw: Vec<Vec<Option<String>>> = vec![Vec::new(); names.len()];

    let mut records = reader.records();
    let mut rows = 0;
    while rows < max_rows {
        let Some(record) = records.next() else { break };
        let record = record.map_err(ReadError::Csv)?;
        for (cells, value) in raw.iter_mut().zip(record.iter()) {
            cells.push((!value.is_empty()).then(|| value.to_owned()));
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

    let (columns, typing) = names
        .into_iter()
        .zip(raw)
        .enumerate()
        .map(|(index, (name, cells))| {
            let (data, typing) = type_column(cells, options.column_type(index));
            (Column { name, data }, typing)
        })
        .unzip();
    Ok((Table { columns }, typing, truncated))
}

/// Infers the type of one column's raw cells and, if `chosen` is set, converts
/// them to that type instead.
fn type_column(cells: Vec<Option<String>>, chosen: Option<DataType>) -> (ColumnData, ColumnTyping) {
    match chosen {
        Some(to) => {
            // Convert by borrowing first, so inference can then consume the
            // cells without a copy. Only the inferred type is kept.
            let (data, conflicts) = convert_column(&cells, to);
            let inferred_type = infer_column(cells).data_type();
            (
                data,
                ColumnTyping {
                    inferred_type,
                    conflicts,
                },
            )
        }
        None => {
            let data = infer_column(cells);
            let typing = ColumnTyping {
                inferred_type: data.data_type(),
                conflicts: Vec::new(),
            };
            (data, typing)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table::Conflict;
    use chrono::NaiveDate;

    fn read(input: &str, max_rows: usize) -> Result<(Table, bool), EngineError> {
        let (table, _, truncated) = read_with(input, max_rows, &[])?;
        Ok((table, truncated))
    }

    /// Reads `input` with `column_types` chosen.
    fn read_with(
        input: &str,
        max_rows: usize,
        column_types: &[Option<DataType>],
    ) -> Result<(Table, Vec<ColumnTyping>, bool), EngineError> {
        let options = ImportOptions {
            column_types: column_types.to_vec(),
        };
        read_table(input.as_bytes(), max_rows, &options)
            .map_err(|e| e.into_engine_error(Path::new("t.csv")))
    }

    fn names(t: &Table) -> Vec<&str> {
        t.columns.iter().map(|c| c.name.as_str()).collect()
    }

    fn types(t: &Table) -> Vec<DataType> {
        t.columns.iter().map(|c| c.data.data_type()).collect()
    }

    fn text(values: &[Option<&str>]) -> ColumnData {
        ColumnData::Text(values.iter().map(|v| v.map(str::to_owned)).collect())
    }

    #[test]
    fn reads_header_and_rows() {
        let (t, truncated) = read("id,city\n1,Cairo\n2,\n", 10).unwrap();
        assert_eq!(names(&t), ["id", "city"]);
        assert_eq!(
            t.columns[0].data,
            ColumnData::Integer(vec![Some(1), Some(2)])
        );
        assert_eq!(t.columns[1].data, text(&[Some("Cairo"), None]));
        assert!(!truncated);
    }

    #[test]
    fn infers_each_column_type() {
        let (t, _) = read("b,i,f,s\ntrue,1,1.5,x\nFALSE,-2,3,y\n", 10).unwrap();
        assert_eq!(
            types(&t),
            [
                DataType::Boolean,
                DataType::Integer,
                DataType::Float,
                DataType::Text
            ]
        );
        assert_eq!(
            t.columns[2].data,
            ColumnData::Float(vec![Some(1.5), Some(3.0)])
        );
    }

    #[test]
    fn reads_date_and_timestamp_columns() {
        let (t, _) = read("day,at\n2024-01-31,2024-01-31T10:20:30Z\n2024-02-29,\n", 10).unwrap();
        let january = NaiveDate::from_ymd_opt(2024, 1, 31).unwrap();
        let february = NaiveDate::from_ymd_opt(2024, 2, 29).unwrap();
        assert_eq!(
            t.columns[0].data,
            ColumnData::Date(vec![Some(january), Some(february)])
        );
        assert_eq!(
            t.columns[1].data,
            ColumnData::Timestamp(vec![january.and_hms_opt(10, 20, 30), None])
        );
    }

    #[test]
    fn whitespace_cell_is_text_not_null() {
        let (t, _) = read("a\n1\n  \n", 10).unwrap();
        assert_eq!(t.columns[0].data, text(&[Some("1"), Some("  ")]));
    }

    #[test]
    fn header_only_gives_empty_text_columns() {
        let (t, truncated) = read("id,city\n", 10).unwrap();
        assert_eq!(names(&t), ["id", "city"]);
        assert_eq!(types(&t), [DataType::Text, DataType::Text]);
        assert_eq!(t.row_count(), 0);
        assert!(!truncated);
    }

    #[test]
    fn exactly_max_rows_is_not_truncated() {
        let (t, truncated) = read("a\n1\n2\n", 2).unwrap();
        assert_eq!(t.row_count(), 2);
        assert!(!truncated);
    }

    #[test]
    fn more_than_max_rows_is_truncated() {
        let (t, truncated) = read("a\n1\n2\n3\n4\n", 2).unwrap();
        assert_eq!(
            t.columns[0].data,
            ColumnData::Integer(vec![Some(1), Some(2)])
        );
        assert!(truncated);
    }

    #[test]
    fn type_is_inferred_from_rows_read_only() {
        // Row 3 is text but lies past max_rows, so it does not affect the type.
        let (t, truncated) = read("a\n1\n2\nx\n", 2).unwrap();
        assert_eq!(types(&t), [DataType::Integer]);
        assert!(truncated);
    }

    #[test]
    fn rows_past_the_lookahead_are_not_read() {
        // Row 4 is malformed but lies beyond max_rows + 1, so it is never parsed.
        let (_, truncated) = read("a\n1\n2\n3\n4,extra\n", 2).unwrap();
        assert!(truncated);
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
        let err = read_table(input, 10, &ImportOptions::default())
            .map_err(|e| e.into_engine_error(Path::new("t.csv")))
            .unwrap_err();
        assert!(
            matches!(err, EngineError::InvalidUtf8 { line: Some(2) }),
            "{err:?}"
        );
    }

    #[test]
    fn quoted_fields_keep_commas_and_newlines() {
        let (t, _) = read("name,note\n\"Doe, J\",\"two\nlines\"\n", 10).unwrap();
        assert_eq!(t.columns[0].data, text(&[Some("Doe, J")]));
        assert_eq!(t.columns[1].data, text(&[Some("two\nlines")]));
    }

    #[test]
    fn bom_is_stripped_from_first_header() {
        let (t, _) = read("\u{feff}id,city\n1,Cairo\n", 10).unwrap();
        assert_eq!(names(&t), ["id", "city"]);
    }

    #[test]
    fn missing_file_is_not_found() {
        let err = preview_file(
            Path::new("definitely/missing/file.csv"),
            10,
            &ImportOptions::default(),
        )
        .unwrap_err();
        assert!(matches!(err, EngineError::NotFound { .. }));
    }

    #[test]
    fn reads_fixture_file() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sample.csv");
        let (t, _, truncated) =
            read_table(File::open(&path).unwrap(), 100, &ImportOptions::default()).unwrap();
        assert_eq!(names(&t), ["id", "name", "amount"]);
        assert_eq!(
            types(&t),
            [DataType::Integer, DataType::Text, DataType::Float]
        );
        assert_eq!(
            t.columns[2].data,
            ColumnData::Float(vec![Some(10.5), None, Some(7.0)])
        );
        assert!(!truncated);
    }

    #[test]
    fn preview_file_formats_fixture() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sample.csv");
        let p = preview_file(&path, 100, &ImportOptions::default()).unwrap();
        assert_eq!(p.columns[2].data_type, DataType::Float);
        assert_eq!(p.columns[2].inferred_type, DataType::Float);
        assert!(p.columns[2].conflicts.is_empty());
        assert_eq!(
            p.columns[2].values,
            [Some("10.5".to_owned()), None, Some("7".to_owned())]
        );
        assert!(!p.truncated);
    }

    /// Input whose first two columns are both named `code`.
    const CODES: &str = "code,code,amount\n007,007,1.50\n012,x,N/A\n";

    #[test]
    fn without_overrides_every_column_is_inferred_with_no_conflicts() {
        let (t, typing, _) = read_with(CODES, 10, &[]).unwrap();
        assert_eq!(types(&t), [DataType::Text, DataType::Text, DataType::Text]);
        for (column, typing) in t.columns.iter().zip(&typing) {
            assert_eq!(typing.inferred_type, column.data.data_type());
            assert!(typing.conflicts.is_empty());
        }
    }

    #[test]
    fn override_applies_to_its_column_by_position() {
        let (t, typing, _) = read_with(CODES, 10, &[None, Some(DataType::Integer)]).unwrap();
        assert_eq!(t.columns[0].data, text(&[Some("007"), Some("012")]));
        assert_eq!(t.columns[1].data, ColumnData::Integer(vec![Some(7), None]));
        assert_eq!(
            typing[1].conflicts,
            [Conflict {
                row: 1,
                value: "x".into()
            }]
        );
        assert!(typing[0].conflicts.is_empty());
    }

    #[test]
    fn inferred_type_is_reported_alongside_the_override() {
        let (t, typing, _) = read_with(CODES, 10, &[Some(DataType::Integer)]).unwrap();
        assert_eq!(types(&t)[0], DataType::Integer);
        assert_eq!(typing[0].inferred_type, DataType::Text);
    }

    #[test]
    fn override_converts_from_the_original_text() {
        // Inferred as Text, so `1.50` is read as written, not as `1.5`.
        let (t, typing, _) = read_with(CODES, 10, &[None, None, Some(DataType::Float)]).unwrap();
        assert_eq!(t.columns[2].data, ColumnData::Float(vec![Some(1.5), None]));
        assert_eq!(typing[2].inferred_type, DataType::Text);
        assert_eq!(typing[2].conflicts.len(), 1);

        let (t, _, _) = read_with("a\n1.50\n2\n", 10, &[Some(DataType::Text)]).unwrap();
        assert_eq!(t.columns[0].data, text(&[Some("1.50"), Some("2")]));
    }

    #[test]
    fn short_options_fall_back_to_inference_and_extra_entries_are_ignored() {
        let (t, _, _) = read_with("a,b\n1,2\n", 10, &[Some(DataType::Float)]).unwrap();
        assert_eq!(types(&t), [DataType::Float, DataType::Integer]);

        let (t, typing, _) = read_with(
            "a\n1\n",
            10,
            &[None, Some(DataType::Date), Some(DataType::Boolean)],
        )
        .unwrap();
        assert_eq!(types(&t), [DataType::Integer]);
        assert_eq!(typing.len(), 1);
    }

    #[test]
    fn override_on_header_only_file_gives_empty_column() {
        let (t, typing, _) = read_with("a\n", 10, &[Some(DataType::Integer)]).unwrap();
        assert_eq!(t.columns[0].data, ColumnData::Integer(Vec::new()));
        assert_eq!(typing[0].inferred_type, DataType::Text);
        assert!(typing[0].conflicts.is_empty());
    }

    #[test]
    fn overrides_do_not_change_truncation() {
        let (t, _, truncated) = read_with("a\n1\n2\n3\n", 2, &[Some(DataType::Boolean)]).unwrap();
        assert_eq!(
            t.columns[0].data,
            ColumnData::Boolean(vec![Some(true), None])
        );
        assert!(truncated);
    }
}
