//! Acceptance tests for B-14: the Control Tower (docs/plan.md#control-tower).
//! Standard library plus `serde_json`, on top of the API of the earlier `b*` tests.
//!
//! The writers on both hosts share one module, `factory_core::status`, so the controller and the
//! gate emit the same allowlisted files. API fixed by these tests:
//!
//! * `StatusWriter::new(dir: &Path, host: &str) -> StatusWriter`. `dir` is `~/af/status/` and is
//!   created if missing. `host` is `dev` or `hasami`. `StatusWriter` is `Send`. It writes
//!   `metrics` and `status.json` into `dir`, and rewrites both after every successful call of
//!   a method below that changes state, through a temporary file and a rename, so `dir` holds
//!   no other file once a call returns.
//! * `set_clock(&mut self, unix_seconds: u64)` fixes the time the writer uses for
//!   `af_last_change_seconds` and for event times, so tests are deterministic.
//! * `set_metric(&mut self, name: &str, labels: &[(&str, &str)], value: f64) -> Result<(), E>`
//!   sets one sample. A sample whose name is not in the plan's list, or has a label key the
//!   metric does not define, or a label value that fails its pattern, is dropped: it is never
//!   written, and the call returns `Err` (earlier samples stay). `E` implements `Debug`.
//!   A valid call replaces the sample with the same name and labels. The writer itself
//!   maintains `af_line_stopped{host}` and `af_last_change_seconds{host}` for its own host.
//! * `set_queue(&mut self, items: Vec<QueueItem>) -> Result<(), E>` where
//!   `QueueItem { item: String, state: String, depends_on: Vec<String>, attempt: u32,
//!   verdict: Option<String> }` (pub fields, `Debug + Clone`). An item whose id, state, dependency
//!   or verdict fails its pattern is dropped (and the call is `Err`).
//! * `push_event(&mut self, e: Event) -> Result<(), E>` where `Event` is an enum with
//!   `BuildAttempt { id: String, attempt: u32, verdict: String }`, rendered `B-07 attempt 1: green`,
//!   and `RigPassedSuite { day: u8, part: u8, rig: String }`, rendered
//!   `day 5 part 1: rig-a passed the suite`. An event with an invalid field is dropped (and `Err`).
//! * `status.json` is an object `{"host": .., "queue": [{"item", "state", "depends_on", "attempt",
//!   "verdict"}], "events": [{"time": <unix seconds>, "text": ..}]}`, with the last 50 events,
//!   oldest first. `verdict` is a string or null.
//! * `metrics_text(&self) -> String` and `status_json(&self) -> String` return what is on disk.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use factory_core::status::{Event, QueueItem, StatusWriter};

static N: AtomicU32 = AtomicU32::new(0);

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("b14-{}-{}-{name}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

const METRICS: &[&str] = &[
    "af_line_stopped", "af_last_change_seconds", "af_item_state", "af_stage_seconds", "af_run_active",
    "af_run_turns", "af_run_tool_calls", "af_run_tokens", "af_rig_parts", "af_rig_cost_usd",
    "af_rig_wrong_submissions", "af_key_spend_usd", "af_key_budget_usd", "af_month_spend_usd",
    "af_month_cap_usd", "af_stars", "af_job_last_run",
    // B-20 (plan, Control Tower): the activity, item-code, live-run and backend metrics.
    "af_item_code", "af_activity", "af_live_turns", "af_live_tool_calls", "af_live_tokens",
    "af_live_seconds", "af_backend_up", "af_backend_waiting",
];

const ANSWER: &str = "48151623420";
const PUZZLE: &[&str] = &[
    "--- Day 5: Hypothetical Lanterns ---",
    "The elves hand you a ledger of lanterns and ask how many glow twice",
    "Each lantern has a colour and a number; sum the numbers of the odd ones",
];

struct Sample {
    name: String,
    labels: Vec<(String, String)>,
    value: f64,
}

/// A strict reader of Prometheus text format: comments, blank lines and `name{k="v",..} value`.
fn parse_prom(text: &str) -> Vec<Sample> {
    assert!(text.is_empty() || text.ends_with('\n'), "metrics file must end with a newline");
    let mut out = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let (head, value) = line.rsplit_once(' ').unwrap_or_else(|| panic!("no value: {line:?}"));
        let value: f64 = value.parse().unwrap_or_else(|_| panic!("bad value: {line:?}"));
        let (name, labels) = match head.split_once('{') {
            None => (head.to_string(), vec![]),
            Some((n, rest)) => {
                let inner = rest.strip_suffix('}').unwrap_or_else(|| panic!("unclosed labels: {line:?}"));
                let mut ls = vec![];
                if !inner.is_empty() {
                    for pair in inner.split("\",") {
                        let pair = pair.strip_suffix('"').unwrap_or(pair);
                        let (k, v) = pair.split_once("=\"").unwrap_or_else(|| panic!("bad label: {line:?}"));
                        assert!(!k.is_empty() && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'), "{line:?}");
                        ls.push((k.to_string(), v.to_string()));
                    }
                }
                (n.to_string(), ls)
            }
        };
        assert!(
            !name.is_empty()
                && !name.as_bytes()[0].is_ascii_digit()
                && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b':'),
            "bad metric name: {line:?}"
        );
        out.push(Sample { name, labels, value });
    }
    out
}

