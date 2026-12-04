//! The runner's report: how each case ended, and whether the suite passed.
//!
//! The runner never executes a binary on the host. The caller runs each case
//! with the command from [`crate::container_command`], stops the container
//! with [`crate::container_stop_command`] at the time limit, caps stdout at
//! [`OUTPUT_CAP`], and records each case as a [`CaseResult`]. The real answer
//! is checked with [`crate::Bounds::check`], and an answer out of range or
//! already rejected is [`Outcome::OutOfBounds`], which fails the [`Report`].

/// The most stdout a binary may print: 1 MiB. Output beyond it is never a
/// pass.
pub const OUTPUT_CAP: usize = 1024 * 1024;

/// How one case ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Exit 0 and the expected output (for the real input: an answer inside
    /// the bounds).
    Pass,
    /// Exit 0 and some other output, or no output for the real input.
    Wrong,
    /// Stopped at the time limit.
    TimedOut,
    /// A non-zero exit or a signal.
    Crashed,
    /// Stdout over [`OUTPUT_CAP`].
    OutputTooLarge,
    /// The real answer is out of range or already rejected.
    OutOfBounds,
}

/// One case's result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaseResult {
    pub name: String,
    pub outcome: Outcome,
}

/// Every case's result, in case order, and the real input's result when the
/// suite ran with one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub results: Vec<CaseResult>,
    /// The real input's result, named `real`, when the suite ran with one.
    pub real: Option<CaseResult>,
}

impl Report {
    /// True when every case passed and the real answer, if any, is inside the
    /// bounds.
    pub fn passed(&self) -> bool {
        self.results.iter().chain(&self.real).all(|r| r.outcome == Outcome::Pass)
    }
}
