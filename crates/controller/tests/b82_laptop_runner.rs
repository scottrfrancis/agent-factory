//! Acceptance tests for B-82's runner on line G (docs/line-backlogs.md 2.4, 2.6 and 2.10): a
//! laptop seat runs through the remote runner and the fake `ssh` of b82_common, which runs the
//! real `af-remote` against a fake laptop `docker`. The item bundle, the fakes and the runner's
//! interface are those of b82_dev_runner.rs (see its header and tests/b82_common/mod.rs).
//!
//! Decisions these tests fix:
//!
//! * A laptop line's env file holds `AF_REMOTE_KEY` and `AF_REMOTE_HOST` and no proxy key of its
//!   own; the runner passes the key file and the host to `ssh` as the controller does, and no
//!   other value of the env file reaches `ssh` or the laptop.
//! * The runner's requests, in order, for one item are `versions`, `run`, and `collect <name>`
//!   (the name being `af-<line>-<id>-<node>` in lowercase). A reset or a SIGTERM ends the `run`
//!   session, which makes `af-remote` kill the rig's container, and then the runner sends `collect
//!   <name>` for what the workspace holds.
//! * The runner sends `stop` when the line goes idle after it ran a laptop seat: once, after the
//!   last item of a run of items, and not between them. A line that ran no laptop seat sends none.

mod b82_common;

use std::fs;
use std::time::{Duration, Instant};

use b82_common::*;
use factory_core::line::{End, Op};

fn rig_runs(w: &World) -> usize {
    w.lap.calls().iter().filter(|c| c.first().is_some_and(|x| x == "run") && has_pair(c, "--workdir", "/work")).count()
}

fn laptop_world(name: &str) -> World {
    let w = World::new(name);
    w.write_env(&w.laptop_env());
    w
}

#[test]
fn a_laptop_item_runs_through_af_remote_and_stop_is_sent_when_the_line_goes_idle() {
    let w = laptop_world("laptop-run");
    w.add_laptop("G-0001", false);
    let mut p = w.once();
    assert_eq!(p.wait(120).code(), Some(0), "{}", w.said());
    let name = dev_name("G-0001");
    let r = w.result("G-0001").expect("a result");
    assert_eq!(r.end, End::Done, "{r:?}; {}; ssh {:?}", w.said(), w.ssh_cmds());
    assert_eq!(w.ssh_words(), ["versions", "run", "collect", "stop"], "{:?}", w.ssh_cmds());
    assert_eq!(w.ssh_cmds()[2], format!("collect {name}"));
    assert_eq!(rig_runs(&w), 1);
    // The workspace the laptop's rig built is in the crate, and its stream in the run directory.
    assert!(w.dir.join("runs/G-0001/crate/day05/Cargo.toml").exists(), "the collected crate");
    assert!(!fs::read_to_string(w.dir.join("runs/G-0001/G1/stream.jsonl")).unwrap().is_empty());
    assert!(w.dir.join("runs/G-0001/G1/remote.json").exists());
    assert_eq!(w.reader().current().unwrap(), None);
    // ssh got dev's key file and the laptop's address, and no other key of the env file.
    let ssh_log = w.lap.file("ssh.log");
    assert!(ssh_log.contains(REMOTE_KEY_FILE) && ssh_log.contains(REMOTE_HOST), "{ssh_log}");
    w.assert_keys_stay_put(&[]);
    assert!(!w.gh_called());
    assert!(w.docker_runs().is_empty(), "no dev container for a laptop seat: {:?}", w.docker_calls());
}

#[test]
fn stop_is_sent_once_after_the_last_of_several_items_and_not_between_them() {
    let w = laptop_world("laptop-two");
    w.add_laptop("G-0001", false);
    w.add_laptop("G-0002", false);
    let mut p = w.once();
    assert_eq!(p.wait(180).code(), Some(0), "{}", w.said());
    assert_eq!(w.end("G-0001").as_deref(), Some("done"), "{}", w.said());
    assert_eq!(w.end("G-0002").as_deref(), Some("done"), "{}", w.said());
    assert_eq!(w.ssh_words(), ["versions", "run", "collect", "versions", "run", "collect", "stop"], "{:?}", w.ssh_cmds());
}

#[test]
fn a_reset_during_a_laptop_plan_unit_ends_the_session_with_no_build_unit_and_collects() {
    let w = laptop_world("laptop-reset");
    w.add_laptop("G-0001", true);
    let name = dev_name("G-0001");
    // The plan unit's container holds after its first line, so the seat is mid-plan-unit.
    w.lap.control("hold");
    let mut p = w.once();
    w.wait_for("the plan unit's container", || rig_runs(&w) == 1 && w.ssh_words().contains(&"run".to_string()));
    w.wait_for("current.json", || w.reader().current().unwrap().is_some());
    let t0 = Instant::now();
    w.ctl.append(&Op::Reset { item: "G-0001".into() }).unwrap();
    let r = w.wait_result("G-0001");
    assert_eq!(r.end, End::Reset, "{r:?}; {}; ssh {:?}", w.said(), w.ssh_cmds());
    assert!(t0.elapsed() <= Duration::from_secs(30), "the session ended in {:?}", t0.elapsed());
    assert_eq!(p.wait(120).code(), Some(0), "{}", w.said());

    let cmds = w.ssh_cmds();
    let collect = cmds.iter().position(|c| *c == format!("collect {name}")).unwrap_or_else(|| panic!("collect was called: {cmds:?}"));
    assert!(cmds.iter().position(|c| c == "run").unwrap() < collect, "{cmds:?}");
    assert!(
        w.lap.file("laptop-stop.log").lines().any(|l| l.starts_with("kill ") && l.contains(&name)),
        "af-remote killed the rig's container when the session ended: {}",
        w.lap.file("laptop-stop.log")
    );
    assert_eq!(rig_runs(&w), 1, "no build unit was started: {:?}", w.lap.calls());
    assert_eq!(w.reader().current().unwrap(), None);
    // The line then goes idle, and the model is stopped.
    assert_eq!(w.ssh_words().last().map(String::as_str), Some("stop"), "{cmds:?}");
}

#[test]
fn sigterm_ends_a_laptop_session_and_records_interrupted() {
    let w = laptop_world("laptop-sigterm");
    w.add_laptop("G-0001", false);
    let name = dev_name("G-0001");
    w.lap.control("hold");
    let mut p = w.spawn(&[LINE], &[]);
    w.wait_for("the rig's container", || rig_runs(&w) == 1);
    w.wait_for("current.json", || w.reader().current().unwrap().is_some());
    p.term();
    let status = p.wait(30);
    assert_eq!(status.code(), Some(0), "{status:?}; {}", w.said());
    let r = w.result("G-0001").expect("a result");
    assert_eq!(r.end, End::Interrupted, "{r:?}");
    w.wait_for("the rig's container to be killed", || w.lap.file("laptop-stop.log").lines().any(|l| l.starts_with("kill ") && l.contains(&name)));
    assert_eq!(w.reader().current().unwrap(), None);
}
