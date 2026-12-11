//! Tests for the mutants of B-84's consumers that its acceptance tests let through (cargo mutants
//! on the diff from 563b133): a drain that stopped part-way through a result, a result whose
//! re-add was already made, a stray directory under `lines/`, the failed examples in a row and
//! the controller's log of each step. The world is b84_common's.

mod b84_common;

use std::fs;

use b84_common::*;
use factory_core::line::{Item, Op, Position};

/// A world with the suites of day 5's parts from an earlier run, issue 9.
fn world(name: &str) -> Floor {
    let f = floor(name, RIGS);
    earlier_suite(&f.w, 1, 9, &GOOD_SUITE);
    earlier_suite(&f.w, 2, 9, &GOOD_SUITE);
    f
}

/// A `pre-receive` hook on the data repo's remote that refuses every push to a branch of line G.
fn refuse_line_g_pushes(f: &Floor) -> std::path::PathBuf {
    let hook = f.w.data_bare().join("hooks/pre-receive");
    fs::create_dir_all(hook.parent().unwrap()).unwrap();
    fs::write(&hook, "#!/bin/sh\nwhile read old new ref; do case \"$ref\" in *-rig-g-*) echo refused >&2; exit 1;; esac; done\nexit 0\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    hook
}

#[test]
fn a_drain_that_stopped_after_the_check_takes_the_result_up_at_the_push_without_checking_it_again() {
    let mut f = world("resume");
    rerun_issue(&mut f.w, 31, 1, &["rig-g"]);
    let item = f.add("G-0001", 31, 1);
    f.ended(&item, "done", Some(DOUBLE));

    // The first pass checks the result, and the data repo refuses its push.
    let hook = refuse_line_g_pushes(&f);
    let _ = f.w.run(&[]);
    assert!(f.reader().awaiting("check").unwrap().is_empty(), "the check is through\n{}", f.said());
    assert_eq!(f.reader().awaiting("push").unwrap(), ["G-0001"], "the push waits\n{}", f.said());
    assert!(g_branches(&f.w).is_empty(), "{:?}", g_branches(&f.w));
    assert!(g_comments(&f.w, 31).is_empty(), "nothing is commented before it is pushed");
    assert!(item_rows(&f.w, "G-0001").is_empty(), "the row waits for the push and the gate");
    let builds = cargo_runs(&f.w).len();
    assert!(builds > 0, "the control: the first pass built the crate to check it");

    // The next pass pushes, comments and records it from the check it kept.
    fs::remove_file(hook).unwrap();
    f.w.run_ok(&[]);
    assert_eq!(cargo_runs(&f.w).len(), builds, "the result is not checked again: {:?}", cargo_runs(&f.w));
    let b = branch(1, 31, 1);
    assert!(tip(&f.w, &b).is_some(), "the crate is pushed to {b}\n{}", f.said());
    let rs = g_comments(&f.w, 31);
    assert_eq!(rs.len(), 1, "{}", f.said());
    assert_eq!(rs[0].answer.as_deref(), Some("42"));
    assert_eq!(tip(&f.w, &b).as_deref(), Some(rs[0].commit.as_str()));
    let row = item_row(&f, "G-0001");
    assert_eq!(row["answer"], "42");
    assert!(verdict(&row).contains("passed the suite"), "{row}");
    for c in CONSUMERS {
        assert!(f.reader().awaiting(c).unwrap().is_empty(), "consumer {c} still awaits\n{}", f.said());
    }
}

#[test]
fn an_interrupted_item_whose_re_add_is_already_in_the_log_is_not_added_a_second_time() {
    let mut f = world("readd-made");
    rerun_issue(&mut f.w, 42, 1, &["rig-g"]);
    let g1 = f.add("G-0001", 42, 1);
    // A pass re-added G-0001 and stopped before it recorded it: the re-add is in the log, and no
    // consumer but check, push and gate has a verdict for G-0001.
    let again = Item { id: "G-0002".into(), run: 2, added_by: "fill:interrupted".into(), ..g1.clone() };
    f.ctl().append(&Op::Add { item: again, position: Position::Front }).unwrap();
    f.ended(&g1, "interrupted", Some(DOUBLE));
    f.w.run_ok(&[]);
    let adds = f.adds_for(42);
    assert_eq!(adds.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["G-0001", "G-0002"], "{adds:?}\n{}", f.said());
    assert_eq!(item_row(&f, "G-0001")["end"], "interrupted");
}

#[test]
fn a_directory_under_lines_that_is_not_one_capital_letter_is_not_drained() {
    let mut f = world("stray");
    rerun_issue(&mut f.w, 31, 1, &["rig-g"]);
    let item = f.add("G-0001", 31, 1);
    f.ended(&item, "done", Some(DOUBLE));
    let stray = f.w.af.join("lines/x");
    fs::rename(f.line(), &stray).unwrap();
    f.w.run_ok(&[]);
    assert!(f.w.new_results_on(31).is_empty(), "{:?}\n{}", f.w.new_results_on(31), f.said());
    assert!(item_rows(&f.w, "G-0001").is_empty());
    assert!(!stray.join("verdicts").exists(), "no consumer wrote a verdict under lines/x");
}

#[test]
fn a_failing_results_row_names_the_examples_it_failed() {
    let mut f = world("failed-examples");
    rerun_issue(&mut f.w, 31, 1, &["rig-g"]);
    let item = f.add("G-0001", 31, 1);
    f.ended(&item, "done", Some(WRONG));
    f.w.run_ok(&[]);
    let row = item_row(&f, "G-0001");
    let failed = row["failed_examples"].as_array().cloned().unwrap_or_default();
    assert!(!failed.is_empty(), "the row names the suite's cases the answer failed: {row}");
    let pushed = rows_in(&branch_file(&f.w, &branch(1, 31, 1), "2026/records/day-05-part-1-i31-rig-g-r1.jsonl").unwrap_or_default());
    assert_eq!(pushed.len(), 1);
    assert_eq!(row["failed_examples"], pushed[0]["failed_examples"], "the row and the pushed record agree");
}

#[test]
fn the_controller_log_names_each_step_a_result_went_through() {
    let mut f = world("log");
    rerun_issue(&mut f.w, 31, 1, &["rig-g"]);
    let item = f.add("G-0001", 31, 1);
    f.ended(&item, "done", Some(DOUBLE));
    f.w.run_ok(&[]);
    let log = f.w.controller_log();
    for step in ["line G G-0001 checked", "line G G-0001 pushed", "line G G-0001 recorded"] {
        assert!(log.contains(step), "the log says {step:?}:\n{log}");
    }
}
