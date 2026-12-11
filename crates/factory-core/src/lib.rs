//! `factory-core`: the formats and types shared by the controller on dev.local
//! and the helpers on hasami (docs/plan.md, "Core types").
//!
//! - [`activity`]: the Control Tower's activity table.
//! - [`thread`]: the build and puzzle issue bodies and the result and verdict comments,
//!   parsed as data-diode allow lists.
//! - [`rigs`]: the rig config, `config/rigs.toml`: limits, rigs and roles.
//! - [`classes`]: the rig classes, `config/classes.toml`, each rig's type.
//! - [`graph`]: a line's graph, `config/graphs/<name>.toml`, and the check it must pass.
//! - [`record`]: the run record's JSONL row, the run directory, the JSONL file
//!   and the scoreboard.
//! - [`status`]: the Control Tower's `metrics` and `status.json` writer.
//! - [`floor`]: the Control Tower's floor: stations, label templates and backends.
//! - [`mutants`]: the mutation report's rule and format, shared by the controller and the gate.
//! - [`line`]: a line's files: its backlog of items, controls, results and verdicts, with the
//!   controller's and the runner's handles.

pub mod activity;
pub mod classes;
pub mod error;
pub mod floor;
pub mod graph;
pub mod line;
pub mod mutants;
pub mod record;
pub mod rigs;
pub mod status;
pub mod thread;

pub use error::Error;
pub use record::{RunFiles, RunRecord, Scoreboard, append_record, read_records};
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
