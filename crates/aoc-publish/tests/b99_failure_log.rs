//! Acceptance tests for B-99 (docs/plan.md#publish): a publication that prints `failed` or `leak`
//! appends one line to `logs/aoc-publish.log` under `AF_HOME`. The harness is B-67's, copied into
//! `b98_common/mod.rs` (it is B-60's world widened); every page, answer and source is made up.
//!
//! API fixed here, all of it output:
//!
//! * The line is `<time> <word> <request> <message>`: the time is RFC 3339 UTC to the second
//!   (`YYYY-MM-DDTHH:MM:SSZ`, not pinned to `AF_NOW`, as the spec does not say which clock), the
//!   word is `failed` or `leak`, the request is `nightly` or `backfill DD` (two digits), and the
//!   message is what standard error shows, with each line break replaced by a space.
//! * The message of a failure with no cached input is standard error's own text, which holds
//!   `no cached input`; a leak's message holds `records.jsonl` and no accepted answer.
//! * Stdout, the exit code and standard error are those of a run without a log: `failed` with
//!   exit 1, `leak` with exit 4.
//! * Runs that print any other word write nothing there. A missing `logs` directory is created.

mod b98_common;

use std::fs;

use b98_common::*;

fn log_path(w: &World) -> std::path::PathBuf {
    w.af.join("logs/aoc-publish.log")
}

/// A world whose cache lacks the day's input, so the run fails as `failed`.
fn no_input_world(name: &str) -> World {
    let w = World::new(name);
    fs::remove_file(w.af.join("cache/aoc/2026/day-05/input.txt")).unwrap();
    w
}

/// Asserts `line` is `<RFC 3339 UTC to the second> <word> <request> <message>` and returns the
/// message.
fn parse_line<'a>(line: &'a str, word: &str, request: &str) -> &'a str {
    let (time, rest) = line.split_once(' ').unwrap_or_else(|| panic!("no fields in {line:?}"));
    let b = time.as_bytes();
    let shape = "dddd-dd-ddTdd:dd:ddZ";
    assert!(
        b.len() == shape.len()
            && shape.bytes().zip(b).all(|(s, c)| if s == b'd' { c.is_ascii_digit() } else { s == *c }),
        "not an RFC 3339 UTC time to the second: {time:?} in {line:?}"
    );
    let (w, rest) = rest.split_once(' ').unwrap_or_else(|| panic!("no word in {line:?}"));
    assert_eq!(w, word, "{line:?}");
    let message = rest.strip_prefix(request).unwrap_or_else(|| panic!("request {request:?} not after the word in {line:?}"));
    message.strip_prefix(' ').unwrap_or_else(|| panic!("no message after the request in {line:?}"))
}

fn one_line(text: &str) -> String {
    text.trim_end().replace("\r\n", " ").replace('\n', " ")
}

#[test]
fn a_backfill_whose_cache_lacks_the_input_prints_failed_and_logs_time_word_request_and_message() {
    let w = no_input_world("noinput");
    let o = w.backfill();
    assert_eq!((o.stdout.as_str(), o.code), ("failed\n", 1), "stderr: {}", o.stderr);
    assert!(o.stderr.contains("no cached input"), "{}", o.stderr);
    let log = fs::read_to_string(log_path(&w)).expect("logs/aoc-publish.log is written");
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(lines.len(), 1, "{log:?}");
    assert!(log.ends_with('\n'), "{log:?}");
    let message = parse_line(lines[0], "failed", "backfill 05");
    assert_eq!(message, one_line(&o.stderr));
    assert!(message.contains("no cached input"), "{message}");
}

#[test]
fn a_nightly_failure_is_logged_with_the_request_nightly() {
    let w = no_input_world("nightly");
    let o = w.run(&[], after_day5());
    assert_eq!((o.stdout.as_str(), o.code), ("failed\n", 1), "stderr: {}", o.stderr);
    let log = fs::read_to_string(log_path(&w)).expect("logs/aoc-publish.log is written");
    assert_eq!(log.lines().count(), 1, "{log:?}");
    let message = parse_line(log.lines().next().unwrap(), "failed", "nightly");
    assert_eq!(message, one_line(&o.stderr));
}

#[test]
fn a_leak_is_logged_with_the_word_leak_and_the_path_and_no_accepted_answer() {
    let w = World::new("leak");
    // An accepted answer in a number field of a record fails the run as `leak` (B-97).
    let r = rec("rig-b", 1, 11, 1, 6201.0, P1, false);
    let leaky = format!("{}{{\"answer\":null,\"day\":5,\"role\":\"validator\",\"rig\":\"rig-b\",\"count\":{P1}}}\n", r.row());
    w.seed_data(&r.path(), &leaky, "a leaky row");
    let o = w.backfill();
    assert_eq!((o.stdout.as_str(), o.code), ("leak\n", 4), "stderr: {}", o.stderr);
    let log = fs::read_to_string(log_path(&w)).expect("logs/aoc-publish.log is written");
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(lines.len(), 1, "{log:?}");
    let message = parse_line(lines[0], "leak", "backfill 05");
    assert!(message.contains("records.jsonl"), "{message}");
    assert_eq!(message, one_line(&o.stderr));
    for a in [P1, P2, WRONG_B2, WRONG_A1] {
        assert!(!log.contains(a), "the log holds {a}");
    }
    assert_eq!(w.public_branches(), vec!["main".to_string()], "something was published");
}

