//! Acceptance tests for B-84's pass around a line run by its runner (docs/line-backlogs.md 2.7,
//! 2.13 step 1 and section 5's B-84; ADR-0017, ADR-0021). The world is tests/b84_common: lines C
//! and D on the pass, line G with `runner = "line"` in `config/rigs.toml`, and the factory
//! checkout at `$AF_HOME/agent-factory`.
//!
//! # The contract
//!
//! * A rig whose entry in `config/rigs.toml` says `runner = "line"` (`RigConfig::runner(rig) ==
//!   Some("line")`, b84_runner_config.rs in factory-core) gets no seat from the pass on any part,
//!   live, backfill or rerun, a rerun that names it included: no container, no `ssh` to the laptop
//!   and no row from the pass. The part's explainer does not count it as a line still running
//!   (`lines_ended`), so it never waits on it.
//! * On its pass the controller fills the backlog of each such rig's line with B-83's
//!   `fill_issue`, for rerun issues only: a live or backfill part adds nothing to it (line G stays
//!   off the floor, ADR-0017; live parts move with B-86). Each item is rendered with B-83's
//!   `render_item` from HEAD of the factory checkout, `$AF_HOME/agent-factory` (dev's
//!   `~/af/agent-factory`), never from its working tree. An issue is filled once. A rig the pass
//!   runs gets no item.
//! * A filled rerun item of part 1 has an empty `after` and `start = "empty"`. One of part 2 names
//!   in `after` the same line's newest item for the same day's part 1, the last one its log adds,
//!   with `start = "after"`. With no such item it is added with an empty `after` and `start =
//!   "after"`, and the runner ends it `no part 1` without running it (b84_runner.rs).
//! * A result of an item that is not a rerun's, such as a live issue a person added to line G by
//!   hand, is left to B-86: no consumer writes a verdict for it, and it is neither recorded,
//!   pushed nor commented.

mod b84_common;

use std::fs;

use b84_common::*;

