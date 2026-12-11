//! Acceptance tests for B-84's consumers of a line's results on reruns (docs/line-backlogs.md 2.8,
//! 2.12 and section 5's B-84; ADR-0021). The controller's pass drains every line's results: each
//! test fills line G's directory as `af-line` leaves it (tests/b84_common, which also holds the
//! world) and runs the real `controller` once or more. Line G has `runner = "line"`, so the pass
//! gives it no seat, and its rerun issues are already in its backlog, so the fill adds nothing.
//!
//! # The contract
//!
//! The consumers are steps of the pass. Each keeps its own verdict directory under the line,
//! `verdicts/<consumer>/<item>.json`, written with B-81's `Controller::write_verdict`, and its
//! backlog is B-81's `LineReader::awaiting(<consumer>)`: the results it has no verdict for. The four
//! named here are `record`, `check`, `push` and `gate` ([`CONSUMERS`]). A consumer writes a verdict
//! for every result of a rerun item once it has dealt with it, a result it does not take (a `reset`
//! one for `check`) included, so after a pass in which nothing waits, no consumer awaits anything.
//! It writes no verdict while a result waits on something (a suite), so it takes the result on a
//! later pass. Consumers drain the results of rerun items only (`mode = "rerun"`): a result of any
//! other mode gets no verdict from any of them, and is left to B-86 (b84_pass.rs).
//!
//! * check: a `done` or `wall` result whose part has a suite: the rerun's suite taken as the pass
//!   takes it (`newest_earlier_suite`, `take_earlier_suite`: the written suite of the part's
//!   highest earlier issue, into `suites/day-DD-part-P-i<issue>`). It builds the crate of
//!   `runs/<id>/crate/` in the toolchain container and runs the binary on the suite and the input in
//!   the acceptance container, with the bounds from the thread, as the pass's `check` does. It
//!   builds in a copy: the run directory is the runner's, and under the line's directory the
//!   consumers write only `verdicts/` (and the re-add below appends to `backlog.jsonl`). While the
//!   part has no suite the result waits, with no verdict from any consumer.
//! * push: each checked result whose crate holds a `Cargo.toml`, passed or failed, to the line's
//!   solve branch for the issue and run, `solve/day-DD-part-P-rig-<l>-i<issue>-r<run>` (B-49's
//!   `solve_branch` with the rig `rig-<l>` and the item's `issue` and `run`), as the pass's `push`
//!   does: the crate at the rig's crate path (`2026/rigs/rig-g/day-05/`, its manifests, `src/` and
//!   `PLAN.md`, never `target/`), the run directory under `2026/runs/<run id>/` (the node's
//!   `stream.jsonl` among it) and the run's row, as the record below writes it (`item`, `answer` and
//!   `gate_path` among its fields), under `2026/records/<run id>.jsonl`, the run id being
//!   `day-DD-part-P-i<issue>-rig-<l>-r<run>`.
//! * gate: an answer of a rerun item that passed the suite inside the bounds is commented on the
//!   issue on its own, once, in exactly the pass's result-comment format (`ResultComment`: kind
//!   `puzzle`, the part, rig `rig-g`, the branch, the base, the pushed commit, the answer), so the
//!   gate on hasami needs no change. A failing answer is pushed and not commented.
//! * record: one row per result in `$AF_HOME/records/puzzle.jsonl`, exactly once: the row the
//!   pass's `row` and `run_record` write for a rerun seat (`rig`, `role` "solver", `kind`
//!   "puzzle", `mode`, `issue`, `day`, `part`, `run`, `harness`, `model`, the tokens read from the
//!   node's stream, `answer`, `verdict`, `gate_path`, `failed_examples`, `after_wall`), plus `item`
//!   (the item's id), `queued_at` (its `added_at`), `runner_version` (the `pin` of the line's
//!   `control.json` when the row is written, `null` with none), `pin` (the item's `pin.commit`) and
//!   `end` (the result's end text). A `done` or `wall` result's row is written once its check, push
//!   and gate are through, so it holds the check's answer and verdict as the pass's row does; a
//!   `wall` row has `after_wall` true and a verdict that says `after the wall limit` (B-74). Any
//!   other end is recorded at once, with the tokens its stream shows, no answer and no
//!   `gate_path`, and is neither checked, pushed nor commented. A `no part 1` row's verdict says
//!   `no part 1`, as the pass's does for a seat that did not run.
//! * re-add: an `interrupted` item is added again once, at the front of its line, with the next id
//!   (B-83's `next_id`), `run` one more than the line's adds for its issue (B-83's `run_of`), the
//!   same issue, bundle, pin, mode, `after` and `start`, and `added_by` "fill:interrupted". A re-add
//!   that is interrupted in turn is not added again: the item is re-added once, never twice. A
//!   `reset` item is not re-added here, since the fill that reset it re-added it (B-83).
//! * merge: once the gate has accepted the line's result and closed the issue, the line's branch
//!   for it is merged into the data repo's `main`, as `closed_pass` and `to_main` do for the pass's
//!   seats (B-47, B-49), once.
//!
//! The pass itself never comments on these issues: a rerun that seats no line on the pass is not
//! stuck.