fn find<'a>(s: &'a [Sample], name: &str, labels: &[(&str, &str)]) -> Option<&'a Sample> {
    s.iter().find(|x| {
        x.name == name && labels.iter().all(|(k, v)| x.labels.iter().any(|(a, b)| a == k && b == v))
    })
}

fn writer(name: &str, host: &str) -> (StatusWriter, PathBuf) {
    let d = tmp(name);
    (StatusWriter::new(&d, host), d)
}

fn metrics(d: &Path) -> Vec<Sample> {
    parse_prom(&fs::read_to_string(d.join("metrics")).expect("metrics file"))
}

fn status(d: &Path) -> serde_json::Value {
    serde_json::from_str(&fs::read_to_string(d.join("status.json")).expect("status.json")).expect("status.json parses")
}

fn fill(w: &mut StatusWriter) {
    w.set_clock(1_800_000_000);
    w.set_metric("af_item_state", &[("kind", "build"), ("item", "B-07"), ("state", "solving")], 1.0).unwrap();
    w.set_metric("af_item_state", &[("kind", "part"), ("item", "day-05-part-1"), ("state", "checking")], 1.0).unwrap();
    w.set_metric("af_stage_seconds", &[("item", "day-05-part-1"), ("stage", "suite")], 41.5).unwrap();
    w.set_metric(
        "af_run_active",
        &[("item", "day-05-part-1"), ("rig", "rig-a"), ("harness", "claude-code"), ("model", "opus-5.5")],
        1.0,
    )
    .unwrap();
    w.set_metric("af_run_turns", &[], 12.0).unwrap();
    w.set_metric("af_run_tokens", &[("type", "output")], 3400.0).unwrap();
    w.set_metric("af_rig_parts", &[("rig", "rig-a"), ("result", "accepted")], 3.0).unwrap();
    w.set_metric("af_rig_cost_usd", &[("rig", "rig-a"), ("item", "day-05-part-1")], 0.62).unwrap();
    w.set_metric("af_rig_wrong_submissions", &[("rig", "rig-a")], 1.0).unwrap();
    w.set_metric("af_month_spend_usd", &[], 12.25).unwrap();
    w.set_metric("af_month_cap_usd", &[], 100.0).unwrap();
    w.set_metric("af_stars", &[], 7.0).unwrap();
    w.set_queue(vec![
        QueueItem {
            item: "B-07".into(),
            state: "solving".into(),
            depends_on: vec!["B-03".into(), "B-04".into()],
            attempt: 2,
            verdict: Some("rejected".into()),
        },
        QueueItem { item: "day-05-part-1".into(), state: "checking".into(), depends_on: vec![], attempt: 1, verdict: None },
    ])
    .unwrap();
    w.push_event(Event::BuildAttempt { id: "B-07".into(), attempt: 1, verdict: "green".into() }).unwrap();
    w.push_event(Event::RigPassedSuite { day: 5, part: 1, rig: "rig-a".into() }).unwrap();
}

