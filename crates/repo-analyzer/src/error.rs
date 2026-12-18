use std::path::PathBuf;

use crate::coverage::CoverageError;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("root not found: {0}")]
    RootNotFound(PathBuf),

    #[error("root is not a directory: {0}")]
    RootNotDirectory(PathBuf),

    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("coverage report {path}: {source}")]
    Coverage {
        path: PathBuf,
        #[source]
        source: CoverageError,
    },

    /// A built-in pattern failed to compile. A bug, covered by a unit test.
    #[error("internal pattern error: {0}")]
    Pattern(String),
}
