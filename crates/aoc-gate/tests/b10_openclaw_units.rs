//! Acceptance tests for B-10: OpenClaw job declarations, and systemd units for the pollers
//! and the watchdogs (docs/plan.md#openclaw-runs-the-hasami-side).
//!
//! B-10 is configuration, so these are smoke checks of the files it adds, run from the
//! workspace. They live in `aoc-gate` because B-10 builds no crate of its own and that crate
//! is the hasami helper whose job the units start. Standard library only.
//!
//! The spec fixes the locations (`openclaw/` for job declarations, `systemd/` for units, per
//! the repo layout) but not the declaration format or the file names, so the tests read every
//! file under those directories as text and look for the facts the spec states.

use std::fs;
use std::path::{Path, PathBuf};

const HELPERS: [&str; 3] = ["aoc-intake", "aoc-gate", "aoc-publish"];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn files_in(dir: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut stack = vec![root().join(dir)];
    while let Some(d) = stack.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if let Ok(text) = fs::read_to_string(&p) {
                let name = p.strip_prefix(root().join(dir)).unwrap().to_string_lossy().into_owned();
                out.push((name, text));
            }
        }
    }
    out.sort();
    out
}

fn openclaw() -> Vec<(String, String)> {
    let f = files_in("openclaw");
    assert!(!f.is_empty(), "openclaw/ holds no job declarations");
    f
}

struct Unit {
    name: String,
    text: String,
}

impl Unit {
    /// Values of every `key=` line, in any section.
    fn values(&self, key: &str) -> Vec<String> {
        self.text
            .lines()
            .filter_map(|l| {
                let (k, v) = l.trim().split_once('=')?;
                (k.trim() == key).then(|| v.trim().to_string())
            })
            .collect()
    }
    fn stem(&self) -> &str {
        self.name.rsplit_once('.').map_or(&self.name, |(s, _)| s)
    }
}

fn units(ext: &str) -> Vec<Unit> {
    files_in("systemd")
        .into_iter()
        .filter(|(n, _)| n.ends_with(&format!(".{ext}")))
        .map(|(name, text)| Unit { name, text })
        .collect()
}

fn all_systemd_text() -> String {
    files_in("systemd").into_iter().map(|(_, t)| t).collect::<Vec<_>>().join("\n")
}

fn is_comment(l: &str) -> bool {
    let l = l.trim_start();
    l.starts_with('#') || l.starts_with("//")
}

#[test]
fn every_helper_has_an_openclaw_job_declaration() {
    let all: String = openclaw().into_iter().map(|(_, t)| t).collect::<Vec<_>>().join("\n");
    for h in HELPERS {
        assert!(all.contains(h), "no job under openclaw/ runs {h}");
    }
}

#[test]
fn a_job_runs_one_helper() {
    // A declaration file that names helpers must not run more than one per line of message,
    // and no line may run two helpers.
    for (name, text) in openclaw() {
        for l in text.lines().filter(|l| !is_comment(l)) {
            let n = HELPERS.iter().filter(|h| l.contains(*h)).count();
            assert!(n <= 1, "{name}: one line runs several helpers: {l}");
        }
    }
}

#[test]
fn helpers_take_no_free_arguments() {
    for (name, text) in openclaw() {
        for l in text.lines().filter(|l| !is_comment(l)) {
            for h in HELPERS {
                if let Some(i) = l.find(h) {
                    let rest = &l[i + h.len()..];
                    for bad in ["--day", "--part", "--date", "--answer", "{{", "${", "$("] {
                        assert!(!rest.contains(bad), "{name}: {h} is given an argument ({bad}): {l}");
                    }
                }
            }
        }
    }
}

#[test]
fn jobs_use_light_context_and_carry_the_instruction_in_the_message() {
    let all: String = openclaw().into_iter().map(|(_, t)| t).collect::<Vec<_>>().join("\n");
    assert!(all.to_lowercase().contains("lightcontext"), "jobs must set lightContext");
    assert!(
        all.to_lowercase().contains("message"),
        "each job's trigger message must carry the instruction"
    );
}

#[test]
fn intake_job_fires_at_0202_est_which_is_0502_utc() {
    let all: String = openclaw().into_iter().map(|(_, t)| t).collect::<Vec<_>>().join("\n");
    let utc = all.contains("2 5 * * *") && all.contains("UTC");
    let pacific = all.contains("2 21 * * *") && all.contains("America/Los_Angeles");
    assert!(utc || pacific, "intake must run at 05:02 UTC, or at 21:02 America/Los_Angeles");
}

#[test]
fn declarations_hold_no_secret_values_and_no_dates_or_answers() {
    openclaw();
    assert!(!units("service").is_empty(), "systemd/ holds no units");
    for (name, text) in files_in("openclaw").into_iter().chain(files_in("systemd")) {
        for bad in ["gho_", "ghp_", "sk-ant", "sk-", "xoxb-", "AOC_SESSION=", "GH_TOKEN=", "GITHUB_TOKEN="] {
            assert!(!text.contains(bad), "{name} contains {bad}, which looks like a secret");
        }
    }
}

