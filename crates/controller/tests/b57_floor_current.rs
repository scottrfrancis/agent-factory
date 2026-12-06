//! Acceptance tests for B-57, controller side (docs/plan.md#control-tower): every write of the
//! floor sets each backend's line to the sum over its live runs, which is 0 once none is live, and
//! the controller's label ends with the time of the write in Pacific time. Standard library,
//! `serde_json` and `controller`.
//!
//! API fixed by these tests:
//!
//! * No new API. `BuildTower::live_start` and `live_event` write every backend in
//!   `factory_core::floor::BACKENDS` on each write: the sum of its live runs' tokens per minute,
//!   0 for a backend with none. `controller::tower::idle_pass` writes every backend's
//!   `{backend}_tpm` as 0.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use controller::BuildTower;
use controller::tower::idle_pass;
use serde_json::Value;

static N: AtomicU32 = AtomicU32::new(0);

fn home() -> PathBuf {
    let d = std::env::temp_dir().join(format!("b57c-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn floor(h: &PathBuf) -> Value {
    let s: Value = serde_json::from_str(&fs::read_to_string(h.join("status/status.json")).unwrap()).unwrap();
    s["floor"].clone()
}

fn tpm(f: &Value, line: &str) -> f64 {
    f[format!("{line}_tpm")].as_f64().unwrap_or_else(|| panic!("{line}_tpm is written: {f}"))
}

fn tokens(id: &str, n: u64) -> String {
    format!(r#"{{"type":"assistant","message":{{"id":"{id}","content":[],"usage":{{"output_tokens":{n}}}}}}}"#)
}

#[test]
fn a_backend_whose_last_run_ended_is_written_as_0_on_the_next_write() {
    let h = home();
    let mut t = BuildTower::open(&h, "B-20", 1);
    t.run_started("solving", "rig-a", "claude-opus-5-5");
    t.run_started("solving", "rig-c", "kimi-k3");
    t.live_start("rig-a", 100);
    t.live_event("rig-a", &tokens("m1", 600), 160);
    assert_eq!(tpm(&floor(&h), "anthropic"), 600.0, "the backend shows its run");
    t.live_end("rig-a");
    t.live_start("rig-c", 200);
    let f = floor(&h);
    assert_eq!(tpm(&f, "anthropic"), 0.0, "{f}");
    assert_eq!(tpm(&f, "devai-ollama"), 0.0, "{f}");
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn every_backend_is_written_on_a_write_including_one_that_never_ran() {
    let h = home();
    let mut t = BuildTower::open(&h, "B-20", 1);
    t.run_started("solving", "rig-a", "claude-opus-5-5");
    t.live_start("rig-a", 100);
    t.live_event("rig-a", &tokens("m1", 600), 160);
    let f = floor(&h);
    assert_eq!(tpm(&f, "anthropic"), 600.0, "{f}");
    for b in factory_core::floor::BACKENDS.iter().filter(|b| **b != "anthropic") {
        assert_eq!(tpm(&f, b), 0.0, "{b}: {f}");
    }
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn an_idle_pass_writes_every_backend_as_0_after_runs_that_left_a_value() {
    let h = home();
    let mut t = BuildTower::open(&h, "B-20", 1);
    t.run_started("solving", "rig-a", "claude-opus-5-5");
    t.run_started("solving", "rig-c", "kimi-k3");
    t.live_start("rig-a", 100);
    t.live_start("rig-c", 100);
    t.live_event("rig-a", &tokens("m1", 600), 160);
    t.live_event("rig-c", &tokens("m2", 300), 166);
    assert!(tpm(&floor(&h), "devai-ollama") > 0.0);
    t.live_end("rig-a");
    t.live_end("rig-c");
    idle_pass(&h, &["rig-a", "rig-c"]);
    let f = floor(&h);
    for b in factory_core::floor::BACKENDS {
        assert_eq!(tpm(&f, b), 0.0, "{b}: {f}");
    }
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn two_live_runs_on_one_backend_are_summed_and_one_ending_leaves_the_other() {
    let h = home();
    let mut t = BuildTower::open(&h, "B-20", 1);
    t.run_started("solving", "rig-a", "claude-opus-5-5");
    t.run_started("solving", "rig-b", "claude-opus-5-5");
    t.live_start("rig-a", 100);
    t.live_start("rig-b", 100);
    t.live_event("rig-a", &tokens("m1", 660), 160);
    t.live_event("rig-b", &tokens("m2", 1100), 166);
    let f = floor(&h);
    assert_eq!(tpm(&f, "rig-a"), 600.0, "{f}");
    assert_eq!(tpm(&f, "rig-b"), 1000.0, "{f}");
    assert_eq!(tpm(&f, "anthropic"), 1600.0, "the sum of both runs: {f}");
    t.live_end("rig-a");
    t.live_event("rig-b", &tokens("m3", 220), 172);
    let f = floor(&h);
    assert_eq!(tpm(&f, "rig-b"), 1100.0, "{f}");
    assert_eq!(tpm(&f, "anthropic"), 1100.0, "only the run still live: {f}");
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn a_rigs_line_is_0_after_its_run_ends() {
    // Already true before B-57: a guard that the backend change leaves it so.
    let h = home();
    let mut t = BuildTower::open(&h, "B-20", 1);
    t.run_started("solving", "rig-a", "claude-opus-5-5");
    t.live_start("rig-a", 100);
    t.live_event("rig-a", &tokens("m1", 600), 160);
    assert_eq!(tpm(&floor(&h), "rig-a"), 600.0);
    t.live_end("rig-a");
    assert_eq!(tpm(&floor(&h), "rig-a"), 0.0);
    let _ = fs::remove_dir_all(&h);
}
