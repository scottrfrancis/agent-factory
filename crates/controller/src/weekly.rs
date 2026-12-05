//! `controller mutants-weekly`: the weekly mutation run's wiring
//! (docs/plan.md#weekly-mutation-run).
//!
//! `systemd/af-mutants-weekly.timer` starts it on Sundays at 03:00 Pacific.
//! It wires the line's state, git, Docker and `gh` into
//! [`controller::mutants_weekly::weekly_pass`], and while the line is busy
//! sleeps the pass's retry delay and asks again, until the pass gives up at
//! 09:00.

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

use controller::mutants_weekly::{
    LineState, WeeklyHost, WeeklyOutcome, WeeklyReport, WeeklyRun, weekly_container_command, weekly_pass,
};
use controller::mutation::run_with_limit;
use controller::{BuildAction, Error, may_start_run, next_build_action};

use crate::{Config, MUTATION_GRACE, REPO, git, gh_issue_create, list_build_issues, log, sh};

/// The time zone the plan's schedule is in.
const ZONE: &str = "America/Los_Angeles";

/// The files `cargo mutants` writes one tested mutant a line to; together
/// they count the mutants a run, partial or not, tested.
const OUTCOME_FILES: [&str; 4] = ["caught.txt", "missed.txt", "timeout.txt", "unviable.txt"];

/// The line as dev sees it.
struct Line<'a> {
    cfg: &'a Config,
}

impl LineState for Line<'_> {
    fn stop_exists(&self) -> bool {
        !may_start_run(&self.cfg.home)
    }

    /// A build issue that is ready to run or waits on hasami. A failed `gh`
    /// call counts as busy: the pass would rather wait than collide.
    fn build_in_flight(&self) -> bool {
        match list_build_issues() {
            Ok(issues) => matches!(next_build_action(&issues), BuildAction::Run { .. } | BuildAction::Wait { .. }),
            Err(e) => {
                log(self.cfg, &format!("mutants-weekly: cannot list build issues, counting the line busy: {e}"));
                true
            }
        }
    }

    /// Seats run inside a controller pass, which holds `controller.lock`
    /// while it runs.
    fn seat_running(&self) -> bool {
        match fs::File::create(self.cfg.home.join("controller.lock")) {
            Ok(lock) => lock.try_lock().is_err(),
            Err(_) => true,
        }
    }
}

/// The weekly run's host: a fresh clone of `main`, `cargo mutants` in the
/// toolchain image with no network, the report under the controller's home,
/// and `gh` with Scott's login for the hardening issue.
struct Host<'a> {
    cfg: &'a Config,
    ws: PathBuf,
    name: String,
    head: RefCell<String>,
}

impl WeeklyHost for Host<'_> {
    fn head(&self) -> Result<String, Error> {
        let _ = fs::remove_dir_all(&self.ws);
        let ws = self.ws.display().to_string();
        sh("git", &["clone", "-q", "--branch", "main", &format!("git@github.com:{REPO}.git"), &ws], None)
            .map_err(Error::Executor)?;
        let head = git(&self.ws, &["rev-parse", "HEAD"]).map_err(Error::Executor)?;
        *self.head.borrow_mut() = head.clone();
        Ok(head)
    }

    fn run_mutants(&self, limit: Duration) -> Result<WeeklyRun, Error> {
        let out_dir = self.ws.join("mutants.out");
        let _ = fs::remove_dir_all(&out_dir);
        let argv = weekly_container_command(&self.cfg.toolchain_image, &self.name, &self.ws, limit);
        let args: Vec<&str> = argv[1..].iter().map(String::as_str).collect();
        let started = Instant::now();
        let out = run_with_limit(&argv[0], &args, limit + MUTATION_GRACE)?;
        if out.timed_out {
            let _ = sh("docker", &["kill", &self.name], None);
        }
        let elapsed = started.elapsed();
        let missed = fs::read_to_string(out_dir.join("missed.txt")).unwrap_or_default();
        Ok(WeeklyRun { missed, timed_out: out.timed_out || elapsed >= limit, mutants: tested(&out_dir), elapsed })
    }

    fn write_report(&self, dir: &str, run: &WeeklyRun) -> Result<(), Error> {
        let dest = self.cfg.home.join(dir);
        fs::create_dir_all(&dest).map_err(|e| Error::Executor(format!("{}: {e}", dest.display())))?;
        let out_dir = self.ws.join("mutants.out");
        for name in OUTCOME_FILES.iter().chain(&["outcomes.json", "mutants.json"]) {
            let _ = fs::copy(out_dir.join(name), dest.join(name));
        }
        let report = WeeklyReport {
            survivors: factory_core::mutants::parse_missed(&run.missed),
            timed_out: run.timed_out,
            mutants: run.mutants,
            elapsed: run.elapsed,
        };
        let json = serde_json::to_string_pretty(&report.to_json(&self.head.borrow())).expect("report serializes");
        let path = dest.join("report.json");
        fs::write(&path, json + "\n").map_err(|e| Error::Executor(format!("{}: {e}", path.display())))
    }

    fn open_issue(&self, title: &str, body: &str) -> Result<(), Error> {
        gh_issue_create(title, body)
    }
}

