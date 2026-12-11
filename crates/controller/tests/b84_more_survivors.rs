//! Tests for the B-84 mutants that b84_survivors.rs left: those a first cargo-mutants run on the
//! diff from 563b133 did not reach before its time limit, run again on their own. They fix the run
//! status and wall time in a line's row, when a re-add was queued, and the text of an error the
//! drain logs. The world is b84_common's.

mod b84_common;

use std::fs;

use b84_common::*;

/// A world with the suites of day 5's parts from an earlier run, issue 9.
fn world(name: &str) -> Floor {
    let f = floor(name, RIGS);
    earlier_suite(&f.w, 1, 9, &GOOD_SUITE);
    earlier_suite(&f.w, 2, 9, &GOOD_SUITE);
    f
}

#[test]
fn a_done_rows_run_finished_and_its_wall_time_is_the_seconds_the_runner_recorded() {
    let mut f = world("done-status");
    rerun_issue(&mut f.w, 31, 1, &["rig-g"]);
    let item = f.add("G-0001", 31, 1);
    // b84_common's ended result says the item ran for 42 seconds.
    f.ended(&item, "done", Some(DOUBLE));
    f.w.run_ok(&[]);
    let row = item_row(&f, "G-0001");
    assert_eq!(row["counters"]["status"], "Finished", "{row}");
    let wall = row["wall_seconds"].as_f64().unwrap_or(-1.0);
    assert!((wall - 42.0).abs() < 1.0, "the row's wall time is the result's 42 seconds: {row}");
}

#[test]
fn a_reset_and_an_interrupted_rows_run_stopped() {
    let mut f = world("stopped-status");
    rerun_issue(&mut f.w, 41, 1, &["rig-g"]);
    rerun_issue(&mut f.w, 42, 1, &["rig-g"]);
    let reset = f.add("G-0001", 41, 1);
    let interrupted = f.add("G-0002", 42, 1);
    f.ended(&reset, "reset", Some(DOUBLE));
    f.ended(&interrupted, "interrupted", Some(DOUBLE));
    f.w.run_ok(&[]);
    for id in ["G-0001", "G-0002"] {
        let row = item_row(&f, id);
        assert_eq!(row["counters"]["status"], "Stopped", "{id}: {row}");
    }
}

#[test]
fn a_re_added_item_is_queued_when_it_is_added_again() {
    let mut f = world("readd-time");
    rerun_issue(&mut f.w, 42, 1, &["rig-g"]);
    let g1 = f.add("G-0001", 42, 1);
    f.ended(&g1, "interrupted", Some(DOUBLE));
    f.w.run_ok(&[]);
    let adds = f.adds_for(42);
    assert_eq!(adds.len(), 2, "{adds:?}\n{}", f.said());
    assert_eq!(g1.added_at, ADDED_AT, "the control: the first add was queued at ADDED_AT");
    assert_ne!(adds[1].added_at, ADDED_AT, "the re-add has its own time: {:?}", adds[1]);
    assert!(adds[1].added_at.starts_with("20") && adds[1].added_at.ends_with('Z'), "an RFC 3339 time in UTC: {}", adds[1].added_at);
}

#[test]
fn a_result_the_drain_cannot_read_is_named_in_the_controller_log() {
    let mut f = world("bad-result");
    rerun_issue(&mut f.w, 31, 1, &["rig-g"]);
    let item = f.add("G-0001", 31, 1);
    f.ended(&item, "done", Some(DOUBLE));
    fs::write(f.line().join("results/G-0001.json"), "{ not json").unwrap();
    // The pass ends with the drain's error, so it is not asserted to succeed.
    let _ = f.w.run(&[]);
    let log = f.w.controller_log();
    assert!(log.contains("G-0001.json"), "the log names the result it could not read:\n{log}");
}
