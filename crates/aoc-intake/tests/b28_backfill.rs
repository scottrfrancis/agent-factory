//! Acceptance tests for B-28, intake side (docs/plan.md#intake): part 2 takes the day of the
//! part 1 issue it answers, `backfill DD` opens part 1 of a day that unlocked earlier, and a
//! backfill day's part 2 issue carries the `backfill` label too. Standard library, `aoc-client`
//! and `factory-core` only.
//!
//! B-07's tests keep `run_part2(client, repo, config, day)` as it is, so these tests add the
//! clock-aware entry points beside it. They fix:
//!
//! * `aoc_intake::run_part2_on(client, repo, config, day: u8, now: i64) -> Result<Outcome, Error>`:
//!   the gate's part 2 path. `now` is Unix seconds. It accepts a `day` from 1 to
//!   `unlock_day(now)` and returns an `Err` for any other day (and for any day when `now` is not
//!   in an unlock day), before any request, commit or issue. The day is the argument, never the
//!   clock's, so a part 1 accepted after the next unlock opens its own day's part 2.
//! * `aoc_intake::run_backfill(client, repo, config, day: u8, now: i64) -> Result<Outcome, Error>`:
//!   opens part 1 of `day` through the same fetch and cache, with the labels `puzzle`,
//!   `day-NN`, `part-1` and `backfill`. It accepts a `day` from 1 to `unlock_day(now) - 1` and
//!   returns an `Err` for any other, before any request, commit or issue. An existing issue
//!   gives `Outcome::AlreadyExists` and opens nothing; a `STOP` file gives `Outcome::Stopped`.
//! * `aoc_intake::Repo` gains `fn has_label(&self, day: u8, part: u8, label: &str) ->
//!   Result<bool, Error>` with a default body returning `Ok(false)`, so B-07's fakes still
//!   compile. `run_part2_on` asks it whether the day's part 1 issue has the `backfill` label,
//!   and gives the part 2 issue the label when it does and not otherwise.
//! * The `aoc-intake` binary takes `part2 DD` and `backfill DD` (`DD` is `1` to `25`, with or
//!   without a leading zero) and no longer takes a bare `part2`.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use aoc_client::{Client, Error as AocError, Fetch, Request, Response};
use aoc_intake::{Config, Error, Outcome, Repo, run_backfill, run_part1, run_part2_on};
use factory_core::{HASAMI_ACCOUNT, PuzzleIssue};

const HASH: &str = "0123456789abcdef0123456789abcdef01234567";
const INPUT: &str = "3\n1\n4\n1\n5\n";

/// Unix seconds for 2026-12-`day` at `h:m` UTC (day 0 is 2026-11-30).
fn dec(day: i64, h: i64, m: i64) -> i64 {
    ((20454 + 334 + day - 1) * 24 + h) * 3600 + m * 60
}

fn page_url(day: u8) -> String {
    format!("https://adventofcode.com/2026/day/{day}")
}
fn input_url(day: u8) -> String {
    format!("https://adventofcode.com/2026/day/{day}/input")
}

fn page(day: u8, both: bool) -> String {
    let mut main = format!(
        "<article class=\"day-desc\"><h2>--- Day {day}: Invented Lights ---</h2><p>Count the lamps of day {day}.</p></article>"
    );
    if both {
        main.push_str(&format!(
            "<article class=\"day-desc\"><h2 id=\"part2\">--- Part Two ---</h2><p>Now count the lamps of day {day} twice.</p></article>"
        ));
    }
    format!("<!DOCTYPE html>\n<html lang=\"en-us\"><head><title>Day {day}</title></head>\n<body><main>\n{main}\n</main></body></html>\n")
}

fn logged_out_page() -> String {
    "<!DOCTYPE html>\n<html><body><main><article><p>To play, please identify yourself via one of these services:</p><p><a href=\"/auth/github\">[GitHub]</a></p></article></main></body></html>\n".to_string()
}

#[derive(Clone, Default)]
struct FakeFetch {
    routes: Arc<Mutex<Vec<(String, Response)>>>,
    seen: Arc<Mutex<Vec<Request>>>,
}

