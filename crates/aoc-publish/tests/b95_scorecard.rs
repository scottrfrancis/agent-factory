//! Acceptance tests for B-95: the running scorecard (docs/plan.md#publish). Fixtures are made up;
//! the world is described in `b95_common/mod.rs`.
//!
//! The API these tests fix is the binary's output, where the spec leaves it open:
//!
//! * A publication, nightly or `backfill DD`, adds `2026/scoreboard.md` and a changed `README.md`
//!   to the day's PR, beside the day's own files, whichever day is published.
//! * `2026/scoreboard.md` holds two markdown tables. The days-by-lines table has a header whose
//!   first cell is free and whose other cells are the line names, and a row per covered day (day
//!   1 to the last day over, in the world day 3), whose first cell is a markdown link to
//!   `.../day-DD/scoreboard.md` and whose other cells are `R/N`, or `-` for no run or for a day
//!   with no accepted answer. The per-line table has ten columns and a row per line, the line's
//!   name first: days right on both parts, parts right of parts run as `R/N`, live runs, reruns,
//!   median wall minutes of part 1, of part 2 (the median over the days, whole minutes or one
//!   decimal), tokens in and tokens out in millions to one decimal, and cost in dollars to the
//!   cent (a leading `$` allowed), each `-` for a line with no number. The runs counted are each
//!   line's newest per day and part, as the day's scoreboard counts them; a run's `mode` says
//!   live or rerun.
//! * The `README.md` block holds the same days-by-lines table with each day's link as
//!   `2026/day-DD/scoreboard.md`, a sentence with the last day covered as `day N` (any case) and the
//!   accepted parts as `A of T` (`T` is twice the days covered), and the link `2026/scoreboard.md`.

mod b95_common;

use std::collections::BTreeMap;

use b95_common::*;

/// The days-by-lines cells of the world through day 3, by day and line.
fn expected_days() -> BTreeMap<u8, BTreeMap<String, String>> {
    let rows = [
        (1u8, ["2/2", "2/2", "2/2"]),
        (2, ["2/2", "1/2", "-"]),
        (3, ["2/2", "0/1", "2/2"]),
    ];
    rows.iter()
        .map(|(d, cells)| (*d, RIGS.iter().map(|r| r.to_string()).zip(cells.iter().map(|c| c.to_string())).collect()))
        .collect()
}

fn summaries(w: &World, day: u8) -> (String, String) {
    (w.pr_raw(&branch(day), "2026/scoreboard.md"), w.pr_raw(&branch(day), "README.md"))
}

#[test]
fn the_pr_adds_the_two_summaries_beside_the_days_own_files() {
    let w = World::new("files");
    let o = w.nightly();
    assert_opened(&w, &o, 3);
    assert_eq!(
        w.pr_files(&branch(3)),
        ["2026/day-03/records.jsonl", "2026/day-03/scoreboard.md", "2026/scoreboard.md", "README.md"]
    );
}

#[test]
fn the_days_by_lines_table_shows_each_lines_parts_right_of_parts_run_for_three_days() {
    let w = World::new("days");
    assert_opened(&w, &w.nightly(), 3);
    let (card, readme) = summaries(&w, 3);

    let t = days_table(&card);
    let mut header = t.lines.clone();
    header.sort();
    assert_eq!(header, RIGS.map(String::from).to_vec());
    // A line with no run on a day is a dash, a line right on one part only is 1/2, and a line
    // that ran one part and was wrong is 0/1.
    assert_eq!(t.cells, expected_days());
    for d in 1..=3u8 {
        assert!(t.links[&d].ends_with(&format!("day-{d:02}/scoreboard.md")), "{:?}", t.links);
    }
    assert_eq!(t.cells.len(), 3, "day 4 is not over");

    // The README block holds the same table, linked from the repo root.
    let r = days_table(&block(&readme));
    assert_eq!(r.cells, t.cells);
    assert_eq!(r.lines, t.lines);
    for d in 1..=3u8 {
        assert_eq!(r.links[&d], format!("2026/day-{d:02}/scoreboard.md"));
    }
}

#[test]
fn the_readme_block_names_the_last_day_covered_and_the_parts_accepted_and_links_the_scorecard() {
    let w = World::new("sentence");
    assert_opened(&w, &w.nightly(), 3);
    let text = block(&w.pr_raw(&branch(3), "README.md")).to_lowercase();
    assert!(text.contains("day 3") && text.contains("6 of 6"), "{text}");
    assert!(text.contains("2026/scoreboard.md"), "{text}");
}

