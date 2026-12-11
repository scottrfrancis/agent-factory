//! Acceptance tests for B-82, the line runner, on dev (docs/line-backlogs.md 2.4 to 2.6, 2.10 and
//! 2.12, and section 5's B-82): `af-line <L>` drains a line's backlog with the Docker runner, against a
//! fake `docker` that records its calls, the containers it holds and their labels. The laptop's
//! side is in b82_laptop_runner.rs, and the runner's end by a signal or a kill is in
//! b82_interrupted.rs. The item bundle these tests build, which B-83 will render, is written down
//! in tests/b82_common/mod.rs.
//!
//! The spec's words are read as follows, and these tests fix them:
//!
//! * The binary is `af-line` in the controller crate (`src/bin/af-line.rs`), run as `af-line <L>
//!   [--once]`. Its environment is the controller's: `AF_HOME` (default `$HOME/af`) holds
//!   `lines/<L>/` and `STOP`, and the env file is `$HOME/.config/agent-factory/env`, whose lines are
//!   `KEY=value`, with an optional `export ` and optional quotes. `--once` is for tests: the
//!   runner works until nothing can be started now (the backlog has no runnable item, the line or
//!   a rig or the factory is stopped, or a runnable item waits on its `after`), writes its status,
//!   and exits 0. Without it the runner waits for more work and never exits on its own except at
//!   a pin that is not its own (see `a_new_pin...`), and the tests that run it so end it with a signal.
//! * Polling: the vendored set has no inotify crate, so the runner polls `backlog.jsonl` and
//!   `control.json` (and looks for `STOP`) while it waits and while an item runs. A reset takes
//!   effect within five seconds of its being appended.
//! * An item's start: the runner writes `current.json` and from then on acts on a reset of that
//!   item in the log. A reset appended before that point, whether before the runner started or
//!   while an earlier item ran, never aborts the item.
//! * Container names and labels: `af-<line>-<id>-<node>` in lowercase (`af-g-g-0001-g1`, since a
//!   laptop run's name must be lowercase), and `--label af.line=<L>` and `--label af.item=<id>`.
//!   The runner finds a run's containers with `docker ps --filter label=af.line=<L>` (and may add
//!   more filters), and stops one with `docker kill <name>`.
//! * The runner's own version is the environment variable `AF_LINE_VERSION` (systemd sets it for
//!   the pinned binary). The runner exits 0 between items when `control.json` pins a version that
//!   is not its own, and it never exits for a pin mid-item. A runner with no `AF_LINE_VERSION`
//!   does not match any pin.
//! * `status.json` is an object with `state` (`working`, `idle`, `waiting`, `stopped`; the
//!   states of 2.4), and while it works `item` and `node`.
//! * An item's results: `done` for a run that ended; its tokens come from the stream.
//! * Keys: the runner's own key is the variable the node names as `key_env`, and the env file's
//!   other values reach no container, no `ssh`, and no file of the line's directory.

mod b82_common;

use std::fs;
use std::time::{Duration, Instant};

use b82_common::*;
use factory_core::line::{Control, End, Op, Switch};
use serde_json::Value;

fn status(w: &World) -> Value {
    let text = fs::read_to_string(w.dir.join("status.json")).unwrap_or_else(|e| panic!("status.json: {e}; {}", w.said()));
    serde_json::from_str(&text).unwrap()
}

fn state(w: &World) -> String {
    status(w)["state"].as_str().unwrap_or("").to_string()
}

fn stopped_line() -> Control {
    Control { line: Switch::Stop, ..Control::default() }
}

fn stopped_rig() -> Control {
    let mut c = Control::default();
    c.rigs.insert("G1".into(), Switch::Stop);
    c
}

// ---- an item run ----------------------------------------------------------------------------