mod b84_common;

use b84_common::*;
use serde_json::Value;

/// A world with the suites of day 5's parts from an earlier run, issue 9.
fn world(name: &str) -> Floor {
    let f = floor(name, RIGS);
    earlier_suite(&f.w, 1, 9, &GOOD_SUITE);
    earlier_suite(&f.w, 2, 9, &GOOD_SUITE);
    f
}

/// Asserts that no consumer awaits any result of line G.
fn nothing_awaits(f: &Floor) {
    for c in CONSUMERS {
        let left = f.reader().awaiting(c).unwrap();
        assert!(left.is_empty(), "consumer {c} still awaits {left:?}\n{}", f.said());
    }
}

/// Asserts that the pass wrote nothing in line G's directory but verdicts between `before` and now.
fn only_verdicts_written(f: &Floor, before: &std::collections::BTreeMap<String, Vec<u8>>) {
    for p in changed(before, &snapshot(&f.line())) {
        assert!(p.starts_with("verdicts/"), "the pass wrote {p} in line G's directory, where its consumers write only verdicts");
    }
}

// ---- done, failed, wall ---------------------------------------------------------------------

#[test]
fn a_done_result_that_passes_the_suite_is_checked_pushed_commented_and_recorded_once_across_two_passes() {
    let mut f = world("done");
    rerun_issue(&mut f.w, 31, 1, &["rig-g"]);
    f.pin_runner("abc1234");
    let item = f.add("G-0001", 31, 1);
    f.ended(&item, "done", Some(DOUBLE));
    let before = snapshot(&f.line());
    f.w.run_ok(&[]);
    only_verdicts_written(&f, &before);
    assert!(ssh_calls(&f.w).is_empty(), "line G got a seat from the pass: {:?}", ssh_calls(&f.w));

    // The gate: one result comment in the pass's format, naming the pushed commit.
    let b = branch(1, 31, 1);
    let rs = g_comments(&f.w, 31);
    assert_eq!(rs.len(), 1, "one result comment of rig-g: {rs:?}\n{}", f.said());
    let rc = &rs[0];
    assert_eq!(rc.kind, "puzzle");
    assert_eq!(rc.part, Some(1));
    assert_eq!(rc.branch, b);
    assert_eq!(rc.answer.as_deref(), Some("42"));
    assert_eq!(rc.tests, None);
    assert_eq!(tip(&f.w, &b).as_deref(), Some(rc.commit.as_str()), "the comment names the branch's pushed commit");
    assert_eq!(f.w.comments_on(31).len(), 1, "nothing else is commented, no stuck comment: {:?}", f.w.comments_on(31));

    // The push: the crate, the run directory and the record on the line's branch.
    let run_id = "day-05-part-1-i31-rig-g-r1";
    let tree = branch_files(&f.w, &b);
    for p in ["2026/rigs/rig-g/day-05/Cargo.toml", "2026/rigs/rig-g/day-05/day05/src/main.rs", "2026/rigs/rig-g/day-05/PLAN.md"] {
        assert!(tree.iter().any(|t| t == p), "{b} holds {p}: {tree:?}");
    }
    let main_rs = branch_file(&f.w, &b, "2026/rigs/rig-g/day-05/day05/src/main.rs").unwrap_or_default();
    assert!(main_rs.contains("G-0001"), "the crate is the item's own: {main_rs:?}");
    assert!(!tree.iter().any(|p| p.contains("target/")), "no build output is pushed: {tree:?}");
    assert!(
        tree.iter().any(|p| p.starts_with(&format!("2026/runs/{run_id}/")) && p.ends_with("stream.jsonl")),
        "the run directory, its stream among it, is pushed under 2026/runs/{run_id}/: {tree:?}"
    );
    let pushed = rows_in(&branch_file(&f.w, &b, &format!("2026/records/{run_id}.jsonl")).unwrap_or_default());
    assert_eq!(pushed.len(), 1, "the record is pushed as 2026/records/{run_id}.jsonl: {tree:?}");
    assert_eq!(pushed[0]["item"], "G-0001");
    assert_eq!(pushed[0]["answer"], "42");
    assert_eq!(pushed[0]["gate_path"], "suite");

    // The record: one row, the pass's row for a rerun seat with the line's fields.
    let row = item_row(&f, "G-0001");
    assert_eq!(g_rows(&f.w).len(), 1, "the pass wrote no row of its own for line G: {:?}", g_rows(&f.w));
    for (k, want) in [
        ("rig", Value::from("rig-g")),
        ("role", "solver".into()),
        ("kind", "puzzle".into()),
        ("mode", "rerun".into()),
        ("issue", 31.into()),
        ("day", 5.into()),
        ("part", 1.into()),
        ("run", 1.into()),
        ("harness", "omp".into()),
        ("model", MODEL_G.into()),
        ("item", "G-0001".into()),
        ("end", "done".into()),
        ("queued_at", ADDED_AT.into()),
        ("pin", f.c2.clone().into()),
        ("runner_version", "abc1234".into()),
        ("answer", "42".into()),
        ("gate_path", "suite".into()),
        ("after_wall", false.into()),
    ] {
        assert_eq!(row[k], want, "the row's {k}: {row}");
    }
    assert_eq!(item.pin.commit, f.c2, "the control: the item was rendered from HEAD");
    assert!(verdict(&row).contains("passed the suite"), "{row}");
    assert!(row["tokens_input"].as_u64().unwrap_or(0) > 0 && row["tokens_output"].as_u64().unwrap_or(0) > 0, "tokens from the stream: {row}");
    nothing_awaits(&f);

    // A second pass finds nothing to do.
    let tip1 = tip(&f.w, &b);
    let line_before = snapshot(&f.line());
    f.w.run_ok(&[]);
    assert_eq!(item_rows(&f.w, "G-0001").len(), 1, "the row is written once");
    assert_eq!(g_comments(&f.w, 31).len(), 1, "the answer is commented once");
    assert_eq!(tip(&f.w, &b), tip1, "the branch is pushed once");
    assert_eq!(changed(&line_before, &snapshot(&f.line())), Vec::<String>::new(), "no verdict is written again");
}

