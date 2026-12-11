//! Tests for B-95's mutants that survived the acceptance tests.
//!
//! * `scorecard.rs` `Scorecard::summaries`, `||` to `&&`: an accepted answer that only the
//!   scorecard file holds, and not the README block, must withhold both summaries. The
//!   acceptance test's leak sits in a link that both summaries hold.
//! * `scorecard.rs` `replace_block`, `start < end` to `start <= end`: equivalent. The two
//!   markers differ, so both cannot be found at one position, and no README tells the two
//!   comparisons apart. No test.

use aoc_publish::{DayRuns, RecordName, Row, Scorecard};

fn run(file: &str, json: &str) -> (RecordName, Row) {
    (RecordName::parse(file).expect("record name"), Row::parse(json).expect("row"))
}

const README: &str = "intro\n<!-- scorecard:start -->\n<!-- scorecard:end -->\nend\n";

#[test]
fn an_answer_only_the_scorecard_file_holds_withholds_both_summaries() {
    // Part 2's accepted answer is the text of the cost column's sum, which only the scorecard
    // file's table of lines prints; the README block holds counts and links only.
    let day = DayRuns::new(
        1,
        vec![
            run(
                "day-01-part-1-i10-rig-a-r1.jsonl",
                r#"{"mode":"live","answer":"914273","wall_seconds":120,"tokens_input":1000,"tokens_output":2000,"cost_usd":0.37}"#,
            ),
            run(
                "day-01-part-2-i11-rig-a-r1.jsonl",
                r#"{"mode":"live","answer":"0.37","wall_seconds":180,"tokens_input":1000,"tokens_output":2000}"#,
            ),
        ],
        [Some("914273".to_string()), Some("0.37".to_string())],
    );
    let card = Scorecard::new(vec![day]);
    assert!(card.render().contains("0.37"), "the scorecard file prints the cost: {}", card.render());
    assert!(!card.block().contains("0.37"), "the README block does not: {}", card.block());
    let out = card.summaries(README).expect("a README with both markers");
    assert!(out.is_none(), "an accepted answer in either summary withholds both");
}

#[test]
fn summaries_holding_no_answer_are_both_written() {
    let day = DayRuns::new(
        1,
        vec![
            run(
                "day-01-part-1-i10-rig-a-r1.jsonl",
                r#"{"mode":"live","answer":"914273","wall_seconds":120,"cost_usd":0.37}"#,
            ),
            run("day-01-part-2-i11-rig-a-r1.jsonl", r#"{"mode":"live","answer":"605118","wall_seconds":180}"#),
        ],
        [Some("914273".to_string()), Some("605118".to_string())],
    );
    let out = Scorecard::new(vec![day]).summaries(README).expect("a README with both markers");
    let [(card_path, _), (readme_path, readme)] = out.expect("no answer in either summary");
    assert_eq!(card_path, "2026/scoreboard.md");
    assert_eq!(readme_path, "README.md");
    assert!(readme.starts_with("intro\n<!-- scorecard:start -->\n") && readme.ends_with("<!-- scorecard:end -->\nend\n"), "{readme}");
}
