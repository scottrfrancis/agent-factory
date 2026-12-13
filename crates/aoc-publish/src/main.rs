//! The `aoc-publish` helper. Its arguments are a fixed allow list: none for
//! the nightly run, which publishes the day that ended at the last unlock, or
//! `backfill D` for a past day that is over, `D` from 1 to 25 (`5` or `05`).
//! It reads the day from what the factory keeps: each line's newest run
//! record on the data repo's `main` and the answers hasami's ledger records
//! as accepted. It writes the scoreboard with answers to the data repo, and
//! opens the day's PR in the public repo, from `publish/day-DD-full`, with
//! what B-67 publishes: every `src/` and the redacted design files of each
//! line `config/publish.toml` names that has a crate, passing or not, the
//! redacted book chapter, the day's run records without answers, and the
//! scoreboard without answers, naming each line withheld for a leak in its
//! code. The PR also carries B-95's running scorecard of every day over at
//! the last unlock: `2026/scoreboard.md`, and the public repo's `README.md`
//! as `origin/main` holds it with its scorecard block replaced; a README
//! without that block fails. The checks read the day's puzzle pages and
//! input in the cache; a day whose cache holds no page or no input fails.
//! It prints one validated word: the outcome, `usage`, `leak` or `failed`.
//! For `leak` and `failed` it writes the reason to standard error and, since
//! B-99, appends it to `logs/aoc-publish.log` under `AF_HOME` with the time,
//! the word and the request.
//!
//! Environment, from `~/.config/agent-factory/env`: `AOC_DATA_DIR` (a
//! checkout of the data repo), `AF_PUBLIC_DIR` (a checkout of the public
//! repo, used only for publishing), and optionally `AF_HOME` (default
//! `~/af`), which holds `STOP`, the gate's `ledger.txt`, the puzzle cache
//! under `cache/aoc/2026/day-DD/`, the staging area under `publish/` and the
//! failure log under `logs/`,
//! `AF_PUBLISH_CONFIG` (default
//! `$AF_PUBLIC_DIR/config/publish.toml`), and `AF_NOW`, unix seconds that
//! stand in for the clock.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use aoc_publish::{
    Cache, Config, DayRuns, Error, Outcome, PUBLIC_REPO, Publication, PublicRepo, README_PATH, Request, Scorecard,
    append_log, branch_name, last_day_over, log_line, parse_lines, pr_open_or_merged, run_publication, write_board,
};

fn main() -> ExitCode {
    let Some(request) = Request::parse_os(std::env::args_os().skip(1).collect()) else {
        println!("usage");
        return ExitCode::from(2);
    };
    let (printed, code, why) = match publish(request) {
        Ok(outcome) => (word(outcome), ExitCode::SUCCESS, None),
        // The message names a path, never the answer.
        Err(Error::Leak(where_)) => ("leak", ExitCode::from(4), Some(where_)),
        Err(e) => ("failed", ExitCode::FAILURE, Some(e.to_string())),
    };
    if let Some(why) = &why {
        eprintln!("{why}");
        log(request, printed, why);
    }
    println!("{printed}");
    code
}

/// Appends the line of a run that printed `word` for `request` to the
/// failure log (B-99), at the helper's clock, or the system's when `AF_NOW`
/// is not a time the log can show. A home, a clock or a file that fails
/// leaves the log as it was and the run's output as it would be.
fn log(request: Request, word: &str, why: &str) {
    let Ok(af) = af_home() else { return };
    let secs = |t: Result<i64, Error>| t.ok().and_then(|t| u64::try_from(t).ok());
    let Some(time) = secs(now()).or_else(|| secs(system_now())) else { return };
    let _ = append_log(&af, &log_line(time, word, request, why));
}

fn word(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::Opened => "opened",
        Outcome::AlreadyExists => "already-exists",
        Outcome::DayNotOver => "day-not-over",
        Outcome::Stopped => "stopped",
    }
}

/// `AF_HOME`, or `~/af` when it is not set.
fn af_home() -> Result<PathBuf, Error> {
    let home = std::env::var("HOME").map_err(|_| setup("HOME is not set"))?;
    Ok(std::env::var("AF_HOME").map_or_else(|_| Path::new(&home).join("af"), PathBuf::from))
}

