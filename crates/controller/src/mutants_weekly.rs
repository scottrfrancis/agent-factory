//! The weekly mutation run on dev (docs/plan.md#weekly-mutation-run).
//!
//! The per-build report mutates only the lines a build changed and stops at
//! 15 minutes, so code no build touches again is never mutated again. Once a
//! week the controller's `mutants-weekly` pass runs `cargo mutants` over every
//! crate at the head of `main`: in the toolchain container with no network and
//! the vendored dependency set, with `--jobs 3`, the workspace's `mutants`
//! profile and `crates/*/src/main.rs` excluded (in `.cargo/mutants.toml`), as
//! the per-build report does, but with `--workspace` instead of `--in-diff`
//! and a six-hour limit.
//!
//! The pass waits for a quiet line: while `STOP` exists, a build issue is in
//! flight or a puzzle seat runs, it runs nothing and asks to be tried again
//! [`RETRY_DELAY`] later, until [`GIVE_UP_MINUTE`] (09:00 Pacific). A run
//! writes its report, partial too, to [`report_dir`], and opens one hardening
//! issue for the survivors in parsers, bounds and the runner, by the rule and
//! in the format of `factory_core::mutants`, with the run's counts.
//!
//! Every effect sits behind [`LineState`] and [`WeeklyHost`], like B-19's
//! `MutationHost`, so the pass is tested with fakes and `main.rs` wires git,
//! Docker and `gh` into it.

use std::path::Path;
use std::time::Duration;

use factory_core::mutants::{Mutant, critical, hardening_issue, parse_missed};
use serde_json::{Value, json};

use crate::Error;
use crate::mutation::{MUTATION_JOBS, MUTATION_PROFILE};

/// How long the weekly run may take before it is stopped.
pub const WEEKLY_LIMIT: Duration = Duration::from_secs(6 * 3600);
/// Parallel mutants, as in the per-build report.
pub const WEEKLY_JOBS: u32 = MUTATION_JOBS;
/// How long a pass that found the line busy waits before it tries again.
pub const RETRY_DELAY: Duration = Duration::from_secs(30 * 60);
/// 09:00 Pacific, in minutes after local midnight: a pass that finds the line
/// busy at or after this gives up for the week.
pub const GIVE_UP_MINUTE: u32 = 9 * 60;

/// The arguments after `cargo` for the weekly run: every crate in the
/// workspace, no diff.
pub fn weekly_args() -> Vec<String> {
    [
        "mutants".to_string(),
        "--workspace".to_string(),
        "--jobs".to_string(),
        WEEKLY_JOBS.to_string(),
        format!("--profile={MUTATION_PROFILE}"),
    ]
    .into()
}

/// The `docker run` argv, program first, that runs the weekly `cargo mutants`
/// on `workspace`. The workspace is mounted at its own path, so the report's
/// paths read the same inside and out, and the report lands in
/// `<workspace>/mutants.out/`. The container has no network, builds offline
/// from the vendored dependency set, and gets nothing from the host: no
/// environment, no Docker socket, no gh config. `timeout` inside the
/// container stops the run at `limit`, and `cargo mutants` keeps what it found
/// so far.
pub fn weekly_container_command(image: &str, name: &str, workspace: &Path, limit: Duration) -> Vec<String> {
    let ws = workspace.display().to_string();
    let mut argv: Vec<String> = [
        "docker",
        "run",
        "--rm",
        "--name",
        name,
        "--network",
        "none",
        "--memory",
        "8g",
        "--mount",
        &format!("type=bind,src={ws},dst={ws}"),
        "--workdir",
        &ws,
        "--env",
        "CARGO_NET_OFFLINE=true",
        image,
        "timeout",
        "--signal=INT",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    argv.push(format!("{}s", limit.as_secs().max(1)));
    argv.push("cargo".into());
    argv.extend(weekly_args());
    argv
}

/// The run's report directory, relative to the controller's home, for a
/// `YYYY-MM-DD` date.
pub fn report_dir(date: &str) -> String {
    format!("records/mutants-weekly-{date}")
}

/// Whether the line is quiet enough for a six-hour run.
pub trait LineState {
    /// `STOP` exists: the line is stopped.
    fn stop_exists(&self) -> bool;
    /// A build issue is being built or waits on hasami.
    fn build_in_flight(&self) -> bool;
    /// A puzzle part has a seat still running.
    fn seat_running(&self) -> bool;
}

/// What one weekly run left: `missed.txt` (partial when `timed_out`), the
/// number of mutants it tested and how long it took.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeeklyRun {
    pub missed: String,
    pub timed_out: bool,
    pub mutants: u32,
    pub elapsed: Duration,
}

/// The git, container, record and `gh` seam of the weekly pass.
pub trait WeeklyHost {
    /// The head of `main`, checked out for the run.
    fn head(&self) -> Result<String, Error>;
    /// Runs `cargo mutants` over every crate, stopped at `limit`.
    fn run_mutants(&self, limit: Duration) -> Result<WeeklyRun, Error>;
    /// Writes the run's report to `dir`, relative to the controller's home.
    fn write_report(&self, dir: &str, run: &WeeklyRun) -> Result<(), Error>;
    /// Opens an issue in the factory repo for Scott to review.
    fn open_issue(&self, title: &str, body: &str) -> Result<(), Error>;
}

