//! Acceptance tests for B-97 (docs/plan.md#publish): `records.jsonl` replaces an answer found in a
//! row's text with `[answer]`, so a verdict that prints one no longer fails the day. They use the
//! B-95 harness (`b95_common/mod.rs`), whose day 3 the nightly run publishes. Every answer below
//! is made up: the harness's `ACCEPTED` and `WRONG` constants, and two fake values.
//!
//! Day 3's accepted answers are `ACCEPTED[2]` (part 1 `3100555`, part 2 `3200666`). Its records
//! hold one wrong answer, `WRONG[2]` (`9003003`), in rig-b's part 1 row. Each test adds rows to
//! rig-b's day 3 part 1 record file on the data repo, which the publication reads as it does the
//! rest.
//!
//! API fixed here, all of it output: the day's PR holds `2026/day-03/records.jsonl` and
//! `2026/day-03/scoreboard.md`.
//!
//! * In every string value of a row, at any depth, each accepted answer of the day becomes
//!   `[answer]`, inside a longer number or word too. Each answer of three characters or more in
//!   the day's records also becomes `[answer]` as a whole word. Keys and numbers are left alone.
//! * An accepted answer left in a number or a key fails the run: stdout `leak`, exit 4, nothing
//!   published.
//! * The scoreboard's `## Redactions` section has the line `- [answer] in records.jsonl: N`, N
//!   being the answers replaced in the day's `records.jsonl`, 0 included. The line
//!   `- [answer]: N` for the markdown stays.
//! * The record files on the data repo keep their text.

mod b95_common;

use b95_common::*;
use serde_json::{Value, json};

/// Day 3's accepted answers and its one wrong answer.
const A1: &str = ACCEPTED[2][0];
const A2: &str = ACCEPTED[2][1];
const W: &str = WRONG[2];
const REC: &str = "2026/records/day-03-part-1-i31-rig-b-r1.jsonl";

fn rig_b_day3_part1() -> Rec {
    records().into_iter().find(|r| r.day == 3 && r.part == 1 && r.rig == "rig-b").unwrap()
}

/// Appends `rows` (one JSON text each) to rig-b's day 3 part 1 record file on the data repo, and
/// pushes, as the data repo's `main` is where the publication reads from.
fn seed_rows(w: &World, rows: &[String]) {
    let rec = rig_b_day3_part1();
    assert_eq!(rec.path(), REC);
    let mut text = rec.row(&w.opts.accepted);
    for r in rows {
        text.push_str(r);
        text.push('\n');
    }
    write(&w.data.join(REC), &text);
    git(&w.data, &["add", "-A"]);
    git(&w.data, &["commit", "--quiet", "-m", "extra rows"]);
    git(&w.data, &["push", "--quiet", "origin", "main"]);
}

/// A validator row with the given extra members.
fn vrow(extra: Value) -> String {
    let mut row = json!({"answer": null, "day": 3, "role": "validator", "rig": "rig-b"});
    for (k, v) in extra.as_object().unwrap() {
        row[k] = v.clone();
    }
    row.to_string()
}

fn published_rows(w: &World) -> Vec<Value> {
    let text = w.pr_raw(&branch(3), "2026/day-03/records.jsonl");
    text.lines().map(|l| serde_json::from_str(l).expect("a JSON row")).collect()
}

/// Redacted validator rows are found by their `rig` and `role`, in file order.
fn validator_rows(w: &World) -> Vec<Value> {
    published_rows(w).into_iter().filter(|r| r["role"] == "validator").collect()
}

fn publish_day3(w: &World) {
    let o = w.nightly();
    assert_opened(w, &o, 3);
}

// ---- 1: the day 10 case ----

#[test]
fn a_part_2_row_printing_part_1s_answer_publishes_with_the_answer_replaced_and_the_rest_unchanged() {
    let w = World::new("printed");
    let verdict = format!("no example in the suite; printed {A1} (real: OutOfBounds)");
    let mut row = json!({
        "answer": A1, "day": 3, "kind": "run", "mode": "live", "part": 2, "rig": "rig-b", "role": "solver",
        "run": 1, "tokens_input": 123456, "tokens_output": 7890, "wall_seconds": 4321.5, "verdict": verdict,
    });
    write(&w.data.join("2026/records/day-03-part-2-i32-rig-b-r1.jsonl"), &format!("{row}\n"));
    git(&w.data, &["add", "-A"]);
    git(&w.data, &["commit", "--quiet", "-m", "part 2 printed part 1"]);
    git(&w.data, &["push", "--quiet", "origin", "main"]);
    publish_day3(&w);
    let rows = published_rows(&w);
    let got = rows.iter().find(|r| r["part"] == 2 && r["rig"] == "rig-b").expect("the part 2 row is published");
    row.as_object_mut().unwrap().remove("answer");
    row["verdict"] = json!("no example in the suite; printed [answer] (real: OutOfBounds)");
    assert_eq!(got, &row);
    let text = w.pr_raw(&branch(3), "2026/day-03/records.jsonl");
    assert!(!text.contains(A1) && !text.contains(A2), "an accepted answer is left in records.jsonl");
}

// ---- 2 and 3: where an accepted answer is replaced ----

#[test]
fn an_accepted_answer_in_a_string_nested_in_an_array_of_objects_is_replaced() {
    let w = World::new("nested");
    seed_rows(&w, &[vrow(json!({"nodes": [{"detail": "first"}, {"detail": format!("reached {A1} at depth {{2}}")}]}))]);
    publish_day3(&w);
    let rows = validator_rows(&w);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["nodes"], json!([{"detail": "first"}, {"detail": "reached [answer] at depth {2}"}]));
}

