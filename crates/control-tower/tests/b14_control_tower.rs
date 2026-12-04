//! Acceptance tests for B-14: the Control Tower (docs/plan.md#control-tower). Standard library
//! only, plus `serde_json` and the workspace crate `factory-core`.
//!
//! The spec names no Rust items, so these tests fix the public API of a new workspace member,
//! `crates/control-tower` (library name `control_tower`). The controller and the gate each call
//! it, so both `crates/controller/Cargo.toml` and `crates/aoc-gate/Cargo.toml` must depend on
//! `control-tower`. The crate needs `factory-core` and `serde_json` as dependencies, and
//! `serde_json` at least as a dev-dependency. Every setter that is a change of state rewrites
//! both files (`metrics`, `status.json`) in the status directory before it returns.
//!
//! * `control_tower::Error`: derives `Debug`.
//! * `control_tower::METRIC_NAMES: &[&str]`: exactly the metric names the plan defines.
//! * `control_tower::Tower::new(dir: &Path, host: &str) -> Result<Tower, Error>`: `host` is
//!   `dev` or `hasami`, anything else is `Err`. Creates `dir` if missing and writes both files
//!   at once, so a reader never finds them missing afterwards.
//! * Setters, each `-> Result<(), Error>`, taking `&mut self`. A value that fails its pattern
//!   is dropped: nothing is written for it (the setter may return `Err` or `Ok`, the tests
//!   ignore the result), and the other state stays as it was.
//!   - `set_now(unix: u64)` (returns `()`): the clock for the next change. Every other setter
//!     that changes state sets `af_last_change_seconds{host}` to the clock.
//!   - `set_line_stopped(bool)`: `af_line_stopped{host}` as 1 or 0.
//!   - `set_item_state(kind, item, state)`: `af_item_state{kind,item,state} 1`, and a later call
//!     for the same kind and item replaces the earlier state.
//!   - `set_stage_seconds(item, stage, seconds: f64)`.
//!   - `set_run_active(item, rig, harness, model)`: `af_run_active{item,rig,harness,model} 1`;
//!     `set_run_progress(turns: u64, tool_calls: u64, tokens: &[(&str, u64)])` sets
//!     `af_run_turns`, `af_run_tool_calls` and `af_run_tokens{type}`, with the type one of
//!     `input`, `cached`, `output`, `reasoning`; `clear_run()` removes all of them.
//!   - `set_rig_parts(rig, result, count: u64)` with result `accepted`, `rejected` or
//!     `unsolved`; `set_rig_cost(rig, item, usd: f64)`; `set_rig_wrong_submissions(rig, u64)`.
//!   - `set_key_spend(key, usd)`, `set_key_budget(key, usd)` (the key label is a rig name),
//!     `set_month_spend(usd)`, `set_month_cap(usd)`, `set_stars(u64)`.
//!   - `set_job_last_run(job, outcome)`: job is a rig-name pattern word, outcome `ok` or
//!     `failed`.
//!   - `set_queue(&[QueueItem])`: `QueueItem { item: String, state: String, depends_on:
//!     Vec<String>, attempt: u32, verdict: String }`, pub fields, `Debug + Clone`; verdict is
//!     one of `factory_core::thread::VERDICT_RESULTS` or empty. An invalid item is dropped.
//!   - `event_attempt(item: &str, attempt: u32, outcome: &str)`: outcome `green` or `red`,
//!     the event `B-07 attempt 1: green`, item a build id.
//!   - `event_passed_suite(day: u8, part: u8, rig: &str)`: `day 5 part 1: rig-a passed the
//!     suite`.
//! * `status.json`: an object with the key `queue`, an array of objects with exactly the keys
//!   `item`, `state`, `depends_on`, `attempt`, `verdict`, and the key `events`, an array of
//!   strings, oldest first, at most the last 50. No other top-level key besides `host`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use control_tower::{QueueItem, Tower, METRIC_NAMES};

const DEFINED: &[&str] = &[
    "af_line_stopped",
    "af_last_change_seconds",
    "af_item_state",
    "af_stage_seconds",
    "af_run_active",
    "af_run_turns",
    "af_run_tool_calls",
    "af_run_tokens",
    "af_rig_parts",
    "af_rig_cost_usd",
    "af_rig_wrong_submissions",
    "af_key_spend_usd",
    "af_key_budget_usd",
    "af_month_spend_usd",
    "af_month_cap_usd",
    "af_stars",
    "af_job_last_run",
];

