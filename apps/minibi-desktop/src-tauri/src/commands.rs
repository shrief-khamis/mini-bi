//! Tauri commands: convert arguments, call the engine, convert results and errors.

use minibi_engine::{
    EngineError, ImportOptions, PREVIEW_ROW_LIMIT, Preview, Query, QueryResult, SourceSpec,
};
use serde::Serialize;

/// Error sent to the frontend when a command fails.
///
/// `kind` is part of the frontend contract: one of `notFound`, `io`,
/// `unsupportedFormat`, `emptyFile`, `parse`, `invalidUtf8`,
/// `columnNotFound`.
#[derive(Debug, Serialize)]
pub struct CommandError {
    /// Machine-readable error category.
    kind: &'static str,
    /// Message to show the user.
    message: String,
}

impl From<EngineError> for CommandError {
    fn from(err: EngineError) -> Self {
        let kind = match &err {
            EngineError::NotFound { .. } => "notFound",
            EngineError::Io { .. } => "io",
            EngineError::UnsupportedFormat { .. } => "unsupportedFormat",
            EngineError::EmptyFile { .. } => "emptyFile",
            EngineError::Parse { .. } => "parse",
            EngineError::InvalidUtf8 { .. } => "invalidUtf8",
            EngineError::ColumnNotFound { .. } => "columnNotFound",
        };
        Self {
            kind,
            message: err.to_string(),
        }
    }
}

/// Reads the header and first rows of the file at `path` for the import preview,
/// reading each column as the type and in the date order chosen in `options`, if any.
///
/// The frontend calls it as
/// `invoke("preview_file", { path, options: { columnTypes: [...], dateOrders: [...] } })`;
/// `options` is deserialized by its camelCase serde names.
///
/// Async so the read does not block the main thread.
///
/// # Errors
///
/// Returns a [`CommandError`] if the format is unsupported or the file cannot be read.
#[tauri::command]
pub async fn preview_file(path: String, options: ImportOptions) -> Result<Preview, CommandError> {
    let spec = SourceSpec::from_path(path)?;
    Ok(minibi_engine::preview(&spec, PREVIEW_ROW_LIMIT, &options)?)
}

/// Reads the columns `query` asks for from every row of the file at `path`, with
/// the column types and date orders in `options`.
///
/// The frontend calls it as
/// `invoke("run_query", { path, options: { columnTypes: [...], dateOrders: [...] }, query: { columns: [...] } })`;
/// `options` and `query` are deserialized by their camelCase serde names.
///
/// Async so the read does not block the main thread.
///
/// # Errors
///
/// Returns a [`CommandError`] if the format is unsupported, the file cannot be
/// read, or it does not have one of the columns.
#[tauri::command]
pub async fn run_query(
    path: String,
    options: ImportOptions,
    query: Query,
) -> Result<QueryResult, CommandError> {
    let spec = SourceSpec::from_path(path)?;
    Ok(minibi_engine::run_query(&spec, &options, &query)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_every_engine_error_to_its_kind() {
        let cases = [
            (EngineError::NotFound { path: "a".into() }, "notFound"),
            (
                EngineError::Io {
                    path: "a".into(),
                    source: std::io::Error::other("x"),
                },
                "io",
            ),
            (
                EngineError::UnsupportedFormat { path: "a".into() },
                "unsupportedFormat",
            ),
            (EngineError::EmptyFile { path: "a".into() }, "emptyFile"),
            (
                EngineError::Parse {
                    line: None,
                    message: "x".into(),
                },
                "parse",
            ),
            (EngineError::InvalidUtf8 { line: None }, "invalidUtf8"),
            (
                EngineError::ColumnNotFound {
                    index: 4,
                    column_count: 3,
                },
                "columnNotFound",
            ),
        ];
        for (err, kind) in cases {
            let message = err.to_string();
            let json = serde_json::to_value(CommandError::from(err)).unwrap();
            assert_eq!(
                json,
                serde_json::json!({ "kind": kind, "message": message })
            );
        }
    }
}
