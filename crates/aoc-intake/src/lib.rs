//! Intake, on hasami (docs/plan.md#intake).
//!
//! [`run_part1`] works out the day from the clock, fetches the puzzle page
//! and the input once through the AoC client, keeps both in a cache outside
//! every repo, commits the input to the private data repo and opens the
//! part's issue there. [`run_part2`] is the gate's path once AoC accepts
//! part 1: it fetches the page again for part 2's text and reuses the
//! cached input.
//!
//! The helper is idempotent: an existing issue means no work, and a cache
//! hit sends no request. The data repo is behind the [`Repo`] trait, a
//! Strategy, so the binary wires `git` and `gh` while the tests use a fake.
//! A `STOP` file makes every path do nothing (jidoka).
//!
//! [`run_part2_on`] is the gate's part 2 path with the day of the part 1
//! issue it answered, checked against the clock, and [`run_backfill`] opens
//! part 1 of a day that unlocked before the factory was armed, with the
//! `backfill` label. A backfill day's part 2 issue carries the label too.
//!
//! [`run_rerun`] opens a fresh issue for a part AoC has already accepted,
//! from the cache alone, with the `rerun` label (B-40). It reads the gate's
//! ledger for the part's `accepted` line and sends no request to AoC.
//! [`run_rerun_rigs`] limits a rerun to named rigs with a `rig:<name>` label
//! for each, every name checked against the rig config (B-56).
//!
//! [`run_dryrun`] and [`run_dryrun_part2`] open a dry run's issues from
//! committed material and send nothing to AoC (docs/plan.md#dry-run).

mod cache;
mod clock;
mod dryrun;
pub mod page;

use std::path::PathBuf;

use aoc_client::{Client, Fetch};
use factory_core::thread::rig_label;
use factory_core::{PuzzleIssue, RigConfig};

use cache::Cache;
pub use clock::unlock_day;
pub use dryrun::{
    DRYRUN_YEARS, DryRunRepo, dryrun_dir, dryrun_input_link, dryrun_input_path, dryrun_puzzle_url, run_dryrun,
    run_dryrun_part2,
};

/// GitHub caps an issue body at this many characters.
pub const MAX_BODY_LEN: usize = 65_536;
/// The private data repo, where inputs and puzzle issues live.
pub const DATA_REPO: &str = "scottrfrancis/agent-factory-data";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The session cookie has expired; the job raises an alert.
    #[error("the AoC session is logged out")]
    LoggedOut,
    #[error("data repo: {0}")]
    Repo(String),
    #[error("AoC client: {0}")]
    Client(aoc_client::Error),
    #[error("cache: {0}")]
    Cache(String),
    #[error("the page has no text for part {0}")]
    NoPuzzleText(u8),
    #[error("the input is empty")]
    EmptyInput,
    #[error("day {0} is not 1 to 25")]
    InvalidDay(u8),
    #[error("day {0} is not open to this path at this time")]
    DayRefused(u8),
    #[error("year {0} is not a past Advent of Code")]
    InvalidYear(u16),
    #[error("part {0} is not 1 or 2")]
    InvalidPart(u8),
    #[error("day {0} part {1} has no accepted answer in the gate's ledger")]
    NotAccepted(u8, u8),
    #[error("rig {0:?} is not a rig in the rig config")]
    UnknownRig(String),
    #[error("the cache lacks day {0} part {1}'s page or the day's input")]
    NotCached(u8, u8),
    #[error("the issue body is {0} characters, over the cap")]
    BodyTooLong(usize),
    #[error("the issue body does not parse: {0}")]
    Format(factory_core::Error),
}

impl From<aoc_client::Error> for Error {
    fn from(e: aoc_client::Error) -> Self {
        match e {
            aoc_client::Error::LoggedOut => Error::LoggedOut,
            other => Error::Client(other),
        }
    }
}

/// What a run did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Opened,
    AlreadyExists,
    BeforeUnlock,
    Stopped,
}

