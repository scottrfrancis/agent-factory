//! Acceptance tests for B-78's rule on a rerun's part 2 (docs/plan.md#lines-as-graphs): a rerun's
//! part 2 seat starts only from its line's part 1 branch in the same rerun. When the line left no
//! part 1 crate there, the seat does not run and its record says `no part 1`. The fallback to the
//! line's crate on the data repo's `main` applies to live parts only. The world is
//! tests/b78_common.
//!
//! The scene: day 5's live part 1 was issue 7, and its rerun was issue 20, limited to lines B and
//! C. Line B left a part 1 crate on its issue 20 branch; line C left none there. Both lines have
//! live branches on issue 7, and `main` holds each line's live crate. The part 2 rerun is issue 21,
//! limited to lines B and C, with its suite from an earlier part 2 run, issue 8.
//!
//! The spec's words are read as follows, and these tests fix them:
//!
//! * "The same rerun" is the day's newest part 1 issue, as a part 2 seat finds its part 1 branch
//!   today: the rerun's part 1, issue 20, here. The case of a day with no part 1 branch at all is
//!   left alone.
//! * A seat that does not run starts no container on its line's key, and writes one solver row in
//!   `records/puzzle.jsonl` whose verdict holds `no part 1`.
#![allow(dead_code)]

mod b78_common;

use b78_common::*;

fn part1_branch(rig: &str, issue: u64) -> String {
    controller::solve_branch(5, 1, rig, issue, 1)
}

/// The scene above, with `rigs_toml` as the config. Line B's graph, if it has one, is `graph`.
fn rerun_scene(name: &str, rigs_toml: &str, graph: Option<&str>) -> World {
    let mut w = World::new(name, rigs_toml);
    if let Some(g) = graph {
        w.graph("b", g);
    }
    let mut main = part1_crate("rig-b", "live");
    main.extend(part1_crate("rig-c", "live"));
    seed_main(&w, &as_refs(&main));
    seed_branch(&w, &part1_branch("rig-b", 7), &as_refs(&part1_crate("rig-b", "live")));
    seed_branch(&w, &part1_branch("rig-c", 7), &as_refs(&part1_crate("rig-c", "live")));
    seed_branch(&w, &part1_branch("rig-b", 20), &as_refs(&part1_crate("rig-b", "rerun")));
    issue(&mut w, 7, 1, "CLOSED", "puzzle day-05 part-1");
    issue(&mut w, 20, 1, "CLOSED", &rerun_labels(1, &["rig-b", "rig-c"]));
    rerun_issue(&mut w, 21, 2, &["rig-b", "rig-c"]);
    earlier_suite(&w, 2, 8, &GOOD_SUITE);
    w
}

#[test]
fn a_rerun_part_2_seat_whose_line_left_no_part_1_crate_in_the_rerun_does_not_run_and_says_no_part_1() {
    let w = rerun_scene("no-part-1", RIGS_ONE_SESSION, None);
    w.run_ok(&[]);
    let b = seen(&w, "rig-b");
    assert_eq!(b.len(), 1, "the control: line B runs: {}", w.controller_log());
    assert_eq!(
        b[0].file("day05/src/part1.rs").as_deref(),
        Some("// rig-b part 1 rerun\n"),
        "the control: line B starts from its branch in the same rerun"
    );
    assert!(
        seen(&w, "rig-c").is_empty(),
        "line C left no part 1 crate in the rerun, so its part 2 seat starts neither from main's crate nor from issue 7's branch: {:?}",
        seen(&w, "rig-c").iter().map(|s| s.file("day05/src/part1.rs")).collect::<Vec<_>>()
    );
    let row = row_of(&w, "rig-c");
    assert!(verdict(&row).contains("no part 1"), "line C's record says no part 1: {row}");
    assert!(row["answer"].is_null(), "{row}");
}

#[test]
fn a_graph_lines_rerun_part_2_starts_its_first_node_from_its_part_1_branch_in_the_same_rerun() {
    let w = rerun_scene("graph-rerun-part-2", RIGS_B_GRAPH, Some(GRAPH_B));
    w.run_ok(&[]);
    let b = seen(&w, "rig-b");
    assert_eq!(b.len(), 3, "line B runs its graph: {}", w.controller_log());
    assert_eq!(
        b[0].file("day05/src/part1.rs").as_deref(),
        Some("// rig-b part 1 rerun\n"),
        "B1 starts from line B's part 1 crate on its issue 20 branch, not from main's or issue 7's: {:?}",
        b[0].files
    );
    assert!(b[0].stdin.starts_with(&node_prompt_head("pi", "plan", 2)), "{:?}", b[0].stdin);
}

#[test]
fn a_graph_lines_live_part_2_keeps_the_fallback_to_its_crate_on_main() {
    let mut w = World::new("graph-live-part-2", RIGS_B_GRAPH);
    w.graph("b", GRAPH_B);
    // Line B's live part 1 branch was merged into main and deleted by the gate; line C's is there.
    let mut main = part1_crate("rig-b", "live");
    main.extend(part1_crate("rig-c", "live"));
    seed_main(&w, &as_refs(&main));
    seed_branch(&w, &part1_branch("rig-c", 7), &as_refs(&part1_crate("rig-c", "live")));
    issue(&mut w, 7, 1, "CLOSED", "puzzle day-05 part-1");
    live_issue(&mut w, 21, 2);
    w.run_ok(&[]);
    let b = seen(&w, "rig-b");
    assert_eq!(b.len(), 3, "line B runs its graph: {}", w.controller_log());
    assert_eq!(
        b[0].file("day05/src/part1.rs").as_deref(),
        Some("// rig-b part 1 live\n"),
        "on a live part B1 falls back to line B's crate on main: {:?}",
        b[0].files
    );
}