#[test]
fn an_accepted_answer_inside_a_longer_number_within_a_string_is_replaced() {
    let w = World::new("longer");
    seed_rows(&w, &[vrow(json!({"verdict": format!("saw 9{A1} ok")}))]);
    publish_day3(&w);
    assert_eq!(validator_rows(&w)[0]["verdict"], "saw 9[answer] ok");
}

// ---- 4: the day's wrong answers ----

#[test]
fn a_wrong_answer_of_three_characters_is_replaced_as_a_whole_word_and_a_two_character_one_is_left() {
    let w = World::new("wrong");
    // "42" is a two-character answer in the day's records. 19003003 holds the wrong answer inside
    // a longer number.
    let short = json!({"answer": "42", "day": 3, "role": "validator", "rig": "rig-b", "verdict": "short 42 stays"}).to_string();
    seed_rows(
        &w,
        &[
            short,
            vrow(json!({"verdict": format!("wrong {W}, then ({W}).")})),
            vrow(json!({"verdict": format!("inside 1{W} and {W}9 stay")})),
        ],
    );
    publish_day3(&w);
    let rows = validator_rows(&w);
    assert_eq!(rows.len(), 3, "{rows:?}");
    assert_eq!(rows[0]["verdict"], "short 42 stays");
    assert_eq!(rows[1]["verdict"], "wrong [answer], then ([answer]).");
    assert_eq!(rows[2]["verdict"], format!("inside 1{W} and {W}9 stay"));
}

// ---- 5: what stays a leak ----

fn leaks(name: &str, row: String) {
    let w = World::new(name);
    seed_rows(&w, &[row]);
    let (public, data) = (w.public_main(), w.data_main());
    let o = w.nightly();
    assert_eq!(o.stdout, "leak\n", "stderr: {}", o.stderr);
    assert_eq!(o.code, 4);
    assert_nothing_published(&w, &public, &data);
}

// These pass on the base too (B-67 already fails such a row as `leak`); they guard B-97 against
// replacing too much.
#[test]
fn an_accepted_answer_in_a_number_field_fails_as_leak_with_nothing_published() {
    leaks("number", vrow(json!({"count": A1.parse::<u64>().unwrap()})));
}

#[test]
fn an_accepted_answer_in_the_digits_of_a_float_fails_as_leak_with_nothing_published() {
    leaks("float", format!("{{\"answer\":null,\"day\":3,\"ratio\":0.{A1}9,\"rig\":\"rig-b\",\"role\":\"validator\"}}"));
}

#[test]
fn an_accepted_answer_in_an_object_key_fails_as_leak_with_nothing_published() {
    let mut row = json!({"answer": null, "day": 3, "role": "validator", "rig": "rig-b"});
    row[format!("key-{A1}")] = json!("x");
    leaks("key", row.to_string());
}

// ---- 6: the scoreboard's count ----

fn redactions(w: &World) -> String {
    let board = w.pr_raw(&branch(3), "2026/day-03/scoreboard.md");
    let at = board.find("## Redactions").expect("a Redactions section");
    board[at..].to_string()
}

#[test]
fn the_scoreboard_counts_the_answers_replaced_in_records() {
    let w = World::new("count");
    // Four replacements: two in one verdict, one nested, one inside a longer number; the second
    // accepted answer once more.
    seed_rows(
        &w,
        &[
            vrow(json!({"verdict": format!("got {A1} then {A1}")})),
            vrow(json!({"nodes": [{"detail": format!("n9{A1}")}], "verdict": format!("and {A2}")})),
        ],
    );
    publish_day3(&w);
    let section = redactions(&w);
    let lines: Vec<&str> = section.lines().map(str::trim).collect();
    assert!(lines.contains(&"- [answer] in records.jsonl: 4"), "{section}");
    // The line for the markdown stays, and the other markers do too.
    assert_eq!(lines.iter().filter(|l| l.starts_with("- [answer]: ")).count(), 1, "{section}");
    for m in ["[puzzle example removed]", "[input removed]", "[puzzle text removed]"] {
        assert!(lines.iter().any(|l| l.starts_with(&format!("- {m}: "))), "{section}");
    }
}

#[test]
fn a_day_with_nothing_replaced_in_records_says_zero() {
    let w = World::new("zero");
    publish_day3(&w);
    assert!(redactions(&w).lines().any(|l| l.trim() == "- [answer] in records.jsonl: 0"), "{}", redactions(&w));
}

// ---- 7: the data repo keeps its text ----

#[test]
fn the_record_files_on_the_data_repo_keep_their_text() {
    let w = World::new("data-kept");
    seed_rows(&w, &[vrow(json!({"verdict": format!("got {A1} ok")}))]);
    let before = git(&w.data_bare, &["show", &format!("main:{REC}")]);
    assert!(before.contains(&format!("got {A1} ok")));
    publish_day3(&w);
    // Control: the published row is the redacted one.
    assert_eq!(validator_rows(&w)[0]["verdict"], "got [answer] ok");
    assert_eq!(git(&w.data_bare, &["show", &format!("main:{REC}")]), before);
    let files = git(&w.data_bare, &["ls-tree", "-r", "--name-only", "main", "2026/records/"]);
    for rec in records() {
        assert!(files.lines().any(|f| f == rec.path()), "{} is gone", rec.path());
    }
}
