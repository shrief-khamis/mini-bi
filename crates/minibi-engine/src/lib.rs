//! Data engine for miniBI: reading, typing and aggregating data files.
//!
//! This crate holds all of miniBI's data logic and has no UI dependencies.

mod convert;
mod dates;
mod error;
mod infer;
mod options;
mod query;
mod source;
mod table;
mod types;

pub use dates::DateOrder;
pub use error::EngineError;
pub use options::ImportOptions;
pub use query::{CONFLICT_EXAMPLE_LIMIT, Query, QueryResult, ResultColumn};
pub use source::SourceSpec;
pub use table::{Column, Conflict, DateOrderInfo, Preview, PreviewColumn, Table};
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
/// original text; empty cells are never conflicts.
///
/// Dates may be written in ISO format or in other common ways, such as
/// `31/01/2024` or `31 Oct 2024`. Where the order of day and month matters,
/// [`PreviewColumn::date_order`] reports the one used: the one that fits the
/// values better or, if both fit equally well, day first, marked as ambiguous.
/// [`ImportOptions::date_orders`] chooses the order instead, with or without a
/// type. Values that don't fit it become null and are conflicts, even if the
/// column keeps its inferred type; otherwise such a column has no conflicts.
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
/// let options = ImportOptions {
///     column_types: vec![None, Some(DataType::Float)],
///     ..ImportOptions::default()
/// };
/// let result = preview(&spec, 100, &options).unwrap();
///
/// let amount = &result.columns[1];
/// assert_eq!(amount.inferred_type, DataType::Text);
/// assert_eq!(amount.data_type, DataType::Float);
/// assert_eq!(amount.values, [Some("1.5".into()), None]);
/// assert_eq!(amount.conflicts, [Conflict { row: 1, value: "N/A".into() }]);
/// # std::fs::remove_file(&path).unwrap();
/// ```
///
/// Choosing the order of day and month for a column that doesn't settle it:
///
/// ```
/// use minibi_engine::{preview, DataType, DateOrder, DateOrderInfo, ImportOptions, SourceSpec};
///
/// let path = std::env::temp_dir().join("minibi_preview_date_order_doctest.csv");
/// std::fs::write(&path, "due\n05/01/2024\n").unwrap();
/// let spec = SourceSpec::from_path(&path).unwrap();
///
/// let detected = preview(&spec, 100, &ImportOptions::default()).unwrap();
/// let due = &detected.columns[0];
/// assert_eq!(due.data_type, DataType::Date);
/// assert_eq!(due.values, [Some("2024-01-05".into())]);
/// assert_eq!(due.date_order, Some(DateOrderInfo { order: DateOrder::DayFirst, ambiguous: true }));
///
/// let options = ImportOptions {
///     date_orders: vec![Some(DateOrder::MonthFirst)],
///     ..ImportOptions::default()
/// };
/// let chosen = preview(&spec, 100, &options).unwrap();
/// let due = &chosen.columns[0];
/// assert_eq!(due.values, [Some("2024-05-01".into())]);
/// assert_eq!(due.date_order, Some(DateOrderInfo { order: DateOrder::MonthFirst, ambiguous: false }));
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

/// Reads the columns a [`Query`] asks for from every row of a source.
///
/// Each column is read as its type and date order in `options`, never as a newly
/// inferred type, so pass the final settings of the import. A value that does
/// not fit becomes null and is counted in [`ResultColumn::conflict_count`]; an
/// empty cell is null but not counted. A column without a type in `options` has
/// it inferred from all rows, as [`preview`] does from the first ones.
///
/// Nulls stay in place, so the returned columns line up row by row. Nothing is
/// cached: the source is read again on every call.
///
/// # Errors
///
/// - [`EngineError::NotFound`] if the file does not exist.
/// - [`EngineError::Io`] if it cannot be opened or read.
/// - [`EngineError::EmptyFile`] if it has no header row.
/// - [`EngineError::ColumnNotFound`] if the query asks for a position past the last column.
/// - [`EngineError::Parse`] if any row has a different number of fields than the header.
/// - [`EngineError::InvalidUtf8`] if any part of the file is not valid UTF-8, even
///   in a column that was not asked for.
///
/// # Examples
///
/// ```
/// use minibi_engine::{
///     run_query, ColumnData, Conflict, DataType, ImportOptions, Query, SourceSpec,
/// };
///
/// let path = std::env::temp_dir().join("minibi_run_query_doctest.csv");
/// std::fs::write(&path, "id,city,amount\n1,Cairo,10.5\n2,Aswan,N/A\n3,,7\n").unwrap();
///
/// let spec = SourceSpec::from_path(&path).unwrap();
/// let options = ImportOptions {
///     column_types: vec![Some(DataType::Integer), Some(DataType::Text), Some(DataType::Float)],
///     ..ImportOptions::default()
/// };
/// let result = run_query(&spec, &options, &Query { columns: vec![2, 0] }).unwrap();
/// assert_eq!(result.row_count, 3);
///
/// let amount = &result.columns[0];
/// assert_eq!(amount.name, "amount");
/// assert_eq!(amount.values, ColumnData::Float(vec![Some(10.5), None, Some(7.0)]));
/// assert_eq!(amount.conflict_count, 1);
/// assert_eq!(amount.conflict_examples, [Conflict { row: 1, value: "N/A".into() }]);
///
/// let id = &result.columns[1];
/// assert_eq!(id.values, ColumnData::Integer(vec![Some(1), Some(2), Some(3)]));
/// # std::fs::remove_file(&path).unwrap();
/// ```
///
/// Asking for a column that does not exist:
///
/// ```
/// use minibi_engine::{run_query, EngineError, ImportOptions, Query, SourceSpec};
///
/// let path = std::env::temp_dir().join("minibi_run_query_missing_column_doctest.csv");
/// std::fs::write(&path, "id\n1\n").unwrap();
///
/// let spec = SourceSpec::from_path(&path).unwrap();
/// let result = run_query(&spec, &ImportOptions::default(), &Query { columns: vec![4] });
/// assert!(matches!(result, Err(EngineError::ColumnNotFound { index: 4, column_count: 1 })));
/// # std::fs::remove_file(&path).unwrap();
/// ```
pub fn run_query(
    spec: &SourceSpec,
    options: &ImportOptions,
    query: &Query,
) -> Result<QueryResult, EngineError> {
    match spec {
        SourceSpec::Csv { path } => source::csv::query_file(path, options, query),
    }
}
