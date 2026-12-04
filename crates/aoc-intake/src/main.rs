//! The `aoc-intake` helper. It takes no free arguments: with none it runs
//! part 1 for the day the clock gives, and with `part2` it runs part 2 for
//! that day. It wires the real AoC client (through `curl`), the data repo
//! (through `git` and `gh`) and the system clock into the library, and
//! prints one validated word: the outcome, or `logged-out` or `failed`.
//!
//! Environment, from `~/.config/agent-factory/env`: `AOC_SESSION`,
//! `AOC_USER_AGENT`, `AOC_DATA_DIR` (a checkout of the data repo), and
//! optionally `AF_HOME` (default `~/af`), which holds `STOP` and the cache
//! under `cache/aoc`.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use aoc_client::{Client, Curl};
use aoc_intake::{Config, DATA_REPO, Error, Outcome, Repo, run_part1, run_part2, unlock_day};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let part2 = match args.as_slice() {
        [] => false,
        [a] if a == "part2" => true,
        _ => {
            println!("usage");
            return ExitCode::from(2);
        }
    };
    match run(part2) {
        Ok(outcome) => {
            println!("{}", word(outcome));
            ExitCode::SUCCESS
        }
        Err(Error::LoggedOut) => {
            println!("logged-out");
            ExitCode::from(3)
        }
        Err(e) => {
            // The error never carries puzzle text, only paths and statuses.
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
        Outcome::BeforeUnlock => "before-unlock",
        Outcome::Stopped => "stopped",
    }
}

fn run(part2: bool) -> Result<Outcome, Error> {
    let home = std::env::var("HOME").map_err(|_| setup("HOME is not set"))?;
    let af = std::env::var("AF_HOME").map_or_else(|_| Path::new(&home).join("af"), PathBuf::from);
    let config = Config::new(af.join("cache").join("aoc"), af.clone());
    let session = env("AOC_SESSION")?;
    let user_agent = env("AOC_USER_AGENT")?;
    let repo = GhRepo { checkout: PathBuf::from(env("AOC_DATA_DIR")?) };
    let client = Client::new(Curl, &session, &user_agent);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| setup("the clock is before 1970"))?
        .as_secs() as i64;
    if part2 {
        match unlock_day(now) {
            Some(day) => run_part2(&client, &repo, &config, day),
            None => Ok(Outcome::BeforeUnlock),
        }
    } else {
        run_part1(&client, &repo, &config, now)
    }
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

/// The data repo through `git` in a checkout and `gh` as hasami's account.
struct GhRepo {
    checkout: PathBuf,
}

impl GhRepo {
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
    let out = child
        .wait_with_output()
        .map_err(|e| Error::Repo(format!("gh failed: {e}")))?;
    if !out.status.success() {
        return Err(Error::Repo(format!("gh {} failed", args.first().unwrap_or(&""))));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

impl Repo for GhRepo {
    fn issue_exists(&self, day: u8, part: u8) -> Result<bool, Error> {
        let day_label = format!("day-{day:02}");
        let part_label = format!("part-{part}");
        let count = gh(
            &[
                "issue", "list", "--repo", DATA_REPO, "--state", "all", "--label", "puzzle",
                "--label", &day_label, "--label", &part_label, "--json", "number", "--jq",
                "length",
            ],
            None,
        )?;
        count
            .parse::<u32>()
            .map(|n| n > 0)
            .map_err(|_| Error::Repo("gh issue list gave no count".to_string()))
    }

    fn commit_input(&self, path: &str, contents: &str) -> Result<String, Error> {
        self.git(&["pull", "--ff-only", "--quiet"])?;
        let file = self.checkout.join(path);
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| Error::Repo(format!("{e}")))?;
        }
        std::fs::write(&file, contents).map_err(|e| Error::Repo(format!("{e}")))?;
        if !self.git(&["status", "--porcelain", "--", path])?.is_empty() {
            self.git(&["add", "--", path])?;
            let message = format!("data: add {path}");
            self.git(&["commit", "--quiet", "-m", &message, "--", path])?;
            self.git(&["push", "--quiet"])?;
        }
        self.git(&["log", "-1", "--format=%H", "--", path])
    }

    fn open_issue(&self, title: &str, body: &str, labels: &[String]) -> Result<(), Error> {
        let mut args = vec!["issue", "create", "--repo", DATA_REPO, "--title", title, "--body-file", "-"];
        for label in labels {
            args.push("--label");
            args.push(label);
        }
        gh(&args, Some(body)).map(|_| ())
    }
}