fn publish(request: Request) -> Result<Outcome, Error> {
    let af = af_home()?;
    let config = Config::new(af.join("publish"), af.clone());
    if poller::stop_requested(&af) {
        return Ok(Outcome::Stopped);
    }
    let now = now()?;
    let Some(day) = request.day(now) else {
        return Ok(Outcome::DayNotOver);
    };

    // Everything is read before anything is written.
    let public = Git { checkout: PathBuf::from(env("AF_PUBLIC_DIR")?) };
    let lines_path = std::env::var("AF_PUBLISH_CONFIG")
        .ok()
        .filter(|v| !v.is_empty())
        .map_or_else(|| public.checkout.join("config/publish.toml"), PathBuf::from);
    let lines = parse_lines(&read(&lines_path)?)?;
    let ledger = read(&af.join("ledger.txt"))?;
    let data = Git { checkout: PathBuf::from(env("AOC_DATA_DIR")?) };
    data.git(&["pull", "--ff-only", "--quiet"])?;
    let runs = DayRuns::read(&data.checkout, day, &ledger)?;
    // The day is over, so the last day over is never before it.
    let scorecard = Scorecard::read(&data.checkout, last_day_over(now).unwrap_or(day), &ledger)?;
    let cache = Cache::read(&af.join("cache/aoc/2026").join(format!("day-{day:02}")))?;
    let readme = public.readme()?;

    // Every named line's code and design files, the chapter, the records, the
    // board and the scorecard, read and checked in memory. A publication the
    // filter would refuse writes nothing, private or public.
    let publication = Publication::assemble(day, &data.checkout, &lines, &runs, &cache, &scorecard, &readme)?;
    // The day's PR state is read before either repo is written, so a state
    // the check does not know fails the run with nothing pushed.
    let checked = Checked { repo: &public, exists: public.pr_exists(&branch_name(day))? };

    // The private side: the scoreboard with answers.
    write_board(&data.checkout, day, &runs.render(true))?;
    let board_path = format!("2026/day-{day:02}/scoreboard.md");
    if !data.git(&["status", "--porcelain", "--", &board_path])?.is_empty() {
        data.git(&["add", "--", &board_path])?;
        let message = format!("data: day {day} scoreboard");
        data.git(&["commit", "--quiet", "-m", &message, "--", &board_path])?;
        data.git(&["push", "--quiet"])?;
    }

    // The public side, already through the filter.
    run_publication(&checked, &config, now, &publication)
}

/// The public repo with its PR check already answered, a Proxy over [`Git`]:
/// [`publish`] reads the day's PR state before it writes anything, and
/// [`run_publication`] gets that answer without asking `gh` a second time.
struct Checked<'a> {
    repo: &'a Git,
    exists: bool,
}

impl PublicRepo for Checked<'_> {
    fn pr_exists(&self, _branch: &str) -> Result<bool, Error> {
        Ok(self.exists)
    }

    fn open_pr(&self, branch: &str, title: &str, body: &str, staged: &Path) -> Result<(), Error> {
        self.repo.open_pr(branch, title, body, staged)
    }
}

/// `AF_NOW` when set, else the system clock, in unix seconds.
fn now() -> Result<i64, Error> {
    if let Ok(v) = std::env::var("AF_NOW") {
        return v.parse().map_err(|_| setup("AF_NOW is not unix seconds"));
    }
    system_now()
}

/// The system clock in unix seconds.
fn system_now() -> Result<i64, Error> {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|_| setup("the clock is before 1970"))?;
    i64::try_from(since.as_secs()).map_err(|_| setup("the clock is out of range"))
}

fn read(path: &Path) -> Result<String, Error> {
    std::fs::read_to_string(path).map_err(|e| setup(&format!("reading {}: {e}", path.display())))
}

fn env(name: &str) -> Result<String, Error> {
    std::env::var(name)
        .ok()
        .filter(|v| !v.is_empty())
        .ok_or_else(|| setup(&format!("{name} is not set")))
}

fn setup(why: &str) -> Error {
    Error::Repo(format!("setup: {why}"))
}

/// A checkout driven through `git`, and the public repo's PRs through `gh`
/// as hasami's account.
struct Git {
    checkout: PathBuf,
}