/// The seam for the private data repo and its issues.
pub trait Repo {
    /// True when the puzzle issue for (`day`, `part`) exists, open or closed.
    fn issue_exists(&self, day: u8, part: u8) -> Result<bool, Error>;
    /// Commits `contents` at `path` and returns the 40-hex commit that holds
    /// it, the same commit when the contents are unchanged.
    fn commit_input(&self, path: &str, contents: &str) -> Result<String, Error>;
    /// True when the puzzle issue for (`day`, `part`) carries `label`.
    fn has_label(&self, _day: u8, _part: u8, _label: &str) -> Result<bool, Error> {
        Ok(false)
    }
    /// True when the repo holds a label named `label`.
    fn label_exists(&self, _label: &str) -> Result<bool, Error> {
        Ok(true)
    }
    /// Creates the label `label` in the repo.
    fn create_label(&self, _label: &str) -> Result<(), Error> {
        Ok(())
    }
    fn open_issue(&self, title: &str, body: &str, labels: &[String]) -> Result<(), Error>;
}

/// Creates each of `labels` that the repo lacks, once, so the issue that carries them can be
/// opened. The first label that cannot be created stops the run.
pub fn ensure_labels<R: Repo + ?Sized>(repo: &R, labels: &[String]) -> Result<(), Error> {
    for label in labels {
        if !repo.label_exists(label)? {
            repo.create_label(label)?;
        }
    }
    Ok(())
}

/// Where the cache and the `STOP` file live, both outside every repo.
#[derive(Debug, Clone)]
pub struct Config {
    pub cache_dir: PathBuf,
    pub stop_dir: PathBuf,
}

impl Config {
    pub fn new(cache_dir: PathBuf, stop_dir: PathBuf) -> Self {
        Config { cache_dir, stop_dir }
    }

    fn stopped(&self) -> bool {
        poller::stop_requested(&self.stop_dir)
    }
}

/// Part 1: the day comes from `now` (Unix seconds).
pub fn run_part1<F: Fetch, R: Repo>(
    client: &Client<F>,
    repo: &R,
    config: &Config,
    now: i64,
) -> Result<Outcome, Error> {
    if config.stopped() {
        return Ok(Outcome::Stopped);
    }
    let Some(day) = unlock_day(now) else {
        return Ok(Outcome::BeforeUnlock);
    };
    run(client, repo, config, day, 1, false)
}

/// Part 2, run by the gate once AoC accepts part 1.
pub fn run_part2<F: Fetch, R: Repo>(
    client: &Client<F>,
    repo: &R,
    config: &Config,
    day: u8,
) -> Result<Outcome, Error> {
    if config.stopped() {
        return Ok(Outcome::Stopped);
    }
    if !(1..=25).contains(&day) {
        return Err(Error::InvalidDay(day));
    }
    run(client, repo, config, day, 2, false)
}

/// The label of a part opened by [`run_backfill`], and of its part 2.
pub const BACKFILL_LABEL: &str = "backfill";

/// Part 2 for `day`, the day of the part 1 issue the gate answered, at
/// `now` (Unix seconds). It accepts a day from 1 to the current unlock day
/// and refuses any other before it sends a request. The part 2 issue
/// carries the `backfill` label when the day's part 1 issue does.
pub fn run_part2_on<F: Fetch, R: Repo>(
    client: &Client<F>,
    repo: &R,
    config: &Config,
    day: u8,
    now: i64,
) -> Result<Outcome, Error> {
    if config.stopped() {
        return Ok(Outcome::Stopped);
    }
    match unlock_day(now) {
        Some(current) if (1..=current).contains(&day) => {}
        _ => return Err(Error::DayRefused(day)),
    }
    if repo.issue_exists(day, 2)? {
        return Ok(Outcome::AlreadyExists);
    }
    let backfill = repo.has_label(day, 1, BACKFILL_LABEL)?;
    open(client, repo, config, day, 2, backfill)
}

