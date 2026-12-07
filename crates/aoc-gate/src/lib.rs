//! The gate on hasami, the final validator (docs/plan.md#gate).
//!
//! The gate repeats dev's work in its own clean container before anything
//! leaves the factory. For a puzzle it rebuilds the named commit, runs the
//! binary on its own copy of the input, and submits the answer to AoC only
//! when the binary prints the answer dev commented. For a build issue it runs
//! the red and green checks of "How a build issue runs" and merges in place of
//! submitting. The mutation report runs on dev, in the controller; the gate
//! keeps its [`BuildChecks::mutants`] seam, and the program's wiring of it
//! returns an empty report, so a merge never waits for `cargo mutants`.
//!
//! Every effect sits behind an object-safe trait ([`Sandbox`], [`Github`],
//! [`Intake`], [`BuildChecks`], and the AoC client's `Fetch`), a Strategy the
//! `aoc-gate` binary fills with the real container, `gh`, git and intake. The
//! gate is an independent protection layer: it shares no state with dev but
//! the issue thread, and it fails closed. Its state, in one directory, holds
//! the `STOP` file (jidoka), the ledger that keeps it idempotent and the
//! record `gate.jsonl`.
//!
//! A dry run ([`Gate::check_dry_run`]) replays a past puzzle: the same rebuild
//! and run, then a comparison with the known answer in place of a submission.
//! A rerun ([`Gate::check_rerun`]) does the same against the answer the
//! ledger records as accepted, and so does any later result on an accepted
//! part that reaches [`Gate::check_puzzle`].

mod build;
mod dryrun;
mod puzzle;
mod rerun;
mod state;
pub mod status;
mod thread;
mod workspace;

use std::path::PathBuf;
use std::time::Duration;

pub use dryrun::{DryRunIntake, judge, known_answer};
pub use rerun::RerunIntake;
pub use build::{crates_changed, out_of_scope};
pub use state::{LEDGER_FILE, RECORD_FILE, STOP_FILE};
pub use thread::{ThreadComment, other_candidates, pending_agreed, pending_result, pending_unheld_result};
pub use workspace::release_binary;

/// The wrong submissions on one part that stop the line.
pub const MAX_WRONG_SUBMISSIONS: u32 = 5;

/// The word a puzzle pass prints when its only failure was a merge, and the
/// result of the record row that logs the failed merge (docs/plan.md#gate).
/// It is not a verdict word, so no comment can carry it.
pub const MERGE_FAILED: &str = "merge-failed";

/// Why a gate step failed. A failure that reaches the caller writes no
/// verdict; the job reports it and the next poll retries.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A container build failed.
    #[error("build failed: {0}")]
    Build(String),
    /// The binary ran past its runtime limit.
    #[error("the run passed its limit of {0:?}")]
    Timeout(Duration),
    /// Any other failure of a seam: Docker, git, `gh`, intake.
    #[error("host: {0}")]
    Host(String),
    /// A job whose fields fail their patterns. Nothing was sent.
    #[error("invalid job: {0}")]
    Invalid(String),
    /// The AoC client refused a request before sending it.
    #[error("aoc client: {0}")]
    Aoc(aoc_client::Error),
    /// The gate's own state directory.
    #[error("state: {0}")]
    State(String),
}

/// What the binary printed and how long it ran.
#[derive(Debug, Clone, PartialEq)]
pub struct RunOutput {
    pub stdout: String,
    pub seconds: f64,
}

/// The clean container with no network, for puzzles.
pub trait Sandbox {
    /// Runs `cargo build --release --offline` on `rig`'s crate at `commit` and
    /// returns the build seconds; `Err(Error::Build(_))` when the build fails.
    fn build(&self, commit: &str, rig: &str) -> Result<f64, Error>;
    /// Runs the built binary on `input` with the runtime limit.
    fn run(&self, commit: &str, rig: &str, input: &str, limit: Duration) -> Result<RunOutput, Error>;
}

/// GitHub, through `gh` with the bot account's token.
pub trait Github {
    fn post_comment(&self, issue: u64, body: &str) -> Result<(), Error>;
    /// Opens a PR of the branch and merges it.
    fn merge_pr(&self, branch: &str, title: &str) -> Result<(), Error>;
    fn close_issue(&self, issue: u64) -> Result<(), Error>;
    fn open_issue(&self, title: &str, body: &str) -> Result<(), Error>;
}

