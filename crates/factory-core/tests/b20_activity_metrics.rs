//! Acceptance tests for B-20: the Control Tower's activity metrics, live run counters, backend
//! probes and key spend, and `floor`, `items` and `nights` in `status.json`
//! (docs/plan.md#control-tower). Standard library plus `serde_json`, on top of B-14's API.
//!
//! API fixed by these tests, all in `factory_core`:
//!
//! * `activity` module: `ACTIVITIES: &[(u8, &str)]` (code, word) for codes 0 to 12 in the plan's
//!   table, `code(word) -> Option<u8>`, `word(code) -> Option<&'static str>`,
//!   `is_busy(code: u8) -> bool` (true for 1 to 9).
//! * `StatusWriter::set_metric` also takes `af_activity{component}` (component is `controller`,
//!   `validator`, `gate` or a rig name; the value must be a code of the table, else `Err`),
//!   `af_item_code{kind,item}`, `af_live_turns|tool_calls|tokens|seconds{rig}`, and
//!   `af_backend_up|waiting{backend}` (`anthropic`, `studio-omlx` or `devai-vllm`).
//! * `status::backend_for_model(model: &str) -> Option<&'static str>` and
//!   `status::backend_waiting(runs: &[(&str, &str)], backend: &str) -> u64`, where a run is
//!   `(model, activity word)`.
//! * `StatusWriter::set_station(&mut self, station: &str, code: u8, label: &str) -> Result<(), E>`
//!   writes `<station>_state` (number, 0 to 4) and `<station>_label` into the flat `floor` object
//!   of `status.json`; a label that is not one of the plan's templates is dropped with `Err`.
//!   `set_line_tokens_per_minute(&mut self, line: &str, tpm: f64)` writes `<line>_tpm`.
//! * Label builders in `status`: `floor_label_controller(item: Option<&str>, rerun: u32)`,
//!   `floor_label_rig(rig, harness, model, activity: &str, run: Option<(u64, u64, u64)>)` with
//!   `(turns, tokens, minutes)`, and `floor_label_backend(backend: &str, up: Option<bool>,
//!   waiting: u64, vllm: Option<(u64, u64, f64)>)` with `(running, queued, cache fraction)`.
//! * `FinishedItem { item: String, stages: Vec<(String, f64)>, waiting: f64, wrong_answers: u32 }`
//!   and `StatusWriter::set_items(Vec<FinishedItem>)`: `items` holds the last 30, each as
//!   `{"item", "intake", "suite", "solve", "check", "gate", "submit", "waiting",
//!   "wrong_answers"}` with seconds as numbers (0 for a stage not given).
//! * `Night { night: String, accepted: u32, wrong_answers: u32 }` and
//!   `StatusWriter::set_nights(Vec<Night>)`: `nights` is an array of
//!   `{"night": "2026-12-04", "accepted", "wrong_answers"}`.
//! * `floor`, `items` and `nights` are always present in `status.json` (empty when unset) and
//!   survive a new writer on the same directory.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use factory_core::activity;
use factory_core::status::{
    FinishedItem, Night, STATES, StatusWriter, backend_for_model, backend_waiting, floor_label_backend,
    floor_label_controller, floor_label_rig,
};
use serde_json::Value;

static N: AtomicU32 = AtomicU32::new(0);

