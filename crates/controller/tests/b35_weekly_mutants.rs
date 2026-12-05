//! Acceptance tests for B-35: the weekly mutation run (docs/plan.md#weekly-mutation-run).
//! Standard library plus the workspace crates `factory-core` and `controller`.
//!
//! The spec names no interfaces, so this file fixes them, following B-19's `MutationHost`.
//! New module `controller::mutants_weekly`:
//! * `WEEKLY_LIMIT: Duration` (six hours), `WEEKLY_JOBS: u32` (3),
//!   `RETRY_DELAY: Duration` (30 minutes), `GIVE_UP_MINUTE: u32` (540, 09:00 Pacific as minutes
//!   after local midnight).
//! * `weekly_args() -> Vec<String>`: the arguments after `cargo`, starting with `mutants`, with
//!   `--workspace` (every crate), `--jobs 3`, the `mutants` profile and no `--in-diff`.
//! * `weekly_container_command(image, name: &str, workspace: &Path, limit: Duration)
//!   -> Vec<String>`: the argv of the `docker run`, with no network, offline, the container
//!   named `name`, `timeout` of `limit` in seconds, then `cargo` and `weekly_args()`; nothing
//!   from the host environment, Docker socket or gh config.
//! * `report_dir(date: &str) -> String`: `records/mutants-weekly-<date>` for `YYYY-MM-DD`.
//! * `trait LineState { fn stop_exists(&self) -> bool; fn build_in_flight(&self) -> bool;
//!   fn seat_running(&self) -> bool; }`
//! * `WeeklyRun { pub missed: String, pub timed_out: bool, pub mutants: u32,
//!   pub elapsed: Duration }`
//! * `trait WeeklyHost { fn head(&self) -> Result<String, Error>` (head of `main`)`;
//!   fn run_mutants(&self, limit: Duration) -> Result<WeeklyRun, Error>;
//!   fn write_report(&self, dir: &str, run: &WeeklyRun) -> Result<(), Error>;
//!   fn open_issue(&self, title: &str, body: &str) -> Result<(), Error>; }`
//! * `WeeklyReport { pub survivors: Vec<Mutant>, pub timed_out: bool, pub mutants: u32,
//!   pub elapsed: Duration }`
//! * `enum WeeklyOutcome { Ran(WeeklyReport), Waiting { retry_after: Duration }, GaveUp }`
//! * `weekly_pass<L: LineState + ?Sized, H: WeeklyHost + ?Sized>(line: &L, host: &H,
//!   local_minute: u32, date: &str) -> Result<WeeklyOutcome, Error>`: when `STOP` exists, a build
//!   issue is in flight or a seat runs, it runs nothing: `Waiting { retry_after: RETRY_DELAY }`
//!   before `GIVE_UP_MINUTE`, `GaveUp` after. Otherwise it runs with `WEEKLY_LIMIT`, writes the
//!   report to `report_dir(date)` (partial too) and opens one hardening issue, by
//!   `factory_core::mutants`' rule and format, when a survivor is critical; the body also gives
//!   the counts of mutants, survivors and the time. A clean run opens none.
//! * `mutants-weekly` is the controller program's argument that runs the pass.
//! Files: `systemd/af-mutants-weekly.timer` and `.service`.