#[test]
fn writes_metrics_in_prometheus_text_format() {
    let (mut w, d) = writer("prom", "dev");
    fill(&mut w);
    let s = metrics(&d);
    assert_eq!(find(&s, "af_stage_seconds", &[("item", "day-05-part-1"), ("stage", "suite")]).unwrap().value, 41.5);
    assert_eq!(find(&s, "af_item_state", &[("kind", "build"), ("item", "B-07"), ("state", "solving")]).unwrap().value, 1.0);
    assert_eq!(find(&s, "af_month_cap_usd", &[]).unwrap().value, 100.0);
    assert_eq!(find(&s, "af_run_tokens", &[("type", "output")]).unwrap().value, 3400.0);
    assert_eq!(w.metrics_text(), fs::read_to_string(d.join("metrics")).unwrap());
    assert_eq!(w.status_json(), fs::read_to_string(d.join("status.json")).unwrap());
}

#[test]
fn the_writer_keeps_the_line_and_last_change_for_its_host() {
    let (mut w, d) = writer("line", "hasami");
    w.set_clock(1_800_000_123);
    w.set_metric("af_stars", &[], 1.0).unwrap();
    let s = metrics(&d);
    assert_eq!(find(&s, "af_last_change_seconds", &[("host", "hasami")]).unwrap().value, 1_800_000_123.0);
    assert!(find(&s, "af_line_stopped", &[("host", "hasami")]).is_some());
    assert!(s.iter().all(|x| x.name != "af_last_change_seconds" || x.labels == [("host".to_string(), "hasami".to_string())]));
    w.set_clock(1_800_000_200);
    w.set_metric("af_stars", &[], 2.0).unwrap();
    let s = metrics(&d);
    assert_eq!(find(&s, "af_last_change_seconds", &[("host", "hasami")]).unwrap().value, 1_800_000_200.0);
    assert_eq!(find(&s, "af_stars", &[]).unwrap().value, 2.0);
    assert_eq!(s.iter().filter(|x| x.name == "af_stars").count(), 1, "a sample is replaced, not repeated");
}

#[test]
fn only_the_plans_metrics_and_labels_appear() {
    let (mut w, d) = writer("allow", "dev");
    fill(&mut w);
    assert!(w.set_metric("af_secret", &[], 1.0).is_err());
    assert!(w.set_metric("af_rig_parts", &[("rig", "rig-a"), ("result", "accepted"), ("answer", "5")], 1.0).is_err());
    assert!(w.set_metric("af_stars", &[("title", "Lanterns")], 1.0).is_err());
    let s = metrics(&d);
    let allowed: HashSet<&str> = METRICS.iter().copied().collect();
    for x in &s {
        assert!(allowed.contains(x.name.as_str()), "unlisted metric {}", x.name);
        for (k, _) in &x.labels {
            assert!(
                ["host", "kind", "item", "state", "stage", "rig", "harness", "model", "type", "result", "key", "job", "outcome", "component", "backend"]
                    .contains(&k.as_str()),
                "label {k}"
            );
        }
    }
    assert!(!s.iter().any(|x| x.name == "af_secret"));
}

#[test]
fn a_label_value_that_fails_its_pattern_is_dropped() {
    let (mut w, d) = writer("drop", "dev");
    fill(&mut w);
    let bad: &[(&str, &[(&str, &str)])] = &[
        ("af_item_state", &[("kind", "build"), ("item", "B-7"), ("state", "solving")]),
        ("af_item_state", &[("kind", "build"), ("item", "B-08"), ("state", "bogus")]),
        ("af_item_state", &[("kind", "story"), ("item", "B-08"), ("state", "gate")]),
        ("af_item_state", &[("kind", "part"), ("item", "day-5-part-1"), ("state", "gate")]),
        ("af_stage_seconds", &[("item", "B-08"), ("stage", "lunch")]),
        ("af_rig_cost_usd", &[("rig", "Rig A"), ("item", "B-08")]),
        ("af_rig_parts", &[("rig", "rig-a"), ("result", "48151623420")]),
        ("af_rig_wrong_submissions", &[("rig", "48151623420")]),
        ("af_run_active", &[("item", "B-08"), ("rig", "rig-a"), ("harness", "claude code\"}\nx 1"), ("model", "opus-5.5")]),
        ("af_run_active", &[("item", "B-08"), ("rig", "rig-a"), ("harness", "pi"), ("model", "The elves hand you a ledger")]),
    ];
    for (name, labels) in bad {
        assert!(w.set_metric(name, labels, 1.0).is_err(), "{name} {labels:?}");
    }
    let text = fs::read_to_string(d.join("metrics")).unwrap();
    for needle in ["B-7", "B-08", "bogus", "story", "day-5", "lunch", "Rig A", "48151623420", "claude code", "elves"] {
        assert!(!text.contains(needle), "{needle} was written");
    }
    let s = parse_prom(&text);
    assert!(find(&s, "af_item_state", &[("item", "B-07"), ("state", "solving")]).is_some(), "valid samples stay");
}