/// Part 1 of a `day` that unlocked before the factory was armed, run by
/// hand. It accepts a day from 1 to the day before the current unlock day
/// and refuses any other before it sends a request. The issue carries the
/// `backfill` label as well as the usual ones.
pub fn run_backfill<F: Fetch, R: Repo>(
    client: &Client<F>,
    repo: &R,
    config: &Config,
    day: u8,
    now: i64,
) -> Result<Outcome, Error> {
    if config.stopped() {
        return Ok(Outcome::Stopped);
    }
    match unlock_day(now) {
        Some(current) if (1..current).contains(&day) => {}
        _ => return Err(Error::DayRefused(day)),
    }
    run(client, repo, config, day, 1, true)
}

/// The label of a part opened by [`run_rerun`].
pub const RERUN_LABEL: &str = "rerun";
/// The gate's ledger, in its state directory beside `STOP`.
pub const LEDGER_FILE: &str = "ledger.txt";

/// A rerun of `part` of `day`, a part AoC has already accepted, run by hand
/// at `now` (Unix seconds). It refuses a part other than 1 or 2, a day
/// outside 1 to the current unlock day, a part with no `accepted` line in
/// the gate's ledger, and a part whose page or input the cache lacks, all
/// before it commits or opens anything. It never fetches and never asks
/// whether an issue exists: each rerun opens a fresh issue with the `rerun`
/// label as well as the usual ones.
pub fn run_rerun<F: Fetch, R: Repo>(
    _client: &Client<F>,
    repo: &R,
    config: &Config,
    day: u8,
    part: u8,
    now: i64,
) -> Result<Outcome, Error> {
    if config.stopped() {
        return Ok(Outcome::Stopped);
    }
    rerun(repo, config, day, part, &[], now)
}

/// A rerun limited to `rigs` (B-56): [`run_rerun`], with a `rig:<name>` label
/// for each rig named, in the order given. Each name must be the name of a
/// rig in `known`, the parsed `config/rigs.toml`, exactly; an unknown rig is
/// refused before anything is committed, labelled or opened. With no rigs it
/// opens the same issue as [`run_rerun`].
#[allow(clippy::too_many_arguments)]
pub fn run_rerun_rigs<F: Fetch, R: Repo>(
    _client: &Client<F>,
    repo: &R,
    config: &Config,
    day: u8,
    part: u8,
    rigs: &[&str],
    known: &RigConfig,
    now: i64,
) -> Result<Outcome, Error> {
    if config.stopped() {
        return Ok(Outcome::Stopped);
    }
    if let Some(unknown) = rigs.iter().find(|name| !known.rigs.iter().any(|r| r.name == **name)) {
        return Err(Error::UnknownRig(unknown.to_string()));
    }
    let labels: Vec<String> = rigs.iter().map(|name| rig_label(name)).collect();
    rerun(repo, config, day, part, &labels, now)
}

/// [`run_rerun`]'s checks and issue, with `rig_labels` after the `rerun` label.
fn rerun<R: Repo>(repo: &R, config: &Config, day: u8, part: u8, rig_labels: &[String], now: i64) -> Result<Outcome, Error> {
    if !matches!(part, 1 | 2) {
        return Err(Error::InvalidPart(part));
    }
    match unlock_day(now) {
        Some(current) if (1..=current).contains(&day) => {}
        _ => return Err(Error::DayRefused(day)),
    }
    if !ledger_accepted(config, day, part)? {
        return Err(Error::NotAccepted(day, part));
    }
    let cache = Cache::new(&config.cache_dir, day);
    let statement = cache.page(part)?.and_then(|p| page::statement(&p, part));
    let input = cache.input()?.filter(|i| !i.is_empty());
    let (Some(statement), Some(input)) = (statement, input) else {
        return Err(Error::NotCached(day, part));
    };
    let mut extra = vec![RERUN_LABEL];
    extra.extend(rig_labels.iter().map(String::as_str));
    publish(repo, day, part, &statement, &input, &extra)
}

