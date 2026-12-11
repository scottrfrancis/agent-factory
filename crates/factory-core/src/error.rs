//! The one error type every parser in this crate returns.

use thiserror::Error;

/// Why a body, comment, config or record was rejected.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum Error {
    #[error("author {found:?} is not the expected account {expected:?}")]
    WrongAuthor { expected: &'static str, found: String },
    #[error("first line is not {expected:?}")]
    WrongHeader { expected: &'static str },
    #[error("line {0:?} is not a `key: value` field")]
    MalformedLine(String),
    #[error("unknown field {0:?}")]
    UnknownField(String),
    #[error("field {0:?} appears more than once")]
    DuplicateField(String),
    #[error("required field {0:?} is missing")]
    MissingField(&'static str),
    #[error("field {0:?} is not allowed here")]
    ForbiddenField(&'static str),
    #[error("field {field:?} has an invalid value: {reason}")]
    InvalidValue { field: &'static str, reason: String },
    #[error("text after the block")]
    TrailingText,
    #[error("rig config: {0}")]
    RigConfig(String),
    #[error("rig classes: {0}")]
    Classes(String),
    #[error("graph: {0}")]
    Graph(String),
    #[error("run record: {0}")]
    RunRecord(String),
    #[error("record file: {0}")]
    Io(String),
    #[error("line file: {0}")]
    Line(String),
}
