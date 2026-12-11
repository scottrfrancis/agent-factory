//! Acceptance tests for B-83's fill policies (docs/line-backlogs.md 2.7), at function level. The
//! pass does not call them yet: B-84 decides which lines the pass hands to runners.
//!
//! API assumed, in the `controller` crate, module `fill`:
//!
//! * `FillIssue { number: u64, mode: String, rigs: Vec<String> }`: an issue as the policy sees it.
//!   `mode` is `live`, `backfill`, `dry-run` or `rerun`; `rigs` are the rig names the issue's
//!   `rig:<name>` labels name (`rig-b`), in order, empty for no label.
//!   `FillIssue::from_labels(number: u64, labels: &[String], dry_run: bool) -> Result<FillIssue, String>`
//!   reads them as `puzzle_pass::mode_of` and `rerun_rigs` do: `dry-run` for a dry run, else `rerun`
//!   with the `rerun` label, else `backfill` with the `backfill` label, else `live`; the rigs only
//!   on a rerun; an invalid `rig:` label is an error.
//! * `fill_issue(home: &Path, issue: &FillIssue, lines: &[char], now: &str,
//!   render: &mut dyn FnMut(char, &str, u32) -> Result<Item, String>) -> Result<Vec<String>, String>`:
//!   applies the default policy of 2.7 to the lines `<home>/lines/<L>/` for each letter of `lines`
//!   (the lines that exist, as `rigs.toml` names them), writing only through
//!   `factory_core::line::Controller`, and returns the ids of the items it added, re-adds
//!   included, in the order added. `render(line, id, run)` makes the item for a line: its id as
//!   `<L>-<NNNN>` (the next number after the highest in the line's log, every add counted, removed
//!   or not, so an id is never reused), its run (1 more than the line's adds for the issue). The
//!   policy sets `added_by` to `fill:<mode>` and `added_at` to `now`.
//!
//! The policy:
//!
//! * An issue whose `fill` is manual on a line adds nothing to it, whatever the issue.
//! * A line the log already holds an `add` for the issue gets nothing again, even when that item
//!   was removed (what Scott took out stays out) or has a result.
//! * Mode `live`, `backfill` or `dry-run`: an add to every line with `fill = auto`, a stopped line
//!   included, at the front behind the live-class items already pending, that is `before` the
//!   first pending item whose mode is `rerun`, or at the back when there is none.
//! * When the line's `current.json` names an item of mode `rerun` that has no result, the live
//!   item's arrival also appends `reset` for that item and adds a re-add of it: a copy with a new
//!   id, `run` one higher, the same bundle, pin and issue, `added_by` `fill:reset`, at `before` the
//!   first pending item after the live item other than the aborted one, or at the back when there
//!   is none. A live item running at the time is not reset.
//! * Mode `rerun`: an add at the back of each line the issue names, a stopped line included, or of
//!   every line with `fill = auto` when it names none. It resets nothing.

mod b83_common;

use std::path::{Path, PathBuf};

use b83_common::temp_dir;
use controller::fill::{FillIssue, fill_issue};
use factory_core::line::{Control, Controller, Current, End, Fill, Item, LineReader, LineResult, Op, Position, Runner, Switch};

const NOW: &str = "2026-12-11T12:00:00Z";

fn home(name: &str) -> PathBuf {
    temp_dir(name)
}

fn line(home: &Path, l: char) -> Controller {
    Controller::open(&home.join("lines").join(l.to_string())).unwrap()
}

fn reader(home: &Path, l: char) -> LineReader {
    LineReader::open(&home.join("lines").join(l.to_string())).unwrap()
}

fn item(id: &str, issue: u64, mode: &str) -> Item {
    let mut i = Item::new(id, issue, 2026, 5, 1);
    i.mode = mode.into();
    i
}

/// Seeds line `l` with items (id, issue, mode), added at the back in order.
fn seed(home: &Path, l: char, items: &[(&str, u64, &str)]) {
    let c = line(home, l);
    for (id, issue, mode) in items {
        c.append(&Op::Add { item: item(id, *issue, mode), position: Position::Back }).unwrap();
    }
}

fn control(home: &Path, l: char, f: impl FnOnce(&mut Control)) {
    let c = line(home, l);
    let mut ctl = c.control().unwrap();
    f(&mut ctl);
    c.write_control(&ctl).unwrap();
}

fn running(home: &Path, l: char, id: &str) {
    let r = Runner::open(&home.join("lines").join(l.to_string())).unwrap();
    r.set_current(&Current { item: id.into(), node: format!("{l}1"), started_at: NOW.into() }).unwrap();
}

