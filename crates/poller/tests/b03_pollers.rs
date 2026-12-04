//! Acceptance tests for B-03: the pollers (docs/plan.md#pollers).
//! Standard library only (the crate may use what it likes).
//!
//! The spec names no Rust items, so these tests fix the public API of the
//! `poller` crate. Times are Unix seconds (`i64`); the tests run in December,
//! when Pacific time is UTC-8 with no daylight-saving change.
//!
//! * `poller::dev_puzzle_interval(now: i64) -> Duration`: one minute from
//!   21:00:00 Pacific up to but not including 00:00:00, ten minutes otherwise.
//! * `poller::dev_build_interval(open_build_issues: usize) -> Option<Duration>`:
//!   one minute while any build issue is open, `None` (no polling) otherwise.
//! * `poller::hasami_puzzle_interval(opened_at: i64, now: i64) -> Duration`:
//!   one minute while `now - opened_at` is under two hours, fifteen minutes
//!   from exactly two hours on (the window is half-open).
//! * `poller::hasami_build_interval() -> Duration`: one minute.
//! * `poller::Conditional`: `new()`, `header(&self) -> Option<(String, String)>`
//!   (the `If-None-Match` header once an ETag is known, else `None`) and
//!   `observe(&mut self, status: u16, etag: Option<&str>) -> poller::Freshness`.
//!   Status 304 is `Freshness::Unchanged` and keeps the stored ETag; status
//!   200 is `Freshness::Changed` and stores the response's ETag (if any).
//!   `Freshness` derives `Debug`, `PartialEq`.
//! * `poller::stop_requested(dir: &Path) -> bool`: true while `dir/STOP`
//!   exists.
//! * `poller::Comment { pub id: u64, pub author: String, pub body: String }`
//!   deriving `Debug`, `Clone`, `PartialEq`, and
//!   `poller::fresh_comments(comments: &[Comment], expected_author: &str,
//!   last_seen_id: Option<u64>) -> Vec<Comment>`: the comments from
//!   `expected_author` whose id is above `last_seen_id`, in input order.

use std::path::PathBuf;
use std::time::Duration;

use poller::{
    Comment, Conditional, Freshness, dev_build_interval, dev_puzzle_interval, fresh_comments,
    hasami_build_interval, hasami_puzzle_interval, stop_requested,
};

const MIN: Duration = Duration::from_secs(60);
const TEN: Duration = Duration::from_secs(600);
const FIFTEEN: Duration = Duration::from_secs(900);

/// Unix seconds of a Pacific (UTC-8) wall-clock time in December 2026.
fn pacific(day: i64, h: i64, m: i64, s: i64) -> i64 {
    // 2026-12-01 00:00:00 UTC
    let dec1: i64 = 1_796_083_200;
    dec1 + (day - 1) * 86_400 + (h + 8) * 3_600 + m * 60 + s
}

#[test]
fn pacific_helper_is_right() {
    // 2026-12-04 21:00 Pacific is 2026-12-05 05:00 UTC.
    assert_eq!(pacific(4, 21, 0, 0), 1_796_083_200 + 4 * 86_400 + 5 * 3_600);
}

// ---------- dev: puzzle issues ----------

#[test]
fn dev_polls_every_minute_from_2100_to_midnight() {
    assert_eq!(dev_puzzle_interval(pacific(4, 21, 0, 0)), MIN);
    assert_eq!(dev_puzzle_interval(pacific(4, 21, 0, 1)), MIN);
    assert_eq!(dev_puzzle_interval(pacific(4, 22, 30, 0)), MIN);
    assert_eq!(dev_puzzle_interval(pacific(4, 23, 59, 59)), MIN);
}

#[test]
fn dev_polls_every_ten_minutes_from_midnight() {
    assert_eq!(dev_puzzle_interval(pacific(5, 0, 0, 0)), TEN);
    assert_eq!(dev_puzzle_interval(pacific(5, 0, 0, 1)), TEN);
    assert_eq!(dev_puzzle_interval(pacific(5, 3, 0, 0)), TEN);
    assert_eq!(dev_puzzle_interval(pacific(5, 12, 0, 0)), TEN);
}

#[test]
fn dev_ten_minute_window_ends_at_2100() {
    assert_eq!(dev_puzzle_interval(pacific(5, 20, 59, 59)), TEN);
    assert_eq!(dev_puzzle_interval(pacific(5, 21, 0, 0)), MIN);
}

// ---------- dev: build issues ----------

#[test]
fn dev_polls_builds_every_minute_while_any_is_open() {
    assert_eq!(dev_build_interval(1), Some(MIN));
    assert_eq!(dev_build_interval(5), Some(MIN));
    assert_eq!(dev_build_interval(0), None);
}

// ---------- hasami ----------

#[test]
fn hasami_polls_every_minute_for_two_hours_after_the_issue_opens() {
    let t0 = pacific(4, 21, 2, 0);
    assert_eq!(hasami_puzzle_interval(t0, t0), MIN);
    assert_eq!(hasami_puzzle_interval(t0, t0 + 60), MIN);
    assert_eq!(hasami_puzzle_interval(t0, t0 + 3_600), MIN);
    assert_eq!(hasami_puzzle_interval(t0, t0 + 7_199), MIN);
}

