//! Acceptance tests for B-53, controller side (docs/plan.md#control-tower): the controller exports
//! `af_run_active` for the explainer while its container runs. B-51 is changing the explainer to a
//! detached container, so these tests do not start an explainer. They fix a unit-level entry point
//! that the controller calls on each pass with what it sees of the container. Standard library and
//! `controller`.
//!
//! API fixed by these tests, in `controller::tower`:
//!
//! * `explainer_pass(home: &Path, running: Option<(&str, &str, &str)>)`, with `(item, harness,
//!   model)`, writes into `home/status/metrics`. `Some(("day-05-part-1", "claude-code",
//!   "fable-5-2"))` writes `af_run_active{item="day-05-part-1",rig="explainer",harness="claude-code",
//!   model="fable-5-2"} 1`, once however often it is called. `None` removes the explainer's sample
//!   and no other: a solver's or the validator's `af_run_active` stays.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use controller::PartTower;
use controller::tower::explainer_pass;

static N: AtomicU32 = AtomicU32::new(0);

fn home() -> PathBuf {
    let d = std::env::temp_dir().join(format!("b53e-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn metrics(h: &PathBuf) -> String {
    fs::read_to_string(h.join("status/metrics")).unwrap()
}

const EXPLAINER: &str = "af_run_active{item=\"day-05-part-1\",rig=\"explainer\",harness=\"claude-code\",model=\"fable-5-2\"} 1";

#[test]
fn a_running_explainer_shows_as_an_active_run_once_however_often_it_is_seen() {
    let h = home();
    explainer_pass(&h, Some(("day-05-part-1", "claude-code", "fable-5-2")));
    explainer_pass(&h, Some(("day-05-part-1", "claude-code", "fable-5-2")));
    let m = metrics(&h);
    assert_eq!(m.matches(EXPLAINER).count(), 1, "{m}");
}

#[test]
fn an_explainer_that_has_ended_loses_its_active_run_and_the_other_seats_keep_theirs() {
    let h = home();
    let mut t = PartTower::open(&h, 5, 1, None);
    t.run_started("rig-a", "claude-code", "claude-opus-5-5");
    explainer_pass(&h, Some(("day-05-part-1", "claude-code", "fable-5-2")));
    assert!(metrics(&h).contains(EXPLAINER));
    explainer_pass(&h, None);
    let m = metrics(&h);
    assert!(!m.contains("rig=\"explainer\""), "{m}");
    assert!(m.contains("af_run_active{item=\"day-05-part-1\",rig=\"rig-a\",harness=\"claude-code\",model=\"claude-opus-5-5\"} 1"), "{m}");
}