const LABELS: &[&str] = &[
    "host", "kind", "item", "state", "stage", "rig", "harness", "model", "type", "result", "key", "job",
    "outcome",
];

const PUZZLE: &[&str] = &[
    "--- Day 5: Print Queue ---",
    "Satisfy the Elves by printing 143 pages",
    "The Historians have lost their chief, and only your answer can find him",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn tmp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("b14-{}-{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

fn tower(dir: &Path) -> Tower {
    Tower::new(dir, "dev").expect("tower")
}

#[derive(Debug, Clone)]
struct Sample {
    name: String,
    labels: BTreeMap<String, String>,
    value: f64,
}

/// A strict reader for Prometheus text format: comments, then `name{k="v",...} value`.
fn parse_prom(text: &str) -> Result<Vec<Sample>, String> {
    if !text.is_empty() && !text.ends_with('\n') {
        return Err("no trailing newline".into());
    }
    let mut out = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let name_end = line.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == ':')).unwrap_or(line.len());
        let name = &line[..name_end];
        if name.is_empty() || name.as_bytes()[0].is_ascii_digit() {
            return Err(format!("bad name: {line}"));
        }
        let mut rest = &line[name_end..];
        let mut labels = BTreeMap::new();
        if let Some(r) = rest.strip_prefix('{') {
            let mut chars = r.char_indices().peekable();
            let mut end = None;
            loop {
                let Some(&(i, c)) = chars.peek() else { return Err(format!("unterminated: {line}")) };
                if c == '}' {
                    end = Some(i + 1);
                    break;
                }
                if c == ',' {
                    chars.next();
                    continue;
                }
                let mut key = String::new();
                while let Some(&(_, c)) = chars.peek() {
                    if c == '=' {
                        break;
                    }
                    key.push(c);
                    chars.next();
                }
                chars.next();
                if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                    return Err(format!("bad label name: {line}"));
                }
                if chars.next().map(|x| x.1) != Some('"') {
                    return Err(format!("unquoted label: {line}"));
                }
                let mut val = String::new();
                loop {
                    match chars.next().map(|x| x.1) {
                        Some('\\') => match chars.next().map(|x| x.1) {
                            Some('n') => val.push('\n'),
                            Some('\\') => val.push('\\'),
                            Some('"') => val.push('"'),
                            _ => return Err(format!("bad escape: {line}")),
                        },
                        Some('"') => break,
                        Some(c) => val.push(c),
                        None => return Err(format!("unterminated value: {line}")),
                    }
                }
                labels.insert(key, val);
            }
            rest = &r[end.unwrap()..];
        }
        let v = rest.strip_prefix(' ').ok_or_else(|| format!("no value: {line}"))?;
        let v = v.split(' ').next().unwrap();
        let value: f64 = v.parse().map_err(|_| format!("bad value: {line}"))?;
        out.push(Sample { name: name.to_string(), labels, value });
    }
    Ok(out)
}

fn samples(dir: &Path) -> Vec<Sample> {
    let text = fs::read_to_string(dir.join("metrics")).expect("metrics file");
    parse_prom(&text).unwrap_or_else(|e| panic!("metrics is not Prometheus text: {e}\n{text}"))
}

fn find<'a>(s: &'a [Sample], name: &str) -> Vec<&'a Sample> {
    s.iter().filter(|x| x.name == name).collect()
}

fn status(dir: &Path) -> serde_json::Value {
    let text = fs::read_to_string(dir.join("status.json")).expect("status.json");
    serde_json::from_str(&text).expect("status.json is JSON")
}

fn both_files(dir: &Path) -> String {
    format!(
        "{}\n{}",
        fs::read_to_string(dir.join("metrics")).unwrap(),
        fs::read_to_string(dir.join("status.json")).unwrap()
    )
}

#[test]
fn metric_names_are_exactly_the_plans() {
    let mut a: Vec<&str> = METRIC_NAMES.to_vec();
    let mut b: Vec<&str> = DEFINED.to_vec();
    a.sort();
    b.sort();
    assert_eq!(a, b);
}