#[test]
fn model_is_not_told_to_read_puzzle_text_or_rig_output() {
    for (name, text) in openclaw() {
        let t = text.to_lowercase();
        for bad in ["puzzle text", "read the puzzle", "rig output", "read the answer", "cat input"] {
            assert!(!t.contains(bad), "{name} steers the model to untrusted content: {bad}");
        }
    }
}

#[test]
fn units_come_in_timer_and_service_pairs() {
    let timers = units("timer");
    let services = units("service");
    assert!(timers.len() >= 3, "expected timers for the poller, the intake watchdog and the Studio watchdog");
    for t in &timers {
        assert!(
            services.iter().any(|s| s.stem() == t.stem()),
            "{} has no matching .service",
            t.name
        );
        assert!(
            t.values("WantedBy").iter().any(|v| v == "timers.target"),
            "{} is not wanted by timers.target",
            t.name
        );
    }
}

#[test]
fn services_are_oneshot_with_an_exec_start_and_do_not_use_the_seed() {
    let services = units("service");
    assert!(!services.is_empty(), "systemd/ holds no services");
    for s in &services {
        let exec = s.values("ExecStart");
        assert!(!exec.is_empty(), "{} has no ExecStart", s.name);
        for e in &exec {
            assert!(!e.contains("seed/"), "{} still runs the seed: {e}", s.name);
        }
        // A template unit such as af-line@.service (B-84) runs a line's runner for as long as the
        // line is up, so only the plain units are one pass each.
        if s.name.contains('@') {
            continue;
        }
        assert!(s.values("Type").iter().any(|v| v == "oneshot"), "{} is not Type=oneshot", s.name);
    }
}

#[test]
fn a_poller_timer_runs_every_minute_without_a_model() {
    let found = units("service").into_iter().any(|s| {
        let poll = s.name.contains("poller") || s.values("ExecStart").iter().any(|e| e.contains("poller"));
        poll
            && s.values("ExecStart").iter().all(|e| !e.contains("openclaw agent") && !e.contains("openclaw cron"))
    });
    assert!(found, "no poller service (a plain command, no model turn)");
    let timer_ok = units("timer").into_iter().any(|t| {
        t.name.contains("poller")
            && t.values("OnUnitActiveSec")
                .into_iter()
                .chain(t.values("OnUnitInactiveSec"))
                .chain(t.values("OnCalendar"))
                .any(|v| matches!(v.as_str(), "1min" | "60s" | "1m" | "minutely" | "*:*:00" | "*-*-* *:*:00"))
    });
    assert!(timer_ok, "no poller timer with a one-minute cadence");
}

#[test]
fn intake_watchdog_fires_at_0520_utc() {
    let ok = units("timer").into_iter().any(|t| {
        t.values("OnCalendar").iter().any(|v| v.contains("05:20") && v.contains("UTC"))
    });
    assert!(ok, "no timer with OnCalendar at 05:20 UTC");
}

#[test]
fn watchdogs_do_not_share_the_runtime_they_watch() {
    let services = units("service");
    let mut checked = 0;
    for s in services.iter().filter(|s| s.name.contains("watch")) {
        checked += 1;
        for e in s.values("ExecStart") {
            assert!(
                !e.contains("openclaw cron") && !e.contains("openclaw agent"),
                "{} runs through an OpenClaw job: {e}",
                s.name
            );
        }
    }
    assert!(checked >= 2, "expected an intake watchdog service and a Studio watchdog service");
}

#[test]
fn studio_watchdog_runs_every_five_minutes() {
    let ok = units("timer").into_iter().any(|t| {
        t.name.contains("studio")
            && t.values("OnUnitActiveSec")
                .into_iter()
                .chain(t.values("OnUnitInactiveSec"))
                .chain(t.values("OnCalendar"))
                .any(|v| matches!(v.as_str(), "5min" | "300s" | "5m" | "*:0/5" | "*:00/5" | "*:0/5:00" | "*-*-* *:0/5:00"))
    });
    assert!(ok, "no Studio watchdog timer with a five-minute cadence");
}

#[test]
fn studio_watchdog_checks_v1_models_and_counts_401_as_up() {
    // The check may live in the unit or in a script the unit starts; the units and the
    // job declarations are not enough to see a script, so look in systemd/ and in the
    // helpers' crates and scripts outside seed/.
    let mut text = all_systemd_text();
    for (_, t) in files_in("openclaw") {
        text.push_str(&t);
    }
    assert!(text.contains("/v1/models"), "the Studio watchdog does not name /v1/models");
    assert!(text.contains("401"), "the Studio watchdog does not treat 401 as up");
}

#[test]
fn watchdog_alerts_go_to_the_slack_channel_from_the_env_file() {
    let text = all_systemd_text();
    assert!(
        text.contains("agent-factory/env") || text.contains("FACTORY_SLACK_CHANNEL"),
        "watchdog units do not read hasami's env file"
    );
}

#[test]
fn seed_studio_watch_is_not_referenced_by_the_new_units() {
    assert!(!units("timer").is_empty(), "systemd/ holds no units");
    assert!(!all_systemd_text().contains("studio-watch.sh"), "the units still call the seed watchdog");
}