#[test]
fn a_done_result_that_fails_the_suite_is_pushed_and_recorded_but_not_commented() {
    let mut f = world("failed");
    rerun_issue(&mut f.w, 31, 1, &["rig-g"]);
    let item = f.add("G-0001", 31, 1);
    f.ended(&item, "done", Some(WRONG));
    f.w.run_ok(&[]);
    assert!(g_comments(&f.w, 31).is_empty(), "a failing answer is not commented: {:?}", g_comments(&f.w, 31));
    let b = branch(1, 31, 1);
    assert!(tip(&f.w, &b).is_some(), "the failing crate is pushed to {b}: {:?}\n{}", g_branches(&f.w), f.said());
    let pushed = rows_in(&branch_file(&f.w, &b, "2026/records/day-05-part-1-i31-rig-g-r1.jsonl").unwrap_or_default());
    assert_eq!(pushed.len(), 1);
    assert!(pushed[0]["gate_path"].is_null(), "{}", pushed[0]);
    let row = item_row(&f, "G-0001");
    assert!(verdict(&row).contains("failed the suite"), "{row}");
    assert!(row["gate_path"].is_null(), "{row}");
    assert_eq!(row["end"], "done");
    nothing_awaits(&f);
}

#[test]
fn a_wall_result_is_checked_and_its_passing_answer_commented_with_a_row_that_says_after_the_wall() {
    let mut f = world("wall");
    rerun_issue(&mut f.w, 31, 1, &["rig-g"]);
    let item = f.add("G-0001", 31, 1);
    f.ended(&item, "wall", Some(DOUBLE));
    f.w.run_ok(&[]);
    let rs = g_comments(&f.w, 31);
    assert_eq!(rs.len(), 1, "a crate left at the wall is checked, and on a rerun its passing answer goes to the gate: {}", f.said());
    assert_eq!(rs[0].answer.as_deref(), Some("42"));
    let row = item_row(&f, "G-0001");
    assert_eq!(row["end"], "wall");
    assert_eq!(row["after_wall"], true, "{row}");
    assert!(verdict(&row).contains("after the wall limit"), "{row}");
    assert_eq!(row["answer"], "42");
    nothing_awaits(&f);
}

