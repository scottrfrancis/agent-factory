//! Acceptance tests for B-95's leak checks (docs/plan.md#publish). Fixtures are made up; the
//! world is described in `b95_common/mod.rs`.
//!
//! API fixed here: when `2026/scoreboard.md` or the README holds an accepted answer of any
//! covered day, neither summary is in the PR, the day still publishes (`opened`, its own files),
//! and the PR body and the day's `2026/day-DD/scoreboard.md` each hold a line that says, in any
//! case, that the scorecard was withheld (the words `scorecard` and `withheld` on one line). On
//! an ordinary day no such line appears. To make a summary hold an earlier day's answer without
//! depending on the number formats, the test gives day 1 the accepted answer
//! `day-01/scoreboard.md`, which only the summaries (the link of day 1's row) can hold when day
//! 3 is published; day 3's own checks use day 3's answers and pass.

mod b95_common;

use b95_common::*;

fn withheld_line(text: &str) -> bool {
    text.lines().any(|l| {
        let l = l.to_lowercase();
        l.contains("scorecard") && l.contains("withheld")
    })
}

#[test]
fn a_summary_holding_an_earlier_days_accepted_answer_is_left_out_and_the_withholding_is_named() {
    let mut opts = Opts::default();
    opts.accepted[0][0] = "day-01/scoreboard.md".to_string();
    let w = World::with("withheld", opts);
    let o = w.nightly();
    assert_opened(&w, &o, 3);
    assert_eq!(w.pr_files(&branch(3)), ["2026/day-03/records.jsonl", "2026/day-03/scoreboard.md"]);
    assert!(withheld_line(&w.pr_body()), "{}", w.pr_body());
    let board = w.pr_raw(&branch(3), "2026/day-03/scoreboard.md");
    assert!(withheld_line(&board), "{board}");
    assert!(!w.pr_body().contains("day-01/scoreboard.md"));
}

#[test]
fn an_ordinary_day_does_not_say_the_scorecard_was_withheld() {
    let w = World::new("ordinary");
    assert_opened(&w, &w.nightly(), 3);
    assert!(!withheld_line(&w.pr_body()), "{}", w.pr_body());
    assert!(!withheld_line(&w.pr_raw(&branch(3), "2026/day-03/scoreboard.md")));
}

#[test]
fn the_summaries_hold_no_answer_value_from_any_record() {
    let w = World::new("noanswers");
    assert_opened(&w, &w.nightly(), 3);
    let (card, readme) = (w.pr_raw(&branch(3), "2026/scoreboard.md"), w.pr_raw(&branch(3), "README.md"));
    let answers = all_answers(&w.opts.accepted);
    assert!(answers.len() >= 9, "{answers:?}");
    for a in &answers {
        assert!(!card.contains(a.as_str()) && !readme.contains(a.as_str()), "a summary holds an answer");
    }
}