#[test]
fn a_line_run_rig_gets_no_seat_on_a_rerun_that_names_it_and_its_backlog_is_filled_once_from_the_checkouts_head() {
    // The control: with line G on the pass, this world seats it, and fills nothing.
    let mut c = floor("rerun-on-the-pass", RIGS_ON_THE_PASS);
    rerun_issue(&mut c.w, 21, 1, &["rig-c", "rig-g"]);
    earlier_suite(&c.w, 1, 9, &GOOD_SUITE);
    let _ = c.w.run(&[]);
    assert!(!ssh_calls(&c.w).is_empty(), "the control: the pass seats line G when it is not on a runner\n{}", c.said());
    assert!(c.adds().is_empty(), "a rig the pass runs gets no item: {:?}", c.adds());

    let mut f = floor("rerun", RIGS);
    rerun_issue(&mut f.w, 21, 1, &["rig-c", "rig-g"]);
    earlier_suite(&f.w, 1, 9, &GOOD_SUITE);
    f.w.run_ok(&[]);
    assert_eq!(seen(&f.w, "rig-c").len(), 1, "the control: line C runs the rerun\n{}", f.said());
    assert_eq!(commented_rigs(&f.w, 21), ["rig-c"]);
    assert!(ssh_calls(&f.w).is_empty(), "line G got a seat from the pass: {:?}", ssh_calls(&f.w));
    assert!(g_rows(&f.w).is_empty(), "the pass wrote a row for line G: {:?}", g_rows(&f.w));

    let adds = f.adds();
    assert_eq!(adds.len(), 1, "the rerun is filled into line G's backlog: {adds:?}\n{}", f.said());
    let item = &adds[0];
    assert_eq!((item.issue, item.year, item.day, item.part), (21, 2026, 5, 1));
    assert_eq!((item.mode.as_str(), item.run), ("rerun", 1));
    assert_eq!((item.after.as_str(), item.start.as_str()), ("", "empty"));
    assert_eq!(item.added_by, "fill:rerun");
    assert_eq!(item.pin.commit, f.c2, "rendered from the checkout's HEAD");
    let node = f.line().join(&item.bundle).join("nodes/G1");
    let read = |rel: &str| fs::read_to_string(node.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"));
    assert_eq!(read("work/AGENTS.md"), format!("{}{}", recipe("two", "plan"), recipe("two", "build")), "HEAD's recipe, not the working tree's");
    assert_eq!(read("prompt.md"), filled(&whole_template("two", "omp"), 1, ""), "HEAD's user template, not the working tree's");
    assert!(node.join("seat.json").is_file(), "line G's item is a laptop seat");

    f.w.run_ok(&[]);
    assert_eq!(f.adds().len(), 1, "an issue is filled once: {:?}", f.adds());
    assert!(ssh_calls(&f.w).is_empty(), "{:?}", ssh_calls(&f.w));
}

#[test]
fn a_live_parts_explainer_does_not_wait_for_a_line_run_rig_which_gets_no_seat_and_no_item() {
    let mut f = floor("live", RIGS);
    live_issue(&mut f.w, 12, 1);
    // A person added the live issue to line G by hand, and line G finished it.
    let hand = f.render("G-0001", 12, 1, "live", 1, "", "empty");
    f.push(&hand);
    f.ended(&hand, "done", Some(DOUBLE));
    f.w.run_ok(&[]);
    assert_eq!(seen(&f.w, "rig-c").len(), 1, "the control: line C runs\n{}", f.said());
    assert_eq!(commented_rigs(&f.w, 12), ["rig-c", "rig-d"], "lines C and D agree, and line G's answer goes nowhere\n{}", f.said());
    assert!(ssh_calls(&f.w).is_empty(), "line G got a seat from the pass: {:?}", ssh_calls(&f.w));
    assert!(
        !f.w.log("explainer-names").trim().is_empty(),
        "the explainer starts once lines C and D have ended, and does not wait for line G\n{}",
        f.said()
    );
    assert_eq!(f.adds().len(), 1, "a live part adds nothing to line G: {:?}", f.adds());
    assert!(g_rows(&f.w).is_empty(), "{:?}", g_rows(&f.w));
    assert!(g_branches(&f.w).is_empty(), "{:?}", g_branches(&f.w));
    for consumer in CONSUMERS {
        assert_eq!(f.reader().awaiting(consumer).unwrap(), ["G-0001"], "the live item's result is left for B-86 by {consumer}");
    }
}

#[test]
fn a_backfill_part_seats_no_line_run_rig_and_fills_nothing() {
    let mut f = floor("backfill", RIGS);
    issue(&mut f.w, 12, 1, "OPEN", "puzzle day-05 part-1 backfill");
    f.w.run_ok(&[]);
    assert_eq!(seen(&f.w, "rig-c").len(), 1, "the control: line C runs the backfill\n{}", f.said());
    assert!(ssh_calls(&f.w).is_empty(), "line G got a seat from the pass: {:?}", ssh_calls(&f.w));
    assert!(g_rows(&f.w).is_empty(), "{:?}", g_rows(&f.w));
    assert!(f.adds().is_empty(), "a backfill part adds nothing to line G: {:?}", f.adds());
}

#[test]
fn a_rerun_part_2_names_the_lines_newest_part_1_item_of_the_day_or_none() {
    let mut f = floor("part-2", RIGS);
    earlier_suite(&f.w, 1, 9, &GOOD_SUITE);
    earlier_suite(&f.w, 2, 9, &GOOD_SUITE);

    // No part 1 item of the day on line G: no `after`, so the runner ends it `no part 1`.
    rerun_issue(&mut f.w, 20, 2, &["rig-g"]);
    f.w.run_ok(&[]);
    let lone = f.adds_for(20);
    assert_eq!(lone.len(), 1, "{lone:?}\n{}", f.said());
    assert_eq!((lone[0].part, lone[0].after.as_str(), lone[0].start.as_str()), (2, "", "after"));

    // Two reruns of part 1, then one of part 2.
    rerun_issue(&mut f.w, 21, 1, &["rig-g"]);
    rerun_issue(&mut f.w, 23, 1, &["rig-g"]);
    f.w.run_ok(&[]);
    let part1: Vec<_> = f.adds().into_iter().filter(|i| i.day == 5 && i.part == 1).collect();
    assert_eq!(part1.len(), 2, "{part1:?}");
    for i in &part1 {
        assert_eq!((i.after.as_str(), i.start.as_str()), ("", "empty"), "{i:?}");
    }
    let newest = part1.last().unwrap().id.clone();
    rerun_issue(&mut f.w, 24, 2, &["rig-g"]);
    f.w.run_ok(&[]);
    let p2 = f.adds_for(24);
    assert_eq!(p2.len(), 1, "{p2:?}");
    assert_eq!(p2[0].part, 2);
    assert_eq!(p2[0].after, newest, "part 2 starts from the line's newest part 1 item of the day");
    assert_eq!(p2[0].start, "after");
}
