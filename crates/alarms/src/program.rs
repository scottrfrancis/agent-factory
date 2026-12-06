//! One run of the helper, at its edges: the env file, the queries through `curl`, hasami's
//! `STOP`, the posts through `openclaw message send`, the state file, the log and the metrics.
//! The judgement in between is [`crate::rules`] and [`crate::lifecycle`].
//!
//! The helper does not stop for hasami's `STOP`, as every other helper does: the stopped-line
//! alarm reads it.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::UNIX_EPOCH;

use factory_core::status::StatusWriter;

use crate::config::Config;
use crate::lifecycle::State;
use crate::prom::{QUERIES, Sample, curl_args, parse_vector};
use crate::rules::{Answers, Input, evaluate};

/// hasami's env file, under `$HOME`.
pub const ENV_FILE: &str = ".config/agent-factory/env";
/// The shipped rules, under `$HOME`, when `AF_ALARMS_CONFIG` is not set.
pub const DEFAULT_CONFIG: &str = "af/agent-factory/config/alarms.toml";
/// The factory's directory on hasami, under `$HOME`.
pub const AF_DIR: &str = "af";
/// Under the factory's directory: the state, the log, the stop file and the status directory.
pub const STATE_FILE: &str = "state/alarms.json";
pub const LOG_FILE: &str = "logs/alarms.log";
pub const STOP_FILE: &str = "STOP";
pub const STATUS_DIR: &str = "status";

/// The env file's `NAME=value` lines, with an optional `export ` and quotes around the value.
pub fn parse_env(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.strip_prefix("export ").unwrap_or(l).split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().trim_matches('"').trim_matches('\'').to_string()))
        .collect()
}

/// The helper's log: one line per event, each starting with the run's time.
struct Log<'a> {
    path: &'a Path,
    now: u64,
}

impl Log<'_> {
    fn line(&self, msg: &str) {
        if let Some(dir) = self.path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let _ = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.path)
            .and_then(|mut f| f.write_all(format!("{} {msg}\n", self.now).as_bytes()));
    }
}

/// One run at `now`, for the factory under `home` and the rules in `config`. A query that fails
/// is logged and judged as unknown; only a config that cannot be read, or a state that cannot
/// be kept, fails the run.
pub fn run(home: &Path, config: &Path, now: u64) -> Result<(), String> {
    let af = home.join(AF_DIR);
    let log_path = af.join(LOG_FILE);
    let log = Log { path: &log_path, now };
    let cfg = fs::read_to_string(config).map_err(|e| e.to_string()).and_then(|t| Config::parse(&t)).map_err(|e| {
        let e = format!("config {}: {e}", config.display());
        log.line(&e);
        e
    })?;
    let env = match fs::read_to_string(home.join(ENV_FILE)) {
        Ok(t) => parse_env(&t),
        Err(e) => {
            log.line(&format!("env file: {e}"));
            BTreeMap::new()
        }
    };
    let value = |name: &str| env.get(name).filter(|v| !v.is_empty());

    let mut answers = Answers::default();
    for q in QUERIES {
        let got = match value("PROMETHEUS_URL") {
            Some(base) => query(base, q),
            None => Err("PROMETHEUS_URL is not set in the env file".into()),
        };
        if let Err(e) = &got {
            log.line(&format!("query {q:?} failed: {e}"));
        }
        answers.0.insert(q, got.ok());
    }

    let state_path = af.join(STATE_FILE);
    let mut state = match fs::read_to_string(&state_path) {
        Ok(t) => State::from_json(&t).unwrap_or_else(|| {
            log.line("the state file is not the state's JSON; starting from no alarms");
            State::default()
        }),
        Err(_) => State::default(),
    };
    state.count_run(answers.any_failed());
    let input = Input { cfg: &cfg, answers: &answers, now, stop_age: stop_age(&af.join(STOP_FILE), now), failed_runs: state.failed_runs };
    let judged = evaluate(&input);

    let channel = value("FACTORY_SLACK_CHANNEL");
    if channel.is_none() {
        log.line("FACTORY_SLACK_CHANNEL is not set in the env file; nothing can post");
    }
    for post in state.step(&judged, now, cfg.repeat_seconds()) {
        let sent = channel.is_some_and(|c| post_message(c, &post.text));
        log.line(&format!("{}: {}", if sent { "posted" } else { "not posted" }, post.text));
        if sent {
            state.sent(&post, now);
        }
    }
    write_atomic(&state_path, &state.to_json()).inspect_err(|e| log.line(e))?;
    export(&af.join(STATUS_DIR), &state, now);
    Ok(())
}

