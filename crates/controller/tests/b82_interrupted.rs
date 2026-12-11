//! Acceptance tests for B-82's runner that is killed or told to stop (docs/line-backlogs.md 2.4
//! and 2.6): a runner killed mid-item records `interrupted` on its restart and kills its labelled
//! containers, and a `SIGTERM` does the same before the runner exits. The fakes and the item
//! bundle are those of b82_dev_runner.rs (see its header and tests/b82_common/mod.rs).
//!
//! Decisions these tests fix:
//!
//! * On start, a `current.json` that names an item with no result is an item the previous
//!   runner did not finish. The runner finds that line's containers with `docker ps --filter
//!   label=af.line=<L>`, sends `docker kill <name>` to each, writes the item's result
//!   `interrupted`, removes `current.json`, and goes on to the next item. It does not run the
//!   interrupted item again: a result exists for it.
//! * `SIGTERM`: `af-line` installs a handler for it (an `extern "C"` declaration of `signal` or
//!   `sigaction`, since std links libc and the vendored set has no signal crate). The runner
//!   kills the node's container (or ends its `ssh` session), writes `interrupted` for the item,
//!   removes `current.json`, and exits 0 without starting another item, within ten seconds.

mod b82_common;

use std::fs;
use std::time::Duration;

use b82_common::*;
use factory_core::line::End;

#[test]
fn a_runner_killed_mid_item_records_interrupted_on_restart_and_kills_its_containers() {
    let w = World::new("sigkill");
    w.add_dev("G-0001");
    w.add_dev("G-0002");
    let n1 = dev_name("G-0001");
    w.hold(&n1);
    let mut p = w.spawn(&[LINE], &[]);
    w.wait_started(&n1);
    w.wait_for("current.json", || w.reader().current().unwrap().is_some());
    p.kill9();
    // What a real container does when its client dies: it goes on.
    assert!(w.f.join("ctr").join(format!("{n1}.pid")).exists(), "the control: the container outlived the runner");
    assert_eq!(w.end("G-0001"), None);
    assert!(w.reader().current().unwrap().is_some(), "current.json names the item the dead runner had");
    assert!(w.kills().is_empty());

    let mut p = w.once();
    assert_eq!(p.wait(60).code(), Some(0), "{}", w.said());
    let r = w.result("G-0001").expect("a result for the interrupted item");
    assert_eq!(r.end, End::Interrupted, "{r:?}");
    assert!(w.kills().contains(&n1), "its labelled container is killed: {:?}", w.kills());
    assert!(!w.f.join("ctr").join(format!("{n1}.pid")).exists(), "and gone");
    assert_eq!(w.docker_runs_of(&n1).len(), 1, "the interrupted item is not run again");
    assert_eq!(w.end("G-0002").as_deref(), Some("done"), "the runner goes on to the next item");
    assert_eq!(w.reader().current().unwrap(), None);
    // The recovery looked the containers up by the line's label.
    let ps = w.docker_calls().into_iter().find(|c| c.first().is_some_and(|x| x == "ps")).expect("docker ps");
    assert!(ps.iter().any(|a| a == "label=af.line=G"), "{ps:?}");
}

#[test]
fn a_restart_with_no_current_item_kills_nothing() {
    let w = World::new("clean-restart");
    w.add_dev("G-0001");
    let mut p = w.once();
    assert_eq!(p.wait(60).code(), Some(0), "{}", w.said());
    let mut p = w.once();
    assert_eq!(p.wait(60).code(), Some(0), "{}", w.said());
    assert_eq!(w.end("G-0001").as_deref(), Some("done"), "a finished item stays done");
    assert!(w.kills().is_empty());
}

#[test]
fn a_current_item_that_already_has_a_result_is_not_marked_interrupted() {
    // The runner died between writing the result and removing current.json.
    let w = World::new("stale-current");
    w.add_dev("G-0001");
    let mut p = w.once();
    assert_eq!(p.wait(60).code(), Some(0), "{}", w.said());
    fs::write(
        w.dir.join("current.json"),
        r#"{"item":"G-0001","node":"G1","started_at":"2026-12-11T10:00:00Z"}"#,
    )
    .unwrap();
    let mut p = w.once();
    assert_eq!(p.wait(60).code(), Some(0), "{}", w.said());
    assert_eq!(w.end("G-0001").as_deref(), Some("done"), "its result is kept");
    assert_eq!(w.reader().current().unwrap(), None, "and current.json is cleared");
}

#[test]
fn sigterm_kills_the_container_records_interrupted_and_exits_before_the_next_item() {
    let w = World::new("sigterm");
    w.add_dev("G-0001");
    w.add_dev("G-0002");
    let n1 = dev_name("G-0001");
    w.hold(&n1);
    let mut p = w.spawn(&[LINE], &[]);
    w.wait_started(&n1);
    w.wait_for("current.json", || w.reader().current().unwrap().is_some());
    p.term();
    let status = p.wait(10);
    assert_eq!(status.code(), Some(0), "the runner handles SIGTERM and exits 0, not by the signal: {status:?}; {}", w.said());
    let r = w.result("G-0001").expect("a result for the item");
    assert_eq!(r.end, End::Interrupted, "{r:?}");
    assert!(w.kills().contains(&n1), "the labelled container is killed: {:?}", w.kills());
    assert_eq!(w.reader().current().unwrap(), None);
    assert_eq!(w.end("G-0002"), None, "no other item starts");
    assert!(w.docker_runs_of(&dev_name("G-0002")).is_empty());
    std::thread::sleep(Duration::from_millis(200));
    assert!(!w.f.join("ctr").join(format!("{n1}.pid")).exists());
}

#[test]
fn sigterm_while_the_line_waits_exits_cleanly() {
    let w = World::new("sigterm-idle");
    let mut p = w.spawn(&[LINE], &[]);
    w.wait_for("status.json", || w.dir.join("status.json").exists());
    p.term();
    assert_eq!(p.wait(10).code(), Some(0), "{}", w.said());
    assert!(w.kills().is_empty());
}
