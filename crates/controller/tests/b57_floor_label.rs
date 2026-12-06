//! Acceptance tests for B-57, the controller's label on the floor (docs/plan.md#control-tower):
//! it ends with the time of the write in Pacific time. Standard library, `serde_json` and
//! `controller`.
//!
//! API fixed by these tests:
//!
//! * `controller::tower::idle_pass_at(home: &Path, rigs: &[&str], now: u64)` is `idle_pass` for a
//!   pass made at `now`, Unix seconds. It writes the controller's label `Controller · dev · idle
//!   · as of HH:MM`, HH:MM being `now` in `America/Los_Angeles`, zero-padded, 24 hours.
//!   `idle_pass` keeps its signature.
//! * `BuildTower::live_start` and `live_event` (their `now` is Unix seconds) rewrite the floor's
//!   controller label with the item and the write's time, `Controller · dev · {item} · as of
//!   HH:MM`.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use controller::BuildTower;
use controller::tower::idle_pass_at;
use serde_json::Value;

static N: AtomicU32 = AtomicU32::new(0);

/// 2027-01-15 21:25 UTC, which is 13:25 in Pacific standard time.
const WINTER: u64 = 1_800_048_300;
/// 2027-07-15 20:07 UTC, which is 13:07 in Pacific daylight time.
const SUMMER: u64 = 1_815_682_020;
/// 2027-01-15 08:05 UTC, which is 00:05 in Pacific standard time.
const SMALL_HOURS: u64 = 1_800_000_300;

fn home() -> PathBuf {
    let d = std::env::temp_dir().join(format!("b57l-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn floor(h: &PathBuf) -> Value {
    let s: Value = serde_json::from_str(&fs::read_to_string(h.join("status/status.json")).unwrap()).unwrap();
    s["floor"].clone()
}

fn tokens(id: &str, n: u64) -> String {
    format!(r#"{{"type":"assistant","message":{{"id":"{id}","content":[],"usage":{{"output_tokens":{n}}}}}}}"#)
}

#[test]
fn an_idle_pass_labels_the_controller_with_the_time_in_pacific_standard_time() {
    let h = home();
    idle_pass_at(&h, &["rig-a"], WINTER);
    assert_eq!(floor(&h)["controller_label"], "Controller · dev · idle · as of 13:25");
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn an_idle_pass_in_summer_uses_pacific_daylight_time() {
    let h = home();
    idle_pass_at(&h, &["rig-a"], SUMMER);
    assert_eq!(floor(&h)["controller_label"], "Controller · dev · idle · as of 13:07");
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn an_idle_pass_pads_the_hour_and_minute_to_two_digits() {
    let h = home();
    idle_pass_at(&h, &["rig-a"], SMALL_HOURS);
    assert_eq!(floor(&h)["controller_label"], "Controller · dev · idle · as of 00:05");
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn a_working_write_labels_the_controller_with_its_item_and_the_time_of_the_write() {
    let h = home();
    let mut t = BuildTower::open(&h, "B-20", 1);
    t.run_started("solving", "rig-a", "claude-opus-5-5");
    t.live_start("rig-a", WINTER);
    assert_eq!(floor(&h)["controller_label"], "Controller · dev · B-20 · as of 13:25");
    t.live_event("rig-a", &tokens("m1", 600), WINTER + 60);
    assert_eq!(floor(&h)["controller_label"], "Controller · dev · B-20 · as of 13:26", "each write moves the time");
    let _ = fs::remove_dir_all(&h);
}