/// The weekly run's report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeeklyReport {
    pub survivors: Vec<Mutant>,
    pub timed_out: bool,
    pub mutants: u32,
    pub elapsed: Duration,
}

impl WeeklyReport {
    pub fn to_json(&self, head: &str) -> Value {
        let survivors: Vec<Value> = self
            .survivors
            .iter()
            .map(|m| json!({ "file": m.file, "line": m.line, "description": m.description, "critical": critical(m) }))
            .collect();
        json!({
            "head": head,
            "mutants": self.mutants,
            "survivors": survivors,
            "timed_out": self.timed_out,
            "elapsed_seconds": self.elapsed.as_secs(),
            "limit_seconds": WEEKLY_LIMIT.as_secs(),
        })
    }
}

/// What a weekly pass did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WeeklyOutcome {
    /// The run happened; its report.
    Ran(WeeklyReport),
    /// The line was busy: try again after `retry_after`.
    Waiting { retry_after: Duration },
    /// The line was busy at 09:00 or later: no run this week.
    GaveUp,
}

/// `h`h `mm`m, for a duration.
fn hours_minutes(d: Duration) -> String {
    let m = d.as_secs() / 60;
    format!("{}h {:02}m", m / 60, m % 60)
}

/// One weekly pass at `local_minute` (minutes after Pacific midnight) on
/// `date` (`YYYY-MM-DD`). A busy line runs nothing; a quiet one runs the
/// mutants over every crate within [`WEEKLY_LIMIT`], writes the report to
/// [`report_dir`] and opens one hardening issue when a survivor is critical.
pub fn weekly_pass<L: LineState + ?Sized, H: WeeklyHost + ?Sized>(
    line: &L,
    host: &H,
    local_minute: u32,
    date: &str,
) -> Result<WeeklyOutcome, Error> {
    if line.stop_exists() || line.build_in_flight() || line.seat_running() {
        return Ok(if local_minute >= GIVE_UP_MINUTE {
            WeeklyOutcome::GaveUp
        } else {
            WeeklyOutcome::Waiting { retry_after: RETRY_DELAY }
        });
    }
    let head = host.head()?;
    let run = host.run_mutants(WEEKLY_LIMIT)?;
    host.write_report(&report_dir(date), &run)?;
    let survivors = parse_missed(&run.missed);
    let worst: Vec<&Mutant> = survivors.iter().filter(|m| critical(m)).collect();
    if !worst.is_empty() {
        let (title, mut body) = hardening_issue(&format!("the weekly mutation run of {date}"), &head, &worst);
        body.push_str(&format!(
            "\nThe run tested {} mutants over every crate and left {} survivors, {} of them listed here, in {} s ({}).{}\n",
            run.mutants,
            survivors.len(),
            worst.len(),
            run.elapsed.as_secs(),
            hours_minutes(run.elapsed),
            if run.timed_out {
                format!(" It stopped at its {} limit, so the report is partial.", hours_minutes(WEEKLY_LIMIT))
            } else {
                String::new()
            },
        ));
        body.push_str(&format!("The report is in `{}` on dev.\n", report_dir(date)));
        host.open_issue(&title, &body)?;
    }
    Ok(WeeklyOutcome::Ran(WeeklyReport {
        survivors,
        timed_out: run.timed_out,
        mutants: run.mutants,
        elapsed: run.elapsed,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_busy_at_nine_exactly_gives_up() {
        struct Busy;
        impl LineState for Busy {
            fn stop_exists(&self) -> bool {
                true
            }
            fn build_in_flight(&self) -> bool {
                false
            }
            fn seat_running(&self) -> bool {
                false
            }
        }
        struct NoHost;
        impl WeeklyHost for NoHost {
            fn head(&self) -> Result<String, Error> {
                unreachable!()
            }
            fn run_mutants(&self, _: Duration) -> Result<WeeklyRun, Error> {
                unreachable!()
            }
            fn write_report(&self, _: &str, _: &WeeklyRun) -> Result<(), Error> {
                unreachable!()
            }
            fn open_issue(&self, _: &str, _: &str) -> Result<(), Error> {
                unreachable!()
            }
        }
        assert_eq!(weekly_pass(&Busy, &NoHost, GIVE_UP_MINUTE, "d").unwrap(), WeeklyOutcome::GaveUp);
        assert!(matches!(weekly_pass(&Busy, &NoHost, GIVE_UP_MINUTE - 1, "d").unwrap(), WeeklyOutcome::Waiting { .. }));
    }

    #[test]
    fn hours_and_minutes_read_plainly() {
        assert_eq!(hours_minutes(Duration::from_secs(7200)), "2h 00m");
        assert_eq!(hours_minutes(Duration::from_secs(3 * 3600 + 5 * 60 + 59)), "3h 05m");
    }

    #[test]
    fn the_report_json_has_the_counts_and_the_limit() {
        let r = WeeklyReport { survivors: vec![], timed_out: true, mutants: 9, elapsed: Duration::from_secs(60) };
        let j = r.to_json("abc");
        assert_eq!(j["limit_seconds"], 21600);
        assert_eq!(j["mutants"], 9);
        assert_eq!(j["head"], "abc");
        assert_eq!(j["timed_out"], true);
    }
}