#[test]
fn no_file_holds_an_answer_or_a_line_of_the_puzzle() {
    let (mut w, d) = writer("leak", "dev");
    fill(&mut w);
    // The fixture puzzle: the writer is offered its lines and the answer in every slot.
    let fixture = tmp("fixture").join("puzzle.md");
    fs::write(&fixture, format!("{}\n\nYour answer is {ANSWER}\n", PUZZLE.join("\n"))).unwrap();
    let lines: Vec<String> = fs::read_to_string(&fixture).unwrap().lines().filter(|l| !l.is_empty()).map(String::from).collect();
    for l in lines.iter().map(String::as_str).chain([ANSWER]) {
        let _ = w.set_metric("af_item_state", &[("kind", "build"), ("item", l), ("state", "gate")], 1.0);
        let _ = w.set_metric("af_rig_parts", &[("rig", l), ("result", "accepted")], 1.0);
        let _ = w.set_metric("af_run_active", &[("item", l), ("rig", l), ("harness", l), ("model", l)], 1.0);
        let _ = w.set_metric("af_job_last_run", &[("job", l), ("outcome", l)], 1.0);
        let _ = w.set_metric("af_key_spend_usd", &[("key", l)], 1.0);
        let _ = w.push_event(Event::BuildAttempt { id: l.into(), attempt: 1, verdict: l.into() });
        let _ = w.push_event(Event::RigPassedSuite { day: 5, part: 1, rig: l.into() });
        let _ = w.set_queue(vec![QueueItem {
            item: l.into(),
            state: l.into(),
            depends_on: vec![l.into()],
            attempt: 1,
            verdict: Some(l.into()),
        }]);
    }
    for f in ["metrics", "status.json"] {
        let text = fs::read_to_string(d.join(f)).unwrap();
        assert!(!text.contains(ANSWER), "{f} holds the answer");
        assert!(!text.to_lowercase().contains("answer"), "{f} has an answer field");
        for l in &lines {
            assert!(!text.contains(l.as_str()), "{f} holds a puzzle line");
        }
    }
}

#[test]
fn status_json_holds_the_queue_and_template_events() {
    let (mut w, d) = writer("json", "dev");
    fill(&mut w);
    let v = status(&d);
    assert_eq!(v["host"], "dev");
    let q = v["queue"].as_array().unwrap();
    assert_eq!(q.len(), 2);
    assert_eq!(q[0]["item"], "B-07");
    assert_eq!(q[0]["state"], "solving");
    assert_eq!(q[0]["depends_on"], serde_json::json!(["B-03", "B-04"]));
    assert_eq!(q[0]["attempt"], 2);
    assert_eq!(q[0]["verdict"], "rejected");
    assert!(q[1]["verdict"].is_null());
    for item in q {
        let mut keys: Vec<&str> = item.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort();
        assert_eq!(keys, ["attempt", "depends_on", "item", "state", "verdict"]);
    }
    let e = v["events"].as_array().unwrap();
    assert_eq!(e.len(), 2);
    assert_eq!(e[0]["text"], "B-07 attempt 1: green");
    assert_eq!(e[1]["text"], "day 5 part 1: rig-a passed the suite");
    assert_eq!(e[0]["time"], 1_800_000_000u64);
}

