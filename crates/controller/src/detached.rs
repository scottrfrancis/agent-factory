//! A run the controller does not wait for (B-51): the [`Detached`] Strategy,
//! its Docker implementation, and what one pass does with a container that an
//! earlier pass started.
//!
//! The explainer runs alongside the next puzzle. The pass starts its
//! container with `docker run -d`, a name and no `--rm`, and goes on. Each
//! later pass takes one [`look`] at it by its name. While it runs, it is
//! stopped once it has run past its wall limit or once the tokens in its log
//! pass its budget, as [`crate::DockerRunner`] stops a run it waits for. Once
//! it has ended, its log is read, with the container's own start and finish
//! times. A container that is gone, or whose log cannot be read, is gone with
//! no log.

use std::process::{Command, Output, Stdio};
use std::time::Duration;

use serde_json::Value;

use crate::Error;
use crate::runner::{Limits, RunStatus, check_limits};
use crate::stream::Counters;
use crate::usage::parse_utc;

/// A container's state, as `docker inspect` reports it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ContainerState {
    /// Only a `Running` of `true` counts as running.
    pub running: bool,
    /// `StartedAt`, in seconds since the Unix epoch; `None` when the daemon
    /// reports none, or its zero time.
    pub started: Option<f64>,
    /// `FinishedAt`, likewise.
    pub finished: Option<f64>,
}

impl ContainerState {
    /// Reads the output of `docker inspect --format '{{json .State}}'`.
    /// Output that is not that JSON is a container that does not run, with no
    /// times.
    pub fn parse(text: &str) -> ContainerState {
        let v: Value = serde_json::from_str(text.trim()).unwrap_or(Value::Null);
        // The daemon's zero time, `0001-01-01T00:00:00Z`, is a time it has not reached.
        let time = |k: &str| v[k].as_str().filter(|t| !t.starts_with("0001-")).and_then(|t| parse_utc(t).ok());
        ContainerState { running: v["Running"] == true, started: time("StartedAt"), finished: time("FinishedAt") }
    }
}

/// A container's log: its standard output, the harness's event stream, and
/// its standard error.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Logs {
    pub stdout: String,
    pub stderr: String,
}

/// The Strategy that keeps a detached container: it starts the container,
/// and looks at it, reads its log, stops it and removes it by its name.
pub trait Detached {
    /// Starts the container from its full argv, program first, and returns
    /// once the container runs.
    fn start(&self, argv: &[String]) -> Result<(), Error>;
    /// The container's state, or `None` once it is gone.
    fn inspect(&self, name: &str) -> Option<ContainerState>;
    /// The container's log so far, or `None` once it is gone.
    fn logs(&self, name: &str) -> Option<Logs>;
    /// Stops the container.
    fn kill(&self, name: &str);
    /// Removes the container.
    fn remove(&self, name: &str);
}

/// What one look at a detached container found.
#[derive(Debug, Clone, PartialEq)]
pub enum Look {
    /// It runs, under its limits.
    Running,
    /// It ran past a limit and was stopped, but still runs; a later look
    /// finds it ended.
    Stopping(RunStatus),
    /// It has ended: its log, its own start and finish times, and the limit
    /// this look stopped it at, if it did.
    Ended { logs: Logs, started: Option<f64>, finished: Option<f64>, stopped: Option<RunStatus> },
    /// It is gone, with no log.
    Gone,
}