use std::cell::{Cell, RefCell};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use controller::Error;
use controller::mutants_weekly::{
    GIVE_UP_MINUTE, LineState, RETRY_DELAY, WEEKLY_JOBS, WEEKLY_LIMIT, WeeklyHost, WeeklyOutcome,
    WeeklyRun, report_dir, weekly_args, weekly_container_command, weekly_pass,
};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(rel: &str) -> String {
    fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

// ---------- the command ----------

#[test]
fn the_limits_are_six_hours_three_jobs_and_a_half_hour_retry_until_nine() {
    assert_eq!(WEEKLY_LIMIT, Duration::from_secs(6 * 3600));
    assert_eq!(WEEKLY_JOBS, 3);
    assert_eq!(RETRY_DELAY, Duration::from_secs(30 * 60));
    assert_eq!(GIVE_UP_MINUTE, 9 * 60);
}

#[test]
fn the_arguments_cover_every_crate_with_no_diff() {
    let a = weekly_args();
    assert_eq!(a[0], "mutants");
    assert!(a.iter().any(|x| x == "--workspace"), "{a:?}");
    assert!(!a.iter().any(|x| x.contains("in-diff")), "{a:?}");
    let joined = a.join(" ");
    assert!(joined.contains("--jobs 3") || joined.contains("--jobs=3") || joined.contains("-j 3"), "{a:?}");
    assert!(joined.contains("--profile=mutants") || joined.contains("--profile mutants"), "{a:?}");
}

#[test]
fn the_exclusion_of_main_rs_stays_in_the_mutants_config() {
    let cfg = read(".cargo/mutants.toml");
    assert!(cfg.contains("crates/*/src/main.rs") && cfg.contains("exclude_globs"));
}

#[test]
fn the_container_has_no_network_runs_offline_and_stops_at_six_hours() {
    let argv = weekly_container_command("img", "weekly-1", Path::new("/ws"), WEEKLY_LIMIT);
    assert_eq!(argv[0], "docker");
    assert_eq!(argv[1], "run");
    let joined = argv.join(" ");
    assert!(joined.contains("--network none"), "{joined}");
    assert!(joined.contains("CARGO_NET_OFFLINE=true"), "{joined}");
    assert!(joined.contains("--name weekly-1"), "{joined}");
    assert!(argv.iter().any(|a| a == "21600s"), "{joined}");
    assert!(!joined.contains("in-diff"), "{joined}");
    assert!(!joined.contains("docker.sock") && !joined.contains(".config/gh"), "{joined}");
    assert!(!argv.iter().any(|a| a == "--env-file" || a == "-e"), "{joined}");
    let tail = &argv[argv.iter().position(|a| a == "cargo").expect("cargo in argv")..];
    assert_eq!(&tail[1..], &weekly_args()[..]);
}

#[test]
fn the_report_directory_is_dated() {
    assert_eq!(report_dir("2026-12-06"), "records/mutants-weekly-2026-12-06");
}

// ---------- the pass ----------

#[derive(Default)]
struct Line {
    stop: bool,
    build: bool,
    seat: bool,
}

impl LineState for Line {
    fn stop_exists(&self) -> bool {
        self.stop
    }
    fn build_in_flight(&self) -> bool {
        self.build
    }
    fn seat_running(&self) -> bool {
        self.seat
    }
}

struct Host {
    run: WeeklyRun,
    runs: Cell<u32>,
    limits: RefCell<Vec<Duration>>,
    reports: RefCell<Vec<(String, String, bool)>>,
    issues: RefCell<Vec<(String, String)>>,
}

impl Host {
    fn new(missed: &str, timed_out: bool) -> Self {
        Host {
            run: WeeklyRun {
                missed: missed.into(),
                timed_out,
                mutants: 1234,
                elapsed: Duration::from_secs(7200),
            },
            runs: Cell::new(0),
            limits: RefCell::default(),
            reports: RefCell::default(),
            issues: RefCell::default(),
        }
    }
}

impl WeeklyHost for Host {
    fn head(&self) -> Result<String, Error> {
        Ok("89abcdef0123456789abcdef0123456789abcdef".into())
    }
    fn run_mutants(&self, limit: Duration) -> Result<WeeklyRun, Error> {
        self.runs.set(self.runs.get() + 1);
        self.limits.borrow_mut().push(limit);
        Ok(WeeklyRun {
            missed: self.run.missed.clone(),
            timed_out: self.run.timed_out,
            mutants: self.run.mutants,
            elapsed: self.run.elapsed,
        })
    }
    fn write_report(&self, dir: &str, run: &WeeklyRun) -> Result<(), Error> {
        self.reports.borrow_mut().push((dir.into(), run.missed.clone(), run.timed_out));
        Ok(())
    }
    fn open_issue(&self, title: &str, body: &str) -> Result<(), Error> {
        self.issues.borrow_mut().push((title.into(), body.into()));
        Ok(())
    }
}

const SURVIVORS: &str = "crates/acceptance/src/bounds.rs:12:5: replace check -> bool with true\n\
crates/controller/src/runner.rs:40:9: replace run -> u32 with 0\n\
crates/controller/src/main.rs:7:5: replace main with ()\n";

const CLEAN: &str = "";

#[test]
fn a_quiet_line_runs_once_with_the_six_hour_limit() {
    let host = Host::new(CLEAN, false);
    let out = weekly_pass(&Line::default(), &host, 3 * 60, "2026-12-06").unwrap();
    assert!(matches!(out, WeeklyOutcome::Ran(_)));
    assert_eq!(host.runs.get(), 1);
    assert_eq!(*host.limits.borrow(), vec![WEEKLY_LIMIT]);
}

fn waits_while(line: Line) {
    let host = Host::new(SURVIVORS, false);
    let out = weekly_pass(&line, &host, 3 * 60, "2026-12-06").unwrap();
    match out {
        WeeklyOutcome::Waiting { retry_after } => assert_eq!(retry_after, Duration::from_secs(1800)),
        _ => panic!("expected Waiting"),
    }
    let out = weekly_pass(&line, &host, 8 * 60 + 30, "2026-12-06").unwrap();
    assert!(matches!(out, WeeklyOutcome::Waiting { .. }));
    assert_eq!(host.runs.get(), 0, "nothing runs while the line is busy");
    assert!(host.reports.borrow().is_empty() && host.issues.borrow().is_empty());
}

#[test]
fn it_waits_while_stop_exists() {
    waits_while(Line { stop: true, ..Line::default() });
}

#[test]
fn it_waits_while_a_build_issue_is_in_flight() {
    waits_while(Line { build: true, ..Line::default() });
}

#[test]
fn it_waits_while_a_puzzle_seat_runs() {
    waits_while(Line { seat: true, ..Line::default() });
}

#[test]
fn it_gives_up_after_nine() {
    for line in [
        Line { stop: true, ..Line::default() },
        Line { build: true, ..Line::default() },
        Line { seat: true, ..Line::default() },
    ] {
        let host = Host::new(SURVIVORS, false);
        let out = weekly_pass(&line, &host, 9 * 60 + 30, "2026-12-06").unwrap();
        assert!(matches!(out, WeeklyOutcome::GaveUp));
        assert_eq!(host.runs.get(), 0);
        assert!(host.issues.borrow().is_empty());
    }
}

#[test]
fn survivors_in_parsers_bounds_and_the_runner_open_one_hardening_issue_with_counts() {
    let host = Host::new(SURVIVORS, false);
    let out = weekly_pass(&Line::default(), &host, 3 * 60, "2026-12-06").unwrap();
    let issues = host.issues.borrow();
    assert_eq!(issues.len(), 1);
    let (title, body) = &issues[0];
    assert!(title.starts_with("Harden the tests after"), "{title}");
    assert!(body.contains("- `crates/acceptance/src/bounds.rs:12`: replace check -> bool with true"), "{body}");
    assert!(body.contains("- `crates/controller/src/runner.rs:40`: replace run -> u32 with 0"), "{body}");
    assert!(!body.contains("main.rs"), "wiring code is never listed: {body}");
    assert!(body.contains("89abcdef0123456789abcdef0123456789abcdef"), "{body}");
    assert!(body.contains("1234"), "mutant count: {body}");
    assert!(["7200", "2h", "2 h", "02:00", "120 min"].iter().any(|t| body.contains(t)), "time: {body}");
    match out {
        WeeklyOutcome::Ran(r) => {
            assert_eq!(r.survivors.len(), 3);
            assert_eq!(r.mutants, 1234);
            assert!(!r.timed_out);
        }
        _ => panic!("expected Ran"),
    }
    assert!(body.contains("survivors"), "{body}");
}

#[test]
fn a_clean_run_opens_no_issue_but_still_writes_its_report() {
    let host = Host::new(CLEAN, false);
    weekly_pass(&Line::default(), &host, 3 * 60, "2026-12-06").unwrap();
    assert!(host.issues.borrow().is_empty());
    assert_eq!(host.reports.borrow().len(), 1);
}

#[test]
fn survivors_only_in_wiring_code_open_no_issue() {
    let host = Host::new("crates/controller/src/main.rs:7:5: replace main with ()\n", false);
    weekly_pass(&Line::default(), &host, 3 * 60, "2026-12-06").unwrap();
    assert!(host.issues.borrow().is_empty());
}

#[test]
fn the_report_goes_to_the_dated_directory() {
    let host = Host::new(SURVIVORS, false);
    weekly_pass(&Line::default(), &host, 3 * 60, "2026-12-06").unwrap();
    let reports = host.reports.borrow();
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].0, "records/mutants-weekly-2026-12-06");
    assert_eq!(reports[0].1, SURVIVORS);
}

