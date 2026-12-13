//! Data sources: where a table is read from.

pub(crate) mod csv;

use std::path::PathBuf;

use crate::error::EngineError;

/// Describes a data source the engine can read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceSpec {
    /// A comma-separated UTF-8 file with a header row.
    Csv {
        /// Path to the file.
        path: PathBuf,
    },
}

impl SourceSpec {
    /// Picks the source kind from the file extension (case-insensitive).
    ///
    /// Only checks the extension: whether the file exists is found out when
    /// it is read.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::UnsupportedFormat`] if the extension is missing
    /// or not a supported format.
    ///
    /// # Examples
    ///
    /// ```
    /// use minibi_engine::SourceSpec;
    ///
    /// assert!(matches!(SourceSpec::from_path("sales.CSV"), Ok(SourceSpec::Csv { .. })));
    /// assert!(SourceSpec::from_path("sales.parquet").is_err());
    /// ```
    pub fn from_path(path: impl Into<PathBuf>) -> Result<Self, EngineError> {
        let path = path.into();
        let is_csv = path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("csv"));
        if is_csv {
            Ok(Self::Csv { path })
        } else {
            Err(EngineError::UnsupportedFormat { path })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_csv_extension_in_any_case() {
        for name in ["a.csv", "a.CSV", "dir/a.Csv"] {
            assert_eq!(
                SourceSpec::from_path(name).unwrap(),
                SourceSpec::Csv { path: name.into() }
            );
        }
    }

    #[test]
    fn rejects_other_or_missing_extensions() {
        for name in ["a.parquet", "a.txt", "a", "csv"] {
            assert!(matches!(
                SourceSpec::from_path(name),
                Err(EngineError::UnsupportedFormat { .. })
            ));
        }
    }
}