/// One pass's look at the container `name`, which the controller started at
/// `started` (seconds since the epoch), at `now` on the controller's clock.
/// The wall clock runs from the container's own start when the daemon
/// reports it, and from `started` when it does not.
pub fn look(d: &dyn Detached, name: &str, limits: &Limits, started: f64, now: f64) -> Look {
    let Some(mut state) = d.inspect(name) else { return Look::Gone };
    let mut stopped = None;
    if state.running {
        // A log that cannot be read yet has used no tokens; the wall clock still holds.
        let tokens = d.logs(name).map_or(0, |l| Counters::from_stream(&l.stdout).tokens);
        let elapsed = Duration::from_secs_f64((now - state.started.unwrap_or(started)).max(0.0));
        let Some(status) = check_limits(limits, elapsed, tokens) else { return Look::Running };
        d.kill(name);
        state = match d.inspect(name) {
            None => return Look::Gone,
            Some(s) if s.running => return Look::Stopping(status),
            Some(s) => s,
        };
        stopped = Some(status);
    }
    match d.logs(name) {
        Some(logs) => Look::Ended { logs, started: state.started, finished: state.finished, stopped },
        None => Look::Gone,
    }
}

/// [`Detached`] over the `docker` command, run with nothing from the
/// controller's environment but `PATH`, as [`crate::DockerRunner`] runs it.
/// The container's name is the last argument of every command.
#[derive(Debug, Clone, Copy, Default)]
pub struct DockerDetached;

/// Runs `program` with `args`, its output captured; `None` when it cannot start.
fn quiet(program: &str, args: &[String]) -> Option<Output> {
    Command::new(program)
        .args(args)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .stdin(Stdio::null())
        .output()
        .ok()
}

/// `docker` with `args`, when it exits 0.
fn docker(args: &[&str]) -> Option<Output> {
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    quiet("docker", &args).filter(|o| o.status.success())
}

