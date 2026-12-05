//! Acceptance tests for B-24, intake side (docs/plan.md#intake): before it opens an issue, intake
//! creates any of its labels (`puzzle`, `day-NN`, `part-N`, `backfill`) that the data repo lacks.
//! Standard library, `aoc-client` and `factory-core` only.
//!
//! API fixed by these tests: `aoc_intake::Repo` gains two methods with default bodies, so the
//! earlier tests' fakes still compile:
//!
//! * `fn label_exists(&self, label: &str) -> Result<bool, Error>`, default `Ok(true)`: the repo
//!   holds a label of that name;
//! * `fn create_label(&self, label: &str) -> Result<(), Error>`, default `Ok(())`.
//!
//! `run_part1`, `run_part2_on` and `run_backfill` ask `label_exists` for each label they will put
//! on the issue, call `create_label` once for each that is missing, and only then `open_issue`.
//! A label that exists is not created again, an existing issue opens nothing and creates nothing,
//! and a `create_label` that fails stops the run with an `Err` before any issue is opened.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use aoc_client::{Client, Error as AocError, Fetch, Request, Response};
use aoc_intake::{Config, Error, Outcome, Repo, run_backfill, run_part1, run_part2_on};
use factory_core::{HASAMI_ACCOUNT, PuzzleIssue};

const HASH: &str = "0123456789abcdef0123456789abcdef01234567";
const INPUT: &str = "3\n1\n4\n";

fn dec(day: i64, h: i64, m: i64) -> i64 {
    ((20454 + 334 + day - 1) * 24 + h) * 3600 + m * 60
}

fn page(day: u8) -> String {
    format!(
        "<!DOCTYPE html>\n<html><head><title>Day {day}</title></head>\n<body><main>\n\
         <article class=\"day-desc\"><h2>--- Day {day}: Lights ---</h2><p>Count the lamps.</p></article>\
         <article class=\"day-desc\"><h2 id=\"part2\">--- Part Two ---</h2><p>Count them twice.</p></article>\n\
         </main></body></html>\n"
    )
}

#[derive(Clone)]
struct FakeFetch(Arc<Mutex<Vec<String>>>);

impl FakeFetch {
    fn new() -> Self {
        FakeFetch(Arc::default())
    }
}

impl Fetch for FakeFetch {
    fn send(&self, request: &Request) -> Result<Response, AocError> {
        self.0.lock().unwrap().push(request.url.clone());
        let url = &request.url;
        match url.strip_prefix("https://adventofcode.com/2026/day/") {
            Some(rest) if rest.ends_with("/input") => Ok(Response { status: 200, body: INPUT.to_string() }),
            Some(rest) => Ok(Response { status: 200, body: page(rest.parse().unwrap()) }),
            None => Err(AocError::Transport(format!("unexpected request to {url}"))),
        }
    }
}

fn client() -> Client<FakeFetch> {
    Client::new(FakeFetch::new(), "tok-0123456789", "agent-factory-intake/0.1 (contact: author@example.invalid)")
}

/// What the repo was asked to do, in order.
#[derive(Debug, Clone, PartialEq)]
enum Call {
    Create(String),
    Open(Vec<String>),
}

#[derive(Clone, Default)]
struct FakeRepo {
    labels: Arc<Mutex<Vec<String>>>,
    issues: Arc<Mutex<Vec<(String, Vec<String>)>>>,
    calls: Arc<Mutex<Vec<Call>>>,
    fail_create: bool,
}

impl FakeRepo {
    fn with_labels(labels: &[&str]) -> Self {
        FakeRepo { labels: Arc::new(Mutex::new(labels.iter().map(|l| l.to_string()).collect())), ..Default::default() }
    }
    fn calls(&self) -> Vec<Call> {
        self.calls.lock().unwrap().clone()
    }
    fn created(&self) -> Vec<String> {
        let mut v: Vec<String> = self
            .calls()
            .into_iter()
            .filter_map(|c| if let Call::Create(l) = c { Some(l) } else { None })
            .collect();
        v.sort();
        v
    }
}

impl Repo for FakeRepo {
    fn issue_exists(&self, day: u8, part: u8) -> Result<bool, Error> {
        Ok(self.issues.lock().unwrap().iter().any(|(body, _)| {
            let i = PuzzleIssue::parse(HASAMI_ACCOUNT, body).unwrap();
            i.day == day && i.part == part
        }))
    }
    fn has_label(&self, day: u8, part: u8, label: &str) -> Result<bool, Error> {
        Ok(self.issues.lock().unwrap().iter().any(|(body, labels)| {
            let i = PuzzleIssue::parse(HASAMI_ACCOUNT, body).unwrap();
            i.day == day && i.part == part && labels.iter().any(|l| l == label)
        }))
    }
    fn commit_input(&self, _path: &str, _contents: &str) -> Result<String, Error> {
        Ok(HASH.to_string())
    }
    fn label_exists(&self, label: &str) -> Result<bool, Error> {
        Ok(self.labels.lock().unwrap().iter().any(|l| l == label))
    }
    fn create_label(&self, label: &str) -> Result<(), Error> {
        self.calls.lock().unwrap().push(Call::Create(label.to_string()));
        if self.fail_create {
            return Err(Error::Repo("label not created".into()));
        }
        self.labels.lock().unwrap().push(label.to_string());
        Ok(())
    }
    fn open_issue(&self, _title: &str, body: &str, labels: &[String]) -> Result<(), Error> {
        self.calls.lock().unwrap().push(Call::Open(labels.to_vec()));
        self.issues.lock().unwrap().push((body.to_string(), labels.to_vec()));
        Ok(())
    }
}