#[test]
fn an_invalid_queue_item_or_event_is_dropped() {
    let (mut w, d) = writer("badjson", "dev");
    fill(&mut w);
    let bad_item = QueueItem { item: "B-7".into(), state: "solving".into(), depends_on: vec![], attempt: 1, verdict: None };
    let bad_state = QueueItem { item: "B-09".into(), state: "thinking hard".into(), depends_on: vec![], attempt: 1, verdict: None };
    let bad_dep = QueueItem { item: "B-10".into(), state: "waiting".into(), depends_on: vec!["see the spec".into()], attempt: 1, verdict: None };
    let bad_verdict = QueueItem { item: "B-11".into(), state: "waiting".into(), depends_on: vec![], attempt: 1, verdict: Some("the tests said no".into()) };
    for b in [bad_item, bad_state, bad_dep, bad_verdict] {
        assert!(w.set_queue(vec![b]).is_err());
    }
    assert!(w.push_event(Event::BuildAttempt { id: "B-7".into(), attempt: 1, verdict: "green".into() }).is_err());
    assert!(w.push_event(Event::BuildAttempt { id: "B-07".into(), attempt: 1, verdict: "the tests said no".into() }).is_err());
    assert!(w.push_event(Event::RigPassedSuite { day: 5, part: 1, rig: "Rig A".into() }).is_err());
    assert!(w.push_event(Event::RigPassedSuite { day: 26, part: 1, rig: "rig-a".into() }).is_err());
    assert!(w.push_event(Event::RigPassedSuite { day: 5, part: 3, rig: "rig-a".into() }).is_err());
    let text = fs::read_to_string(d.join("status.json")).unwrap();
    for needle in ["B-7", "B-09", "B-10", "B-11", "thinking", "see the spec", "tests said no", "Rig A", "day 26", "part 3"] {
        assert!(!text.contains(needle), "{needle} was written");
    }
    let v = status(&d);
    assert_eq!(v["events"].as_array().unwrap().len(), 2);
}

#[test]
fn every_event_matches_a_template_and_the_last_50_stay() {
    let (mut w, d) = writer("events", "dev");
    for i in 0..60u32 {
        w.set_clock(1_800_000_000 + u64::from(i));
        w.push_event(Event::BuildAttempt { id: "B-07".into(), attempt: i + 1, verdict: "green".into() }).unwrap();
    }
    let v = status(&d);
    let e = v["events"].as_array().unwrap();
    assert_eq!(e.len(), 50);
    assert_eq!(e[0]["text"], "B-07 attempt 11: green");
    assert_eq!(e[49]["text"], "B-07 attempt 60: green");
    for ev in e {
        let t = ev["text"].as_str().unwrap();
        let words: Vec<&str> = t.split(' ').collect();
        assert_eq!(words.len(), 4, "{t}");
        assert!(words[0] == "B-07" && words[1] == "attempt" && words[2].trim_end_matches(':').parse::<u32>().is_ok() && words[3] == "green", "{t}");
        assert!(t.starts_with("B-07 attempt ") && t.ends_with(": green"), "{t}");
    }
}

#[test]
fn a_rewrite_is_atomic_so_a_reader_never_sees_half_a_file() {
    let (mut w, d) = writer("atomic", "dev");
    fill(&mut w);
    let dir = d.clone();
    let reader = std::thread::spawn(move || {
        let mut reads = 0u32;
        while reads < 20_000 {
            for f in ["metrics", "status.json"] {
                let text = fs::read_to_string(dir.join(f)).unwrap_or_else(|e| panic!("{f} vanished mid-rewrite: {e}"));
                if f == "metrics" {
                    let s = parse_prom(&text);
                    assert!(find(&s, "af_stars", &[]).is_some() && find(&s, "af_month_cap_usd", &[]).is_some(), "partial metrics");
                } else {
                    serde_json::from_str::<serde_json::Value>(&text).expect("partial status.json");
                }
            }
            reads += 1;
            if dir.join("done").exists() {
                break;
            }
        }
    });
    for i in 0..400 {
        w.set_clock(1_800_000_000 + i);
        w.set_metric("af_stars", &[], (i % 50) as f64).unwrap();
        w.push_event(Event::BuildAttempt { id: "B-07".into(), attempt: (i % 9) as u32 + 1, verdict: "green".into() }).unwrap();
    }
    fs::write(d.join("done"), "").unwrap();
    reader.join().unwrap();
    fs::remove_file(d.join("done")).unwrap();
    let mut names: Vec<String> = fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    assert_eq!(names, ["metrics", "status.json"], "no temporary file is left behind");
}

