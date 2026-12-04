//! The `aoc-publish` helper. It takes no arguments. From the clock it finds
//! the day whose publication is due (the day that ended at the last unlock),
//! writes that day's records and the scoreboard with answers to the data
//! repo, and opens the day's PR in the public repo through the filter. It
//! prints one validated word: the outcome, or `leak` or `failed`.
//!
//! Environment, from `~/.config/agent-factory/env`: `AOC_DATA_DIR` (a
//! checkout of the data repo), `AF_PUBLIC_DIR` (a checkout of the public
//! repo, used only for publishing), and optionally `AF_HOME` (default
//! `~/af`), which holds `STOP`, the day's records in
//! `records/day-NN.jsonl`, and the staging area under `publish/`.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use aoc_publish::{
    Config, Error, Outcome, PUBLIC_REPO, PublicRepo, Solution, accepted_answers, due_day, run,
    write_private,
};
use factory_core::{Scoreboard, read_records};

fn main() -> ExitCode {
    if std::env::args().len() > 1 {
        println!("usage");
        return ExitCode::from(2);
    }
    match publish() {
        Ok(outcome) => {
            println!("{}", word(outcome));
            ExitCode::SUCCESS
        }
        Err(Error::Leak(where_)) => {
            // The message names a path, never the answer.
            eprintln!("{where_}");
            println!("leak");
            ExitCode::from(4)
        }
        Err(e) => {
            eprintln!("{e}");
            println!("failed");
            ExitCode::FAILURE
        }
    }
}

fn word(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::Opened => "opened",
        Outcome::AlreadyExists => "already-exists",
        Outcome::DayNotOver => "day-not-over",
        Outcome::Stopped => "stopped",
    }
}

fn publish() -> Result<Outcome, Error> {
    let home = std::env::var("HOME").map_err(|_| setup("HOME is not set"))?;
    let af = std::env::var("AF_HOME").map_or_else(|_| Path::new(&home).join("af"), PathBuf::from);
    let config = Config::new(af.join("publish"), af.clone());
    if poller::stop_requested(&af) {
        return Ok(Outcome::Stopped);
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| setup("the clock is before 1970"))?
        .as_secs() as i64;
    let Some(day) = due_day(now) else {
        return Ok(Outcome::DayNotOver);
    };
    let data = Git { checkout: PathBuf::from(env("AOC_DATA_DIR")?) };
    let public = Git { checkout: PathBuf::from(env("AF_PUBLIC_DIR")?) };

    let records = read_records(&af.join("records").join(format!("day-{day:02}.jsonl")))
        .map_err(|e| Error::Io(e.to_string()))?;

    // The private side: records and the scoreboard with answers.
    data.git(&["pull", "--ff-only", "--quiet"])?;
    write_private(&data.checkout, day, &records)?;
    let day_dir = format!("2026/day-{day:02}");
    if !data.git(&["status", "--porcelain", "--", &day_dir])?.is_empty() {
        data.git(&["add", "--", &day_dir])?;
        let message = format!("data: day {day} records and scoreboard");
        data.git(&["commit", "--quiet", "-m", &message, "--", &day_dir])?;
        data.git(&["push", "--quiet"])?;
    }

    // The public side: each passing rig's crate, through the filter.
    let issue = format!("day-{day:02}");
    let mut rigs: Vec<String> = records
        .iter()
        .filter(|r| r.issue_id == issue && r.verdict.as_deref() == Some("accepted"))
        .map(|r| r.rig.clone())
        .collect();
    rigs.sort();
    rigs.dedup();
    let solutions: Vec<Solution> = rigs
        .into_iter()
        .map(|rig| {
            let crate_dir = data.checkout.join("2026/rigs").join(&rig).join(&issue);
            Solution { rig, crate_dir }
        })
        .collect();
    let board = Scoreboard::from_records(&records).render(false);
    let answers = accepted_answers(&records);
    run(&public, &config, now, day, &solutions, &board, &answers)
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
        let out = Command::new("git")
            .arg("-C")
            .arg(&self.checkout)
            .args(args)
            .output()
            .map_err(|e| Error::Repo(format!("could not start git: {e}")))?;
        if !out.status.success() {
            return Err(Error::Repo(format!("git {} failed", args.first().unwrap_or(&""))));
        }
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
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
        let count = gh(
            &[
                "pr", "list", "--repo", PUBLIC_REPO, "--state", "all", "--head", branch, "--json",
                "number", "--jq", "length",
            ],
            None,
        )?;
        count
            .parse::<u32>()
            .map(|n| n > 0)
            .map_err(|_| Error::Repo("gh pr list gave no count".to_string()))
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
