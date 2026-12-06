//! Acceptance tests for B-56, intake side (docs/plan.md#line-g-on-bladerunner14):
//! `aoc-intake rerun DD P RIG...` opens the rerun issue with a `rig:<name>` label for each rig it
//! names, each checked against the rig config. An unknown rig is refused before anything is
//! committed, labelled or opened. Standard library, `aoc-client` and `factory-core` only, with the
//! fakes of B-40's tests.
//!
//! The tests fix one addition to `aoc_intake`, since `run_rerun`'s signature stays as B-40 left it:
//!
//! * `aoc_intake::run_rerun_rigs(client, repo, config, day: u8, part: u8, rigs: &[&str],
//!   known: &factory_core::RigConfig, now: i64) -> Result<Outcome, Error>`. `known` is the parsed
//!   `config/rigs.toml` (the binary reads it, the library takes it). A rig name is valid when it
//!   is the name of a rig in `known`. With the same ledger, cache and day rules as `run_rerun`,
//!   it opens one issue labelled `puzzle`, `day-NN`, `part-N`, `rerun` and `rig:<name>` for each
//!   named rig, creating any missing label first. An unknown rig gives `Err` before any request,
//!   commit, label or issue. An empty `rigs` opens the same issue as `run_rerun`.
//! * The binary takes `rerun DD P RIG...` and prints `usage` only for a malformed form.