/// Intake's part 2 path.
pub trait Intake {
    fn run_part2(&self, day: u8) -> Result<(), Error>;
}

/// Another rig's candidate for the same part, scored after AoC accepts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Other {
    pub rig: String,
    pub commit: String,
}

/// One puzzle result to check.
#[derive(Debug, Clone, PartialEq)]
pub struct PuzzleJob {
    pub issue: u64,
    pub day: u8,
    pub part: u8,
    /// dev's result comment.
    pub result: factory_core::ResultComment,
    /// The gate's own copy of the input.
    pub input: String,
    pub limit: Duration,
    pub others: Vec<Other>,
}

/// One dry-run result to check (docs/plan.md#dry-run): the puzzle job, the
/// past year it replays, and the known answer for its part from
/// `answers.json`, which no rig reads.
#[derive(Debug, Clone, PartialEq)]
pub struct DryRunJob {
    pub job: PuzzleJob,
    pub year: u16,
    pub known: String,
}

/// Whether another rig's binary printed the accepted answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Score {
    pub rig: String,
    pub correct: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PuzzleOutcome {
    /// The comment the gate wrote, `None` when it wrote none.
    pub verdict: Option<factory_core::Verdict>,
    /// An answer went to AoC.
    pub submitted: bool,
    /// The gate stopped the line, or the line was already stopped.
    pub stopped: bool,
    pub build_seconds: f64,
    pub run_seconds: f64,
    pub scores: Vec<Score>,
    /// A merge after acceptance failed. The steps after it still ran, and
    /// the ledger leaves `merged` undone, so a later pass retries it.
    pub merge_failed: bool,
}

impl PuzzleOutcome {
    /// No verdict, nothing submitted, nothing timed.
    pub(crate) fn empty() -> Self {
        PuzzleOutcome {
            verdict: None,
            submitted: false,
            stopped: false,
            build_seconds: 0.0,
            run_seconds: 0.0,
            scores: Vec::new(),
            merge_failed: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    Added,
    Modified,
    Deleted,
}

/// One file a branch changes. A rename is a delete and an add.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub path: String,
    pub kind: ChangeKind,
}

/// The tree a check runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Checkout {
    /// The base commit plus only the result's acceptance test files.
    BaseWithTests,
    /// The named commit.
    Commit,
}

/// A mutant `cargo mutants` made that the tests did not catch. The type, the
/// critical rule and the `missed.txt` parser live in `factory-core`, shared
/// with the controller on dev, which runs the mutation report.
pub use factory_core::mutants::{Mutant, critical, parse_missed};

/// The git, container and cargo seam for build issues.
pub trait BuildChecks {
    fn main_head(&self) -> Result<String, Error>;
    /// The files the branch changes from `base` to `commit`.
    fn changes(&self, base: &str, commit: &str) -> Result<Vec<Change>, Error>;
    /// Whether the acceptance tests in `tests` all run and pass on `checkout`.
    fn acceptance_passes(&self, checkout: Checkout, tests: &[String]) -> Result<bool, Error>;
    fn workspace_builds(&self, commit: &str) -> Result<bool, Error>;
    fn workspace_passes(&self, commit: &str) -> Result<bool, Error>;
    /// The surviving mutants on `crates`. The `aoc-gate` program returns none:
    /// the mutation report runs on dev (docs/plan.md#gate).
    fn mutants(&self, commit: &str, crates: &[String]) -> Result<Vec<Mutant>, Error>;
}

/// One build result to check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildJob {
    pub issue: u64,
    /// The build id, `B-06`.
    pub id: String,
    pub title: String,
    pub result: factory_core::ResultComment,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildOutcome {
    pub verdict: Option<factory_core::Verdict>,
    pub merged: bool,
    pub stopped: bool,
    pub survivors: Vec<Mutant>,
}

/// The gate and its state directory.
#[derive(Debug, Clone)]
pub struct Gate {
    state_dir: PathBuf,
}

impl Gate {
    /// The gate keeping its `STOP` file, ledger and record in `state_dir`.
    pub fn new(state_dir: PathBuf) -> Self {
        Gate { state_dir }
    }

    pub fn state_dir(&self) -> &std::path::Path {
        &self.state_dir
    }
}