/// The mutants a run tested: the lines of its outcome files.
fn tested(out_dir: &Path) -> u32 {
    OUTCOME_FILES
        .iter()
        .map(|f| fs::read_to_string(out_dir.join(f)).map_or(0, |t| t.lines().filter(|l| !l.trim().is_empty()).count()))
        .sum::<usize>() as u32
}

/// The Pacific date and the minutes after Pacific midnight, from `date`.
fn pacific_now() -> Result<(String, u32), String> {
    let out = Command::new("date")
        .arg("+%F %H %M")
        .env("TZ", ZONE)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("date: {e}"))?;
    parse_date(&String::from_utf8_lossy(&out.stdout)).ok_or_else(|| "date printed an unexpected time".into())
}

/// Reads `YYYY-MM-DD HH MM`.
fn parse_date(text: &str) -> Option<(String, u32)> {
    let mut it = text.split_whitespace();
    let (date, h, m) = (it.next()?, it.next()?.parse::<u32>().ok()?, it.next()?.parse::<u32>().ok()?);
    (date.len() == 10 && h < 24 && m < 60).then(|| (date.to_string(), h * 60 + m))
}

/// Runs the weekly pass, sleeping while the line is busy, until it runs or
/// gives up.
pub fn main(cfg: &Config) -> ExitCode {
    // One weekly run at a time; it does not hold the controller's own lock,
    // so builds and puzzles are not held back for six hours.
    let Ok(lock) = fs::File::create(cfg.home.join("mutants-weekly.lock")) else { return ExitCode::FAILURE };
    if lock.try_lock().is_err() {
        return ExitCode::SUCCESS;
    }
    let date = match pacific_now() {
        Ok((d, _)) => d,
        Err(e) => {
            eprintln!("controller: {e}");
            return ExitCode::FAILURE;
        }
    };
    let line = Line { cfg };
    let host = Host {
        cfg,
        ws: cfg.home.join(format!("work/mutants-weekly-{date}")),
        name: format!("af-mutants-weekly-{date}"),
        head: RefCell::new(String::new()),
    };
    loop {
        let minute = match pacific_now() {
            Ok((_, m)) => m,
            Err(e) => {
                eprintln!("controller: {e}");
                return ExitCode::FAILURE;
            }
        };
        match weekly_pass(&line, &host, minute, &date) {
            Ok(WeeklyOutcome::Waiting { retry_after }) => {
                log(cfg, &format!("mutants-weekly {date}: the line is busy, trying again in {} min", retry_after.as_secs() / 60));
                std::thread::sleep(retry_after);
            }
            Ok(WeeklyOutcome::GaveUp) => {
                log(cfg, &format!("mutants-weekly {date}: the line stayed busy until 09:00, no run this week"));
                return ExitCode::SUCCESS;
            }
            Ok(WeeklyOutcome::Ran(r)) => {
                log(cfg, &format!(
                    "mutants-weekly {date}: {} mutants, {} survivors in {} s{}",
                    r.mutants,
                    r.survivors.len(),
                    r.elapsed.as_secs(),
                    if r.timed_out { ", stopped at the limit" } else { "" }
                ));
                let _ = fs::remove_dir_all(&host.ws);
                return ExitCode::SUCCESS;
            }
            Err(e) => {
                log(cfg, &format!("mutants-weekly {date}: {e}"));
                eprintln!("controller: {e}");
                return ExitCode::FAILURE;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_date_reads_as_a_day_and_minutes_after_midnight() {
        assert_eq!(parse_date("2026-12-06 03 00\n"), Some(("2026-12-06".into(), 180)));
        assert_eq!(parse_date("2026-12-06 09 01"), Some(("2026-12-06".into(), 541)));
        assert_eq!(parse_date("2026-12-06 24 00"), None);
        assert_eq!(parse_date("garbage"), None);
    }

    #[test]
    fn tested_mutants_are_counted_from_every_outcome_file() {
        let dir = std::env::temp_dir().join(format!("af-weekly-tested-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("caught.txt"), "a\nb\n").unwrap();
        fs::write(dir.join("missed.txt"), "c\n\n").unwrap();
        fs::write(dir.join("unviable.txt"), "d\n").unwrap();
        assert_eq!(tested(&dir), 4);
        fs::remove_dir_all(&dir).unwrap();
    }
}
