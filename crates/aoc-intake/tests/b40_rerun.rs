//! Acceptance tests for B-40, intake side (docs/plan.md#intake): `aoc-intake rerun DD P` opens a
//! fresh issue for a part AoC has already accepted, from the cache, with the `rerun` label as
//! well as the usual ones, and sends no request to AoC. Standard library, `aoc-client` and
//! `factory-core` only.
//!
//! The tests fix:
//!
//! * `aoc_intake::run_rerun(client, repo, config, day: u8, part: u8, now: i64) ->
//!   Result<Outcome, Error>`. `now` is Unix seconds.
//! * The gate's ledger is the file `ledger.txt` in `config.stop_dir` (the gate's state
//!   directory, which also holds `STOP`), one fact per line with whitespace-separated words. A
//!   part is accepted when a line starts `accepted <day> <part>` (day and part as plain
//!   numbers, as the gate writes them). Other lines, such as `wrong 3 1`, do not count.
//! * `run_rerun` returns `Err` before any request, commit or issue when the part has no
//!   `accepted` line, when `part` is not 1 or 2, when `day` is not 1 to `unlock_day(now)`, and
//!   when the cache lacks the part's page or the day's input (it never fetches). A `STOP` file
//!   gives `Outcome::Stopped`.
//! * It does not ask `Repo::issue_exists`: an issue for the part already exists by definition,
//!   and a second rerun of the same part opens a second issue. Every rerun issue carries the
//!   labels `puzzle`, `day-NN`, `part-N` and `rerun`, creates a missing label first, and
//!   returns `Outcome::Opened`. The body is a normal puzzle issue (same input path, URL and
//!   statement text as the first run, and the input's link).
//! * The binary takes `rerun DD P`, `DD` being `1` to `25` with or without a leading zero and
//!   `P` being `1` or `2`; any other form prints `usage` and exits 2.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use aoc_client::{Client, Error as AocError, Fetch, Request, Response};
use aoc_intake::{Config, Error, Outcome, Repo, run_backfill, run_part1, run_part2_on, run_rerun};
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

#[derive(Clone, Default)]
struct FakeFetch {
    routes: Arc<Mutex<Vec<(String, Response)>>>,
    seen: Arc<Mutex<Vec<Request>>>,
}