// ---- reset, interrupted, no part 1 ----------------------------------------------------------

#[test]
fn a_reset_and_an_interrupted_result_are_recorded_and_neither_checked_pushed_nor_commented() {
    let mut f = world("reset");
    rerun_issue(&mut f.w, 41, 1, &["rig-g"]);
    rerun_issue(&mut f.w, 42, 1, &["rig-g"]);
    let reset = f.add("G-0001", 41, 1);
    let interrupted = f.add("G-0002", 42, 1);
    // Each left a crate that would pass, so only the end keeps it from the gate.
    f.ended(&reset, "reset", Some(DOUBLE));
    f.ended(&interrupted, "interrupted", Some(DOUBLE));
    f.w.run_ok(&[]);
    for (id, issue, end) in [("G-0001", 41, "reset"), ("G-0002", 42, "interrupted")] {
        let row = item_row(&f, id);
        assert_eq!(row["end"], end, "{row}");
        assert_eq!(row["issue"], issue, "{row}");
        assert!(row["answer"].is_null() && row["gate_path"].is_null(), "{row}");
        assert!(row["tokens_output"].as_u64().unwrap_or(0) > 0, "the row has the tokens the run spent: {row}");
        assert!(g_comments(&f.w, issue).is_empty(), "{id} is not commented");
    }
    assert!(cargo_runs(&f.w).is_empty(), "nothing is built: {:?}", cargo_runs(&f.w));
    assert!(g_branches(&f.w).is_empty(), "nothing is pushed: {:?}", g_branches(&f.w));
    assert_eq!(f.adds_for(41).len(), 1, "a reset item is not re-added here");
    nothing_awaits(&f);
}

#[test]
fn an_interrupted_item_is_re_added_once_at_the_front_with_a_new_run_number() {
    let mut f = world("readd");
    rerun_issue(&mut f.w, 42, 1, &["rig-g"]);
    rerun_issue(&mut f.w, 43, 1, &["rig-g"]);
    let g1 = f.add("G-0001", 42, 1);
    f.add("G-0002", 43, 1);
    f.ended(&g1, "interrupted", Some(DOUBLE));
    f.w.run_ok(&[]);

    let adds = f.adds_for(42);
    assert_eq!(adds.len(), 2, "the interrupted item is added again: {adds:?}\n{}", f.said());
    let again = &adds[1];
    assert_eq!(again.id, "G-0003", "a new id, the line's next");
    assert_eq!(again.run, 2, "a new run number");
    assert_eq!((again.issue, again.part, again.mode.as_str()), (42, 1, "rerun"));
    assert_eq!(again.bundle, g1.bundle, "the same bundle");
    assert_eq!(again.pin, g1.pin, "the same pin");
    assert_eq!((again.after.as_str(), again.start.as_str()), (g1.after.as_str(), g1.start.as_str()));
    assert_eq!(again.added_by, "fill:interrupted");
    assert_eq!(f.reader().pending().unwrap(), ["G-0003", "G-0002"], "the re-add goes to the front");
    assert_eq!(item_row(&f, "G-0001")["end"], "interrupted");

    f.w.run_ok(&[]);
    assert_eq!(f.adds_for(42).len(), 2, "a second pass adds it no second time");

    // The re-add is interrupted in turn: it is not added again.
    f.ended(again, "interrupted", Some(DOUBLE));
    f.w.run_ok(&[]);
    assert_eq!(f.adds_for(42).len(), 2, "an item is re-added once, never twice: {:?}", f.adds_for(42));
    assert_eq!(item_row(&f, "G-0003")["end"], "interrupted");
    assert_eq!(item_row(&f, "G-0003")["run"], 2);
}