#[test]
fn an_item_is_run_and_its_result_is_written_after_its_run_directory() {
    let w = World::new("run");
    let item = w.add_dev("G-0001");
    let mut p = w.once();
    // The result appears by one rename, so whatever the run directory holds at that moment is all it will hold.
    let dir = w.dir.clone();
    let seen = std::thread::spawn(move || {
        let end = Instant::now() + Duration::from_secs(60);
        while Instant::now() < end {
            if dir.join("results/G-0001.json").exists() {
                let stream = fs::read_to_string(dir.join("runs/G-0001/G1/stream.jsonl")).unwrap_or_default();
                return (stream, dir.join("runs/G-0001/crate/solution.txt").exists(), dir.join("runs/G-0001/layers.json").exists());
            }
            std::thread::sleep(Duration::from_millis(3));
        }
        panic!("no result");
    });
    let (stream, crate_ok, layers_ok) = seen.join().unwrap();
    assert_eq!(stream.lines().collect::<Vec<_>>(), DEV_STREAM, "the stream is complete when the result appears: {}", w.said());
    assert!(crate_ok, "the crate holds the workspace when the result appears");
    assert!(layers_ok, "layers.json is written before the result");
    assert_eq!(p.wait(60).code(), Some(0), "{}", w.said());

    let r = w.result("G-0001").expect("a result");
    assert_eq!(r.item, "G-0001");
    assert_eq!(r.end, End::Done);
    assert!(r.tokens > 0, "the tokens come from the stream: {r:?}");
    assert_eq!(w.reader().current().unwrap(), None, "current.json is gone");
    // layers.json holds the hashes the runner computed again, and they are the pin's.
    let layers: Value = serde_json::from_str(&fs::read_to_string(w.dir.join("runs/G-0001/layers.json")).unwrap()).unwrap();
    for (name, hash) in &item.pin.layers {
        assert_eq!(layers[name.as_str()], Value::String(hash.clone()), "layers.json[{name}]");
    }
    assert!(!item.pin.layers.is_empty());
    assert!(!w.gh_called());
}

#[test]
fn the_container_is_named_labelled_and_given_the_nodes_key_prompt_puzzle_and_layers() {
    let w = World::new("argv");
    w.add_dev("G-0001");
    let mut p = w.once();
    assert_eq!(p.wait(60).code(), Some(0), "{}", w.said());
    let name = dev_name("G-0001");
    assert_eq!(name, "af-g-g-0001-g1");
    let runs = w.docker_runs_of(&name);
    assert_eq!(runs.len(), 1, "one container: {:?}", w.docker_calls());
    let argv = &runs[0];
    assert!(has_pair(argv, "--label", "af.line=G") && has_pair(argv, "--label", "af.item=G-0001"), "labels: {argv:?}");
    assert!(has_pair(argv, "--network", "af-rigs"), "{argv:?}");
    assert!(argv.iter().any(|a| a == "af-puzzle:stage0"), "the image: {argv:?}");
    assert!(has_pair(argv, "--append-system-prompt-file", "/layers/append-system-prompt.md"), "the node's flags: {argv:?}");
    let envs = all_after(argv, "--env");
    assert!(envs.contains(&format!("ANTHROPIC_API_KEY={OWN_KEY}").as_str()), "the key the node names: {envs:?}");
    assert!(envs.contains(&"ANTHROPIC_BASE_URL=http://litellm:4000"), "{envs:?}");
    let mounts = all_after(argv, "--mount");
    let src = |dst: &str| mounts.iter().find(|m| m.contains(dst)).map(|m| m.split("src=").nth(1).unwrap().split(',').next().unwrap().to_string());
    assert!(src("dst=/work").is_some_and(|s| s.ends_with("lines/G/runs/G-0001/crate")), "the crate is the workspace: {mounts:?}");
    assert!(src("dst=/puzzle").is_some_and(|s| s.ends_with("items/G-0001/puzzle")), "{mounts:?}");
    assert!(mounts.iter().any(|m| m.contains("dst=/puzzle") && m.contains("readonly")), "the puzzle is read-only: {mounts:?}");
    assert!(mounts.iter().any(|m| m.contains("dst=/layers") && m.contains("readonly")), "{mounts:?}");
    assert!(!mounts.iter().any(|m| m.contains("docker.sock")), "{mounts:?}");
    assert_eq!(w.seen(&name, "prompt"), USER_PROMPT, "the prompt is on stdin");
    assert_eq!(w.seen(&name, "puzzle.md"), PUZZLE_MD);
    assert!(w.seen(&name, "layers").contains("append-system-prompt.md"));
    let prompt = fs::read_to_string(w.dir.join("runs/G-0001/G1/prompt.md")).unwrap();
    assert_eq!(prompt, USER_PROMPT, "the node's run directory holds the prompt it was given");
}

#[test]
fn the_runner_writes_current_and_status_while_an_item_runs_and_idle_when_it_is_done() {
    let w = World::new("working");
    w.add_dev("G-0001");
    let name = dev_name("G-0001");
    w.hold(&name);
    let mut p = w.once();
    w.wait_started(&name);
    w.wait_for("current.json", || w.reader().current().unwrap().is_some());
    let cur = w.reader().current().unwrap().unwrap();
    assert_eq!((cur.item.as_str(), cur.node.as_str()), ("G-0001", "G1"));
    assert!(!cur.started_at.is_empty());
    w.wait_for("status working", || fs::read_to_string(w.dir.join("status.json")).is_ok_and(|t| t.contains("working")));
    let s = status(&w);
    assert_eq!((s["state"].as_str(), s["item"].as_str(), s["node"].as_str()), (Some("working"), Some("G-0001"), Some("G1")), "{s}");
    w.release(&name);
    assert_eq!(p.wait(60).code(), Some(0), "{}", w.said());
    assert_eq!(state(&w), "idle", "nothing is left to run");
    assert_eq!(w.reader().current().unwrap(), None);
}

