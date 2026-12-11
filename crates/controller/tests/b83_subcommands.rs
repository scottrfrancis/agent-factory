//! Acceptance tests for B-83's controls and backlog subcommands (docs/line-backlogs.md 2.5): the
//! real `controller` binary, run in a factory checkout (its working directory, a git repository)
//! with `$AF_HOME` and a fake `gh`. Every control is a subcommand, so the controller stays the one
//! writer of `STOP`, `control.json` and `backlog.jsonl`.
//!
//! The contract, all with exit status 0 on success, a message on standard error and a non-zero
//! status (2 for a command line that does not parse) on failure, and nothing changed on failure:
//!
//! * `controller stop [REASON]` writes `$AF_HOME/STOP` (its text is the reason and a newline, or
//!   empty); `controller start` deletes it, and is not an error when it is absent.
//! * `controller line <L> stop|start` sets `line` in `lines/<L>/control.json`;
//!   `controller line <L> fill auto|manual` sets `fill`. Other fields of the file are kept.
//! * `controller rig <R> stop|start`, with R a line's letter and a number (`G1`, `B3`), sets that
//!   rig's switch in its line's `control.json`. `start` leaves the rig running (not stopped).
//!   `G`, `g1` and `1` are not rigs.
//! * `controller line <L> reset [ID]` appends `reset` for ID, or for the item in `current.json`
//!   when there is no ID; with no ID and nothing in progress it appends nothing and exits 0.
//! * `controller line <L> pin SHA` points `$AF_HOME/lines/<L>/bin/af-line` at the existing
//!   `$AF_HOME/bin/af-line-<SHA>` and writes `pin` in `control.json`. A missing binary is an
//!   error that changes nothing. Building the binary is out of scope.
//! * `controller backlog <L> add --issue N [--front | --back | --before ID] [--commit SHA]` reads
//!   issue N of the data repo with `gh issue view N --repo <data repo> --json ...`, the input with
//!   a clone of the data repo as the pass does, renders the item from SHA (default: `HEAD`) of the
//!   checkout in the working directory, and appends an `add` at the position (default: back).
//!   The item's `run` is 1 more than the line's adds for the issue (a person may add an issue
//!   again). It prints the new item's id on a line of its own, first on standard output.
//! * `controller backlog <L> move ID --front | --back | --before ID2`.
//! * `controller backlog <L> remove ID` appends `remove`; an ID with no `add`, or whose result
//!   exists, is an error.
//! * `controller backlog <L> show` prints the folded backlog, one line for each item in order,
//!   with its id, and its state: `pending`, `running` (it is `current.json`'s and has no
//!   result) or `done` and its end (the result's `end` text). It writes nothing.
//! * `controller campaign add FILE` is in b83_campaign.rs.
//!
//! No subcommand logs, or keeps a clone or a temporary file, under `$AF_HOME`: what it clones of
//! the data repo goes to a temporary directory it removes, so the only paths that change are
//! those of the handle (`STOP`, `backlog.jsonl`, `control.json`, `items/`) and `pin`'s link.

mod b83_common;

use std::fs;
use std::path::Path;

use b83_common::*;
use factory_core::line::{Control, Current, End, Fill, LineResult, Op, Runner, Switch};

fn runner(c: &Cli, l: &str) -> Runner {
    Runner::open(&c.line_dir(l)).unwrap()
}

fn ops(c: &Cli, l: &str) -> Vec<Op> {
    c.reader(l).ops().unwrap()
}

fn control(c: &Cli, l: &str) -> Control {
    c.reader(l).control().unwrap()
}

fn order(c: &Cli, l: &str) -> Vec<String> {
    c.reader(l).order().unwrap()
}