impl FakeFetch {
    fn with(routes: &[(String, String)]) -> Self {
        let f = FakeFetch::default();
        for (url, body) in routes {
            f.routes.lock().unwrap().push((url.clone(), Response { status: 200, body: body.clone() }));
        }
        f
    }
    fn day(day: u8, both: bool) -> Self {
        FakeFetch::with(&[(page_url(day), page(day, both)), (input_url(day), INPUT.to_string())])
    }
    fn urls(&self) -> Vec<String> {
        self.seen.lock().unwrap().iter().map(|r| r.url.clone()).collect()
    }
}

impl Fetch for FakeFetch {
    fn send(&self, request: &Request) -> Result<Response, AocError> {
        self.seen.lock().unwrap().push(request.clone());
        let routes = self.routes.lock().unwrap();
        match routes.iter().find(|(u, _)| *u == request.url) {
            Some((_, r)) => Ok(r.clone()),
            None => Err(AocError::Transport(format!("unexpected request to {}", request.url))),
        }
    }
}

fn client(f: &FakeFetch) -> Client<FakeFetch> {
    Client::new(f.clone(), "tok-0123456789", "agent-factory-intake/0.1 (contact: author@example.invalid)")
}

#[derive(Clone, Default)]
struct FakeRepo {
    issues: Arc<Mutex<Vec<(String, String, Vec<String>)>>>,
    commits: Arc<Mutex<Vec<(String, String)>>>,
}

impl FakeRepo {
    fn find(&self, day: u8, part: u8) -> Option<(PuzzleIssue, Vec<String>)> {
        self.issues.lock().unwrap().iter().find_map(|(_, body, labels)| {
            let i = PuzzleIssue::parse(HASAMI_ACCOUNT, body).expect("issue body parses");
            (i.day == day && i.part == part).then(|| (i, labels.clone()))
        })
    }
    fn issue_count(&self) -> usize {
        self.issues.lock().unwrap().len()
    }
    fn commit_count(&self) -> usize {
        self.commits.lock().unwrap().len()
    }
}

impl Repo for FakeRepo {
    fn issue_exists(&self, day: u8, part: u8) -> Result<bool, Error> {
        Ok(self.find(day, part).is_some())
    }
    fn has_label(&self, day: u8, part: u8, label: &str) -> Result<bool, Error> {
        Ok(self.find(day, part).is_some_and(|(_, labels)| labels.iter().any(|l| l == label)))
    }
    fn commit_input(&self, path: &str, contents: &str) -> Result<String, Error> {
        self.commits.lock().unwrap().push((path.to_string(), contents.to_string()));
        Ok(HASH.to_string())
    }
    fn open_issue(&self, title: &str, body: &str, labels: &[String]) -> Result<(), Error> {
        self.issues.lock().unwrap().push((title.to_string(), body.to_string(), labels.to_vec()));
        Ok(())
    }
}