#[test]
fn an_empty_line_is_idle_and_starts_nothing_and_a_dev_line_never_uses_ssh() {
    let w = World::new("idle");
    let mut p = w.once();
    assert_eq!(p.wait(60).code(), Some(0), "{}", w.said());
    assert_eq!(state(&w), "idle");
    assert!(w.docker_runs().is_empty());
    assert!(w.ssh_cmds().is_empty(), "no af-remote stop for a line with no laptop seat: {:?}", w.ssh_cmds());
    // A line whose items all ran on dev sends none either, whatever the env file holds.
    w.add_dev("G-0001");
    let mut p = w.once();
    assert_eq!(p.wait(60).code(), Some(0), "{}", w.said());
    assert_eq!(w.end("G-0001").as_deref(), Some("done"));
    assert!(w.ssh_cmds().is_empty(), "{:?}", w.ssh_cmds());
}

#[test]
fn an_item_whose_after_has_no_result_is_passed_over_and_the_next_is_taken() {
    let w = World::new("after");
    let mut first = w.make("G-0002", Place::Dev);
    first.after = "G-0001".into();
    w.push(&first);
    w.add_dev("G-0003");
    let mut p = w.once();
    assert_eq!(p.wait(60).code(), Some(0), "{}", w.said());
    assert_eq!(w.end("G-0003").as_deref(), Some("done"));
    assert_eq!(w.end("G-0002"), None, "an item waiting on a part 1 that has no result is not started");
    assert!(w.docker_runs_of(&dev_name("G-0002")).is_empty());
    assert_eq!(state(&w), "waiting", "pending items wait on `after`");
}

#[test]
fn a_bundle_may_be_named_by_an_absolute_path_and_its_work_files_start_the_crate() {
    let w = World::new("absolute");
    let mut item = w.make("G-0001", Place::Dev);
    let bundle = w.dir.join("items/G-0001");
    fs::create_dir_all(bundle.join("nodes/G1/work")).unwrap();
    fs::write(bundle.join("nodes/G1/work/notes.txt"), "start here\n").unwrap();
    item.pin = pin_of(&bundle);
    item.bundle = bundle.clone();
    w.push(&item);
    let mut p = w.once();
    assert_eq!(p.wait(60).code(), Some(0), "{}", w.said());
    assert_eq!(w.end("G-0001").as_deref(), Some("done"), "{}", w.said());
    assert!(w.seen(&dev_name("G-0001"), "work").contains("notes.txt"), "the container starts with the work files");
    assert_eq!(fs::read_to_string(w.dir.join("runs/G-0001/crate/notes.txt")).unwrap(), "start here\n");
}

// ---- reset ----------------------------------------------------------------------------------

#[test]
fn a_reset_during_a_dev_node_ends_the_item_as_reset_within_five_seconds_and_the_next_item_starts() {
    let w = World::new("reset");
    w.add_dev("G-0001");
    w.add_dev("G-0002");
    let (n1, n2) = (dev_name("G-0001"), dev_name("G-0002"));
    w.hold(&n1);
    let mut p = w.once();
    w.wait_started(&n1);
    let t0 = Instant::now();
    w.ctl.append(&Op::Reset { item: "G-0001".into() }).unwrap();
    let r = w.wait_result("G-0001");
    let took = t0.elapsed();
    assert_eq!(r.end, End::Reset, "{r:?}");
    assert!(took <= Duration::from_secs(5), "the reset took effect in {took:?}");
    assert!(w.kills().contains(&n1), "its container is killed: {:?}; {}", w.kills(), w.said());
    w.wait_started(&n2);
    assert_eq!(p.wait(60).code(), Some(0), "{}", w.said());
    assert_eq!(w.end("G-0001").as_deref(), Some("reset"));
    assert_eq!(w.end("G-0002").as_deref(), Some("done"), "the next item runs");
    assert!(!w.kills().contains(&n2));
    assert_eq!(w.reader().current().unwrap(), None);
    assert!(!w.gh_called());
}