#[test]
fn the_status_server_compose_file_is_locked_down() {
    let text = fs::read_to_string(root().join("config/status-compose.yaml")).expect("config/status-compose.yaml");
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.starts_with('#')).collect();
    assert!(lines.iter().any(|l| l.contains("9466")), "port 9466");
    let image = lines.iter().find_map(|l| l.strip_prefix("image:")).expect("an image").trim();
    let digest = image.split("@sha256:").nth(1).expect("image pinned by digest");
    assert!(digest.len() == 64 && digest.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')), "full sha256 digest");
    let user = lines.iter().find_map(|l| l.strip_prefix("user:")).expect("a non-root user").trim().trim_matches('"').trim_matches('\'');
    let uid = user.split(':').next().unwrap();
    assert!(!uid.is_empty() && uid != "0" && uid != "root", "user {user}");
    assert!(!lines.iter().any(|l| l.replace(' ', "").starts_with("privileged:true")), "privileged: true");
    assert!(!lines.iter().any(|l| l.starts_with("cap_add")), "no added capabilities");
    assert!(!lines.iter().any(|l| l.starts_with("env_file") || l.starts_with("environment")), "no credentials");
    let mounts: Vec<&&str> = lines.iter().filter(|l| l.starts_with("- ") && l.contains(':') && l.contains('/') && !l.contains("9466")).collect();
    assert_eq!(mounts.len(), 1, "mounts exactly one thing: {mounts:?}");
    assert!(mounts[0].contains("af/status") && mounts[0].ends_with(":ro"), "status directory, read-only: {}", mounts[0]);
    assert!(!text.contains("docker.sock"));
}

fn collect(v: &serde_json::Value, key: &str, out: &mut Vec<String>) {
    match v {
        serde_json::Value::Object(m) => {
            for (k, x) in m {
                if k == key {
                    if let Some(s) = x.as_str() {
                        out.push(s.to_string());
                    }
                }
                collect(x, key, out);
            }
        }
        serde_json::Value::Array(a) => a.iter().for_each(|x| collect(x, key, out)),
        _ => {}
    }
}

#[test]
fn the_dashboard_queries_only_metrics_the_writer_defines() {
    let text = fs::read_to_string(root().join("grafana/aoc-factory.json")).expect("grafana/aoc-factory.json");
    let v: serde_json::Value = serde_json::from_str(&text).expect("dashboard is JSON");
    assert_eq!(v["title"], "AoC Factory");
    let mut exprs = vec![];
    collect(&v, "expr", &mut exprs);
    assert!(!exprs.is_empty(), "the dashboard has Prometheus queries");
    let defined: HashSet<&str> = METRICS.iter().copied().collect();
    let mut used = HashSet::new();
    for e in &exprs {
        let b = e.as_bytes();
        let mut i = 0;
        while i < b.len() {
            let start = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] == b':') {
                i += 1;
            }
            let tok = &e[start..i];
            if tok.starts_with("af_") {
                assert!(defined.contains(tok), "query {e:?} uses undefined metric {tok}");
                used.insert(tok.to_string());
            }
            if i == start {
                i += 1;
            }
        }
    }
    for m in ["af_line_stopped", "af_item_state", "af_stage_seconds", "af_rig_parts", "af_key_spend_usd", "af_month_cap_usd", "af_last_change_seconds"] {
        assert!(used.contains(m), "no panel queries {m}");
    }
}

#[test]
fn the_dashboard_has_the_rows_reads_status_json_and_no_log_panel() {
    let text = fs::read_to_string(root().join("grafana/aoc-factory.json")).expect("grafana/aoc-factory.json");
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    let mut types = vec![];
    collect(&v, "type", &mut types);
    assert!(!types.iter().any(|t| t == "logs" || t == "loki"), "a log panel or log data source: {types:?}");
    let lower = text.to_lowercase();
    assert!(!lower.contains("loki") && !lower.contains("\"logs\""));
    let mut titles = vec![];
    collect(&v, "title", &mut titles);
    let titles: Vec<String> = titles.iter().map(|t| t.to_lowercase()).collect();
    for row in ["line", "calendar", "pipeline", "scoreboard", "spend", "build", "capacity"] {
        assert!(titles.iter().any(|t| t.contains(row)), "no row or panel titled for {row}");
    }
    assert!(text.contains("status.json"), "Infinity reads status.json");
    assert!(lower.contains("infinity"), "Infinity data source");
    assert!(lower.contains("stale"), "a stale indicator");
    assert!(text.contains("120"), "stale after two minutes");
}
