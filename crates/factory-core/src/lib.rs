//! `factory-core`: the formats and types shared by the controller on dev.local
//! and the helpers on hasami (docs/plan.md, "Core types").
//!
//! - [`thread`]: the build and puzzle issue bodies and the result and verdict comments,
//!   parsed as data-diode allow lists.
//! - [`rigs`]: the rig config, `config/rigs.toml`.
//! - [`record`]: the run record's JSONL row.

pub mod error;
pub mod record;
pub mod rigs;
pub mod thread;

pub use error::Error;
pub use record::RunRecord;
pub use rigs::{Rig, RigConfig};
pub use thread::{BuildIssue, HASAMI_ACCOUNT, PuzzleIssue, ResultComment, SCOTT_ACCOUNT, Verdict};

/// The crate version, as recorded in run records.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_matches_the_manifest() {
        assert_eq!(VERSION, "0.1.0");
    }
}