impl Git {
    fn git(&self, args: &[&str]) -> Result<String, Error> {
        self.output(args).map(|out| String::from_utf8_lossy(&out).trim().to_string())
    }

    /// What `git` writes to stdout, byte for byte.
    fn output(&self, args: &[&str]) -> Result<Vec<u8>, Error> {
        let out = Command::new("git")
            .arg("-C")
            .arg(&self.checkout)
            .args(args)
            .output()
            .map_err(|e| Error::Repo(format!("could not start git: {e}")))?;
        if !out.status.success() {
            return Err(Error::Repo(format!("git {} failed", args.first().unwrap_or(&""))));
        }
        Ok(out.stdout)
    }

    /// The `README.md` of the repo's `main` as `origin` holds it now, not as
    /// the checkout last saw it.
    fn readme(&self) -> Result<String, Error> {
        self.git(&["fetch", "--quiet", "origin", "main"])?;
        let bytes = self.output(&["show", &format!("origin/main:{README_PATH}")])?;
        String::from_utf8(bytes).map_err(|_| Error::Readme(format!("{README_PATH} on main is not UTF-8")))
    }
}

fn gh(args: &[&str], stdin: Option<&str>) -> Result<String, Error> {
    let mut child = Command::new("gh")
        .args(args)
        .stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| Error::Repo(format!("could not start gh: {e}")))?;
    if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
        pipe.write_all(text.as_bytes())
            .map_err(|e| Error::Repo(format!("could not write to gh: {e}")))?;
    }
    let out = child.wait_with_output().map_err(|e| Error::Repo(format!("gh failed: {e}")))?;
    if !out.status.success() {
        return Err(Error::Repo(format!("gh {} failed", args.first().unwrap_or(&""))));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Copies every regular file under `from` to the same relative path under
/// `to`, returning the relative paths.
fn copy_tree(from: &Path, to: &Path, rel: &str, copied: &mut Vec<String>) -> Result<(), Error> {
    let dir = if rel.is_empty() { from.to_path_buf() } else { from.join(rel) };
    for entry in std::fs::read_dir(&dir).map_err(|e| Error::Io(format!("{}: {e}", dir.display())))? {
        let entry = entry.map_err(|e| Error::Io(e.to_string()))?;
        let name = entry.file_name().into_string().map_err(|_| Error::Io("a staged name is not UTF-8".into()))?;
        let r = if rel.is_empty() { name } else { format!("{rel}/{name}") };
        let kind = entry.file_type().map_err(|e| Error::Io(e.to_string()))?;
        if kind.is_dir() {
            copy_tree(from, to, &r, copied)?;
        } else if kind.is_file() {
            let target = to.join(&r);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).map_err(|e| Error::Io(e.to_string()))?;
            }
            std::fs::copy(entry.path(), &target).map_err(|e| Error::Io(e.to_string()))?;
            copied.push(r);
        }
    }
    Ok(())
}

impl PublicRepo for Git {
    fn pr_exists(&self, branch: &str) -> Result<bool, Error> {
        let states = gh(
            &[
                "pr", "list", "--repo", PUBLIC_REPO, "--state", "all", "--head", branch, "--json",
                "state", "--jq", ".[].state",
            ],
            None,
        )?;
        pr_open_or_merged(&states)
    }

    fn open_pr(&self, branch: &str, title: &str, body: &str, staged: &Path) -> Result<(), Error> {
        self.git(&["fetch", "--quiet", "origin", "main"])?;
        self.git(&["checkout", "--quiet", "-B", branch, "origin/main"])?;
        let mut copied = Vec::new();
        copy_tree(staged, &self.checkout, "", &mut copied)?;
        let mut add = vec!["add", "--"];
        add.extend(copied.iter().map(String::as_str));
        self.git(&add)?;
        self.git(&["commit", "--quiet", "-m", title])?;
        self.git(&["push", "--quiet", "-u", "origin", branch])?;
        self.git(&["checkout", "--quiet", "main"])?;
        gh(
            &[
                "pr", "create", "--repo", PUBLIC_REPO, "--base", "main", "--head", branch,
                "--title", title, "--body-file", "-",
            ],
            Some(body),
        )
        .map(|_| ())
    }
}
