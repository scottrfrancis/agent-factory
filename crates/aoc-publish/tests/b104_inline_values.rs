//! Acceptance tests for B-104: the publisher replaces a puzzle value quoted inline, as the day's
//! cached puzzle pages show it (docs/plan.md#publish). Every page, input line, answer and value
//! is made up. The world is B-67's fixture day 5, in `b104_common/mod.rs`, with pages whose
//! `<article>` holds inline values in `<code>` and `<em>`:
//!
//! * part 1: `light 7 at 12,-3`, `#.##..|` and `4361`; `42` is a two-digit number;
//! * part 2: `^v^>`, `2,5,1` and `905`.
//!
//! Choices the spec leaves open:
//!
//! * The element's whole text is one value, so `light 7 at 12,-3` in a line becomes one marker
//!   and not `light 7 at [marker]`.
//! * The scoreboard's `## Redactions` section gains a bullet for these values. The tests do not
//!   pin its wording: it is the one bullet that is not among the five that exist today, and its
//!   number, after the last colon, is the number of values replaced in the day's markdown.
//! * The check after redaction is tested at the library level in `b104_check.rs`: redaction and
//!   the check read values the same way, so no fixture makes the binary's redaction leave a
//!   value that its check still finds.

mod b104_common;

use b104_common::*;

const M: &str = "[puzzle example removed]";

/// Seeds `files` on the data repo, publishes day 5, expects `opened`.
fn publish(name: &str, files: &[(String, String)]) -> World {
    let w = World::new(name);
    for (p, t) in files {
        write(&w.data_seed.join(p), t);
    }
    commit_push(&w.data_seed, "markdown with inline values");
    let o = w.backfill();
    assert_opened(&w, &o);
    w
}

fn plan(rig: &str, text: &str) -> (String, String) {
    (plan_data(rig), text.to_string())
}

fn decision(rig: &str, text: &str) -> (String, String) {
    (format!("2026/rigs/{rig}/day-05/DECISION.md"), text.to_string())
}

fn readme(rig: &str, text: &str) -> (String, String) {
    (format!("2026/rigs/{rig}/day-05/README.md"), text.to_string())
}

fn book(text: &str) -> (String, String) {
    (BOOK_DATA.to_string(), text.to_string())
}

// ---- values replaced ----

#[test]
fn a_given_quoted_in_a_chapters_prose_is_replaced() {
    let w = publish(
        "given",
        &[book("# Day 5\n\nLamp one is light 7 at 12,-3 on the map.\nIt stays dim.\n")],
    );
    assert_eq!(
        w.pr_raw("2026/day-05/book.md"),
        format!("# Day 5\n\nLamp one is {M} on the map.\nIt stays dim.\n")
    );
}

#[test]
fn an_example_string_and_its_stated_result_in_a_plan_are_both_replaced() {
    let w = publish(
        "string-result",
        &[plan("rig-a", "# Plan\n\n- The first row is #.##..| in the example.\n- It scores 4361 there.\n")],
    );
    assert_eq!(
        w.pr_raw(&pr_path("rig-a", "PLAN.md")),
        format!("# Plan\n\n- The first row is {M} in the example.\n- It scores {M} there.\n")
    );
}

#[test]
fn an_examples_answer_inside_a_tests_name_is_replaced_within_the_name() {
    let w = publish(
        "test-name",
        &[plan(
            "rig-a",
            "# Plan\n\nTest `fn example_is_4361()` checks the sum.\nThe name example_is_4361 appears bare too.\n",
        )],
    );
    assert_eq!(
        w.pr_raw(&pr_path("rig-a", "PLAN.md")),
        format!(
            "# Plan\n\nTest `fn example_is_{M}()` checks the sum.\nThe name example_is_{M} appears bare too.\n"
        )
    );
}

#[test]
fn a_worked_examples_values_in_a_decision_are_each_replaced() {
    let w = publish(
        "worked",
        &[decision("rig-b", "# Decision\n\nA worked walk of ^v^> visits 2,5,1 and scores 905.\nThe heap is kept.\n")],
    );
    assert_eq!(
        w.pr_raw(&pr_path("rig-b", "DECISION.md")),
        format!("# Decision\n\nA worked walk of {M} visits {M} and scores {M}.\nThe heap is kept.\n")
    );
}

#[test]
fn a_code_span_whose_whole_text_is_a_value_becomes_the_marker_without_backticks() {
    let w = publish(
        "span",
        &[
            plan(
                "rig-a",
                "# Plan\n\nThe row `#.##..|` and the total `4361` and `light 7 at 12,-3` and the call `solve(4361)` end.\n",
            ),
            readme("rig-g", "# Readme\n\nSee `^v^>` for the walk.\n"),
        ],
    );
    assert_eq!(
        w.pr_raw(&pr_path("rig-a", "PLAN.md")),
        format!("# Plan\n\nThe row {M} and the total {M} and {M} and the call `solve({M})` end.\n")
    );
    assert_eq!(w.pr_raw(&pr_path("rig-g", "README.md")), format!("# Readme\n\nSee {M} for the walk.\n"));
}

// ---- values left ----