#[test]
fn a_reset_appended_before_the_item_started_is_ignored() {
    // Before the runner started.
    let w = World::new("old-reset");
    w.add_dev("G-0001");
    w.ctl.append(&Op::Reset { item: "G-0001".into() }).unwrap();
    let mut p = w.once();
    assert_eq!(p.wait(60).code(), Some(0), "{}", w.said());
    assert_eq!(w.end("G-0001").as_deref(), Some("done"), "an old reset never aborts a later run of the item");
    assert!(w.kills().is_empty());

    // While an earlier item ran: the reset names the item that has not started.
    let w = World::new("early-reset");
    w.add_dev("G-0001");
    w.add_dev("G-0002");
    let n1 = dev_name("G-0001");
    w.hold(&n1);
    let mut p = w.once();
    w.wait_started(&n1);
    w.ctl.append(&Op::Reset { item: "G-0002".into() }).unwrap();
    w.release(&n1);
    assert_eq!(p.wait(60).code(), Some(0), "{}", w.said());
    assert_eq!(w.end("G-0001").as_deref(), Some("done"));
    assert_eq!(w.end("G-0002").as_deref(), Some("done"), "a reset of an item not yet started is old by the time it starts");
    assert!(w.kills().is_empty());
}

// ---- stops ----------------------------------------------------------------------------------

/// Items 1 and 2; `stop` is applied while 1 runs. Item 1 finishes as `done` and 2 never starts.
fn a_stop_during_an_item(name: &str, stop: impl Fn(&World)) {
    let w = World::new(name);
    w.add_dev("G-0001");
    w.add_dev("G-0002");
    let n1 = dev_name("G-0001");
    w.hold(&n1);
    let mut p = w.once();
    w.wait_started(&n1);
    stop(&w);
    w.release(&n1);
    assert_eq!(p.wait(60).code(), Some(0), "{}", w.said());
    assert_eq!(w.end("G-0001").as_deref(), Some("done"), "the running item finishes: {}", w.said());
    assert!(w.kills().is_empty(), "nothing is killed: {:?}", w.kills());
    assert_eq!(w.end("G-0002"), None, "nothing more starts");
    assert!(w.docker_runs_of(&dev_name("G-0002")).is_empty());
    assert_eq!(state(&w), "stopped");
}

/// Items 1 and 2, stopped before the runner starts: nothing starts.
fn a_stop_before_any_item(name: &str, stop: impl Fn(&World)) {
    let w = World::new(name);
    w.add_dev("G-0001");
    stop(&w);
    let mut p = w.once();
    assert_eq!(p.wait(60).code(), Some(0), "{}", w.said());
    assert!(w.docker_runs().is_empty(), "{:?}", w.docker_calls());
    assert_eq!(w.end("G-0001"), None);
    assert_eq!(state(&w), "stopped");
}

fn stop_file(w: &World) {
    fs::write(w.af.join("STOP"), "").unwrap();
}

#[test]
fn a_line_stopped_during_an_item_finishes_it_and_starts_nothing_more() {
    a_stop_during_an_item("line-stop", |w| w.write_control(&stopped_line()));
    a_stop_before_any_item("line-stop-first", |w| w.write_control(&stopped_line()));
}

#[test]
fn a_rig_stopped_during_an_item_finishes_it_and_starts_nothing_more() {
    a_stop_during_an_item("rig-stop", |w| w.write_control(&stopped_rig()));
    a_stop_before_any_item("rig-stop-first", |w| w.write_control(&stopped_rig()));
}

#[test]
fn the_factory_stop_file_does_the_same() {
    a_stop_during_an_item("factory-stop", stop_file);
    a_stop_before_any_item("factory-stop-first", stop_file);
}

#[test]
fn a_line_started_again_runs_what_it_held() {
    let w = World::new("restart");
    w.add_dev("G-0001");
    w.write_control(&stopped_line());
    let mut p = w.once();
    assert_eq!(p.wait(60).code(), Some(0), "{}", w.said());
    assert_eq!(w.end("G-0001"), None);
    w.write_control(&Control::default());
    let mut p = w.once();
    assert_eq!(p.wait(60).code(), Some(0), "{}", w.said());
    assert_eq!(w.end("G-0001").as_deref(), Some("done"));
}

// ---- pins -----------------------------------------------------------------------------------