#![allow(dead_code)]

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use aoc_client::{Client, Error as AocError, Fetch, Request, Response};
use aoc_intake::{Config, Error, Outcome, Repo, run_part1, run_part2_on, run_rerun_rigs};
use factory_core::{HASAMI_ACCOUNT, PuzzleIssue, RigConfig};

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
        let p = std::env::temp_dir().join(format!("b56-intake-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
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


const RIGS: &str = "{
  rigs = {
    rig-a = { harness = \"claude-code\", model = \"claude-opus-5-5\", provider = \"anthropic\" },
    rig-b = { harness = \"pi\", model = \"claude-opus-5-5\", provider = \"anthropic\" },
    rig-c = { harness = \"pi\", model = \"coder\", provider = \"litellm\" },
  },
}
";

fn known() -> RigConfig {
    RigConfig::parse(RIGS).unwrap()
}

fn sorted(labels: &[String]) -> Vec<String> {
    let mut v = labels.to_vec();
    v.sort();
    v
}

fn strs(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn named_rigs_become_rig_labels_beside_the_usual_ones() {
    let env = Env::new();
    let repo = FakeRepo::default();
    day3_done(&env, &repo);
    let silent = FakeFetch::default();
    let out =
        run_rerun_rigs(&client(&silent), &repo, &env.config(), 3, 1, &["rig-c", "rig-a"], &known(), dec(7, 5, 2)).unwrap();
    assert_eq!(out, Outcome::Opened);
    assert!(silent.urls().is_empty(), "requests: {:?}", silent.urls());
    let all = repo.all(3, 1);
    assert_eq!(all.len(), 2, "the first run's issue and the rerun's");
    let (rerun, labels) = &all[1];
    assert_eq!(
        sorted(labels),
        strs(&["day-03", "part-1", "puzzle", "rerun", "rig:rig-a", "rig:rig-c"]),
        "exactly these labels"
    );
    assert!(rerun.text.contains("Count the lamps of day 3."));
    assert!(!has(&all[0].1, "rerun") && !all[0].1.iter().any(|l| l.starts_with("rig:")), "the first run is untouched");
}

#[test]
fn one_rig_on_part_2_gives_one_rig_label() {
    let env = Env::new();
    let repo = FakeRepo::default();
    day3_done(&env, &repo);
    let out =
        run_rerun_rigs(&client(&FakeFetch::default()), &repo, &env.config(), 3, 2, &["rig-b"], &known(), dec(7, 5, 2)).unwrap();
    assert_eq!(out, Outcome::Opened);
    let all = repo.all(3, 2);
    assert_eq!(all.len(), 2);
    assert_eq!(sorted(&all[1].1), strs(&["day-03", "part-2", "puzzle", "rerun", "rig:rig-b"]));
}

#[test]
fn no_rigs_opens_the_same_issue_as_a_plain_rerun() {
    let env = Env::new();
    let repo = FakeRepo::default();
    day3_done(&env, &repo);
    let out = run_rerun_rigs(&client(&FakeFetch::default()), &repo, &env.config(), 3, 1, &[], &known(), dec(7, 5, 2)).unwrap();
    assert_eq!(out, Outcome::Opened);
    assert_eq!(sorted(&repo.all(3, 1)[1].1), strs(&["day-03", "part-1", "puzzle", "rerun"]));
}

#[test]
fn an_unknown_rig_is_refused_and_nothing_is_opened_committed_or_labelled() {
    for rigs in [&["rig-z"][..], &["rig-a", "rig-z"], &["rig-z", "rig-a"], &["RIG-A"], &["rig-a "], &["rig"], &[""]] {
        let env = Env::new();
        let repo = FakeRepo::with_labels(&["puzzle", "day-03", "part-1"]);
        let seed = FakeRepo::default();
        day3_done(&env, &seed);
        let before = (repo.issue_count(), repo.commit_count(), repo.events.lock().unwrap().len());
        let fetch = FakeFetch::default();
        let r = run_rerun_rigs(&client(&fetch), &repo, &env.config(), 3, 1, rigs, &known(), dec(7, 5, 2));
        assert!(r.is_err(), "rigs {rigs:?} gave {r:?}");
        assert!(fetch.urls().is_empty());
        assert_eq!(
            (repo.issue_count(), repo.commit_count(), repo.events.lock().unwrap().len()),
            before,
            "rigs {rigs:?}: no issue, no commit and no label created"
        );
    }
}

#[test]
fn a_missing_rig_label_is_created_before_the_issue_opens() {
    let env = Env::new();
    let seed = FakeRepo::default();
    day3_done(&env, &seed);
    let repo = FakeRepo::with_labels(&["puzzle", "day-03", "part-1", "rerun", "rig:rig-a"]);
    let out = run_rerun_rigs(
        &client(&FakeFetch::default()),
        &repo,
        &env.config(),
        3,
        1,
        &["rig-a", "rig-b"],
        &known(),
        dec(7, 5, 2),
    )
    .unwrap();
    assert_eq!(out, Outcome::Opened);
    assert_eq!(*repo.events.lock().unwrap(), vec!["create rig:rig-b".to_string(), "open".to_string()]);
}

#[test]
fn a_rerun_of_a_part_not_accepted_is_refused_with_rigs_as_without() {
    let env = Env::new();
    let repo = FakeRepo::default();
    run_part1(&client(&FakeFetch::day(3, true)), &repo, &env.config(), dec(3, 5, 2)).unwrap();
    let before = repo.issue_count();
    let r = run_rerun_rigs(&client(&FakeFetch::default()), &repo, &env.config(), 3, 1, &["rig-a"], &known(), dec(7, 5, 2));
    assert!(r.is_err());
    assert_eq!(repo.issue_count(), before);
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
fn rerun_takes_rig_names_after_the_part() {
    for args in [
        &["rerun", "3", "1", "rig-a"][..],
        &["rerun", "03", "2", "rig-a", "rig-c"],
        &["rerun", "3", "1", "rig-a", "rig-b", "rig-c"],
    ] {
        let (code, stdout) = run_bin(args);
        assert_ne!(stdout, "usage", "args {args:?}");
        assert_ne!(code, Some(2), "args {args:?}");
        assert_ne!(code, Some(0), "no ledger, so no rerun: {args:?}");
        assert_ne!(stdout, "opened");
    }
}

#[test]
fn a_rig_name_with_a_bad_part_or_day_is_still_usage() {
    for args in [&["rerun", "3", "3", "rig-a"][..], &["rerun", "x", "1", "rig-a"], &["rerun", "3", "rig-a"]] {
        let (code, stdout) = run_bin(args);
        assert_eq!((code, stdout.as_str()), (Some(2), "usage"), "args {args:?}");
    }
}
