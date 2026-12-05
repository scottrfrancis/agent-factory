//! Acceptance tests for B-20, gate side (docs/plan.md#control-tower): `af_activity{gate}` and
//! `af_item_code` on every pass, and the gate's floor. Standard library only, on the API of
//! `aoc_gate::status::report` from B-14.
//!
//! API fixed by these tests: every `report` call also writes `af_activity{component="gate"}`
//! (0 `idle` after a pass, 12 `stopped` when `STOP` exists), `af_item_code{kind,item}` for the
//! checked item (its state's position in `factory_core::status::STATES`), and a `floor` in
//! `status.json` with `gate_state` and `gate_label` (`Gate · hasami · idle`).

use std::fs;

use aoc_gate::status::{Checked, report};

fn dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("b20g-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn has(m: &str, line: &str) -> bool {
    m.lines().any(|l| l == line)
}

#[test]
fn an_idle_pass_writes_the_gate_idle_and_a_floor() {
    let d = dir("idle");
    report(&d, 1_800_000_000, "af-gate-build", true, None, 0.0);
    let m = fs::read_to_string(d.join("status/metrics")).unwrap();
    assert!(has(&m, "af_activity{component=\"gate\"} 0"), "{m}");
    let s = fs::read_to_string(d.join("status/status.json")).unwrap();
    assert!(s.contains("\"floor\"") && s.contains("\"gate_state\": 0"), "{s}");
    assert!(s.contains("Gate · hasami · idle"), "{s}");
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn the_stop_file_shows_the_gate_stopped() {
    let d = dir("stop");
    fs::write(d.join(aoc_gate::STOP_FILE), "").unwrap();
    report(&d, 1_800_000_000, "af-gate-build", true, None, 0.0);
    let m = fs::read_to_string(d.join("status/metrics")).unwrap();
    assert!(has(&m, "af_activity{component=\"gate\"} 12"), "{m}");
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn a_verdict_writes_the_items_code_once() {
    let d = dir("code");
    let b = Checked::Build("B-07".into());
    let p = Checked::Part { day: 5, part: 1 };
    report(&d, 1_800_000_000, "af-gate-build", true, Some((&b, "not-red")), 30.0);
    report(&d, 1_800_000_010, "af-gate-puzzle", true, Some((&p, "accepted")), 4.0);
    let m = fs::read_to_string(d.join("status/metrics")).unwrap();
    assert!(has(&m, "af_item_code{kind=\"build\",item=\"B-07\"} 8"), "{m}");
    assert!(has(&m, "af_item_code{kind=\"part\",item=\"day-05-part-1\"} 7"), "{m}");
    report(&d, 1_800_000_020, "af-gate-build", true, Some((&b, "accepted")), 31.0);
    let m = fs::read_to_string(d.join("status/metrics")).unwrap();
    assert!(has(&m, "af_item_code{kind=\"build\",item=\"B-07\"} 7"), "{m}");
    assert_eq!(m.matches("af_item_code{kind=\"build\",item=\"B-07\"}").count(), 1, "{m}");
    let _ = fs::remove_dir_all(&d);
}
