//! Acceptance tests for B-20, controller side (docs/plan.md#control-tower): the activity metrics
//! on every pass, a run's live counters rewritten as its events arrive, and the backend probes.
//! Standard library only.
//!
//! API fixed by these tests:
//!
//! * `controller::tower::idle_pass(home: &Path, rigs: &[&str])` writes `home/status` for an idle
//!   pass: `af_activity` for `controller`, `validator` and each rig, all 0 (all 12 when
//!   `home/STOP` exists), and a `floor` with `controller_state` and `controller_label`.
//! * `BuildTower::state` also writes `af_item_code{kind="build",item}`, the state's position in
//!   `factory_core::status::STATES`.
//! * `BuildTower::live_start(&mut self, rig: &str, now: u64)`, then
//!   `live_event(&mut self, rig: &str, line: &str, now: u64)` per stream line (Claude Code's
//!   stream-json), then `live_end(&mut self, rig: &str)`. While live, `af_live_turns`,
//!   `af_live_tool_calls`, `af_live_tokens` and `af_live_seconds` (now minus the start) and
//!   `af_activity{component=<rig>}` are written. Events always count, but the files are rewritten
//!   at most once every 5 seconds of `now`, the first write at `live_start`. `live_end` writes at
//!   once, drops the rig's `af_live_*` samples and sets its activity to idle.
//! * `controller::probe`: `parse_vllm_metrics(text: &str) -> Option<VllmStats>` with
//!   `VllmStats { running: u64, waiting: u64, kv_cache_usage: f64 }` for the `workhorse` model;
//!   `parse_key_info(json: &str) -> Option<(f64, f64)>` giving (spend, max_budget) from the
//!   proxy's `/key/info`; `curl_args(url: &str) -> Vec<String>` for a probe with a three-second
//!   timeout, the key's header read from stdin (`-H @-`), and the url last.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use controller::BuildTower;
use controller::probe::{VllmStats, curl_args, parse_key_info, parse_vllm_metrics};
use controller::tower::idle_pass;

static N: AtomicU32 = AtomicU32::new(0);

fn home() -> PathBuf {
    let d = std::env::temp_dir().join(format!("b20c-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn metrics(h: &PathBuf) -> String {
    fs::read_to_string(h.join("status/metrics")).unwrap()
}

fn has(m: &str, line: &str) -> bool {
    m.lines().any(|l| l == line)
}

#[test]
fn an_idle_pass_writes_idle_for_every_component_and_a_floor() {
    let h = home();
    idle_pass(&h, &["rig-a", "rig-b", "rig-c"]);
    let m = metrics(&h);
    for c in ["controller", "validator", "rig-a", "rig-b", "rig-c"] {
        assert!(has(&m, &format!("af_activity{{component=\"{c}\"}} 0")), "{c}\n{m}");
    }
    assert!(!m.contains("component=\"gate\""), "the gate's component is the gate's own\n{m}");
    let s = fs::read_to_string(h.join("status/status.json")).unwrap();
    assert!(s.contains("\"floor\"") && s.contains("\"controller_state\": 0"), "{s}");
    assert!(s.contains("Controller · dev · idle"), "{s}");
    assert!(!h.join("status").read_dir().unwrap().any(|e| e.unwrap().file_name().to_string_lossy().ends_with(".tmp")));
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn a_stopped_line_shows_stopped_for_every_component() {
    let h = home();
    fs::write(h.join("STOP"), "").unwrap();
    idle_pass(&h, &["rig-a"]);
    let m = metrics(&h);
    for c in ["controller", "validator", "rig-a"] {
        assert!(has(&m, &format!("af_activity{{component=\"{c}\"}} 12")), "{c}\n{m}");
    }
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn a_build_state_also_writes_its_item_code() {
    let h = home();
    let mut t = BuildTower::open(&h, "B-20", 1);
    t.state("solving");
    assert!(has(&metrics(&h), "af_item_code{kind=\"build\",item=\"B-20\"} 3"), "{}", metrics(&h));
    t.state("gate");
    let m = metrics(&h);
    assert!(has(&m, "af_item_code{kind=\"build\",item=\"B-20\"} 5"), "{m}");
    assert_eq!(m.matches("af_item_code{kind=\"build\",item=\"B-20\"}").count(), 1, "{m}");
    let _ = fs::remove_dir_all(&h);
}

const START: &str = r#"{"type":"system","subtype":"init"}"#;
const THINK: &str = r#"{"type":"assistant","message":{"id":"m1","content":[{"type":"text","text":"hm"}],"usage":{"input_tokens":100,"output_tokens":20}}}"#;
const CALL: &str = r#"{"type":"assistant","message":{"id":"m2","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls"}}],"usage":{"input_tokens":100,"output_tokens":30}}}"#;
const RESULT: &str = r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"ok"}]}}"#;