#[test]
fn a_value_with_a_digit_on_either_side_is_left_while_a_free_one_beside_it_is_replaced() {
    // 14361 has a digit left of 4361, 43611 one right of it; the last 4361 stands free.
    let w = publish("digit-sides", &[plan("rig-a", "# Plan\n\nids 14361, 43611 and 4361 here\n")]);
    assert_eq!(
        w.pr_raw(&pr_path("rig-a", "PLAN.md")),
        format!("# Plan\n\nids 14361, 43611 and {M} here\n")
    );
}

#[test]
fn a_two_digit_number_is_left_while_a_value_beside_it_is_replaced() {
    let w = publish("two-digit", &[plan("rig-a", "# Plan\n\nThere are 42 lanterns, 7 lights and 4361 in all.\n")]);
    assert_eq!(
        w.pr_raw(&pr_path("rig-a", "PLAN.md")),
        format!("# Plan\n\nThere are 42 lanterns, 7 lights and {M} in all.\n")
    );
}

#[test]
fn an_emphasised_word_and_an_ellipsis_are_left_while_a_value_beside_them_is_replaced() {
    // The part 1 page holds `<em>every</em>` and `<code>...</code>`: neither is a value.
    let w = publish(
        "words",
        &[book("# Day 5\n\nLook at every lamp, and everything else...\nThen wait... and 4361 shows.\n")],
    );
    assert_eq!(
        w.pr_raw("2026/day-05/book.md"),
        format!("# Day 5\n\nLook at every lamp, and everything else...\nThen wait... and {M} shows.\n")
    );
}

#[test]
fn a_number_in_a_line_reference_or_a_transcript_turn_is_left_and_other_uses_are_replaced() {
    // 905 is a value on the part 2 page. A line or range after `file.ext:` and a lone `T905`
    // are references; `y:` has no file name before its colon, and the minus stays as text.
    let refs = "Seen at (`PLAN.md:120-905`, `lib.rs:905`, `T905`) in the run.\n";
    let chapter = format!(
        "# Day 5\n\n{refs}Point is `Point{{x:12,y:-905}}` here.\nIt scores 905 again.\n"
    );
    let w = publish("refs", &[book(&chapter)]);
    assert_eq!(
        w.pr_raw("2026/day-05/book.md"),
        format!(
            "# Day 5\n\n{refs}Point is `Point{{x:12,y:-{M}}}` here.\nIt scores {M} again.\n"
        )
    );
}

// ---- lines stay ----

/// `text` with each value of the fixture pages replaced by the marker.
fn with_markers(text: &str) -> String {
    let mut t = text.to_string();
    for v in ["light 7 at 12,-3", "#.##..|", "^v^>", "2,5,1", "4361", "905"] {
        t = t.replace(&format!("`{v}`"), M).replace(v, M);
    }
    t
}

#[test]
fn every_line_of_each_file_is_kept_in_place() {
    let doc = |title: &str| {
        format!(
            "# {title}\n\nrow #.##..| scores 4361\n\nplain line\nwalk ^v^> then 2,5,1 and 905\n\
             - bullet light 7 at 12,-3\n\n`4361`\nend\n"
        )
    };
    let files = [
        book(&doc("Chapter")),
        plan("rig-a", &doc("Plan A")),
        decision("rig-a", &doc("Decision A")),
        readme("rig-a", &doc("Readme A")),
        plan("rig-b", &doc("Plan B")),
    ];
    let w = publish("in-place", &files);
    let published = [
        ("2026/day-05/book.md".to_string(), &files[0].1),
        (pr_path("rig-a", "PLAN.md"), &files[1].1),
        (pr_path("rig-a", "DECISION.md"), &files[2].1),
        (pr_path("rig-a", "README.md"), &files[3].1),
        (pr_path("rig-b", "PLAN.md"), &files[4].1),
    ];
    for (path, original) in published {
        let got = w.pr_raw(&path);
        let want = with_markers(original);
        assert!(want.contains(M), "the fixture holds values");
        assert_ne!(got, **original, "{path} is unchanged");
        assert_eq!(got.lines().count(), original.lines().count(), "{path}: {got}");
        for (n, (g, e)) in got.lines().zip(want.lines()).enumerate() {
            assert_eq!(g, e, "{path} line {}", n + 1);
        }
        assert_eq!(got, want, "{path}");
    }
}

// ---- the scoreboard ----

#[test]
fn the_scoreboard_counts_the_inline_values_replaced() {
    // Three values on three lines, none of them on a line with another.
    let w = publish(
        "count",
        &[book("# Day 5\n\nLamp one is light 7 at 12,-3 on the map.\nThe row is #.##..| today.\nThe sum is 4361 here.\n")],
    );
    let board = w.pr_raw("2026/day-05/scoreboard.md");
    let known = [
        "- [answer]: ",
        "- [puzzle example removed]: ",
        "- [input removed]: ",
        "- [puzzle text removed]: ",
        "- [answer] in records.jsonl: ",
    ];
    let at = board.find("## Redactions").expect("a Redactions section");
    let new: Vec<&str> = board[at..]
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("- ") && !known.iter().any(|k| l.starts_with(k)))
        .collect();
    assert_eq!(new.len(), 1, "want one new bullet for the inline values in:\n{}", &board[at..]);
    let n: u32 = new[0].rsplit(':').next().unwrap().trim().parse().expect("a number after the last colon");
    assert_eq!(n, 3, "{}", new[0]);
    assert!(w.pr_raw("2026/day-05/book.md").matches(M).count() == 3, "the values are replaced");
}
