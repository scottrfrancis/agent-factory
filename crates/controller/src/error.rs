//! The one error type the controller returns.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    /// A build issue's acceptance tests pass on the base commit, so they test
    /// nothing new.
    #[error("not red: the acceptance tests pass on the base commit")]
    NotRed,
    /// A test executor, a container or the Docker call failed.
    #[error("executor: {0}")]
    Executor(String),
    /// A build issue named no acceptance tests.
    #[error("no acceptance tests")]
    NoTests,
    /// A path that is not `crates/<crate>/tests/<name>.rs`.
    #[error("{0:?} is not an acceptance test path")]
    TestPath(String),
    /// A rig whose harness the runner does not know.
    #[error("unknown harness {0:?}")]
    UnknownHarness(String),
    /// A comment that does not render to the fixed format.
    #[error("comment format: {0}")]
    Format(String),
    /// A `gh` call failed.
    #[error("github: {0}")]
    Github(String),
    /// A stream, a price list or a run's times that cannot make a record row.
    #[error("usage: {0}")]
    Usage(String),
    /// A seat of line G ended without a run, for this reason (docs/plan.md#line-g-on-bladerunner14).
    #[error("dropout: {}", .0.reason())]
    Dropout(crate::remote::Dropout),
    /// A file or process could not be read, written or started.
    #[error("{context}: {source}")]
    Io {
        context: String,
        #[source]
        source: std::io::Error,
    },
}

impl Error {
    pub(crate) fn io(context: impl std::fmt::Display, source: std::io::Error) -> Self {
        Error::Io { context: context.to_string(), source }
    }
}