impl FakeFetch {
    fn day(day: u8, both: bool) -> Self {
        let f = FakeFetch::default();
        for (url, body) in [(page_url(day), page(day, both)), (input_url(day), INPUT.to_string())] {
            f.routes.lock().unwrap().push((url, Response { status: 200, body }));
        }
        f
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

/// A data repo that keeps every call in order, and knows which labels exist.
#[derive(Clone, Default)]
struct FakeRepo {
    issues: Arc<Mutex<Vec<(String, String, Vec<String>)>>>,
    commits: Arc<Mutex<Vec<(String, String)>>>,
    known_labels: Arc<Mutex<Option<Vec<String>>>>,
    events: Arc<Mutex<Vec<String>>>,
}

impl FakeRepo {
    /// A repo whose label list is exactly `labels` (anything else is missing).
    fn with_labels(labels: &[&str]) -> Self {
        let r = FakeRepo::default();
        *r.known_labels.lock().unwrap() = Some(labels.iter().map(|s| s.to_string()).collect());
        r
    }
    /// Every issue for (`day`, `part`), in the order opened.
    fn all(&self, day: u8, part: u8) -> Vec<(PuzzleIssue, Vec<String>)> {
        self.issues
            .lock()
            .unwrap()
            .iter()
            .filter_map(|(_, body, labels)| {
                let i = PuzzleIssue::parse(HASAMI_ACCOUNT, body).expect("issue body parses");
                (i.day == day && i.part == part).then(|| (i, labels.clone()))
            })
            .collect()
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
        Ok(!self.all(day, part).is_empty())
    }
    fn has_label(&self, day: u8, part: u8, label: &str) -> Result<bool, Error> {
        Ok(self.all(day, part).first().is_some_and(|(_, labels)| labels.iter().any(|l| l == label)))
    }
    fn label_exists(&self, label: &str) -> Result<bool, Error> {
        Ok(match &*self.known_labels.lock().unwrap() {
            Some(known) => known.iter().any(|l| l == label),
            None => true,
        })
    }
    fn create_label(&self, label: &str) -> Result<(), Error> {
        self.events.lock().unwrap().push(format!("create {label}"));
        if let Some(known) = &mut *self.known_labels.lock().unwrap() {
            known.push(label.to_string());
        }
        Ok(())
    }
    fn commit_input(&self, path: &str, contents: &str) -> Result<String, Error> {
        self.commits.lock().unwrap().push((path.to_string(), contents.to_string()));
        Ok(HASH.to_string())
    }
    fn open_issue(&self, title: &str, body: &str, labels: &[String]) -> Result<(), Error> {
        self.events.lock().unwrap().push("open".to_string());
        self.issues.lock().unwrap().push((title.to_string(), body.to_string(), labels.to_vec()));
        Ok(())
    }
}

struct TempDir(PathBuf);
impl TempDir {
    fn new() -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let p = std::env::temp_dir().join(format!("b40-intake-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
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
    fn ledger(&self, lines: &[&str]) {
        fs::write(self.stop.0.join("ledger.txt"), format!("{}\n", lines.join("\n"))).unwrap();
    }
}

fn has(labels: &[String], want: &str) -> bool {
    labels.iter().any(|l| l == want)
}

/// Day 3, opened live at its unlock with both parts cached, and accepted in the ledger.
fn day3_done(env: &Env, repo: &FakeRepo) {
    run_part1(&client(&FakeFetch::day(3, true)), repo, &env.config(), dec(3, 5, 2)).unwrap();
    run_part2_on(&client(&FakeFetch::day(3, true)), repo, &env.config(), 3, dec(3, 9, 0)).unwrap();
    env.ledger(&[
        &format!("accepted 3 1 42 {HASH}"),
        &format!("accepted 3 2 99 {HASH}"),
    ]);
}

#[test]
fn a_rerun_opens_a_fresh_issue_from_the_cache_with_no_request() {
    let env = Env::new();
    let repo = FakeRepo::default();
    day3_done(&env, &repo);
    let commits = repo.commit_count();

    let silent = FakeFetch::default();
    let out = run_rerun(&client(&silent), &repo, &env.config(), 3, 1, dec(7, 5, 2)).unwrap();
    assert_eq!(out, Outcome::Opened);
    assert!(silent.urls().is_empty(), "requests: {:?}", silent.urls());
    assert!(repo.commit_count() >= commits);

    let all = repo.all(3, 1);
    assert_eq!(all.len(), 2, "the first run's issue and the rerun's");
    let (first, first_labels) = &all[0];
    let (rerun, labels) = &all[1];
    for want in ["puzzle", "day-03", "part-1", "rerun"] {
        assert!(has(labels, want), "labels {labels:?} lack {want}");
    }
    assert!(!has(first_labels, "rerun"), "the first run stays unlabelled");
    assert_eq!(rerun.input, "2026/day-03/input.txt");
    assert_eq!(rerun.url, page_url(3));
    assert_eq!(rerun.input, first.input);
    assert!(rerun.text.contains("Count the lamps of day 3."));
    assert!(rerun.text.contains(&format!(
        "https://github.com/scottrfrancis/agent-factory-data/blob/{HASH}/2026/day-03/input.txt"
    )));
}

#[test]
fn a_part_2_rerun_carries_part_2s_text_and_labels() {
    let env = Env::new();
    let repo = FakeRepo::default();
    day3_done(&env, &repo);
    let silent = FakeFetch::default();
    let out = run_rerun(&client(&silent), &repo, &env.config(), 3, 2, dec(7, 5, 2)).unwrap();
    assert_eq!(out, Outcome::Opened);
    assert!(silent.urls().is_empty());
    let all = repo.all(3, 2);
    assert_eq!(all.len(), 2);
    let (issue, labels) = &all[1];
    assert!(issue.text.contains("Now count the lamps of day 3 twice."));
    for want in ["puzzle", "day-03", "part-2", "rerun"] {
        assert!(has(labels, want), "labels {labels:?} lack {want}");
    }
    assert!(!has(labels, "part-1"));
}

#[test]
fn a_second_rerun_of_the_same_part_opens_a_second_issue() {
    let env = Env::new();
    let repo = FakeRepo::default();
    day3_done(&env, &repo);
    let silent = FakeFetch::default();
    for _ in 0..2 {
        let out = run_rerun(&client(&silent), &repo, &env.config(), 3, 1, dec(7, 5, 2)).unwrap();
        assert_eq!(out, Outcome::Opened);
    }
    assert_eq!(repo.all(3, 1).len(), 3);
    assert_eq!(repo.all(3, 1).iter().filter(|(_, l)| has(l, "rerun")).count(), 2);
    assert!(silent.urls().is_empty());
}

#[test]
fn a_rerun_of_a_backfill_day_works_the_same() {
    let env = Env::new();
    let repo = FakeRepo::default();
    run_backfill(&client(&FakeFetch::day(2, false)), &repo, &env.config(), 2, dec(7, 5, 2)).unwrap();
    env.ledger(&[&format!("accepted 2 1 7 {HASH}")]);
    let silent = FakeFetch::default();
    assert_eq!(run_rerun(&client(&silent), &repo, &env.config(), 2, 1, dec(7, 6, 0)).unwrap(), Outcome::Opened);
    assert!(silent.urls().is_empty());
    assert!(has(&repo.all(2, 1)[1].1, "rerun"));
}

#[test]
fn a_part_with_no_accepted_line_is_refused() {
    let cases: &[&[&str]] = &[
        &[],
        &["wrong 3 1", "wrong 3 1"],
        &[&format!("accepted 3 2 99 {HASH}")],  // other part
        &[&format!("accepted 4 1 99 {HASH}")],  // other day
        &["dry-accepted 2024 3 1 5"],
        &["done 3 1 part2"],
    ];
    for ledger in cases {
        let env = Env::new();
        let repo = FakeRepo::default();
        run_part1(&client(&FakeFetch::day(3, true)), &repo, &env.config(), dec(3, 5, 2)).unwrap();
        if !ledger.is_empty() {
            env.ledger(ledger);
        }
        let before = (repo.issue_count(), repo.commit_count());
        let fetch = FakeFetch::default();
        assert!(run_rerun(&client(&fetch), &repo, &env.config(), 3, 1, dec(7, 5, 2)).is_err(), "ledger {ledger:?}");
        assert!(fetch.urls().is_empty());
        assert_eq!((repo.issue_count(), repo.commit_count()), before, "ledger {ledger:?}");
    }
}

#[test]
fn a_part_other_than_1_or_2_or_a_day_out_of_range_is_refused() {
    let env = Env::new();
    let repo = FakeRepo::default();
    day3_done(&env, &repo);
    env.ledger(&[
        &format!("accepted 3 1 42 {HASH}"),
        &format!("accepted 3 2 99 {HASH}"),
        &format!("accepted 3 3 99 {HASH}"),
        &format!("accepted 0 1 99 {HASH}"),
        &format!("accepted 9 1 99 {HASH}"),
    ]);
    let before = repo.issue_count();
    let fetch = FakeFetch::default();
    for (day, part, now) in [(3u8, 0u8, dec(7, 5, 2)), (3, 3, dec(7, 5, 2)), (0, 1, dec(7, 5, 2)), (9, 1, dec(7, 5, 2)), (3, 1, dec(0, 12, 0))] {
        assert!(run_rerun(&client(&fetch), &repo, &env.config(), day, part, now).is_err(), "day {day} part {part} at {now}");
    }
    assert!(fetch.urls().is_empty());
    assert_eq!(repo.issue_count(), before);
}

#[test]
fn an_empty_cache_is_refused_without_a_request() {
    let env = Env::new();
    env.ledger(&[&format!("accepted 3 1 42 {HASH}")]);
    let repo = FakeRepo::default();
    let fetch = FakeFetch::day(3, true);
    assert!(run_rerun(&client(&fetch), &repo, &env.config(), 3, 1, dec(7, 5, 2)).is_err());
    assert!(fetch.urls().is_empty(), "requests: {:?}", fetch.urls());
    assert_eq!(repo.issue_count(), 0);
}

#[test]
fn a_missing_rerun_label_is_created_before_the_issue_opens() {
    let env = Env::new();
    let seed = FakeRepo::default();
    day3_done(&env, &seed);
    let repo = FakeRepo::with_labels(&["puzzle", "day-03", "part-1"]);
    let out = run_rerun(&client(&FakeFetch::default()), &repo, &env.config(), 3, 1, dec(7, 5, 2)).unwrap();
    assert_eq!(out, Outcome::Opened);
    assert_eq!(*repo.events.lock().unwrap(), vec!["create rerun".to_string(), "open".to_string()]);
}

#[test]
fn a_stop_file_stops_a_rerun() {
    let env = Env::new();
    let repo = FakeRepo::default();
    day3_done(&env, &repo);
    fs::write(env.stop.0.join("STOP"), "").unwrap();
    let before = repo.issue_count();
    let fetch = FakeFetch::default();
    assert_eq!(run_rerun(&client(&fetch), &repo, &env.config(), 3, 1, dec(7, 5, 2)).unwrap(), Outcome::Stopped);
    assert_eq!(repo.issue_count(), before);
    assert!(fetch.urls().is_empty());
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
fn rerun_needs_a_day_and_a_part_of_1_or_2() {
    for args in [
        &["rerun"][..],
        &["rerun", "3"],
        &["rerun", "3", "1", "1"],
        &["rerun", "3", "0"],
        &["rerun", "3", "3"],
        &["rerun", "3", "x"],
        &["rerun", "3", ""],
        &["rerun", "3", "01"],
        &["rerun", "3", "-1"],
    ] {
        let (code, stdout) = run_bin(args);
        assert_eq!((code, stdout.as_str()), (Some(2), "usage"), "args {args:?}");
    }
}

#[test]
fn rerun_refuses_a_day_outside_1_to_25() {
    for day in ["0", "26", "100", "abc", "-1", "3x", ""] {
        let (code, stdout) = run_bin(&["rerun", day, "1"]);
        assert_ne!(code, Some(0), "rerun {day:?}");
        assert_ne!(stdout, "opened", "rerun {day:?}");
    }
}

#[test]
fn rerun_takes_a_day_with_or_without_a_leading_zero_and_opens_nothing_without_a_ledger() {
    for day in ["3", "03", "25"] {
        for part in ["1", "2"] {
            let (code, stdout) = run_bin(&["rerun", day, part]);
            assert_ne!(stdout, "usage", "rerun {day} {part}");
            assert_ne!(code, Some(2), "rerun {day} {part}");
            assert_ne!(code, Some(0), "no accepted line, so no rerun: {day} {part}");
            assert_ne!(stdout, "opened");
        }
    }
}
