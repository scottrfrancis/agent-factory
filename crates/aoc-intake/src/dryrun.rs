//! Intake's dry run (docs/plan.md#dry-run): a past puzzle with a known
//! answer, opened from material already committed under
//! `dryrun/YYYY/day-NN/` in the data repo. Nothing here talks to AoC.
//!
//! [`run_dryrun`] opens the part 1 issue from `part1.md`, and
//! [`run_dryrun_part2`], the gate's path after part 1 is accepted, opens
//! the part 2 issue from `puzzle.md`. Neither reads `input.txt` or
//! `answers.json`: the body links to the committed input, and the known
//! answers stay with the gate. The data repo sits behind [`DryRunRepo`], a
//! Strategy, as the live path sits behind [`crate::Repo`].

use aoc_client::{Client, Fetch};
use factory_core::{HASAMI_ACCOUNT, PuzzleIssue};

use crate::{Config, DATA_REPO, Error, MAX_BODY_LEN, Outcome, is_commit, labels};

/// The first and last years of Advent of Code a dry run may replay.
pub const DRYRUN_YEARS: std::ops::RangeInclusive<u16> = 2015..=2025;

/// The seam for the data repo's committed dry-run material and its issues.
pub trait DryRunRepo {
    /// A file of the data repo, by path from its root.
    fn read_file(&self, path: &str) -> Result<String, Error>;
    /// True when the dry-run issue for (`year`, `day`, `part`) exists, open or closed.
    fn issue_exists(&self, year: u16, day: u8, part: u8) -> Result<bool, Error>;
    /// The 40-hex commit that holds the file.
    fn file_commit(&self, path: &str) -> Result<String, Error>;
    fn open_issue(&self, title: &str, body: &str, labels: &[String]) -> Result<(), Error>;
}

/// The directory of one dry-run day in the data repo.
pub fn dryrun_dir(year: u16, day: u8) -> String {
    format!("dryrun/{year}/day-{day:02}")
}

/// The dry-run day's input path, as the issue names it.
pub fn dryrun_input_path(year: u16, day: u8) -> String {
    format!("{}/input.txt", dryrun_dir(year, day))
}

pub fn dryrun_puzzle_url(year: u16, day: u8) -> String {
    format!("https://adventofcode.com/{year}/day/{day}")
}

pub fn dryrun_input_link(commit: &str, year: u16, day: u8) -> String {
    format!("https://github.com/{DATA_REPO}/blob/{commit}/{}", dryrun_input_path(year, day))
}

/// Part 1 of a dry run, from `part1.md`. The client is unused: a dry run
/// sends no request to AoC.
pub fn run_dryrun<F: Fetch, R: DryRunRepo>(
    _client: &Client<F>,
    repo: &R,
    config: &Config,
    year: u16,
    day: u8,
) -> Result<Outcome, Error> {
    open(repo, config, year, day, 1)
}

/// Part 2 of a dry run, from `puzzle.md`, run by the gate once part 1 is
/// accepted against the known answer.
pub fn run_dryrun_part2<F: Fetch, R: DryRunRepo>(
    _client: &Client<F>,
    repo: &R,
    config: &Config,
    year: u16,
    day: u8,
) -> Result<Outcome, Error> {
    open(repo, config, year, day, 2)
}

fn open<R: DryRunRepo>(repo: &R, config: &Config, year: u16, day: u8, part: u8) -> Result<Outcome, Error> {
    if config.stopped() {
        return Ok(Outcome::Stopped);
    }
    if !(1..=25).contains(&day) {
        return Err(Error::InvalidDay(day));
    }
    if !DRYRUN_YEARS.contains(&year) {
        return Err(Error::InvalidYear(year));
    }
    if repo.issue_exists(year, day, part)? {
        return Ok(Outcome::AlreadyExists);
    }
    let dir = dryrun_dir(year, day);
    let text_file = if part == 1 { "part1.md" } else { "puzzle.md" };
    let statement = repo.read_file(&format!("{dir}/{text_file}"))?;
    if statement.trim().is_empty() {
        return Err(Error::NoPuzzleText(part));
    }

    let path = dryrun_input_path(year, day);
    let commit = repo.file_commit(&path)?;
    if !is_commit(&commit) {
        return Err(Error::Repo(format!("not a 40-hex commit: {commit:?}")));
    }

    let issue = PuzzleIssue {
        day,
        part,
        input: path,
        url: dryrun_puzzle_url(year, day),
        text: format!("{}\n\nInput: {}\n", statement.trim_end(), dryrun_input_link(&commit, year, day)),
    };
    let body = issue.render_dry_run();
    if body.len() > MAX_BODY_LEN {
        return Err(Error::BodyTooLong(body.len()));
    }
    match PuzzleIssue::parse_marked(HASAMI_ACCOUNT, &body) {
        Ok((_, true)) => {}
        Ok((_, false)) => return Err(Error::Repo("the dry-run body lost its flag".into())),
        Err(e) => return Err(Error::Format(e)),
    }

    let title = format!("Dry run {year} day {day}, part {part}");
    repo.open_issue(&title, &body, &labels(day, part))?;
    Ok(Outcome::Opened)
}