/// Asks Prometheus at `base` one instant query through `curl`.
fn query(base: &str, q: &str) -> Result<Vec<Sample>, String> {
    let out = Command::new("curl")
        .args(curl_args(base, q))
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("could not start curl: {e}"))?;
    if !out.status.success() {
        let code = out.status.code().map_or("by a signal".to_string(), |c| c.to_string());
        let why = String::from_utf8_lossy(&out.stderr).lines().next().unwrap_or_default().to_string();
        return Err(format!("curl exited {code} {why}").trim_end().to_string());
    }
    parse_vector(&String::from_utf8_lossy(&out.stdout))
}

/// Posts `text` to `channel` as the watchdogs do. True when `openclaw` says it went.
fn post_message(channel: &str, text: &str) -> bool {
    Command::new("openclaw")
        .args(["message", "send", "--channel", "slack", "--target", channel, "-m", text])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// How long the file at `path` has stood unchanged at `now`, if it exists.
pub fn stop_age(path: &Path, now: u64) -> Option<u64> {
    let modified = fs::metadata(path).and_then(|m| m.modified()).ok()?;
    let at = modified.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    Some(now.saturating_sub(at))
}

/// Writes `text` to `path` through a temporary file in the same directory and a rename.
fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    let dir = path.parent().ok_or("the state file has no directory")?;
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let tmp = dir.join(format!(".alarms.{}.tmp", std::process::id()));
    fs::write(&tmp, text).and_then(|()| fs::rename(&tmp, path)).map_err(|e| format!("{}: {e}", path.display()))
}

/// Writes `af_alarm_active` for each active alarm into hasami's metrics, and none for the rest,
/// through the status writer's allow list. Nothing is rewritten when the file already holds
/// exactly these alarms, so the gate's writes are disturbed as little as can be.
pub fn export(dir: &Path, state: &State, now: u64) {
    let mut w = StatusWriter::new(dir, "hasami");
    w.set_clock(now);
    let want: Vec<Vec<(&str, String)>> = state.exported().into_iter().map(Vec::from).collect();
    let have: Vec<Vec<(&str, String)>> = w.samples("af_alarm_active").into_iter().map(|(l, _)| l).collect();
    if want == have {
        return;
    }
    w.hold();
    let _ = w.clear_metric("af_alarm_active");
    for labels in &want {
        let pairs: Vec<(&str, &str)> = labels.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let _ = w.set_metric("af_alarm_active", &pairs, 1.0);
    }
    let _ = w.release();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_env_file_reads_names_and_values_with_or_without_export_and_quotes() {
        let env = parse_env("# OLD_URL=x\nPROMETHEUS_URL=http://mini:9090\nexport FACTORY_SLACK_CHANNEL=\"C0\"\n  A = 'b' \n\nnot a line\n");
        assert_eq!(env.get("PROMETHEUS_URL").map(String::as_str), Some("http://mini:9090"));
        assert_eq!(env.get("FACTORY_SLACK_CHANNEL").map(String::as_str), Some("C0"));
        assert_eq!(env.get("A").map(String::as_str), Some("b"));
        assert_eq!(env.len(), 3);
    }

    #[test]
    fn a_files_age_is_counted_from_its_last_change_and_never_below_zero() {
        let p = std::env::temp_dir().join(format!("alarms-stop-{}", std::process::id()));
        assert_eq!(stop_age(&p, 1000), None);
        fs::write(&p, "x").unwrap();
        let f = fs::OpenOptions::new().write(true).open(&p).unwrap();
        f.set_modified(UNIX_EPOCH + std::time::Duration::from_secs(1_000_000)).unwrap();
        assert_eq!(stop_age(&p, 1_000_600), Some(600));
        assert_eq!(stop_age(&p, 999_000), Some(0));
        let _ = fs::remove_file(&p);
    }
}
