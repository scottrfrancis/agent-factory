//! The one error type this crate returns.

use std::path::PathBuf;

use thiserror::Error;

/// Why a suite, a bounds file or an answer was rejected, or a run failed.
#[derive(Debug, Error)]
pub enum Error {
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("case {0:?} has an input but no expected output")]
    MissingExpected(String),
    #[error("case {0:?} has an expected output but no input")]
    MissingInput(String),
    #[error("bounds.toml: {0}")]
    BoundsFormat(String),
    #[error("answer {answer:?} is not below {limit}, which AoC called too high")]
    TooHigh { answer: String, limit: String },
    #[error("answer {answer:?} is not above {limit}, which AoC called too low")]
    TooLow { answer: String, limit: String },
    #[error("answer {0:?} was already rejected")]
    AlreadyRejected(String),
}

impl Error {
    pub(crate) fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Error::Io { path: path.into(), source }
    }
}