fn ids(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

/// The files a subcommand may write: through the controller's handle, `backlog.jsonl`,
/// `control.json` and `items/`, and `STOP`; and for `pin`, the line's link.
fn allowed(path: &str) -> bool {
    path == "STOP"
        || path.ends_with("/backlog.jsonl")
        || path.ends_with("/control.json")
        || path.contains("/items/")
        || path.ends_with("/bin/af-line")
}

/// Runs `args`, and checks that what changed under `$AF_HOME` is only what the controller's handle
/// writes, that the runner's files are byte for byte what they were, and no temporary file is left.
fn through_the_handle(c: &Cli, args: &[&str]) -> String {
    let before = c.snapshot();
    let out = c.ok(args);
    let after = c.snapshot();
    for p in changed(&before, &after) {
        assert!(allowed(&p), "controller {args:?} wrote {p}, which is not the controller's to write");
    }
    for (p, bytes) in &before {
        if ["/current.json", "/status.json", "/runs/", "/results/", "/verdicts/"].iter().any(|k| p.contains(k)) {
            assert_eq!(after.get(p), Some(bytes), "controller {args:?} touched the runner's {p}");
        }
    }
    assert!(!after.keys().any(|p| p.contains(".tmp")), "a temporary file is left: {:?}", after.keys().collect::<Vec<_>>());
    out
}

/// A world in which line G runs an item and has a result for another, written by the runner.
fn busy(name: &str) -> Cli {
    let mut c = cli(name);
    c.rerun(301, 1, &["rig-g"]);
    c.rerun(302, 1, &["rig-g"]);
    c.rerun(303, 1, &["rig-g"]);
    c.ok(&["backlog", "G", "add", "--issue", "301"]);
    c.ok(&["backlog", "G", "add", "--issue", "302"]);
    c.ok(&["backlog", "G", "add", "--issue", "303"]);
    let r = runner(&c, "G");
    r.write_result(&LineResult { item: "G-0001".into(), end: End::Wall, tokens: 9, seconds: 8, detail: "d".into() }).unwrap();
    r.write_run_file("G-0001", "stream.jsonl", b"{}\n").unwrap();
    r.set_current(&Current { item: "G-0002".into(), node: "G1".into(), started_at: "2026-12-11T10:00:00Z".into() }).unwrap();
    r.write_status(&serde_json::json!({"state": "working"})).unwrap();
    c
}

#[test]
fn stop_and_start_write_and_delete_the_factorys_stop_file() {
    let c = cli("stop-start");
    through_the_handle(&c, &["stop", "disk is full"]);
    assert_eq!(fs::read_to_string(c.home().join("STOP")).unwrap().trim_end(), "disk is full");
    through_the_handle(&c, &["start"]);
    assert!(!c.home().join("STOP").exists());
    through_the_handle(&c, &["stop"]);
    assert!(c.home().join("STOP").exists(), "stopped with no reason");
    through_the_handle(&c, &["start"]);
    through_the_handle(&c, &["start"]);
    assert!(!c.home().join("STOP").exists());
}

#[test]
fn a_line_is_stopped_started_and_set_to_fill_auto_or_manual() {
    let c = cli("line-switches");
    through_the_handle(&c, &["line", "G", "stop"]);
    assert_eq!(control(&c, "G").line, Switch::Stop);
    through_the_handle(&c, &["line", "G", "fill", "manual"]);
    let ctl = control(&c, "G");
    assert_eq!((ctl.line, ctl.fill), (Switch::Stop, Fill::Manual), "the stop is kept when the fill changes");
    through_the_handle(&c, &["line", "G", "start"]);
    assert_eq!((control(&c, "G").line, control(&c, "G").fill), (Switch::Run, Fill::Manual));
    through_the_handle(&c, &["line", "G", "fill", "auto"]);
    assert_eq!(control(&c, "G").fill, Fill::Auto);
    assert!(!c.line_dir("B").exists(), "another line is untouched");
}

#[test]
fn a_rig_is_stopped_and_started_and_stops_its_line() {
    let c = cli("rig-switches");
    through_the_handle(&c, &["rig", "B3", "stop"]);
    let ctl = control(&c, "B");
    assert_eq!(ctl.rigs.get("B3"), Some(&Switch::Stop));
    assert_eq!(ctl.line, Switch::Run, "the line's own switch is not touched");
    assert!(ctl.stopped(), "a stopped rig stops its line (2.5)");
    through_the_handle(&c, &["rig", "B1", "stop"]);
    through_the_handle(&c, &["rig", "B3", "start"]);
    let ctl = control(&c, "B");
    assert_ne!(ctl.rigs.get("B3"), Some(&Switch::Stop));
    assert_eq!(ctl.rigs.get("B1"), Some(&Switch::Stop), "B1 stays stopped");
    through_the_handle(&c, &["rig", "B1", "start"]);
    assert!(!control(&c, "B").stopped());
}

#[test]
fn a_command_line_that_does_not_parse_is_refused_and_writes_nothing() {
    let c = cli("usage");
    c.ok(&["line", "G", "start"]);
    c.ok(&["rig", "G1", "start"]);
    let before = c.snapshot();
    for args in [
        vec!["rig", "G", "stop"],
        vec!["rig", "g1", "stop"],
        vec!["rig", "1", "stop"],
        vec!["line", "G", "frobnicate"],
        vec!["line", "G", "fill", "sometimes"],
        vec!["line", "GG", "stop"],
        vec!["line", "g", "stop"],
        vec!["backlog", "G"],
        vec!["backlog", "G", "add"],
        vec!["backlog", "G", "add", "--issue", "x"],
        vec!["backlog", "G", "add", "--issue", "1", "--front", "--back"],
        vec!["backlog", "G", "move", "G-0001"],
        vec!["backlog", "G", "frobnicate"],
        vec!["campaign"],
    ] {
        let o = c.run(&args);
        assert_eq!(o.status.code(), Some(2), "controller {args:?}: {}", String::from_utf8_lossy(&o.stderr));
    }
    assert_eq!(changed(&before, &c.snapshot()), Vec::<String>::new());
}

#[test]
fn reset_names_the_item_in_progress_or_the_one_given() {
    let c = busy("reset");
    let n = ops(&c, "G").len();
    through_the_handle(&c, &["line", "G", "reset"]);
    assert_eq!(ops(&c, "G").len(), n + 1);
    assert_eq!(ops(&c, "G").last(), Some(&Op::Reset { item: "G-0002".into() }), "the item in progress");
    through_the_handle(&c, &["line", "G", "reset", "G-0002"]);
    assert_eq!(ops(&c, "G").last(), Some(&Op::Reset { item: "G-0002".into() }));
    assert_eq!(ops(&c, "G").len(), n + 2);
}

#[test]
fn a_reset_with_nothing_in_progress_does_nothing() {
    let mut c = cli("reset-idle");
    c.rerun(301, 1, &["rig-g"]);
    c.ok(&["backlog", "G", "add", "--issue", "301"]);
    let n = ops(&c, "G").len();
    through_the_handle(&c, &["line", "G", "reset"]);
    assert_eq!(ops(&c, "G").len(), n, "no operation appended");
}

#[test]
fn pin_points_the_lines_runner_at_an_installed_binary_and_writes_the_pin() {
    let c = cli("pin");
    fs::create_dir_all(c.home().join("bin")).unwrap();
    let bin = c.home().join("bin/af-line-abc1234");
    fs::write(&bin, "#!/bin/sh\n").unwrap();
    through_the_handle(&c, &["line", "G", "pin", "abc1234"]);
    assert_eq!(control(&c, "G").pin.as_deref(), Some("abc1234"));
    let link = c.line_dir("G").join("bin/af-line");
    assert_eq!(link.canonicalize().unwrap(), bin.canonicalize().unwrap());
    // A newer pin moves the link.
    let bin2 = c.home().join("bin/af-line-def5678");
    fs::write(&bin2, "#!/bin/sh\n# newer\n").unwrap();
    through_the_handle(&c, &["line", "G", "pin", "def5678"]);
    assert_eq!(link.canonicalize().unwrap(), bin2.canonicalize().unwrap());
    assert_eq!(control(&c, "G").pin.as_deref(), Some("def5678"));
}

#[test]
fn pinning_a_binary_that_is_not_installed_is_an_error_that_changes_nothing() {
    let c = cli("pin-missing");
    let before = c.snapshot();
    let err = c.fails(&["line", "G", "pin", "deadbee"]);
    assert!(err.contains("af-line-deadbee"), "the error names the binary: {err}");
    assert_eq!(changed(&before, &c.snapshot()), Vec::<String>::new());
    assert!(!c.line_dir("G").join("bin").exists() && !c.line_dir("G").join("control.json").exists());
}

#[test]
fn adding_an_issue_renders_an_item_from_the_checkouts_head_and_appends_it() {
    let mut c = cli("add");
    c.rerun(301, 1, &["rig-d"]);
    let out = through_the_handle(&c, &["backlog", "D", "add", "--issue", "301"]);
    assert_eq!(out.lines().next().unwrap().trim(), "D-0001", "the new id first on standard output");
    assert_eq!(order(&c, "D"), ids(&["D-0001"]));
    let item = c.reader("D").item("D-0001").unwrap().unwrap();
    assert_eq!((item.issue, item.year, item.day, item.part, item.mode.as_str(), item.run), (301, 2026, 5, 1, "rerun", 1));
    assert!(!item.added_by.is_empty() && !item.added_at.is_empty());
    assert_pin(&c.line_dir("D"), &item, &c.checkout.c2);
    let node = bundle_dir(&c.line_dir("D"), &item).join("nodes/D1");
    assert!(read(&node, "work/AGENTS.md").contains("[two]"), "HEAD's recipe, not the dirty tree's");
    assert!(!read(&node, "work/AGENTS.md").contains("dirty"));
    assert_eq!(read(&bundle_dir(&c.line_dir("D"), &item), "puzzle/puzzle.md"), CLEAN);
    assert_eq!(fs::read_to_string(bundle_dir(&c.line_dir("D"), &item).join("puzzle/input.txt")).unwrap(), INPUT, "the data repo's input");
    assert!(c.w.log("gh.log").contains("issue view 301"), "the issue is read with gh issue view");
}

#[test]
fn adding_with_a_commit_renders_from_that_commit() {
    let mut c = cli("add-commit");
    c.live(302, 1);
    c.ok(&["backlog", "D", "add", "--issue", "302", "--commit", &c.checkout.c1.clone()]);
    let item = c.reader("D").item("D-0001").unwrap().unwrap();
    assert_eq!(item.mode, "live");
    assert_pin(&c.line_dir("D"), &item, &c.checkout.c1);
    let node = bundle_dir(&c.line_dir("D"), &item).join("nodes/D1");
    assert!(read(&node, "work/AGENTS.md").contains("[one]"));
    assert_eq!(item.limits.wall_seconds, 2700, "that commit's rigs.toml");
}

#[test]
fn adding_puts_the_item_at_the_front_the_back_or_before_another() {
    let mut c = cli("add-position");
    for n in 301..=305 {
        c.rerun(n, 1, &["rig-d"]);
    }
    c.ok(&["backlog", "D", "add", "--issue", "301"]);
    c.ok(&["backlog", "D", "add", "--issue", "302", "--back"]);
    c.ok(&["backlog", "D", "add", "--issue", "303", "--front"]);
    c.ok(&["backlog", "D", "add", "--issue", "304", "--before", "D-0002"]);
    assert_eq!(order(&c, "D"), ids(&["D-0003", "D-0001", "D-0004", "D-0002"]));
    // The same issue again is a new run on the line.
    c.ok(&["backlog", "D", "add", "--issue", "301"]);
    let again = c.reader("D").item("D-0005").unwrap().unwrap();
    assert_eq!((again.issue, again.run), (301, 2));
}

#[test]
fn an_add_that_cannot_render_changes_nothing() {
    let mut c = cli("add-fails");
    c.rerun(301, 1, &["rig-d"]);
    let before = c.snapshot();
    assert!(c.fails(&["backlog", "D", "add", "--issue", "999"]).contains("999"), "the error names the issue");
    let nope = "0123456789abcdef0123456789abcdef01234567";
    assert!(c.fails(&["backlog", "D", "add", "--issue", "301", "--commit", nope]).contains(nope), "the error names the commit");
    assert!(c.fails(&["backlog", "X", "add", "--issue", "301"]).contains("rig-x"), "the error names the missing rig");
    assert_eq!(changed(&before, &c.snapshot()), Vec::<String>::new(), "no backlog, no control file, no half bundle");
}

#[test]
fn moving_and_removing_reorder_the_backlog_and_a_remove_needs_a_pending_item() {
    let mut c = cli("move-remove");
    for n in 301..=304 {
        c.rerun(n, 1, &["rig-d"]);
        c.ok(&["backlog", "D", "add", "--issue", &n.to_string()]);
    }
    assert_eq!(order(&c, "D"), ids(&["D-0001", "D-0002", "D-0003", "D-0004"]));
    through_the_handle(&c, &["backlog", "D", "move", "D-0004", "--front"]);
    assert_eq!(order(&c, "D"), ids(&["D-0004", "D-0001", "D-0002", "D-0003"]));
    through_the_handle(&c, &["backlog", "D", "move", "D-0004", "--before", "D-0003"]);
    assert_eq!(order(&c, "D"), ids(&["D-0001", "D-0002", "D-0004", "D-0003"]));
    through_the_handle(&c, &["backlog", "D", "move", "D-0001", "--back"]);
    assert_eq!(order(&c, "D"), ids(&["D-0002", "D-0004", "D-0003", "D-0001"]));
    through_the_handle(&c, &["backlog", "D", "remove", "D-0004"]);
    assert_eq!(order(&c, "D"), ids(&["D-0002", "D-0003", "D-0001"]));
    // An item with a result is not pending, and an id that was never added is no item.
    runner(&c, "D")
        .write_result(&LineResult { item: "D-0002".into(), end: End::Done, tokens: 1, seconds: 1, detail: String::new() })
        .unwrap();
    let n = ops(&c, "D").len();
    assert!(c.fails(&["backlog", "D", "remove", "D-0002"]).contains("D-0002"));
    assert!(c.fails(&["backlog", "D", "remove", "D-0099"]).contains("D-0099"));
    assert!(c.fails(&["backlog", "D", "move", "D-0099", "--front"]).contains("D-0099"));
    assert_eq!(ops(&c, "D").len(), n, "a refused command appends nothing");
}

#[test]
fn show_prints_the_folded_backlog_with_each_items_state() {
    let c = busy("show");
    let before = c.snapshot();
    let out = through_the_handle(&c, &["backlog", "G", "show"]);
    assert_eq!(changed(&before, &c.snapshot()), Vec::<String>::new(), "show writes nothing");
    let lines: Vec<&str> = out.lines().filter(|l| !l.trim().is_empty()).collect();
    assert_eq!(lines.len(), 3, "one line for each item: {out}");
    for (line, id) in lines.iter().zip(["G-0001", "G-0002", "G-0003"]) {
        assert!(line.contains(id), "{line} should name {id}, in the backlog's order");
    }
    assert!(lines[0].contains("done") && lines[0].contains("wall"), "done, with its end: {}", lines[0]);
    assert!(lines[1].contains("running"), "{}", lines[1]);
    assert!(lines[2].contains("pending"), "{}", lines[2]);
    assert!(!lines[2].contains("running") && !lines[2].contains("done"));
}

#[test]
fn show_leaves_out_what_was_removed_and_an_empty_line_prints_nothing() {
    let c = busy("show-removed");
    c.ok(&["backlog", "G", "remove", "G-0003"]);
    let out = c.ok(&["backlog", "G", "show"]);
    assert!(!out.contains("G-0003"));
    assert_eq!(c.ok(&["backlog", "D", "show"]).trim(), "", "a line with no backlog");
}

#[test]
fn every_subcommand_leaves_the_runners_files_as_they_were() {
    let c = busy("handle-only");
    let runner_files: Vec<String> = files(&c.line_dir("G")).into_iter().filter(|f| !(f == "backlog.jsonl" || f == "control.json" || f.starts_with("items/"))).collect();
    assert!(runner_files.iter().any(|f| f == "current.json") && runner_files.iter().any(|f| f.starts_with("results/")));
    for args in [
        vec!["stop", "why"],
        vec!["start"],
        vec!["line", "G", "stop"],
        vec!["line", "G", "start"],
        vec!["line", "G", "fill", "manual"],
        vec!["line", "G", "fill", "auto"],
        vec!["rig", "G1", "stop"],
        vec!["rig", "G1", "start"],
        vec!["line", "G", "reset"],
        vec!["backlog", "G", "move", "G-0003", "--front"],
        vec!["backlog", "G", "remove", "G-0003"],
        vec!["backlog", "G", "show"],
    ] {
        through_the_handle(&c, &args);
    }
    let mut c = c;
    c.rerun(304, 1, &["rig-g"]);
    through_the_handle(&c, &["backlog", "G", "add", "--issue", "304", "--commit", &c.checkout.c1.clone()]);
    let first = Path::new("items").join("G-0004");
    assert!(c.line_dir("G").join(first).is_dir());
}
