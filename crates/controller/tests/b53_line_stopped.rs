//! Acceptance tests for B-53, controller side (docs/plan.md#control-tower): the controller writes
//! `af_line_stopped{host="dev"}` as 1 while `STOP` exists, on a pass that goes no further, and as 0
//! once it is gone. These pass on the base commit as well: the metric is existing behaviour that
//! the stopped-line alarm now depends on, and the tests pin it. Standard library and `controller`.
//!
//! The pass that returns early is the controller's tower pass for a stopped line:
//! `controller::tower::idle_pass(home, rigs)`.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use controller::tower::idle_pass;

static N: AtomicU32 = AtomicU32::new(0);

fn home() -> PathBuf {
    let d = std::env::temp_dir().join(format!("b53l-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn metrics(h: &PathBuf) -> String {
    fs::read_to_string(h.join("status/metrics")).unwrap()
}

#[test]
fn the_controller_writes_the_line_stopped_while_stop_exists_and_clears_it_when_stop_goes() {
    let h = home();
    fs::write(h.join("STOP"), "five wrong submissions on day-05-part-1\n").unwrap();
    idle_pass(&h, &["rig-a"]);
    let m = metrics(&h);
    assert!(m.contains("af_line_stopped{host=\"dev\"} 1"), "{m}");
    fs::remove_file(h.join("STOP")).unwrap();
    idle_pass(&h, &["rig-a"]);
    let m = metrics(&h);
    assert!(m.contains("af_line_stopped{host=\"dev\"} 0"), "{m}");
    assert!(!m.contains("af_line_stopped{host=\"dev\"} 1"), "{m}");
}