#[test]
fn hasami_polls_every_fifteen_minutes_from_the_two_hour_mark() {
    let t0 = pacific(4, 21, 2, 0);
    assert_eq!(hasami_puzzle_interval(t0, t0 + 7_200), FIFTEEN);
    assert_eq!(hasami_puzzle_interval(t0, t0 + 7_201), FIFTEEN);
    assert_eq!(hasami_puzzle_interval(t0, t0 + 86_400), FIFTEEN);
}

#[test]
fn hasami_two_hour_mark_counts_from_the_issue_not_from_midnight() {
    // Opened at 23:30 Pacific: the mark falls at 01:30, after midnight.
    let t0 = pacific(4, 23, 30, 0);
    assert_eq!(hasami_puzzle_interval(t0, pacific(5, 0, 0, 0)), MIN);
    assert_eq!(hasami_puzzle_interval(t0, pacific(5, 1, 29, 59)), MIN);
    assert_eq!(hasami_puzzle_interval(t0, pacific(5, 1, 30, 0)), FIFTEEN);
}

#[test]
fn hasami_polls_build_issue_comments_every_minute() {
    assert_eq!(hasami_build_interval(), MIN);
}

// ---------- conditional requests ----------

#[test]
fn first_request_is_unconditional() {
    assert_eq!(Conditional::new().header(), None);
}

#[test]
fn etag_from_a_200_is_sent_back_as_if_none_match() {
    let mut c = Conditional::new();
    assert_eq!(c.observe(200, Some("\"abc\"")), Freshness::Changed);
    let (name, value) = c.header().expect("header after an etag");
    assert!(name.eq_ignore_ascii_case("if-none-match"));
    assert_eq!(value, "\"abc\"");
}

#[test]
fn a_304_is_unchanged_and_keeps_the_etag() {
    let mut c = Conditional::new();
    c.observe(200, Some("\"abc\""));
    assert_eq!(c.observe(304, None), Freshness::Unchanged);
    assert_eq!(c.header().unwrap().1, "\"abc\"");
    assert_eq!(c.observe(304, Some("\"abc\"")), Freshness::Unchanged);
}

#[test]
fn a_new_200_replaces_the_etag() {
    let mut c = Conditional::new();
    c.observe(200, Some("\"abc\""));
    assert_eq!(c.observe(200, Some("\"def\"")), Freshness::Changed);
    assert_eq!(c.header().unwrap().1, "\"def\"");
}

// ---------- STOP ----------

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("b03-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn stop_file_is_detected_and_removal_restarts() {
    let d = scratch("stop");
    assert!(!stop_requested(&d));
    std::fs::write(d.join("STOP"), "gate: five wrong submissions\n").unwrap();
    assert!(stop_requested(&d));
    std::fs::remove_file(d.join("STOP")).unwrap();
    assert!(!stop_requested(&d));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn an_empty_stop_file_still_stops() {
    let d = scratch("stop-empty");
    std::fs::write(d.join("STOP"), "").unwrap();
    assert!(stop_requested(&d));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn other_files_do_not_stop() {
    let d = scratch("stop-other");
    std::fs::write(d.join("stop.txt"), "").unwrap();
    std::fs::write(d.join("STOPPED"), "").unwrap();
    assert!(!stop_requested(&d));
    let _ = std::fs::remove_dir_all(&d);
}

// ---------- comments ----------

fn c(id: u64, author: &str, body: &str) -> Comment {
    Comment { id, author: author.into(), body: body.into() }
}

#[test]
fn comment_from_an_unexpected_account_is_ignored() {
    let all = [
        c(1, "mallory", "factory-result v1\nkind: build"),
        c(2, "scottrfrancis", "factory-result v1\nkind: build"),
        c(3, "hasami-scootersoft", "factory-verdict v1"),
    ];
    let got = fresh_comments(&all, "scottrfrancis", None);
    assert_eq!(got, vec![all[1].clone()]);
    let got = fresh_comments(&all, "hasami-scootersoft", None);
    assert_eq!(got, vec![all[2].clone()]);
}

#[test]
fn account_match_is_exact() {
    let all = [c(1, "scottrfrancis2", "x"), c(2, "ScottRFrancis", "x"), c(3, "scottrfranci", "x")];
    assert!(fresh_comments(&all, "scottrfrancis", None).is_empty());
}

#[test]
fn only_comments_newer_than_the_last_seen_start_work() {
    let all = [
        c(10, "scottrfrancis", "a"),
        c(11, "scottrfrancis", "b"),
        c(12, "scottrfrancis", "c"),
    ];
    assert_eq!(fresh_comments(&all, "scottrfrancis", None).len(), 3);
    assert_eq!(fresh_comments(&all, "scottrfrancis", Some(10)), all[1..].to_vec());
    assert!(fresh_comments(&all, "scottrfrancis", Some(12)).is_empty());
    assert!(fresh_comments(&all, "scottrfrancis", Some(99)).is_empty());
}

#[test]
fn an_ignored_comment_does_not_hide_a_later_one() {
    let all = [c(5, "scottrfrancis", "a"), c(6, "mallory", "b"), c(7, "scottrfrancis", "c")];
    let got = fresh_comments(&all, "scottrfrancis", Some(5));
    assert_eq!(got, vec![all[2].clone()]);
}

#[test]
fn no_comments_means_no_work() {
    assert!(fresh_comments(&[], "scottrfrancis", None).is_empty());
}
