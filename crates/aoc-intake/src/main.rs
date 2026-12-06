//! The `aoc-intake` helper. It takes no free arguments: with none it runs
//! part 1 for the day the clock gives. `part2 DD` is the gate's path once AoC
//! accepts part 1 of day `DD`; it opens that day's part 2, for any day from
//! 1 to the current unlock day. `backfill DD` opens part 1 of a day that
//! unlocked earlier, with the `backfill` label; Scott or the operator runs it
//! by hand, one day at a time. Two fixed forms name a past puzzle for a dry
//! run (docs/plan.md#dry-run): `dryrun YYYY DD` opens part 1 and
//! `dryrun-part2 YYYY DD`, the gate's path, opens part 2, both from material
//! committed in the data repo; they send nothing to AoC and need no session.
//! `rerun DD P` opens a fresh issue for part `P` (`1` or `2`) of a day AoC
//! has accepted, from the cache and the gate's ledger, with the `rerun`
//! label; it sends nothing to AoC and is run by hand, one part at a time.
//! `rerun DD P RIG...` limits the rerun to the rigs it names, with a
//! `rig:<name>` label for each (B-56). Each name must match the rig-name
//! pattern, or the form is `usage`, and be a rig in `config/rigs.toml`, or
//! the run fails; the gate runs this form for part 2 of a limited rerun.
//! `DD` is `1` to `25`, with or without a leading zero. It wires the real AoC
//! client (through `curl`), the data repo (through `git` and `gh`) and the
//! system clock into the library, and prints one validated word: the
//! outcome, or `logged-out` or `failed`.
//!
//! Environment, from `~/.config/agent-factory/env`: `AOC_SESSION`,
//! `AOC_USER_AGENT`, `AOC_DATA_DIR` (a checkout of the data repo), and
//! optionally `AF_HOME` (default `~/af`), which holds `STOP` and the cache
//! under `cache/aoc`.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use aoc_client::{Client, Curl, Fetch, Request, Response};
use aoc_intake::{
    Config, DATA_REPO, DRYRUN_YEARS, DryRunRepo, Error, Outcome, Repo, run_backfill, run_dryrun,
    run_dryrun_part2, run_part1, run_part2_on, run_rerun, run_rerun_rigs,
};
use factory_core::RigConfig;
use factory_core::thread::is_rig_name;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = match args.as_slice() {
        [] => Mode::Part1,
        [a, d] if a == "part2" || a == "backfill" => match day_arg(d) {
            Some(day) if a == "part2" => Mode::Part2 { day },
            Some(day) => Mode::Backfill { day },
            None => {
                println!("usage");
                return ExitCode::from(2);
            }
        },
        [a, d, p, rigs @ ..] if a == "rerun" => match (day_arg(d), part_arg(p)) {
            (Some(day), Some(part)) if rigs.iter().all(|r| is_rig_name(r)) => Mode::Rerun { day, part, rigs: rigs.to_vec() },
            _ => {
                println!("usage");
                return ExitCode::from(2);
            }
        },
        [a, y, d] if a == "dryrun" || a == "dryrun-part2" => match (year_arg(y), day_arg(d)) {
            (Some(year), Some(day)) if a == "dryrun" => Mode::DryRun { year, day },
            (Some(year), Some(day)) => Mode::DryRunPart2 { year, day },
            _ => {
                println!("usage");
                return ExitCode::from(2);
            }
        },
        _ => {
            println!("usage");
            return ExitCode::from(2);
        }
    };
    match run(mode) {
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

/// What one run does.
enum Mode {
    Part1,
    Part2 { day: u8 },
    Backfill { day: u8 },
    DryRun { year: u16, day: u8 },
    DryRunPart2 { year: u16, day: u8 },
    /// `rigs` limits the rerun to those rigs (B-56); none is every rig.
    Rerun { day: u8, part: u8, rigs: Vec<String> },
}

/// A part: exactly `1` or `2`.
fn part_arg(s: &str) -> Option<u8> {
    match s {
        "1" => Some(1),
        "2" => Some(2),
        _ => None,
    }
}

/// A dry run's year: four digits, a past Advent of Code.
fn year_arg(s: &str) -> Option<u16> {
    if s.len() != 4 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok().filter(|y| DRYRUN_YEARS.contains(y))
}

/// A day: `1` to `25`, with or without a leading zero.
fn day_arg(s: &str) -> Option<u8> {
    if !matches!(s.len(), 1 | 2) || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok().filter(|d| (1..=25).contains(d))
}

/// The dry run's fetcher: it refuses every request, so a dry run cannot
/// reach AoC even by mistake, and it needs no session cookie.
struct NoFetch;

impl Fetch for NoFetch {
    fn send(&self, _request: &Request) -> Result<Response, aoc_client::Error> {
        Err(aoc_client::Error::Transport("a dry run sends no request".to_string()))
    }
}

fn run(mode: Mode) -> Result<Outcome, Error> {
    let home = std::env::var("HOME").map_err(|_| setup("HOME is not set"))?;
    let af = std::env::var("AF_HOME").map_or_else(|_| Path::new(&home).join("af"), PathBuf::from);
    let config = Config::new(af.join("cache").join("aoc"), af.clone());
    if let Mode::DryRun { year, day } | Mode::DryRunPart2 { year, day } = mode {
        let repo = GhRepo { checkout: PathBuf::from(env("AOC_DATA_DIR")?) };
        let client = Client::new(NoFetch, "", "agent-factory-intake dry run");
        return match mode {
            Mode::DryRun { .. } => run_dryrun(&client, &repo, &config, year, day),
            _ => run_dryrun_part2(&client, &repo, &config, year, day),
        };
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| setup("the clock is before 1970"))?
        .as_secs() as i64;
    if let Mode::Rerun { day, part, rigs } = &mode {
        // A rerun works from the cache and the gate's ledger alone, so it
        // gets the fetcher that refuses every request and needs no session.
        let repo = GhRepo { checkout: PathBuf::from(env("AOC_DATA_DIR")?) };
        let client = Client::new(NoFetch, "", "agent-factory-intake rerun");
        if rigs.is_empty() {
            return run_rerun(&client, &repo, &config, *day, *part, now);
        }
        let known = load_rigs(&af)?;
        let rigs: Vec<&str> = rigs.iter().map(String::as_str).collect();
        return run_rerun_rigs(&client, &repo, &config, *day, *part, &rigs, &known, now);
    }
    let session = env("AOC_SESSION")?;
    let user_agent = env("AOC_USER_AGENT")?;
    let repo = GhRepo { checkout: PathBuf::from(env("AOC_DATA_DIR")?) };
    let client = Client::new(Curl, &session, &user_agent);
    match mode {
        Mode::Part2 { day } => run_part2_on(&client, &repo, &config, day, now),
        Mode::Backfill { day } => run_backfill(&client, &repo, &config, day, now),
        _ => run_part1(&client, &repo, &config, now),
    }
}

/// The rig config a rerun's named rigs are checked against: the first
/// `config/rigs.toml` in the working directory, under `$AF_HOME`, and in
/// hasami's checkout of the factory repo, `$AF_HOME/agent-factory`.
fn load_rigs(af: &Path) -> Result<RigConfig, Error> {
    let candidates =
        [PathBuf::from("config/rigs.toml"), af.join("config/rigs.toml"), af.join("agent-factory/config/rigs.toml")];
    let path = candidates.iter().find(|p| p.is_file()).ok_or_else(|| setup("no config/rigs.toml"))?;
    let text = std::fs::read_to_string(path).map_err(|e| setup(&format!("{}: {e}", path.display())))?;
    RigConfig::parse(&text).map_err(|e| setup(&format!("{}: {e}", path.display())))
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

impl GhRepo {
    /// True when a puzzle issue for (`day`, `part`) whose block names `input`
    /// exists, open or closed. The input path tells a live issue from a dry
    /// run's issue for the same day and part, which carry the same labels.
    fn puzzle_issue_exists(&self, day: u8, part: u8, input: &str) -> Result<bool, Error> {
        self.puzzle_issue_with(day, part, input, None)
    }

    /// As [`GhRepo::puzzle_issue_exists`], for an issue that also carries `label` when one is named.
    fn puzzle_issue_with(&self, day: u8, part: u8, input: &str, label: Option<&str>) -> Result<bool, Error> {
        let day_label = format!("day-{day:02}");
        let part_label = format!("part-{part}");
        let filter = format!("[.[] | select(.body | contains(\"\\ninput: {input}\\n\"))] | length");
        let mut args = vec![
            "issue", "list", "--repo", DATA_REPO, "--state", "all", "--label", "puzzle", "--label", &day_label,
            "--label", &part_label,
        ];
        if let Some(label) = label {
            args.extend(["--label", label]);
        }
        args.extend(["--limit", "200", "--json", "body", "--jq", &filter]);
        let count = gh(&args, None)?;
        count
            .parse::<u32>()
            .map(|n| n > 0)
            .map_err(|_| Error::Repo("gh issue list gave no count".to_string()))
    }
}

impl DryRunRepo for GhRepo {
    fn read_file(&self, path: &str) -> Result<String, Error> {
        self.git(&["pull", "--ff-only", "--quiet"])?;
        std::fs::read_to_string(self.checkout.join(path)).map_err(|e| Error::Repo(format!("{path}: {e}")))
    }

    fn issue_exists(&self, year: u16, day: u8, part: u8) -> Result<bool, Error> {
        self.puzzle_issue_exists(day, part, &aoc_intake::dryrun_input_path(year, day))
    }

    fn file_commit(&self, path: &str) -> Result<String, Error> {
        let commit = self.git(&["log", "-1", "--format=%H", "--", path])?;
        if commit.is_empty() {
            return Err(Error::Repo(format!("{path} is not committed")));
        }
        Ok(commit)
    }

    fn open_issue(&self, title: &str, body: &str, labels: &[String]) -> Result<(), Error> {
        aoc_intake::ensure_labels(self, labels)?;
        Repo::open_issue(self, title, body, labels)
    }
}

impl Repo for GhRepo {
    fn issue_exists(&self, day: u8, part: u8) -> Result<bool, Error> {
        self.puzzle_issue_exists(day, part, &aoc_intake::input_path(day))
    }

    fn has_label(&self, day: u8, part: u8, label: &str) -> Result<bool, Error> {
        self.puzzle_issue_with(day, part, &aoc_intake::input_path(day), Some(label))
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

    fn label_exists(&self, label: &str) -> Result<bool, Error> {
        let names = gh(&["label", "list", "--repo", DATA_REPO, "--limit", "1000", "--json", "name", "--jq", ".[].name"], None)?;
        Ok(names.lines().any(|l| l == label))
    }

    fn create_label(&self, label: &str) -> Result<(), Error> {
        gh(&["label", "create", label, "--repo", DATA_REPO], None).map(|_| ())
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

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: &str = "[rigs.rig-a]\nharness = \"pi\"\nmodel = \"coder\"\nprovider = \"litellm\"\n";
    const TWO: &str = "[rigs.rig-g]\nharness = \"omp\"\nmodel = \"qwen\"\nprovider = \"llama\"\n";

    fn af(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("intake-rigs-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn names(c: &RigConfig) -> Vec<&str> {
        c.rigs.iter().map(|r| r.name.as_str()).collect()
    }

    #[test]
    fn the_rig_config_is_found_in_hasamis_checkout_and_af_home_s_own_comes_first() {
        let home = af("checkout");
        write(&home.join("agent-factory/config/rigs.toml"), TWO);
        assert_eq!(names(&load_rigs(&home).unwrap()), ["rig-g"]);
        write(&home.join("config/rigs.toml"), ONE);
        assert_eq!(names(&load_rigs(&home).unwrap()), ["rig-a"]);
    }

    #[test]
    fn no_rig_config_or_one_that_does_not_parse_is_an_error() {
        let home = af("none");
        assert!(load_rigs(&home).is_err());
        write(&home.join("config/rigs.toml"), "[rigs]\n");
        assert!(load_rigs(&home).is_err());
    }
}
