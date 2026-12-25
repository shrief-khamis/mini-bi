//! CSV reading.
//!
//! The external `csv` crate is referred to as `::csv` here, because this
//! module has the same name.

use std::fs::File;
use std::io::{BufReader, ErrorKind as IoErrorKind, Read};
use std::path::Path;

use crate::convert::convert_column;
use crate::dates::DateOrder;
use crate::error::EngineError;
use crate::infer::{infer_column, infer_type};
use crate::options::ImportOptions;
use crate::query::{Query, QueryResult};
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
    /// A requested column is past the last one.
    ColumnNotFound {
        /// Position asked for, from 0.
        index: usize,
        /// Number of columns in the header.
        column_count: usize,
    },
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
            Self::ColumnNotFound {
                index,
                column_count,
            } => {
                return EngineError::ColumnNotFound {
                    index,
                    column_count,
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
/// column types and applying the types and date orders chosen in `options`.
pub(crate) fn preview_file(
    path: &Path,
    max_rows: usize,
    options: &ImportOptions,
) -> Result<Preview, EngineError> {
    let (table, typing, truncated) =
        read_table(open(path)?, max_rows, options).map_err(|e| e.into_engine_error(path))?;
    Ok(Preview::new(&table, typing, truncated))
}

/// Opens `path` and reads the columns `query` asks for from every row, with the
/// types and date orders in `options`.
pub(crate) fn query_file(
    path: &Path,
    options: &ImportOptions,
    query: &Query,
) -> Result<QueryResult, EngineError> {
    read_columns(open(path)?, options, query).map_err(|e| e.into_engine_error(path))
}

/// Opens the file at `path` for buffered reading.
fn open(path: &Path) -> Result<BufReader<File>, EngineError> {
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
    Ok(BufReader::new(file))
}

/// Starts reading comma-separated UTF-8 input: returns a reader positioned at
/// the first data row, and the column names without a byte order mark.
fn read_header<R: Read>(input: R) -> Result<(::csv::Reader<R>, Vec<String>), ReadError> {
    let mut reader = ::csv::ReaderBuilder::new()
        .delimiter(b',')
        .has_headers(true)
        .flexible(false)
        .from_reader(input);

    let headers = reader.headers().map_err(ReadError::Csv)?;
    if headers.is_empty() {
        return Err(ReadError::Empty);
    }
    let names = headers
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
    Ok((reader, names))
}

/// The raw text of a cell, or `None` if it is empty.
fn raw_cell(value: &str) -> Option<String> {
    (!value.is_empty()).then(|| value.to_owned())
}

/// Reads the header and up to `max_rows` data rows from comma-separated UTF-8 input.
///
/// Returns the table, how each column was typed, and whether the input has
/// more rows. An empty cell is null.
///
/// Every column's type is inferred from the rows read. A column with a type
/// or date order chosen in `options` is then converted from its original text
/// (see [`convert_column`]), to the inferred type if only an order was chosen;
/// the others keep the inferred result and have no conflicts. An order chosen
/// for a column that is not read as Date or Timestamp is ignored.
///
/// Reads at most one record past `max_rows`, to find out whether there are more.
/// Rows with a different number of fields than the header are an error.
pub(crate) fn read_table<R: Read>(
    input: R,
    max_rows: usize,
    options: &ImportOptions,
) -> Result<(Table, Vec<ColumnTyping>, bool), ReadError> {
    let (mut reader, names) = read_header(input)?;
    let mut raw: Vec<Vec<Option<String>>> = vec![Vec::new(); names.len()];

    let mut records = reader.records();
    let mut rows = 0;
    while rows < max_rows {
        let Some(record) = records.next() else { break };
        let record = record.map_err(ReadError::Csv)?;
        for (cells, value) in raw.iter_mut().zip(record.iter()) {
            cells.push(raw_cell(value));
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
            let (data, typing) =
                type_column(cells, options.column_type(index), options.date_order(index));
            (Column { name, data }, typing)
        })
        .unzip();
    Ok((Table { columns }, typing, truncated))
}

/// Reads every data row of comma-separated UTF-8 input, keeping only the columns
/// `query` asks for. An empty cell is null.
///
/// A column with a type in `options` is converted to it (see
/// [`convert_column`]). One without is typed as in [`read_table`], from all rows.
///
/// Every row is checked in full: one with a different number of fields than the
/// header, or that is not valid UTF-8, is an error even if the problem is in a
/// column that is not kept. A position past the last column is an error before
/// any row is read.
fn read_columns<R: Read>(
    input: R,
    options: &ImportOptions,
    query: &Query,
) -> Result<QueryResult, ReadError> {
    let (mut reader, names) = read_header(input)?;
    let mut selected = Vec::with_capacity(query.columns.len());
    for &index in &query.columns {
        let name = names.get(index).ok_or(ReadError::ColumnNotFound {
            index,
            column_count: names.len(),
        })?;
        selected.push((index, name.clone(), Vec::new()));
    }

    let mut record = ::csv::StringRecord::new();
    let mut row_count = 0;
    while reader.read_record(&mut record).map_err(ReadError::Csv)? {
        for (index, _, cells) in &mut selected {
            // Never out of range: the reader rejects rows shorter than the header.
            cells.push(record.get(*index).and_then(raw_cell));
        }
        row_count += 1;
    }

    let columns = selected
        .into_iter()
        .map(|(index, name, cells)| {
            let order = options.date_order(index);
            let (data, conflicts) = match options.column_type(index) {
                // Converted directly: `type_column` would also infer the type.
                Some(to) => {
                    let (data, conflicts, _) = convert_column(&cells, to, order);
                    (data, conflicts)
                }
                None => {
                    let (data, typing) = type_column(cells, None, order);
                    (data, typing.conflicts)
                }
            };
            (Column { name, data }, conflicts)
        })
        .collect();
    Ok(QueryResult::new(columns, row_count))
}

/// Infers the type of one column's raw cells and, if a type or an order that
/// applies to it is chosen, converts them with that instead.
fn type_column(
    cells: Vec<Option<String>>,
    chosen_type: Option<DataType>,
    chosen_order: Option<DateOrder>,
) -> (ColumnData, ColumnTyping) {
    if chosen_type.is_none() && chosen_order.is_none() {
        let (data, date_order) = infer_column(cells);
        let typing = ColumnTyping {
            inferred_type: data.data_type(),
            conflicts: Vec::new(),
            date_order,
        };
        return (data, typing);
    }
    // Only the inferred type is needed here, and the conversion still needs the
    // original text, so the cells are borrowed rather than consumed.
    let inferred_type = infer_type(&cells);
    let to = chosen_type.unwrap_or(inferred_type);
    let (data, conflicts, date_order) = convert_column(&cells, to, chosen_order);
    let typing = ColumnTyping {
        inferred_type,
        conflicts,
        date_order,
    };
    (data, typing)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table::{Conflict, DateOrderInfo};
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
            ..ImportOptions::default()
        };
        read_table(input.as_bytes(), max_rows, &options)
            .map_err(|e| e.into_engine_error(Path::new("t.csv")))
    }

    /// Previews `input` with types and date orders chosen.
    fn preview_with(
        input: &str,
        column_types: &[Option<DataType>],
        date_orders: &[Option<DateOrder>],
    ) -> Preview {
        let options = ImportOptions {
            column_types: column_types.to_vec(),
            date_orders: date_orders.to_vec(),
        };
        let (table, typing, truncated) = read_table(input.as_bytes(), 10, &options).unwrap();
        Preview::new(&table, typing, truncated)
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

    /// Two ambiguous date columns and one that holds no dates.
    const DATES: &str = "a,b,n\n05/01/2024,05/01/2024,1\n06/02/2024,06/02/2024,2\n";

    #[test]
    fn without_a_chosen_order_the_order_is_worked_out() {
        let preview = preview_with(DATES, &[], &[]);
        let ambiguous = Some(DateOrderInfo {
            order: DateOrder::DayFirst,
            ambiguous: true,
        });
        assert_eq!(preview.columns[0].date_order, ambiguous);
        assert_eq!(preview.columns[1].date_order, ambiguous);
        assert_eq!(preview.columns[2].date_order, None);
    }

    #[test]
    fn order_applies_to_its_column_by_position_and_keeps_the_inferred_type() {
        let month_first = Some(DateOrder::MonthFirst);
        // The last entries are for a column of integers and a missing column.
        let preview = preview_with(DATES, &[], &[None, month_first, month_first, month_first]);
        let [a, b, n] = &preview.columns[..] else {
            panic!("three columns expected");
        };
        assert_eq!(a.values[0].as_deref(), Some("2024-01-05"));
        assert_eq!(b.values[0].as_deref(), Some("2024-05-01"));
        assert_eq!(b.data_type, DataType::Date);
        assert_eq!(b.inferred_type, DataType::Date);
        assert_eq!(
            b.date_order,
            Some(DateOrderInfo {
                order: DateOrder::MonthFirst,
                ambiguous: false,
            })
        );
        assert_eq!(n, &preview_with(DATES, &[], &[]).columns[2]);
    }

    #[test]
    fn order_and_type_apply_together() {
        let preview = preview_with(
            DATES,
            &[Some(DataType::Timestamp), Some(DataType::Text)],
            &[Some(DateOrder::MonthFirst), Some(DateOrder::MonthFirst)],
        );
        assert_eq!(
            preview.columns[0].values[0].as_deref(),
            Some("2024-05-01 00:00:00")
        );
        assert_eq!(preview.columns[0].inferred_type, DataType::Date);
        // The order of a column read as Text is ignored.
        assert_eq!(preview.columns[1].values[0].as_deref(), Some("05/01/2024"));
        assert_eq!(preview.columns[1].date_order, None);
    }

    #[test]
    fn inferred_type_can_have_conflicts_with_a_chosen_order() {
        let preview = preview_with(
            "a\n05/01/2024\n31/01/2024\n",
            &[],
            &[Some(DateOrder::MonthFirst)],
        );
        let column = &preview.columns[0];
        assert_eq!(column.data_type, column.inferred_type);
        assert_eq!(column.values, [Some("2024-05-01".to_owned()), None]);
        assert_eq!(
            column.conflicts,
            [Conflict {
                row: 1,
                value: "31/01/2024".into()
            }]
        );
    }

    /// Reads the columns of `input` at `positions` with types and date orders chosen.
    fn query(
        input: impl AsRef<[u8]>,
        positions: &[usize],
        column_types: &[Option<DataType>],
        date_orders: &[Option<DateOrder>],
    ) -> Result<QueryResult, EngineError> {
        let options = ImportOptions {
            column_types: column_types.to_vec(),
            date_orders: date_orders.to_vec(),
        };
        let query = Query {
            columns: positions.to_vec(),
        };
        read_columns(input.as_ref(), &options, &query)
            .map_err(|e| e.into_engine_error(Path::new("t.csv")))
    }

    #[test]
    fn query_returns_columns_in_the_requested_order() {
        // The first two columns share a name but not a type.
        let types = [
            Some(DataType::Text),
            Some(DataType::Integer),
            Some(DataType::Float),
        ];
        let result = query(CODES, &[2, 1, 0, 2], &types, &[]).unwrap();
        let found: Vec<_> = result
            .columns
            .iter()
            .map(|c| (c.name.as_str(), c.data_type))
            .collect();
        assert_eq!(
            found,
            [
                ("amount", DataType::Float),
                ("code", DataType::Integer),
                ("code", DataType::Text),
                ("amount", DataType::Float),
            ]
        );
        assert_eq!(
            result.columns[1].values,
            ColumnData::Integer(vec![Some(7), None])
        );
        assert_eq!(result.columns[2].values, text(&[Some("007"), Some("012")]));
        assert_eq!(result.columns[0], result.columns[3]);
        assert_eq!(result.row_count, 2);
    }

    #[test]
    fn query_reads_rows_past_the_preview_and_keeps_the_chosen_type() {
        let rows = crate::PREVIEW_ROW_LIMIT + 50;
        let mut input = "a\n".to_owned() + &"1\n".repeat(rows);
        input.push_str("1.5\n2\n");
        let result = query(&input, &[0], &[Some(DataType::Integer)], &[]).unwrap();
        assert_eq!(result.row_count, rows + 2);

        let column = &result.columns[0];
        let mut expected = vec![Some(1); rows];
        expected.extend([None, Some(2)]);
        assert_eq!(column.values, ColumnData::Integer(expected));
        assert_eq!(column.conflict_count, 1);
        assert_eq!(
            column.conflict_examples,
            [Conflict {
                row: rows,
                value: "1.5".into()
            }]
        );
    }

    #[test]
    fn query_counts_all_conflicts_but_lists_the_first_few() {
        // Row 0 fits and row 1 is empty, so the conflicts start at row 2.
        let input = "a,b\n1,\n,\nc2,\nc3,\nc4,\n5,\nc6,\nc7,\nc8,\nc9,\n";
        let result = query(input, &[0], &[Some(DataType::Integer)], &[]).unwrap();
        let column = &result.columns[0];
        assert_eq!(column.conflict_count, 7);
        let expected = [2, 3, 4, 6, 7].map(|row| Conflict {
            row,
            value: format!("c{row}"),
        });
        assert_eq!(column.conflict_examples, expected);
        assert_eq!(column.values.len(), 10);
    }

    #[test]
    fn query_applies_the_date_order_by_position() {
        let result = query(
            DATES,
            &[1, 0],
            &[Some(DataType::Date), Some(DataType::Date)],
            &[Some(DateOrder::DayFirst), Some(DateOrder::MonthFirst)],
        )
        .unwrap();
        let first = |i: usize| result.columns[i].values.display()[0].clone();
        assert_eq!(first(0).as_deref(), Some("2024-05-01"));
        assert_eq!(first(1).as_deref(), Some("2024-01-05"));
    }

    #[test]
    fn query_without_a_type_infers_from_all_rows() {
        let result = query("a\n1\n2\nx\n", &[0], &[], &[]).unwrap();
        let column = &result.columns[0];
        assert_eq!(column.values, text(&[Some("1"), Some("2"), Some("x")]));
        assert_eq!(column.conflict_count, 0);
    }

    #[test]
    fn query_past_the_last_column_fails_before_reading_rows() {
        // The row is malformed, but the position is checked first.
        let err = query("a,b\n1\n", &[0, 2], &[], &[]).unwrap_err();
        assert!(
            matches!(
                err,
                EngineError::ColumnNotFound {
                    index: 2,
                    column_count: 2
                }
            ),
            "{err:?}"
        );
    }

    #[test]
    fn query_for_no_columns_still_counts_rows() {
        let result = query("a\n1\n2\n", &[], &[], &[]).unwrap();
        assert!(result.columns.is_empty());
        assert_eq!(result.row_count, 2);
    }

    #[test]
    fn query_on_header_only_file_gives_empty_columns_of_the_chosen_type() {
        let types = [Some(DataType::Float), Some(DataType::Date)];
        let result = query("a,b\n", &[1, 0], &types, &[]).unwrap();
        assert_eq!(result.columns[0].values, ColumnData::Date(Vec::new()));
        assert_eq!(result.columns[1].values, ColumnData::Float(Vec::new()));
        assert_eq!(result.row_count, 0);
    }

    #[test]
    fn query_succeeds_when_every_value_conflicts() {
        let result = query("a\nx\ny\n", &[0], &[Some(DataType::Float)], &[]).unwrap();
        assert_eq!(
            result.columns[0].values,
            ColumnData::Float(vec![None, None])
        );
        assert_eq!(result.columns[0].conflict_count, 2);
    }

    #[test]
    fn query_reports_bad_rows_anywhere() {
        // Past the preview, and in the column that is not requested.
        let rows = crate::PREVIEW_ROW_LIMIT + 50;
        let good = "a,b\n".to_owned() + &"1,2\n".repeat(rows);
        let bad_line = rows as u64 + 2;

        let err = query(good.clone() + "1\n", &[0], &[], &[]).unwrap_err();
        assert!(
            matches!(err, EngineError::Parse { line: Some(line), .. } if line == bad_line),
            "{err:?}"
        );

        let mut input = good.into_bytes();
        input.extend(b"1,\xff\n");
        let err = query(input, &[0], &[], &[]).unwrap_err();
        assert!(
            matches!(err, EngineError::InvalidUtf8 { line: Some(line) } if line == bad_line),
            "{err:?}"
        );
    }

    #[test]
    fn query_reports_empty_and_missing_files() {
        assert!(matches!(
            query("", &[0], &[], &[]),
            Err(EngineError::EmptyFile { .. })
        ));
        let missing = query_file(
            Path::new("definitely/missing/file.csv"),
            &ImportOptions::default(),
            &Query::default(),
        );
        assert!(matches!(missing, Err(EngineError::NotFound { .. })));
    }

    #[test]
    fn query_and_preview_agree() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sample.csv");
        let preview = preview_file(&path, 100, &ImportOptions::default()).unwrap();
        assert!(!preview.truncated);
        // As the app does: query with the types the preview settled on.
        let options = ImportOptions {
            column_types: preview.columns.iter().map(|c| Some(c.data_type)).collect(),
            ..ImportOptions::default()
        };
        let columns = (0..preview.columns.len()).collect();
        let result = query_file(&path, &options, &Query { columns }).unwrap();
        assert_eq!(result.columns.len(), preview.columns.len());
        for (queried, previewed) in result.columns.iter().zip(&preview.columns) {
            assert_eq!(queried.name, previewed.name);
            assert_eq!(queried.data_type, previewed.data_type);
            assert_eq!(queried.values.display(), previewed.values);
        }
    }
}