#[test]
fn live_counters_and_activity_follow_the_event_stream() {
    let h = home();
    let mut t = BuildTower::open(&h, "B-20", 1);
    t.live_start("rig-a", 1000);
    let m = metrics(&h);
    assert!(has(&m, "af_activity{component=\"rig-a\"} 4"), "model from the start\n{m}");
    assert!(has(&m, "af_live_turns{rig=\"rig-a\"} 0"), "{m}");
    t.live_event("rig-a", START, 1000);
    t.live_event("rig-a", THINK, 1006);
    let m = metrics(&h);
    assert!(has(&m, "af_live_turns{rig=\"rig-a\"} 1"), "{m}");
    assert!(has(&m, "af_live_tokens{rig=\"rig-a\"} 120"), "{m}");
    assert!(has(&m, "af_live_seconds{rig=\"rig-a\"} 6"), "{m}");
    assert!(has(&m, "af_activity{component=\"rig-a\"} 4"), "{m}");
    t.live_event("rig-a", CALL, 1012);
    let m = metrics(&h);
    assert!(has(&m, "af_activity{component=\"rig-a\"} 5"), "tools from the call's start\n{m}");
    assert!(has(&m, "af_live_tool_calls{rig=\"rig-a\"} 1"), "{m}");
    t.live_event("rig-a", RESULT, 1018);
    let m = metrics(&h);
    assert!(has(&m, "af_activity{component=\"rig-a\"} 4"), "model after the result\n{m}");
    assert!(has(&m, "af_live_turns{rig=\"rig-a\"} 2"), "{m}");
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn files_are_rewritten_at_most_once_every_five_seconds() {
    let h = home();
    let mut t = BuildTower::open(&h, "B-20", 1);
    t.live_start("rig-a", 2000);
    t.live_event("rig-a", THINK, 2001);
    t.live_event("rig-a", CALL, 2004);
    let m = metrics(&h);
    assert!(has(&m, "af_live_turns{rig=\"rig-a\"} 0"), "no rewrite inside 5 seconds\n{m}");
    t.live_event("rig-a", RESULT, 2005);
    let m = metrics(&h);
    assert!(has(&m, "af_live_turns{rig=\"rig-a\"} 2"), "events inside the window still counted\n{m}");
    assert!(has(&m, "af_live_tool_calls{rig=\"rig-a\"} 1"), "{m}");
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn the_end_of_a_run_writes_at_once_and_clears_its_live_samples() {
    let h = home();
    let mut t = BuildTower::open(&h, "B-20", 1);
    t.live_start("rig-a", 3000);
    t.live_event("rig-a", CALL, 3001);
    t.live_end("rig-a");
    let m = metrics(&h);
    assert!(!m.contains("af_live_"), "{m}");
    assert!(has(&m, "af_activity{component=\"rig-a\"} 0"), "{m}");
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn two_rigs_keep_separate_live_counters() {
    let h = home();
    let mut t = BuildTower::open(&h, "B-20", 1);
    t.live_start("rig-a", 4000);
    t.live_start("rig-c", 4000);
    t.live_event("rig-a", THINK, 4010);
    t.live_event("rig-c", CALL, 4011);
    t.live_end("rig-c");
    t.live_event("rig-a", CALL, 4020);
    let m = metrics(&h);
    assert!(has(&m, "af_live_turns{rig=\"rig-a\"} 2"), "{m}");
    assert!(!m.contains("af_live_turns{rig=\"rig-c\"}"), "{m}");
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn vllm_stats_come_from_the_workhorse_model_lines() {
    let text = "\
# HELP vllm:num_requests_running Number of requests in model execution batches.
# TYPE vllm:num_requests_running gauge
vllm:num_requests_running{engine=\"0\",model_name=\"workhorse\"} 2.0
vllm:num_requests_running{engine=\"0\",model_name=\"other\"} 9.0
vllm:num_requests_waiting{engine=\"0\",model_name=\"workhorse\"} 3.0
vllm:num_requests_waiting{engine=\"0\",model_name=\"other\"} 8.0
vllm:kv_cache_usage_perc{engine=\"0\",model_name=\"workhorse\"} 0.25
vllm:kv_cache_usage_perc{engine=\"0\",model_name=\"other\"} 0.9
";
    assert_eq!(parse_vllm_metrics(text), Some(VllmStats { running: 2, waiting: 3, kv_cache_usage: 0.25 }));
    assert_eq!(parse_vllm_metrics("<html>502 Bad Gateway</html>"), None);
    assert_eq!(parse_vllm_metrics(""), None);
}

#[test]
fn key_info_gives_spend_and_budget() {
    let ok = r#"{"key":"hashed","info":{"spend":1.25,"max_budget":10.0,"key_alias":"rig-a"}}"#;
    assert_eq!(parse_key_info(ok), Some((1.25, 10.0)));
    assert_eq!(parse_key_info(r#"{"info":{"spend":0.0,"max_budget":null}}"#), None);
    assert_eq!(parse_key_info("not json"), None);
    assert_eq!(parse_key_info("{}"), None);
}

#[test]
fn a_probe_times_out_in_three_seconds_and_keeps_the_key_off_the_command_line() {
    let a = curl_args("http://studio.local:8000/v1/models");
    let i = a.iter().position(|x| x == "--max-time").expect("a timeout");
    assert_eq!(a[i + 1], "3");
    let h = a.iter().position(|x| x == "-H").expect("a header option");
    assert_eq!(a[h + 1], "@-", "the header comes from stdin");
    assert_eq!(a.last().unwrap(), "http://studio.local:8000/v1/models");
    assert!(a.iter().all(|x| !x.to_lowercase().contains("bearer") && !x.to_lowercase().contains("authorization")));
}