#[test]
fn a_part_2_whose_part_1_result_left_no_crate_is_recorded_no_part_1() {
    let mut f = world("no-part-1");
    rerun_issue(&mut f.w, 51, 1, &["rig-g"]);
    rerun_issue(&mut f.w, 52, 2, &["rig-g"]);
    let p1 = f.add("G-0001", 51, 1);
    let p2 = f.render("G-0002", 52, 2, "rerun", 1, "G-0001", "after");
    f.push(&p2);
    // Part 1 was reset before it wrote a crate, so the runner ended part 2 without running it.
    f.ended(&p1, "reset", None);
    f.ended(&p2, "no part 1", None);
    f.w.run_ok(&[]);
    let row = item_row(&f, "G-0002");
    assert_eq!(row["end"], "no part 1", "{row}");
    assert!(verdict(&row).contains("no part 1"), "{row}");
    assert!(row["answer"].is_null(), "{row}");
    assert_eq!((row["issue"].clone(), row["part"].clone()), (Value::from(52), Value::from(2)));
    assert!(g_comments(&f.w, 52).is_empty());
    assert!(g_branches(&f.w).is_empty(), "{:?}", g_branches(&f.w));
    assert_eq!(item_row(&f, "G-0001")["end"], "reset");
    nothing_awaits(&f);
}

// ---- a consumer that missed results -----------------------------------------------------------

#[test]
fn a_consumer_that_missed_three_results_catches_up_on_its_next_pass() {
    // Day 5 part 1 has no earlier suite yet, so the check waits, and with it the push, the gate
    // and the rows of the three results line G finished meanwhile.
    let mut f = floor("catch-up", RIGS);
    let mut items = Vec::new();
    for (issue, id) in [(61u64, "G-0001"), (62, "G-0002"), (63, "G-0003")] {
        rerun_issue(&mut f.w, issue, 1, &["rig-g"]);
        items.push((issue, f.add(id, issue, 1)));
    }
    for (_, item) in &items {
        f.ended(item, "done", Some(DOUBLE));
    }
    // The pass cannot run a rerun with no suite, as today, and says so; it is not asserted to succeed.
    let _ = f.w.run(&[]);
    assert_eq!(f.reader().awaiting("check").unwrap(), ["G-0001", "G-0002", "G-0003"], "the check waits for a suite\n{}", f.said());
    for (issue, item) in &items {
        assert!(g_comments(&f.w, *issue).is_empty(), "{} is not commented before it is checked", item.id);
        assert!(item_rows(&f.w, &item.id).is_empty(), "{}'s row waits for its check", item.id);
    }
    assert!(g_branches(&f.w).is_empty(), "{:?}", g_branches(&f.w));

    earlier_suite(&f.w, 1, 9, &GOOD_SUITE);
    f.w.run_ok(&[]);
    for (issue, item) in &items {
        let rs = g_comments(&f.w, *issue);
        assert_eq!(rs.len(), 1, "{} is commented on #{issue}: {}", item.id, f.said());
        assert_eq!(rs[0].branch, branch(1, *issue, 1));
        assert_eq!(item_rows(&f.w, &item.id).len(), 1, "{} is recorded once", item.id);
        assert!(tip(&f.w, &branch(1, *issue, 1)).is_some(), "{} is pushed", item.id);
    }
    nothing_awaits(&f);
}

// ---- merge ----------------------------------------------------------------------------------

#[test]
fn once_the_gate_has_accepted_and_closed_the_rerun_the_lines_branch_is_merged_into_main_once() {
    let mut f = world("merge");
    rerun_issue(&mut f.w, 71, 1, &["rig-g"]);
    let item = f.add("G-0001", 71, 1);
    f.ended(&item, "done", Some(DOUBLE));
    f.w.run_ok(&[]);
    let rs = g_comments(&f.w, 71);
    assert_eq!(rs.len(), 1, "{}", f.said());
    let b = branch(1, 71, 1);
    assert!(!on_main(&f.w, &b), "the control: nothing reaches main before the gate accepts");

    accept(&f.w, 71, &rs[0]);
    close(&f.w, 71);
    f.w.run_ok(&[]);
    assert!(on_main(&f.w, &b), "line G's branch is merged into main once the gate closed the issue: {}", f.said());
    let main_rs = main_file(&f.w, "2026/rigs/rig-g/day-05/day05/src/main.rs").unwrap_or_default();
    assert!(main_rs.contains("G-0001"), "main holds line G's crate: {main_rs:?}");
    let rows = rows_in(&main_file(&f.w, "2026/records/day-05-part-1-i71-rig-g-r1.jsonl").unwrap_or_default());
    assert_eq!(rows.len(), 1, "main holds the run's record, for the nightly publish");
    assert_eq!(rows[0]["item"], "G-0001");

    let prs = pr_creates(&f.w).len();
    f.w.run_ok(&[]);
    assert_eq!(pr_creates(&f.w).len(), prs, "the branch is merged once: {:?}", pr_creates(&f.w));
}