fn issue(number: u64, mode: &str, rigs: &[&str]) -> FillIssue {
    FillIssue { number, mode: mode.into(), rigs: rigs.iter().map(|s| s.to_string()).collect() }
}

/// Runs the policy with a renderer that makes a bare item of the issue.
fn fill(home: &Path, i: &FillIssue, lines: &[char]) -> Vec<String> {
    let (n, mode) = (i.number, i.mode.clone());
    fill_issue(home, i, lines, NOW, &mut |l, id, run| {
        assert!(id.starts_with(&format!("{l}-")), "the id {id} names line {l}");
        let mut it = item(id, n, &mode);
        it.run = run;
        Ok(it)
    })
    .unwrap()
}

fn order(home: &Path, l: char) -> Vec<String> {
    reader(home, l).order().unwrap()
}

fn ids(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn a_live_issue_goes_to_the_front_of_every_line_with_fill_auto() {
    let home = home("live-front");
    seed(&home, 'B', &[("B-0001", 10, "rerun"), ("B-0002", 11, "rerun")]);
    seed(&home, 'D', &[("D-0001", 10, "rerun")]);
    let added = fill(&home, &issue(300, "live", &[]), &['B', 'D', 'G']);
    assert_eq!(added.len(), 3, "one item for each line: {added:?}");
    assert_eq!(order(&home, 'B'), ids(&["B-0003", "B-0001", "B-0002"]));
    assert_eq!(order(&home, 'D'), ids(&["D-0002", "D-0001"]));
    assert_eq!(order(&home, 'G'), ids(&["G-0001"]), "a line with no backlog yet gets its first item");
    let it = reader(&home, 'B').item("B-0003").unwrap().unwrap();
    assert_eq!((it.issue, it.mode.as_str(), it.run), (300, "live", 1));
    assert_eq!((it.added_by.as_str(), it.added_at.as_str()), ("fill:live", NOW));
}

#[test]
fn backfill_and_dry_run_items_are_live_class_and_go_to_the_front_too() {
    let home = home("backfill");
    seed(&home, 'D', &[("D-0001", 10, "rerun")]);
    fill(&home, &issue(301, "backfill", &[]), &['D']);
    fill(&home, &issue(302, "dry-run", &[]), &['D']);
    assert_eq!(order(&home, 'D'), ids(&["D-0002", "D-0003", "D-0001"]), "behind the live-class item already there, ahead of the rerun");
}

#[test]
fn a_live_item_goes_behind_a_live_item_already_there() {
    let home = home("behind-live");
    seed(&home, 'D', &[("D-0001", 10, "live"), ("D-0002", 11, "backfill"), ("D-0003", 12, "rerun"), ("D-0004", 13, "rerun")]);
    fill(&home, &issue(300, "live", &[]), &['D']);
    assert_eq!(order(&home, 'D'), ids(&["D-0001", "D-0002", "D-0005", "D-0003", "D-0004"]));
    // With only live items there, it goes to the back.
    let h2 = home_with_live_only();
    fill(&h2, &issue(300, "live", &[]), &['D']);
    assert_eq!(order(&h2, 'D'), ids(&["D-0001", "D-0002"]));
}

fn home_with_live_only() -> PathBuf {
    let h = home("live-only");
    seed(&h, 'D', &[("D-0001", 10, "live")]);
    h
}

#[test]
fn a_live_item_arriving_while_a_rerun_item_runs_adds_a_reset_and_re_adds_the_aborted_item_behind_it() {
    let home = home("preempt");
    let mut aborted = item("D-0001", 10, "rerun");
    aborted.bundle = PathBuf::from("items/D-0001");
    aborted.pin.commit = "c".repeat(40);
    aborted.pin.layers.insert("D1/prompt.md".into(), "h".repeat(64));
    aborted.run = 1;
    let c = line(&home, 'D');
    c.append(&Op::Add { item: aborted.clone(), position: Position::Back }).unwrap();
    seed(&home, 'D', &[("D-0002", 11, "rerun"), ("D-0003", 12, "rerun")]);
    running(&home, 'D', "D-0001");

    let added = fill(&home, &issue(300, "live", &[]), &['D']);
    assert_eq!(added, ids(&["D-0004", "D-0005"]), "the live item, then the aborted item's re-add");

    let ops = reader(&home, 'D').ops().unwrap();
    let resets: Vec<&Op> = ops.iter().filter(|o| matches!(o, Op::Reset { .. })).collect();
    assert_eq!(resets, [&Op::Reset { item: "D-0001".into() }], "one reset, for the item in progress");

    // The runner ends the aborted item as reset; what is pending is then in the order the policy chose.
    let r = Runner::open(&home.join("lines/D")).unwrap();
    r.write_result(&LineResult { item: "D-0001".into(), end: End::Reset, tokens: 5, seconds: 3, detail: String::new() }).unwrap();
    r.clear_current().unwrap();
    assert_eq!(reader(&home, 'D').pending().unwrap(), ids(&["D-0004", "D-0005", "D-0002", "D-0003"]), "live, the aborted item again, then the rest");

    let again = reader(&home, 'D').item("D-0005").unwrap().unwrap();
    assert_eq!((again.issue, again.run, again.mode.as_str()), (10, 2, "rerun"), "the same issue with a new run number");
    assert_eq!((again.bundle, again.pin), (aborted.bundle, aborted.pin), "the same settings and bundle");
    assert_eq!(again.added_by, "fill:reset");
    assert_ne!(again.id, "D-0001", "an id is never reused");
}

#[test]
fn a_live_item_with_only_the_running_rerun_ahead_re_adds_it_at_the_back() {
    let home = home("preempt-alone");
    seed(&home, 'D', &[("D-0001", 10, "rerun")]);
    running(&home, 'D', "D-0001");
    fill(&home, &issue(300, "live", &[]), &['D']);
    let r = Runner::open(&home.join("lines/D")).unwrap();
    r.write_result(&LineResult { item: "D-0001".into(), end: End::Reset, tokens: 0, seconds: 0, detail: String::new() }).unwrap();
    assert_eq!(reader(&home, 'D').pending().unwrap(), ids(&["D-0002", "D-0003"]));
}

#[test]
fn a_live_item_arriving_while_a_live_item_runs_resets_nothing() {
    let home = home("no-reset-live");
    seed(&home, 'D', &[("D-0001", 10, "live"), ("D-0002", 11, "rerun")]);
    running(&home, 'D', "D-0001");
    fill(&home, &issue(300, "live", &[]), &['D']);
    let ops = reader(&home, 'D').ops().unwrap();
    assert!(!ops.iter().any(|o| matches!(o, Op::Reset { .. })), "a live item in progress is not aborted");
    assert_eq!(order(&home, 'D'), ids(&["D-0001", "D-0003", "D-0002"]));
}

#[test]
fn a_line_that_runs_nothing_has_nothing_to_reset() {
    let home = home("idle");
    seed(&home, 'D', &[("D-0001", 10, "rerun")]);
    fill(&home, &issue(300, "live", &[]), &['D']);
    let ops = reader(&home, 'D').ops().unwrap();
    assert!(!ops.iter().any(|o| matches!(o, Op::Reset { .. })));
    assert_eq!(order(&home, 'D'), ids(&["D-0002", "D-0001"]));
}

#[test]
fn a_reruns_items_go_to_the_back_of_each_named_line_a_stopped_line_included() {
    let home = home("rerun-back");
    seed(&home, 'B', &[("B-0001", 10, "live")]);
    seed(&home, 'G', &[("G-0001", 10, "rerun")]);
    control(&home, 'G', |c| c.line = Switch::Stop);
    let added = fill(&home, &issue(400, "rerun", &["rig-b", "rig-g"]), &['B', 'D', 'G']);
    assert_eq!(added.len(), 2);
    assert_eq!(order(&home, 'B'), ids(&["B-0001", "B-0002"]));
    assert_eq!(order(&home, 'G'), ids(&["G-0001", "G-0002"]), "a stopped line still gets the rerun's item (B-65's rule)");
    assert!(order(&home, 'D').is_empty(), "a line the rerun does not name gets nothing");
    assert_eq!(reader(&home, 'G').item("G-0002").unwrap().unwrap().added_by, "fill:rerun");
}

#[test]
fn a_stopped_rig_does_not_keep_a_rerun_out_either() {
    let home = home("rerun-stopped-rig");
    control(&home, 'B', |c| {
        c.rigs.insert("B3".into(), Switch::Stop);
    });
    fill(&home, &issue(400, "rerun", &["rig-b"]), &['B']);
    assert_eq!(order(&home, 'B'), ids(&["B-0001"]));
}

#[test]
fn a_rerun_naming_no_line_goes_to_every_line_with_fill_auto() {
    let home = home("rerun-all");
    control(&home, 'D', |c| c.fill = Fill::Manual);
    let added = fill(&home, &issue(400, "rerun", &[]), &['B', 'D', 'G']);
    assert_eq!(added.len(), 2);
    assert_eq!(order(&home, 'B'), ids(&["B-0001"]));
    assert_eq!(order(&home, 'G'), ids(&["G-0001"]));
    assert!(order(&home, 'D').is_empty());
}

#[test]
fn a_rerun_never_aborts_an_item_in_progress() {
    let home = home("rerun-no-reset");
    seed(&home, 'D', &[("D-0001", 10, "rerun"), ("D-0002", 11, "live")]);
    running(&home, 'D', "D-0001");
    fill(&home, &issue(400, "rerun", &["rig-d"]), &['D']);
    assert!(!reader(&home, 'D').ops().unwrap().iter().any(|o| matches!(o, Op::Reset { .. })));
    assert_eq!(order(&home, 'D'), ids(&["D-0001", "D-0002", "D-0003"]));
}

#[test]
fn a_line_with_fill_manual_gets_no_item_from_an_issue() {
    let home = home("manual");
    control(&home, 'G', |c| c.fill = Fill::Manual);
    control(&home, 'D', |c| c.fill = Fill::Manual);
    seed(&home, 'D', &[("D-0001", 10, "rerun")]);
    running(&home, 'D', "D-0001");
    for i in [issue(300, "live", &[]), issue(301, "backfill", &[]), issue(302, "dry-run", &[]), issue(400, "rerun", &["rig-g", "rig-d"]), issue(401, "rerun", &[])] {
        assert!(fill(&home, &i, &['D', 'G']).is_empty(), "{} {}", i.mode, i.number);
    }
    assert!(order(&home, 'G').is_empty());
    assert_eq!(order(&home, 'D'), ids(&["D-0001"]));
    let ops = reader(&home, 'D').ops().unwrap();
    assert!(!ops.iter().any(|o| matches!(o, Op::Reset { .. })), "a manual line's rerun item is not preempted by a fill that adds nothing");
}

#[test]
fn an_issue_already_in_a_backlog_is_not_added_twice() {
    let home = home("twice");
    let i = issue(300, "live", &[]);
    assert_eq!(fill(&home, &i, &['D', 'G']).len(), 2);
    assert!(fill(&home, &i, &['D', 'G']).is_empty(), "the second pass adds nothing");
    assert_eq!(order(&home, 'D'), ids(&["D-0001"]));
    // The policy is per line: a line that lacks the issue still gets it.
    seed(&home, 'B', &[("B-0001", 9, "rerun")]);
    assert_eq!(fill(&home, &i, &['B', 'D', 'G']), ids(&["B-0002"]));
}

#[test]
fn what_scott_removed_is_not_added_again_and_an_id_is_never_reused() {
    let home = home("removed");
    let i = issue(300, "live", &[]);
    fill(&home, &i, &['D']);
    line(&home, 'D').append(&Op::Remove { id: "D-0001".into() }).unwrap();
    assert!(fill(&home, &i, &['D']).is_empty(), "removed by hand: it stays out");
    assert!(order(&home, 'D').is_empty());
    assert_eq!(fill(&home, &issue(301, "live", &[]), &['D']), ids(&["D-0002"]), "the next id after the removed one's");
    // An item with a result is in the backlog too.
    Runner::open(&home.join("lines/D")).unwrap()
        .write_result(&LineResult { item: "D-0002".into(), end: End::Done, tokens: 1, seconds: 1, detail: String::new() })
        .unwrap();
    assert!(fill(&home, &issue(301, "live", &[]), &['D']).is_empty());
}

#[test]
fn the_labels_of_an_issue_give_its_mode_and_the_lines_it_names() {
    let l = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let live = FillIssue::from_labels(5, &l(&["puzzle", "day-05", "part-1"]), false).unwrap();
    assert_eq!((live.number, live.mode.as_str(), live.rigs.len()), (5, "live", 0));
    let back = FillIssue::from_labels(5, &l(&["puzzle", "backfill"]), false).unwrap();
    assert_eq!(back.mode, "backfill");
    let dry = FillIssue::from_labels(5, &l(&["puzzle", "rerun"]), true).unwrap();
    assert_eq!(dry.mode, "dry-run");
    let rerun = FillIssue::from_labels(6, &l(&["puzzle", "rerun", "rig:rig-d", "rig:rig-b"]), false).unwrap();
    assert_eq!((rerun.mode.as_str(), rerun.rigs), ("rerun", l(&["rig-d", "rig-b"])));
    assert!(FillIssue::from_labels(6, &l(&["puzzle", "rerun", "rig:Not A Rig"]), false).is_err());
}

#[test]
fn a_renderer_that_fails_adds_nothing_to_its_line() {
    let home = home("render-fails");
    let r = fill_issue(&home, &issue(300, "live", &[]), &['D'], NOW, &mut |_, _, _| Err("commit unknown".into()));
    assert!(r.is_err());
    assert!(order(&home, 'D').is_empty());
}