#[test]
fn a_run_stopped_at_its_limit_keeps_its_partial_report() {
    let host = Host::new("crates/acceptance/src/bounds.rs:12:5: replace check -> bool with true\n", true);
    let out = weekly_pass(&Line::default(), &host, 3 * 60, "2026-12-06").unwrap();
    let reports = host.reports.borrow();
    assert_eq!(reports.len(), 1);
    assert!(reports[0].2, "the report says it was stopped");
    assert!(reports[0].1.contains("bounds.rs:12"));
    assert_eq!(host.issues.borrow().len(), 1, "partial survivors still get the issue");
    assert!(matches!(out, WeeklyOutcome::Ran(r) if r.timed_out));
}

// ---------- the units ----------

fn directives(text: &str) -> Vec<(String, String)> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#') && !l.starts_with('['))
        .filter_map(|l| l.split_once('=').map(|(k, v)| (k.trim().to_string(), v.trim().to_string())))
        .collect()
}

#[test]
fn the_timer_fires_sundays_at_three_pacific() {
    let d = directives(&read("systemd/af-mutants-weekly.timer"));
    let cal: Vec<&String> = d.iter().filter(|(k, _)| k == "OnCalendar").map(|(_, v)| v).collect();
    assert_eq!(cal.len(), 1, "{d:?}");
    let c = cal[0];
    assert!(c.starts_with("Sun"), "{c}");
    assert!(c.contains("03:00"), "{c}");
    assert!(c.contains("America/Los_Angeles"), "{c}");
    assert!(d.iter().any(|(k, v)| k == "WantedBy" && v == "timers.target"));
}

#[test]
fn the_service_runs_the_controllers_weekly_pass() {
    let d = directives(&read("systemd/af-mutants-weekly.service"));
    assert!(d.iter().any(|(k, v)| k == "Type" && v == "oneshot"), "{d:?}");
    let exec = d.iter().find(|(k, _)| k == "ExecStart").expect("ExecStart");
    assert!(exec.1.contains("controller") && exec.1.contains("mutants-weekly"), "{exec:?}");
}
