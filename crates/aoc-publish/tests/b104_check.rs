//! Acceptance tests for B-104's check after redaction (docs/plan.md#publish): the check reads
//! the published markdown as redaction does, so a value it still finds fails the publication
//! with `leak`. The pages and values are those of `b104_common/mod.rs`; all are made up.
//!
//! Why this is a library test: redaction and the check read values in the same way, so no
//! fixture makes the binary's redaction leave a value that its check still finds, and the
//! binary-level `leak` with nothing published cannot be reached. The check is `Redactor::find`,
//! which the publication calls on every redacted markdown file (B-67); the test fixes that it
//! finds each inline value in text that redaction has not touched, finds none in redacted text,
//! and leaves text with no value alone. It uses only the API that exists today.

mod b104_common;

use aoc_publish::Redactor;
use b104_common::{INPUT, PAGE1, PAGE2};

fn redactor() -> Redactor {
    Redactor::new(&[], &[PAGE1, PAGE2], INPUT)
}

#[test]
fn the_check_finds_each_inline_value_in_raw_text_and_none_in_redacted_text() {
    let r = redactor();
    let raw = [
        "Lamp one is light 7 at 12,-3 on the map.\n",
        "The row is #.##..| today.\n",
        "The sum is 4361 here.\n",
        "Test `fn example_is_4361()` passes.\n",
        "The walk ^v^> goes on.\n",
        "It visits 2,5,1 first.\n",
        "It scores 905 in the end.\n",
        "The row `#.##..|` is quoted.\n",
    ];
    for text in raw {
        assert!(r.find(text).is_some(), "the check misses a value in {text:?}");
        let (out, counts) = r.redact(text);
        assert_eq!(r.find(&out), None, "{text:?} -> {out:?}");
        assert_eq!(out.lines().count(), text.lines().count(), "{text:?}");
        let _ = counts;
    }
}

#[test]
fn the_check_finds_nothing_in_text_with_a_digit_beside_every_value_or_two_digit_numbers_only() {
    let r = redactor();
    let kept = "ids 14361 and 43611 with 42 lanterns and 7 lights.\n";
    assert_eq!(r.find(kept), None);
    // The same text with one free value beside them is found.
    let found = format!("{kept}and 4361 once more.\n");
    assert!(r.find(&found).is_some(), "the check misses a free value");
}