#[test]
fn two_failures_in_a_row_leave_two_lines_the_second_appended_after_the_first() {
    let w = no_input_world("twice");
    let first = w.backfill();
    assert_eq!(first.stdout, "failed\n");
    let after_first = fs::read_to_string(log_path(&w)).expect("the first run writes the log");
    assert_eq!(after_first.lines().count(), 1, "{after_first:?}");
    let second = w.run(&[], after_day5());
    assert_eq!(second.stdout, "failed\n");
    let log = fs::read_to_string(log_path(&w)).unwrap();
    assert!(log.starts_with(&after_first), "the first line was not kept as it was: {log:?}");
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(lines.len(), 2, "{log:?}");
    parse_line(lines[0], "failed", "backfill 05");
    parse_line(lines[1], "failed", "nightly");
}

#[test]
fn a_missing_logs_directory_is_created() {
    let w = no_input_world("nologsdir");
    assert!(!w.af.join("logs").exists());
    let o = w.backfill();
    assert_eq!(o.stdout, "failed\n");
    assert!(w.af.join("logs").is_dir());
    assert!(log_path(&w).is_file());
}

#[test]
fn a_run_that_opens_its_pr_writes_no_line() {
    let w = World::new("opened");
    let o = w.backfill();
    assert_opened(&w, &o);
    assert!(!log_path(&w).exists(), "{:?}", fs::read_to_string(log_path(&w)));
    // The same holds when a log is there already: nothing is appended.
    let w = no_input_world("opened-after-failure");
    let _ = w.backfill();
    let before = fs::read_to_string(log_path(&w)).expect("a failure writes the log");
    fs::write(w.af.join("cache/aoc/2026/day-05/input.txt"), INPUT).unwrap();
    let o = w.backfill();
    assert_opened(&w, &o);
    assert_eq!(fs::read_to_string(log_path(&w)).unwrap(), before);
}

#[test]
fn a_run_that_prints_another_word_writes_no_line() {
    // `already-exists`, `day-not-over` and `usage` each print a word that is neither `failed` nor
    // `leak`. A failure in the same world first shows that the log is being written at all.
    let w = no_input_world("otherwords");
    let _ = w.backfill();
    let before = fs::read_to_string(log_path(&w)).expect("a failure writes the log");
    w.states(&[&format!("{BRANCH} MERGED")]);
    fs::write(w.af.join("cache/aoc/2026/day-05/input.txt"), INPUT).unwrap();
    let o = w.backfill();
    assert_eq!(o.stdout, "already-exists\n", "stderr: {}", o.stderr);
    let o = w.run(&["backfill", "9"], after_day5());
    assert_eq!(o.stdout, "day-not-over\n");
    let o = w.run(&["backfill", "26"], after_day5());
    assert_eq!(o.stdout, "usage\n");
    assert_eq!(fs::read_to_string(log_path(&w)).unwrap(), before);
}

#[test]
fn a_logs_path_that_is_a_file_leaves_the_word_the_exit_code_and_standard_error_as_they_would_be() {
    let w = no_input_world("logsisafile");
    let expected_stderr = format!("cache: no cached input in {}\n", w.af.join("cache/aoc/2026/day-05").display());
    fs::write(w.af.join("logs"), "not a directory\n").unwrap();
    let o = w.backfill();
    assert_eq!((o.stdout.as_str(), o.code), ("failed\n", 1));
    assert_eq!(o.stderr, expected_stderr);
    assert_eq!(fs::read_to_string(w.af.join("logs")).unwrap(), "not a directory\n");
    // Once the file is out of the way the next failure is logged, so the run above was not one
    // that never tries.
    fs::remove_file(w.af.join("logs")).unwrap();
    let o = w.backfill();
    assert_eq!((o.stdout.as_str(), o.code), ("failed\n", 1));
    assert_eq!(o.stderr, expected_stderr);
    let log = fs::read_to_string(log_path(&w)).expect("the next failure is logged");
    assert_eq!(log.lines().count(), 1, "{log:?}");
}

#[test]
fn a_leak_whose_log_cannot_be_written_still_prints_leak_with_exit_4() {
    let w = World::new("leak-nolog");
    let r = rec("rig-b", 1, 11, 1, 6201.0, P1, false);
    let leaky = format!("{}{{\"answer\":null,\"day\":5,\"role\":\"validator\",\"rig\":\"rig-b\",\"count\":{P1}}}\n", r.row());
    w.seed_data(&r.path(), &leaky, "a leaky row");
    fs::write(w.af.join("logs"), "not a directory\n").unwrap();
    let o = w.backfill();
    assert_eq!((o.stdout.as_str(), o.code), ("leak\n", 4), "stderr: {}", o.stderr);
    assert!(o.stderr.contains("records.jsonl"), "{}", o.stderr);
    assert!(!o.stderr.contains(P1));
    // The next leak, with the file gone, is logged.
    fs::remove_file(w.af.join("logs")).unwrap();
    let o = w.backfill();
    assert_eq!(o.stdout, "leak\n");
    assert!(fs::read_to_string(log_path(&w)).expect("the next leak is logged").contains("leak"));
}