struct TempDir(PathBuf);
impl TempDir {
    fn new() -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let p = std::env::temp_dir().join(format!("b28-intake-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        fs::create_dir_all(&p).unwrap();
        TempDir(p)
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Env {
    cache: TempDir,
    stop: TempDir,
}
impl Env {
    fn new() -> Self {
        Env { cache: TempDir::new(), stop: TempDir::new() }
    }
    fn config(&self) -> Config {
        Config::new(self.cache.0.clone(), self.stop.0.clone())
    }
}

fn has(labels: &[String], want: &str) -> bool {
    labels.iter().any(|l| l == want)
}

// ---------- part 2 takes the day it is given ----------

#[test]
fn part2_for_the_named_day_opens_after_the_next_day_has_unlocked() {
    let env = Env::new();
    let repo = FakeRepo::default();
    // Day 7 part 1 opened at its own unlock.
    run_part1(&client(&FakeFetch::day(7, false)), &repo, &env.config(), dec(7, 5, 2)).unwrap();

    // Part 1 is accepted after day 8 unlocked. Only day 7's pages are routed.
    let fetch = FakeFetch::day(7, true);
    let out = run_part2_on(&client(&fetch), &repo, &env.config(), 7, dec(8, 5, 2)).unwrap();
    assert_eq!(out, Outcome::Opened);
    assert!(fetch.urls().iter().all(|u| u.starts_with(&page_url(7))), "requests: {:?}", fetch.urls());

    let (issue, labels) = repo.find(7, 2).expect("day 7 part 2 is open");
    assert_eq!(issue.input, "2026/day-07/input.txt");
    assert_eq!(issue.url, page_url(7));
    assert!(issue.text.contains("Now count the lamps of day 7 twice."));
    assert!(repo.find(8, 2).is_none() && repo.find(8, 1).is_none());
    for want in ["puzzle", "day-07", "part-2"] {
        assert!(has(&labels, want), "labels {labels:?} lack {want}");
    }
    assert!(!has(&labels, "backfill"), "a live day's part 2 is not a backfill: {labels:?}");
}

#[test]
fn part2_for_the_current_day_still_opens() {
    let env = Env::new();
    let repo = FakeRepo::default();
    run_part1(&client(&FakeFetch::day(7, false)), &repo, &env.config(), dec(7, 5, 2)).unwrap();
    let out = run_part2_on(&client(&FakeFetch::day(7, true)), &repo, &env.config(), 7, dec(7, 9, 0)).unwrap();
    assert_eq!(out, Outcome::Opened);
    assert!(repo.find(7, 2).is_some());
}

#[test]
fn part2_is_idempotent_on_the_named_day() {
    let env = Env::new();
    let repo = FakeRepo::default();
    run_part1(&client(&FakeFetch::day(7, false)), &repo, &env.config(), dec(7, 5, 2)).unwrap();
    run_part2_on(&client(&FakeFetch::day(7, true)), &repo, &env.config(), 7, dec(8, 5, 2)).unwrap();
    let silent = FakeFetch::default();
    let out = run_part2_on(&client(&silent), &repo, &env.config(), 7, dec(8, 5, 2)).unwrap();
    assert_eq!(out, Outcome::AlreadyExists);
    assert!(silent.urls().is_empty());
    assert_eq!(repo.issue_count(), 2);
}

#[test]
fn part2_for_a_day_after_the_current_unlock_day_is_refused() {
    let env = Env::new();
    for (day, now) in [(8u8, dec(7, 5, 2)), (25, dec(7, 5, 2)), (7, dec(6, 23, 0)), (0, dec(7, 5, 2)), (26, dec(25, 6, 0)), (1, dec(0, 12, 0))] {
        let fetch = FakeFetch::day(day.max(1), true);
        let repo = FakeRepo::default();
        assert!(run_part2_on(&client(&fetch), &repo, &env.config(), day, now).is_err(), "day {day} at {now}");
        assert!(fetch.urls().is_empty(), "requests: {:?}", fetch.urls());
        assert_eq!(repo.issue_count(), 0);
        assert_eq!(repo.commit_count(), 0);
    }
}

#[test]
fn part2_after_the_event_is_refused() {
    // After Dec 25 there is no unlock day, so no day is accepted.
    let env = Env::new();
    let fetch = FakeFetch::day(25, true);
    let repo = FakeRepo::default();
    assert!(run_part2_on(&client(&fetch), &repo, &env.config(), 25, dec(26, 6, 0)).is_err());
    assert_eq!(repo.issue_count(), 0);
}

// ---------- backfill ----------

#[test]
fn backfill_opens_an_earlier_day_with_the_backfill_label() {
    let env = Env::new();
    let fetch = FakeFetch::day(3, false);
    let repo = FakeRepo::default();
    let out = run_backfill(&client(&fetch), &repo, &env.config(), 3, dec(7, 5, 2)).unwrap();
    assert_eq!(out, Outcome::Opened);

    let mut urls = fetch.urls();
    urls.sort();
    assert_eq!(urls, vec![page_url(3), input_url(3)]);
    assert!(fetch.seen.lock().unwrap().iter().all(|r| r.cookie == "session=tok-0123456789"));
    assert_eq!(*repo.commits.lock().unwrap(), vec![("2026/day-03/input.txt".to_string(), INPUT.to_string())]);

    assert_eq!(repo.issue_count(), 1);
    let (issue, labels) = repo.find(3, 1).expect("day 3 part 1 is open");
    assert_eq!(issue.input, "2026/day-03/input.txt");
    assert_eq!(issue.url, page_url(3));
    assert!(issue.text.contains("Count the lamps of day 3."));
    assert!(issue.text.contains(&format!(
        "https://github.com/scottrfrancis/agent-factory-data/blob/{HASH}/2026/day-03/input.txt"
    )));
    for want in ["puzzle", "day-03", "part-1", "backfill"] {
        assert!(has(&labels, want), "labels {labels:?} lack {want}");
    }
}

#[test]
fn backfill_takes_the_day_before_the_current_one_and_day_one() {
    for (day, now) in [(6u8, dec(7, 5, 0)), (1, dec(2, 5, 0)), (24, dec(25, 5, 0))] {
        let env = Env::new();
        let repo = FakeRepo::default();
        let out = run_backfill(&client(&FakeFetch::day(day, false)), &repo, &env.config(), day, now).unwrap();
        assert_eq!(out, Outcome::Opened, "day {day}");
        assert!(repo.find(day, 1).is_some());
    }
}

#[test]
fn backfill_of_the_current_or_a_later_day_is_refused() {
    let env = Env::new();
    for (day, now) in [(7u8, dec(7, 5, 2)), (8, dec(7, 5, 2)), (25, dec(7, 5, 2)), (0, dec(7, 5, 2)), (26, dec(25, 5, 2)), (1, dec(1, 5, 2))] {
        let fetch = FakeFetch::day(day.max(1), false);
        let repo = FakeRepo::default();
        assert!(run_backfill(&client(&fetch), &repo, &env.config(), day, now).is_err(), "day {day} at {now}");
        assert!(fetch.urls().is_empty(), "requests: {:?}", fetch.urls());
        assert_eq!(repo.issue_count(), 0);
        assert_eq!(repo.commit_count(), 0);
    }
}

#[test]
fn backfill_before_the_unlock_or_after_the_event_is_refused() {
    let env = Env::new();
    for now in [dec(1, 4, 59), dec(0, 5, 2), dec(26, 5, 2)] {
        let fetch = FakeFetch::day(1, false);
        let repo = FakeRepo::default();
        assert!(run_backfill(&client(&fetch), &repo, &env.config(), 1, now).is_err(), "at {now}");
        assert!(fetch.urls().is_empty());
        assert_eq!(repo.issue_count(), 0);
    }
}

#[test]
fn backfill_of_a_day_whose_issue_exists_opens_nothing() {
    let env = Env::new();
    let repo = FakeRepo::default();
    run_backfill(&client(&FakeFetch::day(3, false)), &repo, &env.config(), 3, dec(7, 5, 2)).unwrap();
    let commits = repo.commit_count();

    let silent = FakeFetch::default();
    let out = run_backfill(&client(&silent), &repo, &env.config(), 3, dec(7, 5, 2)).unwrap();
    assert_eq!(out, Outcome::AlreadyExists);
    assert!(silent.urls().is_empty(), "requests: {:?}", silent.urls());
    assert_eq!(repo.issue_count(), 1);
    assert_eq!(repo.commit_count(), commits);
}

#[test]
fn backfill_of_a_day_that_part_1_opened_live_opens_nothing() {
    let env = Env::new();
    let repo = FakeRepo::default();
    run_part1(&client(&FakeFetch::day(3, false)), &repo, &env.config(), dec(3, 5, 2)).unwrap();
    let silent = FakeFetch::default();
    let out = run_backfill(&client(&silent), &repo, &env.config(), 3, dec(7, 5, 2)).unwrap();
    assert_eq!(out, Outcome::AlreadyExists);
    assert_eq!(repo.issue_count(), 1);
    assert!(silent.urls().is_empty());
}

#[test]
fn backfill_uses_the_cache_without_a_request() {
    let env = Env::new();
    run_backfill(&client(&FakeFetch::day(3, false)), &FakeRepo::default(), &env.config(), 3, dec(7, 5, 2)).unwrap();
    let fresh = FakeRepo::default();
    let silent = FakeFetch::default();
    let out = run_backfill(&client(&silent), &fresh, &env.config(), 3, dec(7, 5, 2)).unwrap();
    assert_eq!(out, Outcome::Opened);
    assert!(silent.urls().is_empty(), "requests: {:?}", silent.urls());
    assert!(has(&fresh.find(3, 1).unwrap().1, "backfill"));
}

#[test]
fn backfill_on_the_logged_out_page_is_an_alert() {
    let env = Env::new();
    let fetch = FakeFetch::with(&[(page_url(3), logged_out_page()), (input_url(3), INPUT.to_string())]);
    let repo = FakeRepo::default();
    let err = run_backfill(&client(&fetch), &repo, &env.config(), 3, dec(7, 5, 2)).unwrap_err();
    assert!(matches!(err, Error::LoggedOut), "got {err:?}");
    assert_eq!(repo.issue_count(), 0);
    assert_eq!(repo.commit_count(), 0);
}

#[test]
fn a_stop_file_stops_backfill_and_part2() {
    let env = Env::new();
    fs::write(env.stop.0.join("STOP"), "").unwrap();
    let fetch = FakeFetch::day(3, true);
    let repo = FakeRepo::default();
    assert_eq!(run_backfill(&client(&fetch), &repo, &env.config(), 3, dec(7, 5, 2)).unwrap(), Outcome::Stopped);
    assert_eq!(run_part2_on(&client(&fetch), &repo, &env.config(), 3, dec(7, 5, 2)).unwrap(), Outcome::Stopped);
    assert!(fetch.urls().is_empty());
    assert_eq!(repo.issue_count(), 0);
}

#[test]
fn a_backfill_days_part2_carries_the_label_too() {
    let env = Env::new();
    let repo = FakeRepo::default();
    run_backfill(&client(&FakeFetch::day(3, false)), &repo, &env.config(), 3, dec(7, 5, 2)).unwrap();

    // The gate runs part 2 of day 3 with its own day, on the cached input.
    let fetch = FakeFetch::with(&[(page_url(3), page(3, true))]);
    let out = run_part2_on(&client(&fetch), &repo, &env.config(), 3, dec(7, 9, 0)).unwrap();
    assert_eq!(out, Outcome::Opened);
    assert_eq!(fetch.urls(), vec![page_url(3)]);

    let (issue, labels) = repo.find(3, 2).expect("day 3 part 2 is open");
    assert_eq!(issue.input, "2026/day-03/input.txt");
    assert!(issue.text.contains("Now count the lamps of day 3 twice."));
    for want in ["puzzle", "day-03", "part-2", "backfill"] {
        assert!(has(&labels, want), "labels {labels:?} lack {want}");
    }
    // A live day opened beside it stays unlabelled.
    run_part1(&client(&FakeFetch::day(7, false)), &repo, &env.config(), dec(7, 5, 2)).unwrap();
    assert!(!has(&repo.find(7, 1).unwrap().1, "backfill"));
}

// ---------- the binary's arguments ----------

fn run_bin(args: &[&str]) -> (Option<i32>, String) {
    let home = TempDir::new();
    let out = Command::new(env!("CARGO_BIN_EXE_aoc-intake"))
        .args(args)
        .env_clear()
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HOME", &home.0)
        .env("AF_HOME", home.0.join("af"))
        .output()
        .expect("the aoc-intake binary starts");
    (out.status.code(), String::from_utf8_lossy(&out.stdout).trim().to_string())
}

#[test]
fn part2_and_backfill_without_a_day_are_usage_errors() {
    for args in [&["part2"][..], &["backfill"], &["backfill", "3", "4"], &["part2", "3", "4"]] {
        let (code, stdout) = run_bin(args);
        assert_eq!((code, stdout.as_str()), (Some(2), "usage"), "args {args:?}");
    }
}

#[test]
fn a_day_outside_1_to_25_or_not_a_number_is_refused() {
    for verb in ["part2", "backfill"] {
        for day in ["0", "26", "100", "abc", "-1", "3x", ""] {
            let (code, stdout) = run_bin(&[verb, day]);
            assert_ne!(code, Some(0), "{verb} {day:?}");
            assert!(!matches!(stdout.as_str(), "opened" | "already-exists"), "{verb} {day:?}: {stdout}");
        }
    }
}

#[test]
fn part2_and_backfill_take_a_day_with_or_without_a_leading_zero() {
    // The environment has no session, so a valid form fails in setup, not in the arguments.
    for verb in ["part2", "backfill"] {
        for day in ["3", "03", "25"] {
            let (code, stdout) = run_bin(&[verb, day]);
            assert_ne!(stdout, "usage", "{verb} {day}");
            assert_ne!(code, Some(2), "{verb} {day}");
        }
    }
}

