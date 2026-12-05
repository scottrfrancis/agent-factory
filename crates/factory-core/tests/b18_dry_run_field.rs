//! Acceptance tests for B-18, the dry-run field (docs/plan.md#dry-run, and the input path rule
//! under docs/plan.md#core-types). Standard library plus `factory-core`.
//!
//! The spec names no Rust items, so these tests fix the additions to `factory_core`. The
//! existing `PuzzleIssue` struct keeps its fields, because earlier tests build it by literal.
//!
//! * `PuzzleIssue::render_dry_run(&self) -> String`: the block of `render`, with one more field
//!   line `dry-run: yes` inside the block (before the blank line), then the text.
//! * `PuzzleIssue::parse_marked(author, body) -> Result<(PuzzleIssue, bool), Error>`: like
//!   `parse`, and the bool is true exactly when the block has `dry-run: yes`.
//! * `PuzzleIssue::parse` accepts a dry-run body too and drops the flag, so a consumer that does
//!   not care (the controller) treats a dry-run issue like any other puzzle issue.
//! * A dry-run issue's `input` is `dryrun/YYYY/day-NN/input.txt` (4-digit year, NN 01 to 25) and
//!   its `url` is `https://adventofcode.com/YYYY/day/D` for that year. That input path is valid
//!   only with `dry-run: yes`, and `dry-run: yes` is valid only with such a path.
//! * `factory_core::thread::is_dryrun_input_path(&str) -> bool` checks the path pattern.
//! * The only value of `dry-run` is `yes`; the field may appear once.

use factory_core::thread::{is_dryrun_input_path, is_input_path};
use factory_core::{HASAMI_ACCOUNT, PuzzleIssue};

const DRY_BODY: &str = "factory-puzzle v1\nday: 5\npart: 1\ninput: dryrun/2023/day-05/input.txt\nurl: https://adventofcode.com/2023/day/5\ndry-run: yes\n\nCount the lamps.\n";

fn dry_issue() -> PuzzleIssue {
    PuzzleIssue {
        day: 5,
        part: 1,
        input: "dryrun/2023/day-05/input.txt".into(),
        url: "https://adventofcode.com/2023/day/5".into(),
        text: "Count the lamps.\n".into(),
    }
}

fn live_issue() -> PuzzleIssue {
    PuzzleIssue {
        day: 5,
        part: 1,
        input: "2026/day-05/input.txt".into(),
        url: "https://adventofcode.com/2026/day/5".into(),
        text: "Count the lamps.\n".into(),
    }
}

fn body_with(input: &str, extra: &str) -> String {
    format!(
        "factory-puzzle v1\nday: 5\npart: 1\ninput: {input}\nurl: https://adventofcode.com/2023/day/5\n{extra}\nText.\n"
    )
}

#[test]
fn a_dry_run_issue_round_trips_with_its_flag() {
    let body = dry_issue().render_dry_run();
    let block = body.split("\n\n").next().unwrap();
    assert!(block.lines().any(|l| l == "dry-run: yes"), "{body}");
    assert!(body.ends_with("\n\nCount the lamps.\n"), "{body}");
    let (issue, dry) = PuzzleIssue::parse_marked(HASAMI_ACCOUNT, &body).unwrap();
    assert!(dry);
    assert_eq!(issue, dry_issue());
}

#[test]
fn a_written_out_dry_run_body_parses() {
    let (issue, dry) = PuzzleIssue::parse_marked(HASAMI_ACCOUNT, DRY_BODY).unwrap();
    assert!(dry);
    assert_eq!(issue, dry_issue());
}

#[test]
fn the_plain_parser_accepts_a_dry_run_issue_and_drops_the_flag() {
    assert_eq!(PuzzleIssue::parse(HASAMI_ACCOUNT, DRY_BODY).unwrap(), dry_issue());
}

#[test]
fn a_live_issue_is_not_marked() {
    let (issue, dry) = PuzzleIssue::parse_marked(HASAMI_ACCOUNT, &live_issue().render()).unwrap();
    assert!(!dry);
    assert_eq!(issue, live_issue());
}

#[test]
fn a_dry_run_field_on_a_2026_input_is_rejected() {
    let body = body_with("2026/day-05/input.txt", "dry-run: yes\n");
    assert!(PuzzleIssue::parse_marked(HASAMI_ACCOUNT, &body).is_err());
    assert!(PuzzleIssue::parse(HASAMI_ACCOUNT, &body).is_err());
}

#[test]
fn a_dryrun_input_without_the_field_is_rejected() {
    let body = body_with("dryrun/2023/day-05/input.txt", "");
    assert!(PuzzleIssue::parse_marked(HASAMI_ACCOUNT, &body).is_err());
    assert!(PuzzleIssue::parse(HASAMI_ACCOUNT, &body).is_err());
}

#[test]
fn only_yes_is_a_value_and_the_field_is_single() {
    for extra in ["dry-run: no\n", "dry-run: YES\n", "dry-run: true\n", "dry-run: yes\ndry-run: yes\n", "dry-run:yes\n", "dry-run: \n"] {
        let body = body_with("dryrun/2023/day-05/input.txt", extra);
        assert!(PuzzleIssue::parse_marked(HASAMI_ACCOUNT, &body).is_err(), "{extra:?}");
    }
}

#[test]
fn no_other_optional_field_is_allowed_beside_the_dry_run_field() {
    for extra in ["dry-run: yes\nextra: 1\n", "dry-run: yes\nlabel: x\n"] {
        let body = body_with("dryrun/2023/day-05/input.txt", extra);
        assert!(PuzzleIssue::parse_marked(HASAMI_ACCOUNT, &body).is_err(), "{extra:?}");
    }
}

#[test]
fn a_dry_run_issue_still_needs_hasami_as_its_author() {
    assert!(PuzzleIssue::parse_marked("someone-else", DRY_BODY).is_err());
}

#[test]
fn the_dryrun_path_pattern() {
    for ok in ["dryrun/2023/day-05/input.txt", "dryrun/2024/day-25/input.txt", "dryrun/2015/day-01/input.txt"] {
        assert!(is_dryrun_input_path(ok), "{ok}");
        assert!(!is_input_path(ok), "{ok} is not a live input path");
    }
    for bad in [
        "dryrun/2023/day-00/input.txt",
        "dryrun/2023/day-26/input.txt",
        "dryrun/2023/day-5/input.txt",
        "dryrun/23/day-05/input.txt",
        "dryrun/20233/day-05/input.txt",
        "dryrun/2023/day-05/input.txt/",
        "dryrun/2023/day-05/answers.json",
        "dryrun/../day-05/input.txt",
        "dryrun/2023/../2023/day-05/input.txt",
        "/dryrun/2023/day-05/input.txt",
        "dryrun/2023/day-05/input.txtx",
        "dry-run/2023/day-05/input.txt",
        "2026/day-05/input.txt",
        "",
    ] {
        assert!(!is_dryrun_input_path(bad), "{bad}");
    }
}

#[test]
fn a_bad_dryrun_path_in_a_dry_run_issue_is_rejected() {
    for input in ["dryrun/2023/day-26/input.txt", "dryrun/2023/day-05/answers.json", "dryrun/../2026/day-05/input.txt", "dryrun/2023/day-5/input.txt"] {
        let body = body_with(input, "dry-run: yes\n");
        assert!(PuzzleIssue::parse_marked(HASAMI_ACCOUNT, &body).is_err(), "{input}");
    }
}