impl Detached for DockerDetached {
    fn start(&self, argv: &[String]) -> Result<(), Error> {
        let (program, args) = argv.split_first().ok_or_else(|| Error::Executor("an empty container command".into()))?;
        let out = quiet(program, args).ok_or_else(|| Error::Executor(format!("{program} did not start")))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(Error::Executor(format!("docker run exited {}: {}", out.status, String::from_utf8_lossy(&out.stderr).trim())))
        }
    }

    fn inspect(&self, name: &str) -> Option<ContainerState> {
        docker(&["inspect", "--format", "{{json .State}}", name]).map(|o| ContainerState::parse(&String::from_utf8_lossy(&o.stdout)))
    }

    fn logs(&self, name: &str) -> Option<Logs> {
        docker(&["logs", name]).map(|o| Logs {
            stdout: String::from_utf8_lossy(&o.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&o.stderr).into_owned(),
        })
    }

    fn kill(&self, name: &str) {
        let _ = docker(&["kill", name]);
    }

    fn remove(&self, name: &str) {
        let _ = docker(&["rm", name]);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    const NOW: f64 = 1_796_000_000.0;
    const T0: &str = "2026-12-06T10:00:00.500000000Z";
    const T1: &str = "2026-12-06T10:07:30.000000000Z";

    fn state_json(running: bool, started: &str, finished: &str) -> String {
        format!(
            "{{\"Status\":\"{}\",\"Running\":{running},\"Paused\":false,\"ExitCode\":0,\"StartedAt\":\"{started}\",\"FinishedAt\":\"{finished}\"}}\n",
            if running { "running" } else { "exited" }
        )
    }

    /// A log whose assistant turns used `tokens` tokens in all.
    fn log_of(tokens: u64) -> Logs {
        Logs {
            stdout: format!(
                "{{\"type\":\"system\",\"subtype\":\"init\"}}\n{{\"type\":\"assistant\",\"message\":{{\"id\":\"m1\",\"content\":[],\"usage\":{{\"input_tokens\":{tokens},\"output_tokens\":0}}}}}}\n"
            ),
            stderr: "warn\n".into(),
        }
    }

    fn running_since(started: Option<f64>) -> Option<ContainerState> {
        Some(ContainerState { running: true, started, finished: None })
    }

    fn ended(started: f64, finished: f64) -> Option<ContainerState> {
        Some(ContainerState { running: false, started: Some(started), finished: Some(finished) })
    }

    /// A container whose `inspect` answers each state in turn, the last one
    /// from then on, and whose log is `logs`. Every call is recorded.
    struct Fake {
        states: RefCell<Vec<Option<ContainerState>>>,
        logs: Option<Logs>,
        calls: RefCell<Vec<String>>,
    }

    impl Fake {
        fn new(states: Vec<Option<ContainerState>>, logs: Option<Logs>) -> Fake {
            Fake { states: RefCell::new(states), logs, calls: RefCell::new(Vec::new()) }
        }

        fn calls(&self) -> Vec<String> {
            self.calls.borrow().clone()
        }

        fn kills(&self) -> usize {
            self.calls().iter().filter(|c| c.starts_with("kill ")).count()
        }
    }

    impl Detached for Fake {
        fn start(&self, _argv: &[String]) -> Result<(), Error> {
            Ok(())
        }

        fn inspect(&self, name: &str) -> Option<ContainerState> {
            self.calls.borrow_mut().push(format!("inspect {name}"));
            let mut s = self.states.borrow_mut();
            if s.len() > 1 { s.remove(0) } else { s[0].clone() }
        }

        fn logs(&self, name: &str) -> Option<Logs> {
            self.calls.borrow_mut().push(format!("logs {name}"));
            self.logs.clone()
        }

        fn kill(&self, name: &str) {
            self.calls.borrow_mut().push(format!("kill {name}"));
        }

        fn remove(&self, name: &str) {
            self.calls.borrow_mut().push(format!("rm {name}"));
        }
    }

    fn limits(wall: u64, tokens: u64) -> Limits {
        Limits { wall: Duration::from_secs(wall), token_budget: tokens }
    }

    #[test]
    fn a_running_containers_state_has_its_start_and_no_finish() {
        let s = ContainerState::parse(&state_json(true, T0, "0001-01-01T00:00:00Z"));
        assert_eq!(s, ContainerState { running: true, started: Some(parse_utc(T0).unwrap()), finished: None });
    }

    #[test]
    fn an_ended_containers_state_has_both_times() {
        let s = ContainerState::parse(&state_json(false, T0, T1));
        assert_eq!(s, ContainerState { running: false, started: Some(parse_utc(T0).unwrap()), finished: Some(parse_utc(T1).unwrap()) });
        assert_eq!(s.finished.unwrap() - s.started.unwrap(), 449.5);
    }

    #[test]
    fn output_that_is_not_the_state_is_a_container_that_does_not_run_with_no_times() {
        for text in ["", "\n", "[]", "not json", "{\"Running\":\"true\"}", "{\"StartedAt\":\"yesterday\"}"] {
            assert_eq!(ContainerState::parse(text), ContainerState::default(), "{text:?}");
        }
    }

    #[test]
    fn a_gone_container_is_gone_and_its_log_is_not_read() {
        let d = Fake::new(vec![None], Some(log_of(1)));
        assert_eq!(look(&d, "c", &limits(60, 100), NOW - 1.0, NOW), Look::Gone);
        assert_eq!(d.calls(), ["inspect c"]);
    }

    #[test]
    fn a_container_under_both_limits_is_left_running() {
        let d = Fake::new(vec![running_since(Some(NOW - 30.0))], Some(log_of(100)));
        assert_eq!(look(&d, "c", &limits(60, 100), NOW - 30.0, NOW), Look::Running);
        assert_eq!(d.kills(), 0, "{:?}", d.calls());
        assert!(d.calls().contains(&"logs c".to_string()), "its tokens are read from its log: {:?}", d.calls());
    }

    #[test]
    fn a_container_past_its_wall_limit_is_stopped_and_read_with_its_own_times() {
        let d = Fake::new(vec![running_since(Some(NOW - 61.0)), ended(NOW - 61.0, NOW)], Some(log_of(5)));
        let got = look(&d, "c", &limits(60, 100), NOW - 2.0, NOW);
        assert_eq!(
            got,
            Look::Ended { logs: log_of(5), started: Some(NOW - 61.0), finished: Some(NOW), stopped: Some(RunStatus::WallClock) }
        );
        assert_eq!(d.calls(), ["inspect c", "logs c", "kill c", "inspect c", "logs c"]);
    }

    #[test]
    fn the_wall_clock_runs_from_the_controllers_start_when_the_daemon_reports_none() {
        let d = Fake::new(vec![running_since(None), ended(NOW - 61.0, NOW)], Some(log_of(5)));
        assert!(matches!(look(&d, "c", &limits(60, 100), NOW - 61.0, NOW), Look::Ended { stopped: Some(RunStatus::WallClock), .. }));
        let d = Fake::new(vec![running_since(None)], Some(log_of(5)));
        assert_eq!(look(&d, "c", &limits(60, 100), NOW - 59.0, NOW), Look::Running);
        assert_eq!(d.kills(), 0);
    }

    #[test]
    fn the_daemons_start_wins_over_the_controllers() {
        let d = Fake::new(vec![running_since(Some(NOW - 10.0))], Some(log_of(5)));
        assert_eq!(look(&d, "c", &limits(60, 100), NOW - 600.0, NOW), Look::Running);
        let d = Fake::new(vec![running_since(Some(NOW - 600.0)), ended(NOW - 600.0, NOW)], Some(log_of(5)));
        assert!(matches!(look(&d, "c", &limits(60, 100), NOW - 10.0, NOW), Look::Ended { stopped: Some(RunStatus::WallClock), .. }));
    }

    #[test]
    fn a_container_whose_log_passes_the_token_budget_is_stopped() {
        let d = Fake::new(vec![running_since(Some(NOW - 1.0)), ended(NOW - 1.0, NOW)], Some(log_of(101)));
        let got = look(&d, "c", &limits(60, 100), NOW - 1.0, NOW);
        assert!(matches!(got, Look::Ended { stopped: Some(RunStatus::TokenBudget), .. }), "{got:?}");
        assert_eq!(d.kills(), 1);
    }

    #[test]
    fn a_running_container_whose_log_cannot_be_read_runs_on_under_its_wall_limit() {
        let d = Fake::new(vec![running_since(Some(NOW - 1.0))], None);
        assert_eq!(look(&d, "c", &limits(60, 0), NOW - 1.0, NOW), Look::Running);
    }

    #[test]
    fn a_container_still_running_after_its_stop_is_stopping() {
        let d = Fake::new(vec![running_since(Some(NOW - 61.0))], Some(log_of(5)));
        assert_eq!(look(&d, "c", &limits(60, 100), NOW - 61.0, NOW), Look::Stopping(RunStatus::WallClock));
        assert_eq!(d.kills(), 1);
    }

    #[test]
    fn a_container_gone_after_its_stop_is_gone() {
        let d = Fake::new(vec![running_since(Some(NOW - 61.0)), None], Some(log_of(5)));
        assert_eq!(look(&d, "c", &limits(60, 100), NOW - 61.0, NOW), Look::Gone);
    }

    #[test]
    fn an_ended_container_is_read_and_not_stopped() {
        let d = Fake::new(vec![ended(NOW - 450.0, NOW - 5.0)], Some(log_of(500)));
        assert_eq!(
            look(&d, "c", &limits(60, 100), NOW - 900.0, NOW),
            Look::Ended { logs: log_of(500), started: Some(NOW - 450.0), finished: Some(NOW - 5.0), stopped: None }
        );
        assert_eq!(d.calls(), ["inspect c", "logs c"]);
    }

    #[test]
    fn an_ended_container_whose_log_cannot_be_read_is_gone() {
        let d = Fake::new(vec![ended(NOW - 450.0, NOW - 5.0)], None);
        assert_eq!(look(&d, "c", &limits(60, 100), NOW - 900.0, NOW), Look::Gone);
    }
}