struct Env(PathBuf, PathBuf);
impl Env {
    fn new() -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let base = std::env::temp_dir().join(format!("b24-intake-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        let (c, s) = (base.join("cache"), base.join("stop"));
        fs::create_dir_all(&c).unwrap();
        fs::create_dir_all(&s).unwrap();
        Env(c, s)
    }
    fn config(&self) -> Config {
        Config::new(self.0.clone(), self.1.clone())
    }
}
impl Drop for Env {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.0.parent().unwrap());
    }
}

fn assert_created_before_open(repo: &FakeRepo) {
    check_order(&repo.calls());
}

fn check_order(calls: &[Call]) {
    let open = calls.iter().position(|c| matches!(c, Call::Open(_))).expect("the issue is opened");
    assert!(calls[..open].iter().all(|c| matches!(c, Call::Create(_))), "{calls:?}");
    assert!(calls[open + 1..].iter().all(|c| !matches!(c, Call::Create(_))), "no label is created after the issue: {calls:?}");
}

#[test]
fn a_repo_without_the_labels_gets_them_before_the_issue() {
    let env = Env::new();
    let repo = FakeRepo::default();
    let out = run_part1(&client(), &repo, &env.config(), dec(7, 5, 2)).unwrap();
    assert_eq!(out, Outcome::Opened);
    assert_eq!(repo.created(), ["day-07", "part-1", "puzzle"]);
    assert_created_before_open(&repo);
    let Call::Open(labels) = repo.calls().pop().unwrap() else { panic!("the last call opens the issue") };
    for want in ["puzzle", "day-07", "part-1"] {
        assert!(labels.iter().any(|l| l == want), "{labels:?}");
    }
}

#[test]
fn only_the_missing_labels_are_created() {
    let env = Env::new();
    let repo = FakeRepo::with_labels(&["puzzle", "day-07", "part-1", "backfill"]);
    run_part1(&client(), &repo, &env.config(), dec(7, 5, 2)).unwrap();
    assert_eq!(repo.created(), Vec::<String>::new());
    assert_eq!(repo.calls().len(), 1);

    let repo = FakeRepo::with_labels(&["puzzle", "part-1"]);
    run_part1(&client(), &repo, &env.config(), dec(8, 5, 2)).unwrap();
    assert_eq!(repo.created(), ["day-08"]);
    assert_created_before_open(&repo);
}

#[test]
fn part_two_creates_its_part_label() {
    let env = Env::new();
    let repo = FakeRepo::with_labels(&["puzzle", "day-07", "part-1"]);
    run_part1(&client(), &repo, &env.config(), dec(7, 5, 2)).unwrap();
    let before = repo.calls().len();
    let out = run_part2_on(&client(), &repo, &env.config(), 7, dec(8, 5, 2)).unwrap();
    assert_eq!(out, Outcome::Opened);
    assert_eq!(repo.created(), ["part-2"]);
    check_order(&repo.calls()[before..]);
}

#[test]
fn a_backfill_creates_the_backfill_label_too() {
    let env = Env::new();
    let repo = FakeRepo::with_labels(&["puzzle", "part-1"]);
    let out = run_backfill(&client(), &repo, &env.config(), 3, dec(7, 5, 2)).unwrap();
    assert_eq!(out, Outcome::Opened);
    assert_eq!(repo.created(), ["backfill", "day-03"]);
    assert_created_before_open(&repo);
}

#[test]
fn a_backfill_days_part_two_creates_the_backfill_label_when_it_is_missing() {
    let env = Env::new();
    let repo = FakeRepo::with_labels(&["puzzle", "part-1", "day-03", "backfill"]);
    run_backfill(&client(), &repo, &env.config(), 3, dec(7, 5, 2)).unwrap();
    // Someone deleted the labels afterwards; part 2 needs them again.
    repo.labels.lock().unwrap().retain(|l| l == "puzzle");
    let before = repo.calls().len();
    run_part2_on(&client(), &repo, &env.config(), 3, dec(7, 6, 0)).unwrap();
    let mut made: Vec<String> =
        repo.calls()[before..].iter().filter_map(|c| if let Call::Create(l) = c { Some(l.clone()) } else { None }).collect();
    made.sort();
    assert_eq!(made, ["backfill", "day-03", "part-2"]);
}

#[test]
fn an_existing_issue_creates_nothing() {
    let env = Env::new();
    let repo = FakeRepo::default();
    run_part1(&client(), &repo, &env.config(), dec(7, 5, 2)).unwrap();
    let calls = repo.calls();
    let out = run_part1(&client(), &repo, &env.config(), dec(7, 9, 0)).unwrap();
    assert_eq!(out, Outcome::AlreadyExists);
    assert_eq!(repo.calls(), calls);
}

#[test]
fn a_refused_run_creates_nothing() {
    let env = Env::new();
    let repo = FakeRepo::default();
    assert!(run_backfill(&client(), &repo, &env.config(), 7, dec(7, 5, 2)).is_err());
    assert!(run_part2_on(&client(), &repo, &env.config(), 9, dec(7, 5, 2)).is_err());
    assert_eq!(run_part1(&client(), &repo, &env.config(), dec(0, 12, 0)).unwrap(), Outcome::BeforeUnlock);
    assert!(repo.calls().is_empty(), "{:?}", repo.calls());
}

#[test]
fn a_label_that_cannot_be_created_stops_the_run_before_the_issue() {
    let env = Env::new();
    let repo = FakeRepo { fail_create: true, ..Default::default() };
    assert!(run_part1(&client(), &repo, &env.config(), dec(7, 5, 2)).is_err());
    assert!(repo.calls().iter().all(|c| matches!(c, Call::Create(_))), "{:?}", repo.calls());
    assert!(repo.issues.lock().unwrap().is_empty());
}