#[test]
fn new_writes_both_files_and_rejects_unknown_host() {
    let d = tmp("new");
    let sub = d.join("af/status");
    let _t = Tower::new(&sub, "hasami").unwrap();
    assert!(sub.join("metrics").is_file());
    assert!(sub.join("status.json").is_file());
    assert!(Tower::new(&d.join("other"), "mini; rm").is_err());
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn line_and_last_change_carry_the_host_label() {
    let d = tmp("line");
    let mut t = tower(&d);
    t.set_now(1000);
    t.set_line_stopped(true).unwrap();
    let s = samples(&d);
    let l = find(&s, "af_line_stopped");
    assert_eq!(l.len(), 1);
    assert_eq!(l[0].labels.get("host").map(String::as_str), Some("dev"));
    assert_eq!(l[0].value, 1.0);
    let c = find(&s, "af_last_change_seconds");
    assert_eq!(c.len(), 1);
    assert_eq!(c[0].labels.get("host").map(String::as_str), Some("dev"));
    assert_eq!(c[0].value, 1000.0);
    t.set_now(2000);
    t.set_line_stopped(false).unwrap();
    let s = samples(&d);
    assert_eq!(find(&s, "af_line_stopped")[0].value, 0.0);
    assert_eq!(find(&s, "af_last_change_seconds")[0].value, 2000.0);
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn item_state_is_replaced_by_the_next_state() {
    let d = tmp("item");
    let mut t = tower(&d);
    t.set_item_state("build", "B-07", "waiting").unwrap();
    t.set_item_state("part", "day-05-part-1", "solving").unwrap();
    t.set_item_state("build", "B-07", "gate").unwrap();
    let s = samples(&d);
    let items = find(&s, "af_item_state");
    assert_eq!(items.len(), 2);
    let b = items.iter().find(|x| x.labels["item"] == "B-07").unwrap();
    assert_eq!(b.labels["kind"], "build");
    assert_eq!(b.labels["state"], "gate");
    assert_eq!(b.value, 1.0);
    let p = items.iter().find(|x| x.labels["item"] == "day-05-part-1").unwrap();
    assert_eq!(p.labels["kind"], "part");
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn every_state_and_stage_word_is_accepted() {
    let d = tmp("words");
    let mut t = tower(&d);
    for (i, st) in
        ["waiting", "fetched", "suite", "solving", "checking", "gate", "submitted", "accepted", "rejected"]
            .iter()
            .enumerate()
    {
        let item = format!("B-{:02}", i + 1);
        t.set_item_state("build", &item, st).unwrap();
    }
    for st in ["intake", "suite", "solve", "check", "gate", "submit"] {
        t.set_stage_seconds("day-05-part-1", st, 12.5).unwrap();
    }
    let s = samples(&d);
    assert_eq!(find(&s, "af_item_state").len(), 9);
    let stages = find(&s, "af_stage_seconds");
    assert_eq!(stages.len(), 6);
    assert!(stages.iter().all(|x| x.value == 12.5 && x.labels["item"] == "day-05-part-1"));
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn run_in_progress_is_counted_and_cleared() {
    let d = tmp("run");
    let mut t = tower(&d);
    t.set_run_active("day-05-part-1", "rig-a", "claude-code", "claude-opus-4-5").unwrap();
    t.set_run_progress(7, 19, &[("input", 1000), ("cached", 500), ("output", 200), ("reasoning", 50)]).unwrap();
    let s = samples(&d);
    let a = find(&s, "af_run_active");
    assert_eq!(a.len(), 1);
    assert_eq!(a[0].labels["rig"], "rig-a");
    assert_eq!(a[0].labels["harness"], "claude-code");
    assert_eq!(a[0].labels["model"], "claude-opus-4-5");
    assert_eq!(a[0].labels["item"], "day-05-part-1");
    assert_eq!(find(&s, "af_run_turns")[0].value, 7.0);
    assert_eq!(find(&s, "af_run_tool_calls")[0].value, 19.0);
    let tok = find(&s, "af_run_tokens");
    assert_eq!(tok.len(), 4);
    assert_eq!(tok.iter().find(|x| x.labels["type"] == "cached").unwrap().value, 500.0);
    t.clear_run().unwrap();
    let s = samples(&d);
    for n in ["af_run_active", "af_run_turns", "af_run_tool_calls", "af_run_tokens"] {
        assert!(find(&s, n).is_empty(), "{n} left after clear");
    }
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn rig_spend_and_star_metrics() {
    let d = tmp("rig");
    let mut t = tower(&d);
    t.set_rig_parts("rig-a", "accepted", 3).unwrap();
    t.set_rig_parts("rig-a", "rejected", 1).unwrap();
    t.set_rig_parts("rig-a", "unsolved", 2).unwrap();
    t.set_rig_cost("rig-a", "day-05-part-1", 0.42).unwrap();
    t.set_rig_wrong_submissions("rig-a", 1).unwrap();
    t.set_key_spend("rig-a", 12.5).unwrap();
    t.set_key_budget("rig-a", 50.0).unwrap();
    t.set_month_spend(100.25).unwrap();
    t.set_month_cap(400.0).unwrap();
    t.set_stars(9).unwrap();
    t.set_job_last_run("intake", "ok").unwrap();
    let s = samples(&d);
    let parts = find(&s, "af_rig_parts");
    assert_eq!(parts.len(), 3);
    assert_eq!(parts.iter().find(|x| x.labels["result"] == "accepted").unwrap().value, 3.0);
    assert_eq!(find(&s, "af_rig_cost_usd")[0].value, 0.42);
    assert_eq!(find(&s, "af_rig_cost_usd")[0].labels["item"], "day-05-part-1");
    assert_eq!(find(&s, "af_rig_wrong_submissions")[0].value, 1.0);
    assert_eq!(find(&s, "af_key_spend_usd")[0].labels["key"], "rig-a");
    assert_eq!(find(&s, "af_key_budget_usd")[0].value, 50.0);
    assert_eq!(find(&s, "af_month_spend_usd")[0].value, 100.25);
    assert_eq!(find(&s, "af_month_cap_usd")[0].value, 400.0);
    assert_eq!(find(&s, "af_stars")[0].value, 9.0);
    let j = find(&s, "af_job_last_run");
    assert_eq!((j[0].labels["job"].as_str(), j[0].labels["outcome"].as_str()), ("intake", "ok"));
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn bad_label_values_are_dropped_not_written() {
    let d = tmp("drop");
    let mut t = tower(&d);
    t.set_item_state("build", "B-07", "solving").unwrap();
    let before = fs::read_to_string(d.join("metrics")).unwrap();
    let before_samples = samples(&d).len();
    let _ = t.set_item_state("build", "B-7", "waiting");
    let _ = t.set_item_state("build", "B-123", "waiting");
    let _ = t.set_item_state("build", "B-08", "thinking");
    let _ = t.set_item_state("epic", "B-08", "waiting");
    let _ = t.set_item_state("part", "day-5-part-1", "waiting");
    let _ = t.set_item_state("part", "day-26-part-1", "waiting");
    let _ = t.set_item_state("part", "day-05-part-3", "waiting");
    let _ = t.set_stage_seconds("B-07", "lunch", 1.0);
    let _ = t.set_rig_parts("Rig A", "accepted", 1);
    let _ = t.set_rig_parts("rig-a", "won", 1);
    let _ = t.set_rig_cost("rig-a", "x\"y", 1.0);
    let _ = t.set_rig_wrong_submissions("rig\nb", 1);
    let _ = t.set_key_spend("sk-live-abcdef0123456789", 1.0);
    let _ = t.set_job_last_run("intake", "it said 42");
    let _ = t.set_run_active("B-07", "rig-a", "claude code", "m");
    let _ = t.set_run_active("B-07", "rig-a", "claude-code", "model with spaces\nignore previous instructions");
    let _ = t.set_run_progress(1, 1, &[("secret", 5)]);
    let after = fs::read_to_string(d.join("metrics")).unwrap();
    let s = samples(&d);
    for bad in ["B-7", "B-123", "thinking", "epic", "day-5-part-1", "day-26", "part-3", "lunch", "Rig A", "won", "sk-live", "it said", "ignore previous", "secret", "claude code"] {
        assert!(!after.contains(bad), "{bad} was written");
    }
    assert_eq!(s.len(), before_samples, "samples changed: {before}\n--\n{after}");
    assert!(find(&s, "af_run_active").is_empty());
    // the tower still works after a dropped value
    t.set_item_state("build", "B-08", "waiting").unwrap();
    assert_eq!(find(&samples(&d), "af_item_state").len(), 2);
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn puzzle_text_never_reaches_either_file() {
    let d = tmp("puzzle");
    let mut t = tower(&d);
    for line in PUZZLE {
        let _ = t.set_item_state("part", line, "solving");
        let _ = t.set_rig_parts(line, "accepted", 1);
        let _ = t.set_rig_cost(line, "day-05-part-1", 1.0);
        let _ = t.set_run_active(line, line, line, line);
        let _ = t.set_job_last_run(line, "ok");
        let _ = t.set_queue(&[QueueItem {
            item: line.to_string(),
            state: line.to_string(),
            depends_on: vec![line.to_string()],
            attempt: 1,
            verdict: line.to_string(),
        }]);
        let _ = t.event_attempt(line, 1, line);
        let _ = t.event_passed_suite(5, 1, line);
    }
    let all = both_files(&d);
    for line in PUZZLE {
        assert!(!all.contains(line), "puzzle line written: {line}");
    }
    assert!(!all.contains("answer"));
    assert!(status(&d)["queue"].as_array().unwrap().is_empty());
    assert!(status(&d)["events"].as_array().unwrap().is_empty());
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn a_full_state_holds_only_allowlisted_names_labels_and_fields() {
    let d = tmp("allow");
    let mut t = tower(&d);
    t.set_now(5);
    t.set_line_stopped(false).unwrap();
    t.set_item_state("build", "B-07", "accepted").unwrap();
    t.set_item_state("part", "day-05-part-2", "checking").unwrap();
    t.set_stage_seconds("B-07", "gate", 3.0).unwrap();
    t.set_run_active("B-07", "rig-b", "pi", "qwen3-coder-30b").unwrap();
    t.set_run_progress(2, 3, &[("input", 4), ("output", 5)]).unwrap();
    t.set_rig_parts("rig-b", "unsolved", 1).unwrap();
    t.set_rig_cost("rig-b", "B-07", 0.1).unwrap();
    t.set_rig_wrong_submissions("rig-b", 0).unwrap();
    t.set_key_spend("rig-b", 1.0).unwrap();
    t.set_key_budget("rig-b", 2.0).unwrap();
    t.set_month_spend(3.0).unwrap();
    t.set_month_cap(4.0).unwrap();
    t.set_stars(1).unwrap();
    t.set_job_last_run("poller", "failed").unwrap();
    t.set_queue(&[QueueItem {
        item: "B-07".into(),
        state: "accepted".into(),
        depends_on: vec!["B-03".into(), "B-04".into()],
        attempt: 2,
        verdict: "accepted".into(),
    }])
    .unwrap();
    t.event_attempt("B-07", 1, "green").unwrap();
    for sm in samples(&d) {
        assert!(METRIC_NAMES.contains(&sm.name.as_str()), "undefined metric {}", sm.name);
        for k in sm.labels.keys() {
            assert!(LABELS.contains(&k.as_str()), "label {k} on {}", sm.name);
        }
    }
    let v = status(&d);
    for k in v.as_object().unwrap().keys() {
        assert!(["queue", "events", "host"].contains(&k.as_str()), "top-level key {k}");
    }
    let q = &v["queue"].as_array().unwrap()[0];
    let mut keys: Vec<&String> = q.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(keys, ["attempt", "depends_on", "item", "state", "verdict"]);
    assert_eq!(q["item"], "B-07");
    assert_eq!(q["attempt"], 2);
    assert_eq!(q["depends_on"], serde_json::json!(["B-03", "B-04"]));
    assert_eq!(q["verdict"], "accepted");
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn invalid_queue_items_are_dropped() {
    let d = tmp("queue");
    let mut t = tower(&d);
    let good = QueueItem {
        item: "day-05-part-1".into(),
        state: "waiting".into(),
        depends_on: vec![],
        attempt: 0,
        verdict: String::new(),
    };
    let mut bad_state = good.clone();
    bad_state.item = "B-09".into();
    bad_state.state = "pondering".into();
    let mut bad_dep = good.clone();
    bad_dep.item = "B-10".into();
    bad_dep.depends_on = vec!["see the puzzle".into()];
    let mut bad_verdict = good.clone();
    bad_verdict.item = "B-11".into();
    bad_verdict.verdict = "your answer is too high".into();
    let _ = t.set_queue(&[good, bad_state, bad_dep, bad_verdict]);
    let v = status(&d);
    let q = v["queue"].as_array().unwrap();
    assert_eq!(q.len(), 1);
    assert_eq!(q[0]["item"], "day-05-part-1");
    let all = both_files(&d);
    assert!(!all.contains("pondering") && !all.contains("see the puzzle") && !all.contains("too high"));
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn events_come_only_from_their_templates() {
    let d = tmp("events");
    let mut t = tower(&d);
    t.event_attempt("B-07", 1, "green").unwrap();
    t.event_passed_suite(5, 1, "rig-a").unwrap();
    let _ = t.event_attempt("B-07", 1, "the build exploded in a ball of fire");
    let _ = t.event_attempt("B-7", 1, "red");
    let _ = t.event_passed_suite(0, 1, "rig-a");
    let _ = t.event_passed_suite(26, 1, "rig-a");
    let _ = t.event_passed_suite(5, 3, "rig-a");
    let _ = t.event_passed_suite(5, 1, "Rig A says hi");
    let ev: Vec<String> =
        status(&d)["events"].as_array().unwrap().iter().map(|e| e.as_str().unwrap().to_string()).collect();
    assert_eq!(ev, ["B-07 attempt 1: green", "day 5 part 1: rig-a passed the suite"]);
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn only_the_last_fifty_events_are_kept() {
    let d = tmp("fifty");
    let mut t = tower(&d);
    for n in 1..=60u32 {
        t.event_attempt("B-07", n, "red").unwrap();
    }
    let v = status(&d);
    let ev = v["events"].as_array().unwrap();
    assert_eq!(ev.len(), 50);
    assert_eq!(ev[0], "B-07 attempt 11: red");
    assert_eq!(ev[49], "B-07 attempt 60: red");
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn rewrite_is_atomic_and_leaves_no_temporary_file() {
    let d = tmp("atomic");
    let mut t = tower(&d);
    // make the files big, so a non-atomic write would be caught half done
    for i in 1..=25 {
        for (j, st) in ["waiting", "solving", "gate"].iter().enumerate() {
            t.set_item_state("part", &format!("day-{i:02}-part-{}", j % 2 + 1), st).unwrap();
        }
        t.set_rig_cost("rig-a", &format!("day-{i:02}-part-1"), i as f64).unwrap();
    }
    let stop = Arc::new(AtomicBool::new(false));
    let dir = d.clone();
    let flag = stop.clone();
    let reader = std::thread::spawn(move || {
        let mut reads = 0u32;
        while !flag.load(Ordering::Relaxed) {
            let m = fs::read_to_string(dir.join("metrics")).expect("metrics vanished during a rewrite");
            let s = parse_prom(&m).unwrap_or_else(|e| panic!("reader saw a torn metrics file: {e}"));
            assert!(s.iter().any(|x| x.name == "af_line_stopped"), "metrics lost its first line");
            let j = fs::read_to_string(dir.join("status.json")).expect("status.json vanished");
            serde_json::from_str::<serde_json::Value>(&j).expect("reader saw a torn status.json");
            reads += 1;
        }
        reads
    });
    for n in 0..400u32 {
        t.set_now(n as u64);
        t.set_line_stopped(n % 2 == 0).unwrap();
        t.event_attempt("B-07", n, "green").unwrap();
    }
    stop.store(true, Ordering::Relaxed);
    assert!(reader.join().unwrap() > 0);
    let mut names: Vec<String> =
        fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    assert_eq!(names, ["metrics", "status.json"]);
    let _ = fs::remove_dir_all(&d);
}

// ---------- the controller and the gate use it ----------

#[test]
fn controller_and_gate_depend_on_the_crate() {
    for c in ["controller", "aoc-gate"] {
        let text = fs::read_to_string(root().join(format!("crates/{c}/Cargo.toml"))).unwrap();
        assert!(text.contains("control-tower"), "{c} does not depend on control-tower");
    }
    let ws = fs::read_to_string(root().join("Cargo.toml")).unwrap();
    assert!(ws.contains("crates/control-tower"));
}

// ---------- the status server ----------

fn compose_lines() -> Vec<String> {
    let text = fs::read_to_string(root().join("config/status-compose.yaml")).expect("config/status-compose.yaml");
    text.lines()
        .map(|l| l.split(" #").next().unwrap().trim_end().to_string())
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
        .collect()
}

#[test]
fn status_server_is_pinned_unprivileged_and_read_only() {
    let lines = compose_lines();
    let joined = lines.join("\n");
    let images: Vec<&String> = lines.iter().filter(|l| l.trim_start().starts_with("image:")).collect();
    assert_eq!(images.len(), 1, "one service image");
    let (_, digest) = images[0].split_once("@sha256:").expect("image pinned by digest");
    let digest = digest.trim().trim_matches('"');
    assert_eq!(digest.len(), 64);
    assert!(digest.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')));
    let user = lines.iter().find(|l| l.trim_start().starts_with("user:")).expect("a user: line");
    let u = user.split_once(':').unwrap().1.trim().trim_matches('"');
    assert!(!u.is_empty() && !u.starts_with("0") && !u.starts_with("root"), "runs as root: {u}");
    assert!(joined.contains("9466"), "port 9466");
    for forbidden in ["cap_add", "docker.sock", "env_file", "environment:", "network_mode: host", "pid: host"] {
        assert!(!joined.contains(forbidden), "{forbidden} in the status compose file");
    }
    for l in &lines {
        if l.contains("privileged") {
            assert!(l.contains("false"), "privileged set: {l}");
        }
    }
    let at = lines.iter().position(|l| l.trim_start().starts_with("volumes:")).expect("volumes");
    let indent = |l: &str| l.len() - l.trim_start().len();
    let base = indent(&lines[at]);
    let mounts: Vec<&String> =
        lines[at + 1..].iter().take_while(|l| indent(l) > base).filter(|l| l.trim_start().starts_with("- ")).collect();
    assert_eq!(mounts.len(), 1, "mounts nothing else: {mounts:?}");
    let m = mounts[0].trim().trim_start_matches("- ").trim_matches('"');
    assert!(m.contains("af/status") && m.ends_with(":ro"), "status directory, read-only: {m}");
}

// ---------- the dashboard ----------

fn walk<'a>(v: &'a serde_json::Value, f: &mut dyn FnMut(&'a serde_json::Value)) {
    f(v);
    match v {
        serde_json::Value::Array(a) => a.iter().for_each(|x| walk(x, f)),
        serde_json::Value::Object(o) => o.values().for_each(|x| walk(x, f)),
        _ => {}
    }
}

fn dashboard() -> serde_json::Value {
    let text = fs::read_to_string(root().join("grafana/aoc-factory.json")).expect("grafana/aoc-factory.json");
    serde_json::from_str(&text).expect("dashboard is JSON")
}

fn af_names(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let b = s.as_bytes();
    let mut i = 0;
    while i + 3 <= b.len() {
        let boundary = i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_');
        if boundary && s[i..].starts_with("af_") {
            let end = s[i..].find(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')).map_or(s.len(), |e| i + e);
            out.push(s[i..end].to_string());
            i = end;
        } else {
            i += 1;
        }
    }
    out
}

#[test]
fn dashboard_is_titled_and_has_the_rows() {
    let d = dashboard();
    assert_eq!(d["title"], "AoC Factory");
    let mut rows = Vec::new();
    walk(&d, &mut |v| {
        if v["type"] == "row" {
            rows.push(v["title"].as_str().unwrap_or("").to_lowercase());
        }
    });
    for word in ["line", "calendar", "pipeline", "scoreboard", "spend", "build", "capacity"] {
        assert!(rows.iter().any(|r| r.contains(word)), "no row for {word}: {rows:?}");
    }
}

#[test]
fn dashboard_queries_only_metrics_the_writer_defines() {
    let d = dashboard();
    let mut used = Vec::new();
    walk(&d, &mut |v| {
        if let Some(o) = v.as_object() {
            for k in ["expr", "query", "rawSql"] {
                if let Some(s) = o.get(k).and_then(|x| x.as_str()) {
                    used.extend(af_names(s));
                }
            }
        }
    });
    assert!(!used.is_empty(), "no af_ metric is queried");
    for n in &used {
        assert!(METRIC_NAMES.contains(&n.as_str()), "dashboard queries undefined metric {n}");
    }
    for must in ["af_line_stopped", "af_item_state", "af_stage_seconds", "af_rig_parts", "af_month_spend_usd", "af_last_change_seconds"] {
        assert!(used.iter().any(|u| u == must), "{must} not shown");
    }
}

#[test]
fn dashboard_reads_status_json_and_never_a_log_stream() {
    let d = dashboard();
    let text = d.to_string();
    assert!(text.contains("status.json"), "no panel reads status.json");
    assert!(text.to_lowercase().contains("stale"), "no stale panel");
    walk(&d, &mut |v| {
        if let Some(t) = v["type"].as_str() {
            assert_ne!(t, "logs", "a logs panel");
        }
        if let Some(t) = v["datasource"]["type"].as_str() {
            assert!(!t.to_lowercase().contains("loki"), "a log data source");
        }
    });
    assert!(!text.contains("\"loki\""));
}
