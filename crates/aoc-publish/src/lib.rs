//! Publish, on hasami (docs/plan.md#publish).
//!
//! [`DayRuns`] reads a day as the factory keeps it: each line's newest run
//! record on each part from the data repo, right when its answer is the one
//! hasami's ledger records as accepted. Each row is read as plain JSON into a
//! [`Row`], which keeps only the fields publishing uses. A line passes the
//! day when it is right on both parts. [`write_board`] keeps the scoreboard
//! with answers in the private data repo. Once the day is over, [`run`]
//! opens one PR in the public repo with every `src/` of each passing
//! solution and the scoreboard without answers. [`Request`] is the helper's
//! fixed allow list of arguments: the nightly run, or a backfill of a past
//! day.
//!
//! [`stage_with`] is the data-diode filter: it lets only `src/` trees and the
//! public scoreboard through, never follows a symlink, removes the
//! `#[cfg(test)]` items from each `.rs` file and leaves out files only test
//! code declares, and refuses the whole publication if what it would write
//! holds anything on the [`Blacklist`]: an accepted answer, an example block
//! of the day's puzzle or a run of its input. It checks everything in memory
//! before it writes a byte, so a refusal leaves nothing behind. The public
//! repo is behind the [`PublicRepo`] trait, a Strategy, so the binary wires
//! `git` and `gh` while the tests use a fake. A `STOP` file makes the helper
//! do nothing (jidoka).

mod blacklist;
mod clock;
mod day;
mod filter;
mod lines;
mod pr_state;
mod private;
mod request;
mod strip;

use std::fs;
use std::path::PathBuf;

pub use blacklist::Blacklist;
pub use clock::{day_over_at, due_day};
pub use day::{DayRuns, RECORDS_DIR, RecordName, Row, Run, ledger_answers};
pub use filter::{Solution, screen, stage, stage_with};
pub use lines::parse_lines;
pub use pr_state::pr_open_or_merged;
pub use private::{accepted_answers, write_board, write_private};
pub use request::Request;

/// The public repo, where published solutions and scoreboards land.
pub const PUBLIC_REPO: &str = "scottrfrancis/agent-factory";
/// The private data repo, where records and answers stay.
pub const DATA_REPO: &str = "scottrfrancis/agent-factory-data";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// An accepted answer, an example block or a run of the input appears
    /// in what would be published. The message names where, never what.
    #[error("leak: {0}")]
    Leak(String),
    #[error("repo: {0}")]
    Repo(String),
    #[error("day {0} is not 1 to 25")]
    InvalidDay(u8),
    #[error("rig name {0:?} is not valid")]
    InvalidRig(String),
    #[error("solution: {0}")]
    Solution(String),
    #[error("io: {0}")]
    Io(String),
    #[error("record: {0}")]
    Record(factory_core::Error),
    /// The lines file is missing or not `lines = [...]` of rig names.
    #[error("config: {0}")]
    Config(String),
    /// The day's puzzle cache lacks a page or the input.
    #[error("cache: {0}")]
    Cache(String),
}

/// What a run did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Opened,
    AlreadyExists,
    DayNotOver,
    Stopped,
}

/// The seam for the public repo and its PRs.
pub trait PublicRepo {
    /// True when a PR from `branch` is open or merged. A PR closed without
    /// merging does not count, so its day is published again.
    fn pr_exists(&self, branch: &str) -> Result<bool, Error>;
    /// Opens one PR from `branch` whose tree adds exactly the files under
    /// `staged`, at the same relative paths.
    fn open_pr(&self, branch: &str, title: &str, body: &str, staged: &std::path::Path) -> Result<(), Error>;
}

/// Where staging happens and where the `STOP` file lives, both outside
/// every repo.
#[derive(Debug, Clone)]
pub struct Config {
    pub stage_dir: PathBuf,
    pub stop_dir: PathBuf,
}

impl Config {
    pub fn new(stage_dir: PathBuf, stop_dir: PathBuf) -> Self {
        Config { stage_dir, stop_dir }
    }

    fn stopped(&self) -> bool {
        poller::stop_requested(&self.stop_dir)
    }
}

/// The public PR's branch for `day`.
pub fn branch_name(day: u8) -> String {
    format!("publish/day-{day:02}")
}

pub(crate) fn check_day(day: u8) -> Result<(), Error> {
    if (1..=25).contains(&day) { Ok(()) } else { Err(Error::InvalidDay(day)) }
}

/// [`run_with`] against only the accepted answers.
pub fn run<R: PublicRepo>(
    repo: &R,
    config: &Config,
    now: i64,
    day: u8,
    solutions: &[Solution],
    scoreboard: &str,
    answers: &[String],
) -> Result<Outcome, Error> {
    run_with(repo, config, now, day, solutions, scoreboard, &Blacklist::answers(answers))
}

/// Publishes `day` once it is over: stages the filtered tree, checked
/// against `black`, and opens one PR from [`branch_name`]. Does nothing with
/// `STOP` present, before the next unlock, or when the day's PR is open or
/// merged.
pub fn run_with<R: PublicRepo>(
    repo: &R,
    config: &Config,
    now: i64,
    day: u8,
    solutions: &[Solution],
    scoreboard: &str,
    black: &Blacklist,
) -> Result<Outcome, Error> {
    check_day(day)?;
    if config.stopped() {
        return Ok(Outcome::Stopped);
    }
    if now < day_over_at(day) {
        return Ok(Outcome::DayNotOver);
    }
    let branch = branch_name(day);
    if repo.pr_exists(&branch)? {
        return Ok(Outcome::AlreadyExists);
    }

    let out = config.stage_dir.join(format!("day-{day:02}"));
    if out.exists() {
        fs::remove_dir_all(&out).map_err(|e| Error::Io(format!("clearing {}: {e}", out.display())))?;
    }
    fs::create_dir_all(&out).map_err(|e| Error::Io(format!("creating {}: {e}", out.display())))?;

    let paths = stage_with(day, solutions, scoreboard, black, &out)?;
    let title = format!("publish: day {day} solutions and scoreboard");
    let mut rigs: Vec<&str> = solutions.iter().map(|s| s.rig.as_str()).collect();
    rigs.sort_unstable();
    rigs.dedup();
    let mut body = format!(
        "Day {day} is over. This PR adds each passing solution's `src/` and the scoreboard without answers.\n\nRigs: {}\n\nFiles:\n\n",
        if rigs.is_empty() { "none".to_string() } else { rigs.join(", ") }
    );
    for p in &paths {
        body.push_str(&format!("- `{}`\n", p.to_string_lossy().replace('\\', "/")));
    }
    filter::check_text("the PR title", &title, &black.answers)?;
    filter::check_text("the PR body", &body, &black.answers)?;

    repo.open_pr(&branch, &title, &body, &out)?;
    Ok(Outcome::Opened)
}