#[test]
fn the_per_line_table_counts_medians_sums_and_roundings_with_a_dash_for_a_missing_number() {
    let w = World::new("lines");
    assert_opened(&w, &w.nightly(), 3);
    let t = line_table(&w.pr_raw(&branch(3), "2026/scoreboard.md"));
    assert_eq!(t.keys().cloned().collect::<Vec<_>>(), RIGS.map(String::from).to_vec());

    // rig-a: six newest runs (the superseded day 1 run and day 4 count nowhere), one a rerun.
    let a = &t["rig-a"];
    assert_eq!(&a[..4], ["3", "6/6", "5", "1"], "{a:?}");
    assert_minutes(&a[4], 41.4, "a part 1");
    assert_minutes(&a[5], 90.0, "a part 2");
    assert_eq!([plain(&a[6]), plain(&a[7]), plain(&a[8])], ["8.4", "1.4", "10.07"], "{a:?}");

    // rig-b: right on one day of two, three parts of five; an even number of part 2 runs, whose
    // median is the mean of the middle two.
    let b = &t["rig-b"];
    assert_eq!(&b[..4], ["1", "3/5", "4", "1"], "{b:?}");
    assert_minutes(&b[4], 2000.0 / 60.0, "b part 1");
    assert_minutes(&b[5], 75.0, "b part 2");
    assert_eq!([plain(&b[6]), plain(&b[7]), plain(&b[8])], ["5.5", "1.0", "5.61"], "{b:?}");

    // rig-g: no tokens out and no cost on any run, so a dash.
    let g = &t["rig-g"];
    assert_eq!(&g[..4], ["2", "4/4", "3", "1"], "{g:?}");
    assert_minutes(&g[4], 25.0, "g part 1");
    assert_minutes(&g[5], 45.0, "g part 2");
    assert_eq!([plain(&g[6]), g[7].trim().to_string(), g[8].trim().to_string()], ["2.1", "-", "-"], "{g:?}");
}

#[test]
fn a_backfill_of_day_2_while_day_3_is_over_writes_the_summaries_through_day_3() {
    let w = World::new("backfill");
    let o = w.run(&["backfill", "2"], night_of_day3());
    assert_opened(&w, &o, 2);
    assert_eq!(w.pr_files(&branch(2)).iter().filter(|f| f.starts_with("2026/day-0")).cloned().collect::<Vec<_>>(), [
        "2026/day-02/records.jsonl",
        "2026/day-02/scoreboard.md"
    ]);
    let (card, readme) = summaries(&w, 2);
    assert_eq!(days_table(&card).cells, expected_days());
    assert_eq!(days_table(&block(&readme)).cells, expected_days());
    assert!(block(&readme).to_lowercase().contains("day 3"));
    assert_eq!(line_table(&card)["rig-a"][..2], ["3", "6/6"]);
}

#[test]
fn only_days_that_are_over_are_covered() {
    let w = World::new("covered");
    let o = w.run(&[], night_of_day2());
    assert_opened(&w, &o, 2);
    let (card, readme) = summaries(&w, 2);
    let t = days_table(&card);
    assert_eq!(t.cells.keys().copied().collect::<Vec<_>>(), [1, 2], "day 3 has runs but is not over");
    assert!(block(&readme).to_lowercase().contains("day 2"));
    // rig-a ran day 3 and day 4, which are not counted: two days, four parts.
    assert_eq!(line_table(&card)["rig-a"][..2], ["2", "4/4"]);
}

#[test]
fn a_day_with_no_accepted_answer_shows_a_dash_for_every_line() {
    let w = World::with("noanswer", Opts { ledger_days: vec![1, 3, 4], ..Opts::default() });
    assert_opened(&w, &w.nightly(), 3);
    let (card, readme) = summaries(&w, 3);
    let t = days_table(&card);
    let dashes: BTreeMap<String, String> = RIGS.iter().map(|r| (r.to_string(), "-".to_string())).collect();
    assert_eq!(t.cells[&2], dashes);
    // The other days are as before.
    assert_eq!(t.cells[&1], expected_days()[&1]);
    assert_eq!(t.cells[&3], expected_days()[&3]);
    assert_eq!(days_table(&block(&readme)).cells, t.cells);
    let text = block(&readme).to_lowercase();
    assert!(text.contains("4 of 6"), "{text}");
}