fn tmp() -> PathBuf {
    let d = std::env::temp_dir().join(format!("b20-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn status(w: &StatusWriter) -> Value {
    serde_json::from_str(&w.status_json()).unwrap()
}

#[test]
fn the_activity_table_has_the_plans_codes_in_order() {
    let words = [
        "idle", "working", "writing suite", "revising suite", "model", "tools", "checking", "rebuilding",
        "mutating", "submitting", "cooling down", "failed", "stopped",
    ];
    assert_eq!(activity::ACTIVITIES.len(), 13);
    for (i, w) in words.iter().enumerate() {
        assert_eq!(activity::ACTIVITIES[i], (i as u8, *w));
        assert_eq!(activity::code(w), Some(i as u8));
        assert_eq!(activity::word(i as u8), Some(*w));
    }
    assert_eq!(activity::code("napping"), None);
    assert_eq!(activity::word(13), None);
}

#[test]
fn busy_is_codes_1_to_9() {
    for c in 0..=12u8 {
        assert_eq!(activity::is_busy(c), (1..=9).contains(&c), "code {c}");
    }
}

#[test]
fn activity_item_code_live_and_backend_metrics_are_written() {
    let d = tmp();
    let mut w = StatusWriter::new(&d, "dev");
    w.set_clock(1_800_000_000);
    w.set_metric("af_activity", &[("component", "controller")], 1.0).unwrap();
    w.set_metric("af_activity", &[("component", "rig-a")], 5.0).unwrap();
    w.set_metric("af_item_code", &[("kind", "build"), ("item", "B-20")], 3.0).unwrap();
    w.set_metric("af_item_code", &[("kind", "part"), ("item", "day-05-part-1")], 7.0).unwrap();
    w.set_metric("af_live_turns", &[("rig", "rig-a")], 4.0).unwrap();
    w.set_metric("af_live_tool_calls", &[("rig", "rig-a")], 9.0).unwrap();
    w.set_metric("af_live_tokens", &[("rig", "rig-a")], 1234.0).unwrap();
    w.set_metric("af_live_seconds", &[("rig", "rig-a")], 61.0).unwrap();
    w.set_metric("af_backend_up", &[("backend", "studio-omlx")], 1.0).unwrap();
    w.set_metric("af_backend_waiting", &[("backend", "devai-vllm")], 2.0).unwrap();
    let m = w.metrics_text();
    for line in [
        "af_activity{component=\"controller\"} 1",
        "af_activity{component=\"rig-a\"} 5",
        "af_item_code{kind=\"build\",item=\"B-20\"} 3",
        "af_item_code{kind=\"part\",item=\"day-05-part-1\"} 7",
        "af_live_turns{rig=\"rig-a\"} 4",
        "af_live_tool_calls{rig=\"rig-a\"} 9",
        "af_live_tokens{rig=\"rig-a\"} 1234",
        "af_live_seconds{rig=\"rig-a\"} 61",
        "af_backend_up{backend=\"studio-omlx\"} 1",
        "af_backend_waiting{backend=\"devai-vllm\"} 2",
    ] {
        assert!(m.lines().any(|l| l == line), "missing {line}\n{m}");
    }
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn values_and_labels_that_fail_their_patterns_are_dropped() {
    let d = tmp();
    let mut w = StatusWriter::new(&d, "dev");
    assert!(w.set_metric("af_activity", &[("component", "controller")], 13.0).is_err());
    assert!(w.set_metric("af_activity", &[("component", "controller")], -1.0).is_err());
    assert!(w.set_metric("af_activity", &[("component", "Not A Rig!")], 1.0).is_err());
    assert!(w.set_metric("af_backend_up", &[("backend", "api.anthropic.com")], 1.0).is_err());
    assert!(w.set_metric("af_item_code", &[("kind", "build"), ("item", "day-05-part-1")], 1.0).is_err());
    assert!(w.set_metric("af_item_code", &[("kind", "part"), ("item", "B-20")], 1.0).is_err());
    assert!(w.set_metric("af_live_turns", &[("rig", "rig a")], 1.0).is_err());
    let m = w.metrics_text();
    for n in ["af_activity", "af_backend_up", "af_item_code", "af_live_turns"] {
        assert!(!m.contains(n), "{n} written\n{m}");
    }
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn backends_come_from_the_model() {
    assert_eq!(backend_for_model("claude-opus-5-5"), Some("anthropic"));
    assert_eq!(backend_for_model("claude-sonnet-5-5"), Some("anthropic"));
    assert_eq!(backend_for_model("coder"), Some("studio-omlx"));
    assert_eq!(backend_for_model("workhorse"), Some("devai-vllm"));
    assert_eq!(backend_for_model("gpt-9"), None);
    assert_eq!(backend_for_model(""), None);
}

#[test]
fn backend_waiting_counts_runs_in_the_model_activity_on_that_backend() {
    let runs = [
        ("claude-opus-5-5", "model"),
        ("claude-opus-5-5", "tools"),
        ("coder", "model"),
        ("coder", "model"),
        ("workhorse", "tools"),
        ("claude-sonnet-5-5", "model"),
    ];
    assert_eq!(backend_waiting(&runs, "anthropic"), 2);
    assert_eq!(backend_waiting(&runs, "studio-omlx"), 2);
    assert_eq!(backend_waiting(&runs, "devai-vllm"), 0);
    assert_eq!(backend_waiting(&[], "anthropic"), 0);
}

#[test]
fn floor_labels_follow_their_templates() {
    assert_eq!(floor_label_controller(None, 0), "Controller · dev · idle");
    assert_eq!(floor_label_controller(Some("B-20"), 0), "Controller · dev · B-20");
    assert_eq!(floor_label_controller(Some("B-20"), 2), "Controller · dev · B-20, rerun 2");
    assert_eq!(floor_label_controller(Some("not an item"), 0), "Controller");

    let idle = floor_label_rig("rig-a", "claude-code", "claude-opus-5-5", "model", None);
    assert!(idle.to_lowercase().starts_with("rig-a · claude-code · claude-opus-5-5 · model"), "{idle}");
    assert!(!idle.contains("turns"), "{idle}");
    let busy = floor_label_rig("rig-a", "claude-code", "claude-opus-5-5", "tools", Some((7, 9000, 3)));
    assert!(busy.ends_with(" · claude-code · claude-opus-5-5 · tools · 7 turns · 9k tok · 3 min"), "{busy}");
    assert_eq!(floor_label_rig("rig-a", "claude code!", "x", "tools", None), "rig-a");

    assert_eq!(floor_label_backend("anthropic", None, 2, None), "anthropic · 2 waiting");
    assert_eq!(floor_label_backend("studio-omlx", Some(true), 1, None), "studio-omlx · up · 1 waiting");
    assert_eq!(floor_label_backend("studio-omlx", Some(false), 0, None), "studio-omlx · down · 0 waiting");
    assert_eq!(
        floor_label_backend("devai-vllm", Some(true), 1, Some((2, 3, 0.5))),
        "devai-vllm · up · 1 waiting · 2 running · 3 queued · cache 50%"
    );
}

#[test]
fn the_floor_is_one_flat_object_of_state_codes_labels_and_rates() {
    let d = tmp();
    let mut w = StatusWriter::new(&d, "dev");
    w.set_clock(1_800_000_000);
    assert_eq!(status(&w)["floor"], serde_json::json!({}), "floor is present before any station is set");
    w.set_station("controller", 1, &floor_label_controller(Some("B-20"), 0)).unwrap();
    w.set_station("thread", 0, "Issue thread · 3 open").unwrap();
    w.set_station("proxy", 2, "LiteLLM proxy · 2 runs · $1.5 of $100").unwrap();
    w.set_line_tokens_per_minute("rig-a", 1200.0).unwrap();
    w.set_line_tokens_per_minute("devai-vllm", 300.0).unwrap();
    let f = status(&w)["floor"].clone();
    assert_eq!(f["controller_state"], 1);
    assert_eq!(f["controller_label"], "Controller · dev · B-20");
    assert_eq!(f["thread_state"], 0);
    assert_eq!(f["thread_label"], "Issue thread · 3 open");
    assert_eq!(f["proxy_state"], 2);
    assert_eq!(f["rig-a_tpm"], 1200.0);
    assert_eq!(f["devai-vllm_tpm"], 300.0);
    assert!(f.as_object().unwrap().values().all(|v| !v.is_object() && !v.is_array()), "flat: {f}");
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn a_floor_entry_that_fails_its_pattern_is_dropped() {
    let d = tmp();
    let mut w = StatusWriter::new(&d, "dev");
    w.set_station("thread", 0, "Issue thread · 3 open").unwrap();
    assert!(w.set_station("thread", 0, "The answer is 48151623420").is_err());
    assert!(w.set_station("thread", 5, "Issue thread · 3 open").is_err());
    assert!(w.set_station("not a station", 0, "Issue thread · 3 open").is_err());
    assert!(w.set_line_tokens_per_minute("rig a", 1.0).is_err());
    assert!(w.set_line_tokens_per_minute("rig-a", f64::NAN).is_err());
    let text = w.status_json();
    assert!(!text.contains("48151623420") && !text.contains("not a station") && !text.contains("rig a"), "{text}");
    assert_eq!(status(&w)["floor"]["thread_label"], "Issue thread · 3 open", "earlier entry stays");
    let _ = fs::remove_dir_all(&d);
}

fn item(id: &str, wrong: u32) -> FinishedItem {
    FinishedItem {
        item: id.into(),
        stages: vec![("intake".into(), 5.0), ("solve".into(), 600.0), ("gate".into(), 30.0)],
        waiting: 120.5,
        wrong_answers: wrong,
    }
}

#[test]
fn items_hold_each_finished_items_stage_seconds_waiting_and_wrong_answers() {
    let d = tmp();
    let mut w = StatusWriter::new(&d, "dev");
    assert_eq!(status(&w)["items"], serde_json::json!([]));
    w.set_items(vec![item("B-07", 0), item("day-05-part-1", 2)]).unwrap();
    let items = status(&w)["items"].clone();
    let a = &items[0];
    assert_eq!(a["item"], "B-07");
    for (k, v) in [("intake", 5.0), ("suite", 0.0), ("solve", 600.0), ("check", 0.0), ("gate", 30.0), ("submit", 0.0), ("waiting", 120.5)] {
        assert_eq!(a[k].as_f64(), Some(v), "{k}");
    }
    assert_eq!(a["wrong_answers"], 0);
    assert_eq!(items[1]["item"], "day-05-part-1");
    assert_eq!(items[1]["wrong_answers"], 2);
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn items_keep_the_last_30_and_drop_invalid_ones() {
    let d = tmp();
    let mut w = StatusWriter::new(&d, "dev");
    let many: Vec<FinishedItem> = (1..=40).map(|n| item(&format!("B-{n:02}"), 0)).collect();
    w.set_items(many).unwrap();
    let items = status(&w)["items"].clone();
    let items = items.as_array().unwrap();
    assert_eq!(items.len(), 30);
    assert_eq!(items[0]["item"], "B-11");
    assert_eq!(items[29]["item"], "B-40");
    assert!(w.set_items(vec![item("B-07", 0), item("the answer", 0)]).is_err());
    assert!(!w.status_json().contains("the answer"));
    let mut bad = item("B-08", 0);
    bad.stages.push(("brooding".into(), 1.0));
    assert!(w.set_items(vec![bad]).is_err());
    assert!(!w.status_json().contains("brooding"));
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn nights_count_accepted_parts_and_wrong_answers() {
    let d = tmp();
    let mut w = StatusWriter::new(&d, "hasami");
    assert_eq!(status(&w)["nights"], serde_json::json!([]));
    w.set_nights(vec![
        Night { night: "2026-12-04".into(), accepted: 2, wrong_answers: 1 },
        Night { night: "2026-12-05".into(), accepted: 1, wrong_answers: 0 },
    ])
    .unwrap();
    let n = status(&w)["nights"].clone();
    assert_eq!(n[0], serde_json::json!({"night": "2026-12-04", "accepted": 2, "wrong_answers": 1}));
    assert_eq!(n[1]["night"], "2026-12-05");
    assert!(w.set_nights(vec![Night { night: "last tuesday".into(), accepted: 1, wrong_answers: 0 }]).is_err());
    assert!(!w.status_json().contains("last tuesday"));
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn floor_items_and_nights_survive_a_new_writer() {
    let d = tmp();
    let mut w = StatusWriter::new(&d, "dev");
    w.set_clock(1_800_000_000);
    w.set_station("thread", 0, "Issue thread · 3 open").unwrap();
    w.set_line_tokens_per_minute("rig-a", 10.0).unwrap();
    w.set_items(vec![item("B-07", 1)]).unwrap();
    w.set_nights(vec![Night { night: "2026-12-04".into(), accepted: 2, wrong_answers: 1 }]).unwrap();
    w.set_metric("af_activity", &[("component", "controller")], 0.0).unwrap();
    let (s, m) = (w.status_json(), w.metrics_text());
    drop(w);
    let w = StatusWriter::new(&d, "dev");
    assert_eq!(w.status_json(), s);
    assert_eq!(w.metrics_text(), m);
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn the_item_code_is_the_states_position() {
    assert_eq!(STATES.iter().position(|s| *s == "gate"), Some(5));
    assert_eq!(STATES.iter().position(|s| *s == "rejected"), Some(8));
}