#[test]
fn a_new_pin_makes_the_runner_exit_only_between_items() {
    let w = World::new("pin");
    w.add_dev("G-0001");
    w.add_dev("G-0002");
    let n1 = dev_name("G-0001");
    w.hold(&n1);
    // Not `--once`: only the pin ends this runner.
    let mut p = w.spawn(&[LINE], &[("AF_LINE_VERSION", "aaa111")]);
    w.wait_started(&n1);
    w.write_control(&Control { pin: Some("bbb222".into()), ..Control::default() });
    std::thread::sleep(Duration::from_secs(3));
    assert!(p.alive(), "the runner does not exit while an item runs: {}", w.said());
    assert!(w.kills().is_empty());
    assert_eq!(w.end("G-0001"), None);
    w.release(&n1);
    let status = p.wait(60);
    assert_eq!(status.code(), Some(0), "systemd starts the pinned runner after an exit 0: {}", w.said());
    assert_eq!(w.end("G-0001").as_deref(), Some("done"), "the running item finished first");
    assert_eq!(w.end("G-0002"), None, "the item after it is left to the pinned runner");
    assert!(w.docker_runs_of(&dev_name("G-0002")).is_empty());
}

#[test]
fn a_pin_to_the_runners_own_version_changes_nothing() {
    let w = World::new("own-pin");
    w.add_dev("G-0001");
    w.add_dev("G-0002");
    w.write_control(&Control { pin: Some("aaa111".into()), ..Control::default() });
    let mut p = w.spawn(&[LINE, "--once"], &[("AF_LINE_VERSION", "aaa111")]);
    assert_eq!(p.wait(60).code(), Some(0), "{}", w.said());
    assert_eq!(w.end("G-0001").as_deref(), Some("done"));
    assert_eq!(w.end("G-0002").as_deref(), Some("done"));
}

#[test]
fn an_item_whose_layer_hashes_differ_from_its_pin_ends_pin_mismatch_with_no_container() {
    let w = World::new("mismatch");
    w.add_dev("G-0001");
    // A layer changes after the item was pinned.
    fs::write(w.dir.join("items/G-0001/nodes/G1/layers/append-system-prompt.md"), "ADAPTER, edited\n").unwrap();
    w.add_dev("G-0002");
    let mut p = w.once();
    assert_eq!(p.wait(60).code(), Some(0), "{}", w.said());
    let r = w.result("G-0001").expect("a result");
    assert_eq!(r.end, End::PinMismatch, "{r:?}");
    assert_eq!(r.end.as_str(), "pin mismatch");
    assert!(w.docker_runs_of(&dev_name("G-0001")).is_empty(), "no container for it: {:?}", w.docker_calls());
    assert_eq!(w.end("G-0002").as_deref(), Some("done"), "the next item runs");

    // The user prompt is a layer too.
    let w = World::new("mismatch-prompt");
    w.add_dev("G-0001");
    fs::write(w.dir.join("items/G-0001/nodes/G1/prompt.md"), "A different prompt.\n").unwrap();
    let mut p = w.once();
    assert_eq!(p.wait(60).code(), Some(0), "{}", w.said());
    assert_eq!(w.end("G-0001").as_deref(), Some("pin mismatch"));
    assert!(w.docker_runs().is_empty());
}

// ---- gh and keys ------------------------------------------------------------------------------

#[test]
fn a_gh_on_path_is_never_run() {
    let w = World::new("no-gh");
    assert!(w.bin.join("gh").exists(), "the control: the fake gh is first on the runner's PATH");
    w.add_dev("G-0001");
    w.add_dev("G-0002");
    w.add_dev("G-0003");
    let n2 = dev_name("G-0002");
    w.hold(&n2);
    let mut p = w.once();
    w.wait_started(&n2);
    w.ctl.append(&Op::Reset { item: "G-0002".into() }).unwrap();
    assert_eq!(p.wait(60).code(), Some(0), "{}", w.said());
    assert_eq!(w.end("G-0001").as_deref(), Some("done"));
    assert_eq!(w.end("G-0002").as_deref(), Some("reset"));
    assert_eq!(w.end("G-0003").as_deref(), Some("done"));
    assert!(!w.gh_called(), "gh was run: {}", fs::read_to_string(w.f.join("gh-called")).unwrap_or_default());
}

#[test]
fn only_the_lines_own_key_reaches_a_container_and_no_key_is_written_to_the_line() {
    let w = World::new("keys");
    w.add_dev("G-0001");
    let mut p = w.once();
    assert_eq!(p.wait(60).code(), Some(0), "{}", w.said());
    assert_eq!(w.end("G-0001").as_deref(), Some("done"));
    let argv = &w.docker_runs()[0];
    assert!(argv.iter().any(|a| a.contains(OWN_KEY)), "the control: the node's own key is passed: {argv:?}");
    w.assert_keys_stay_put(&[OWN_KEY]);
    let env_log = fs::read_to_string(w.f.join("docker-env.log")).unwrap();
    assert!(!env_log.contains("GH_TOKEN"), "no docker call runs with a gh token in its environment");
}