/// True when the gate's ledger holds a line that starts `accepted <day> <part>`.
fn ledger_accepted(config: &Config, day: u8, part: u8) -> Result<bool, Error> {
    let path = config.stop_dir.join(LEDGER_FILE);
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(Error::Cache(format!("{}: {e}", path.display()))),
    };
    let (day, part) = (day.to_string(), part.to_string());
    Ok(text.lines().any(|line| {
        let mut words = line.split_whitespace();
        words.next() == Some("accepted") && words.next() == Some(day.as_str()) && words.next() == Some(part.as_str())
    }))
}

/// The path of the day's input, in the data repo and in the cache.
pub fn input_path(day: u8) -> String {
    format!("2026/day-{day:02}/input.txt")
}

pub fn puzzle_url(day: u8) -> String {
    format!("https://adventofcode.com/2026/day/{day}")
}

pub fn input_link(commit: &str, day: u8) -> String {
    format!("https://github.com/{DATA_REPO}/blob/{commit}/{}", input_path(day))
}

pub fn labels(day: u8, part: u8) -> Vec<String> {
    vec!["puzzle".to_string(), format!("day-{day:02}"), format!("part-{part}")]
}

fn run<F: Fetch, R: Repo>(
    client: &Client<F>,
    repo: &R,
    config: &Config,
    day: u8,
    part: u8,
    backfill: bool,
) -> Result<Outcome, Error> {
    if repo.issue_exists(day, part)? {
        return Ok(Outcome::AlreadyExists);
    }
    open(client, repo, config, day, part, backfill)
}

/// Reads the page and input from the cache or fetches them, commits the
/// input and opens the issue, once the caller knows the issue is missing.
fn open<F: Fetch, R: Repo>(
    client: &Client<F>,
    repo: &R,
    config: &Config,
    day: u8,
    part: u8,
    backfill: bool,
) -> Result<Outcome, Error> {
    let cache = Cache::new(&config.cache_dir, day);

    let statement = match cache.page(part)?.and_then(|p| page::statement(&p, part)) {
        Some(text) => text,
        None => {
            let fetched = client.fetch_puzzle(day)?;
            let text = page::statement(&fetched, part).ok_or(Error::NoPuzzleText(part))?;
            cache.store_page(part, &fetched)?;
            text
        }
    };

    let input = match cache.input()?.filter(|i| !i.is_empty()) {
        Some(input) => input,
        None => {
            let fetched = client.fetch_input(day)?;
            if fetched.is_empty() {
                return Err(Error::EmptyInput);
            }
            cache.store_input(&fetched)?;
            fetched
        }
    };

    let extra: &[&str] = if backfill { &[BACKFILL_LABEL] } else { &[] };
    publish(repo, day, part, &statement, &input, extra)
}

/// Commits the input, renders and checks the issue body, creates any label
/// the repo lacks and opens the issue with the usual labels and `extra`.
fn publish<R: Repo>(
    repo: &R,
    day: u8,
    part: u8,
    statement: &str,
    input: &str,
    extra: &[&str],
) -> Result<Outcome, Error> {
    let path = input_path(day);
    let commit = repo.commit_input(&path, input)?;
    if !is_commit(&commit) {
        return Err(Error::Repo(format!("not a 40-hex commit: {commit:?}")));
    }

    let issue = PuzzleIssue {
        day,
        part,
        input: path,
        url: puzzle_url(day),
        text: format!("{statement}\n\nInput: {}\n", input_link(&commit, day)),
    };
    let body = issue.render();
    if body.len() > MAX_BODY_LEN {
        return Err(Error::BodyTooLong(body.len()));
    }
    PuzzleIssue::parse(factory_core::HASAMI_ACCOUNT, &body).map_err(Error::Format)?;

    let title = format!("Day {day}, part {part}");
    let mut labels = labels(day, part);
    labels.extend(extra.iter().map(|l| l.to_string()));
    ensure_labels(repo, &labels)?;
    repo.open_issue(&title, &body, &labels)?;
    Ok(Outcome::Opened)
}

pub(crate) fn is_commit(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}
