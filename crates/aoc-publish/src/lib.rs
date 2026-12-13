//! Publish, on hasami (docs/plan.md#publish).
//!
//! [`DayRuns`] reads a day as the factory keeps it: each line's newest run
//! record on each part from the data repo, right when its answer is the one
//! hasami's ledger records as accepted. Each row is read as plain JSON into a
//! [`Row`], which keeps only the fields publishing uses. A line passes the
//! day when it is right on both parts. [`write_board`] keeps the scoreboard
//! with answers in the private data repo. [`Request`] is the helper's fixed
//! allow list of arguments: the nightly run, or a backfill of a past day.
//!
//! Since B-67 the day's public PR carries every named line's code and design
//! files, passing or not, the book chapter, the run records without answers
//! and the scoreboard ([`Publication`], ADR-0016). Once the day is over,
//! [`run_publication`] opens it from the branch [`branch_name`]. Since B-95
//! it also carries the running [`Scorecard`] of every day that is over,
//! `2026/scoreboard.md` and the block of the public `README.md`.
//!
//! The filter is a data diode (the data-diode list control pattern). Its
//! white list is the paths a PR may hold. The [`Blacklist`] holds the
//! accepted answers, the puzzle's example blocks and runs of its input, and
//! code that holds any of them is refused:
//! [`stage_with`] refuses the whole publication, and [`Publication`]
//! withholds the line. Markdown is scrubbed by the [`Redactor`] and must then
//! pass its gate. Since B-97 the answers in the run records' text are
//! scrubbed too, and no accepted answer may be left in the records after it.
//! Everything is read and checked in memory before a byte is
//! written, so a refusal leaves nothing behind. [`stage_with`] and [`run`]
//! keep B-09's library interface: `src/` trees and a scoreboard. The public
//! repo is behind the [`PublicRepo`] trait, a Strategy, so the binary wires
//! `git` and `gh` while the tests use a fake. A `STOP` file makes the helper
//! do nothing (jidoka). Since B-99 a run that fails or leaks appends its
//! reason to [`LOG_PATH`] under `AF_HOME` ([`log_line`], [`append_log`]).

mod blacklist;
mod clock;
mod day;
mod failure_log;
mod filter;
mod lines;
mod pr_state;
mod private;
mod publication;
mod redact;
mod request;
mod scorecard;
mod strip;

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

pub use blacklist::{Blacklist, Cache, Check};
pub use clock::{day_over_at, due_day, last_day_over};
pub use day::{DayRuns, RECORDS_DIR, RecordName, Row, Run, ledger_answers};
pub use failure_log::{LOG_PATH, append_log, log_line};
pub use filter::{Solution, stage, stage_with};
pub use lines::parse_lines;
pub use pr_state::pr_open_or_merged;
pub use private::{accepted_answers, write_board, write_private};
pub use publication::{BOOK_DIR, DESIGN_FILES, MARKDOWN_WITHHELD, Publication, Withheld};
pub use redact::{Counts, MIN_ANSWER, Marker, Redactor, redactable};
pub use request::Request;
pub use scorecard::{README_PATH, SCORECARD_PATH, SCORECARD_WITHHELD, Scorecard};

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
    /// The public `README.md` lacks the scorecard's block, or is not UTF-8.
    #[error("readme: {0}")]
    Readme(String),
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

/// The public PR's branch for `day`. B-67 moved it from `publish/day-DD`,
/// whose PRs for days 1 to 7 merged under B-60, so those days publish again.
pub fn branch_name(day: u8) -> String {
    format!("publish/day-{day:02}-full")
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
    open_day(repo, config, now, day, &black.answers, || {
        let files = filter::gather(day, solutions, scoreboard, black)?;
        let rigs: Vec<&str> = solutions.iter().map(|s| s.rig.as_str()).collect();
        let summary = format!(
            "Day {day} is over. This PR adds each passing solution's `src/` and the scoreboard without answers.\n\n\
             Rigs: {}\n\n",
            listed(rigs)
        );
        Ok((files, summary))
    })
}

/// Opens the PR of `publication`, already read and checked, once its day is
/// over, from [`branch_name`]. Does nothing with `STOP` present, before the
/// next unlock, or when the day's PR is open or merged.
pub fn run_publication<R: PublicRepo>(
    repo: &R,
    config: &Config,
    now: i64,
    publication: &Publication,
) -> Result<Outcome, Error> {
    let day = publication.day();
    open_day(repo, config, now, day, publication.accepted(), || {
        let withheld: Vec<String> =
            publication.withheld().iter().map(|w| format!("{} ({})", w.rig, w.check.name())).collect();
        let scorecard = if publication.scorecard_withheld() {
            SCORECARD_WITHHELD
        } else {
            "Scorecard: `2026/scoreboard.md` and the README's block cover every day that is over."
        };
        let summary = format!(
            "Day {day} is over. This PR adds each named line's `src/` and design files, the design files \
             and the book chapter redacted, the day's run records without answers, and the scoreboard.\n\n\
             Rigs: {}\n\nWithheld: {}\n\n{scorecard}\n\n",
            listed(publication.published().iter().map(String::as_str).collect()),
            listed(withheld.iter().map(String::as_str).collect()),
        );
        Ok((publication.files().clone(), summary))
    })
}

/// `items` sorted, deduplicated and joined, or `none`.
fn listed(mut items: Vec<&str>) -> String {
    items.sort_unstable();
    items.dedup();
    if items.is_empty() { "none".to_string() } else { items.join(", ") }
}

/// The steps every publication shares: the checks before it, staging the
/// files `build` returns under the config's stage directory, and one PR whose
/// title and body, the summary `build` returns and the file list, must hold
/// none of `answers`.
fn open_day<R, F>(repo: &R, config: &Config, now: i64, day: u8, answers: &[String], build: F) -> Result<Outcome, Error>
where
    R: PublicRepo,
    F: FnOnce() -> Result<(BTreeMap<String, Vec<u8>>, String), Error>,
{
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

    let (files, summary) = build()?;
    filter::write_staged(&out, day, &files)?;
    let title = format!("publish: day {day} solutions and scoreboard");
    let mut body = format!("{summary}Files:\n\n");
    for p in files.keys() {
        body.push_str(&format!("- `{p}`\n"));
    }
    filter::check_text("the PR title", &title, answers)?;
    filter::check_text("the PR body", &body, answers)?;

    repo.open_pr(&branch, &title, &body, &out)?;
    Ok(Outcome::Opened)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_in_a_pr_body_is_sorted_without_repeats_or_says_none() {
        assert_eq!(listed(vec!["rig-b", "rig-a", "rig-b"]), "rig-a, rig-b");
        assert_eq!(listed(vec!["rig-g"]), "rig-g");
        assert_eq!(listed(Vec::new()), "none");
    }

    #[test]
    fn the_branch_is_the_full_one() {
        assert_eq!(branch_name(5), "publish/day-05-full");
        assert_eq!(branch_name(25), "publish/day-25-full");
    }
}
