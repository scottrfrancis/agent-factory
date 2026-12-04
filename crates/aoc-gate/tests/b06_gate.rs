//! Acceptance tests for B-06: the gate, puzzle and build paths (docs/plan.md#gate).
//! Standard library only, plus the workspace crates `aoc-client` and `factory-core`, which
//! B-06 depends on.
//!
//! The spec names no Rust items, so these tests fix the public API of the `aoc-gate` crate
//! (library name `aoc_gate`, next to the `aoc-gate` binary, which only wires the real
//! container, `gh`, git, `cargo mutants` and intake into it). The crate is a new workspace
//! member, `crates/aoc-gate`, and replaces `seed/gate.sh`. Every effect is behind a trait the
//! tests replace, and the traits are object safe.
//!
//! * `aoc_gate::Error`: derives `Debug`; has `Build(String)` (a container build failed),
//!   `Host(String)` (any other failure of a seam) and others the tests do not name.
//! * `aoc_gate::RunOutput { pub stdout: String, pub seconds: f64 }`.
//! * `aoc_gate::Sandbox`, the clean container with no network, for puzzles:
//!   - `fn build(&self, commit: &str, rig: &str) -> Result<f64, Error>`: runs
//!     `cargo build --release --offline` on that rig's crate at the commit, returns the build
//!     seconds, `Err(Error::Build(_))` when the build fails;
//!   - `fn run(&self, commit: &str, rig: &str, input: &str, limit: Duration)
//!     -> Result<RunOutput, Error>`: runs the built binary on that input with the limit.
//! * `aoc_gate::Github`: `fn post_comment(&self, issue: u64, body: &str)`,
//!   `fn merge_pr(&self, branch: &str, title: &str)`, `fn close_issue(&self, issue: u64)` and
//!   `fn open_issue(&self, title: &str, body: &str)`, each returning `Result<(), Error>`.
//!   `merge_pr` opens a PR of the branch and merges it.
//! * `aoc_gate::Intake`: `fn run_part2(&self, day: u8) -> Result<(), Error>`.
//! * `aoc_gate::Other { pub rig: String, pub commit: String }`: another rig's candidate.
//! * `aoc_gate::PuzzleJob`, pub fields: `issue: u64`, `day: u8`, `part: u8`,
//!   `result: factory_core::ResultComment` (dev's comment), `input: String` (the gate's own copy
//!   of the input), `limit: Duration`, `others: Vec<Other>`.
//! * `aoc_gate::Score { pub rig: String, pub correct: bool }`.
//! * `aoc_gate::PuzzleOutcome`, pub fields: `verdict: Option<factory_core::Verdict>` (the
//!   comment the gate wrote, `None` when it wrote none), `submitted: bool`, `stopped: bool`
//!   (the gate stopped the line, or the line was already stopped), `build_seconds: f64`,
//!   `run_seconds: f64`, `scores: Vec<Score>`.
//! * `aoc_gate::Gate::new(state_dir: PathBuf)`: the gate's state, and its `STOP` file at
//!   `state_dir/STOP`. The gate keeps its ledger (accepted parts, wrong submissions) and its
//!   record `state_dir/gate.jsonl` there.
//!   - `fn check_puzzle<F: aoc_client::Fetch>(&self, client: &aoc_client::Client<F>,
//!     sandbox: &dyn Sandbox, gh: &dyn Github, intake: &dyn Intake, job: &PuzzleJob)
//!     -> Result<PuzzleOutcome, Error>`;
//!   - `fn wrong_submissions(&self, day: u8, part: u8) -> u32`;
//!   - `fn check_build(&self, checks: &dyn BuildChecks, gh: &dyn Github, job: &BuildJob)
//!     -> Result<BuildOutcome, Error>`.
//! * `aoc_gate::ChangeKind`: `Added`, `Modified`, `Deleted`. `aoc_gate::Change { pub path:
//!   String, pub kind: ChangeKind }`. `aoc_gate::Checkout`: `BaseWithTests` (the base commit
//!   plus only the acceptance test files of the result), `Commit` (the named commit).
//! * `aoc_gate::Mutant { pub file: String, pub line: u32, pub description: String }`; derives
//!   `Debug`, `Clone`, `PartialEq`.
//! * `aoc_gate::BuildChecks`, the git, container and cargo seam for build issues:
//!   `fn main_head(&self) -> Result<String, Error>`;
//!   `fn changes(&self, base: &str, commit: &str) -> Result<Vec<Change>, Error>` (the files
//!   the branch changes, renames counted as a delete and an add);
//!   `fn acceptance_passes(&self, checkout: Checkout, tests: &[String]) -> Result<bool, Error>`;
//!   `fn workspace_builds(&self, commit: &str) -> Result<bool, Error>`;
//!   `fn workspace_passes(&self, commit: &str) -> Result<bool, Error>`;
//!   `fn mutants(&self, commit: &str, crates: &[String]) -> Result<Vec<Mutant>, Error>`
//!   (the surviving mutants of `cargo mutants` on those crates).
//! * `aoc_gate::BuildJob`, pub fields: `issue: u64`, `id: String` (`B-06`), `title: String`,
//!   `result: factory_core::ResultComment`.
//! * `aoc_gate::BuildOutcome`, pub fields: `verdict: Option<factory_core::Verdict>`,
//!   `merged: bool`, `stopped: bool`, `survivors: Vec<Mutant>`.
//!
//! Verdict words: AoC's right answer is `accepted`, and `too-high`, `too-low`, `wrong` and
//! `wait` (with `wait-seconds`) are carried over. The verdict names the result's commit.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use aoc_client::{Client, Error as AocError, Fetch, Method, Request, Response};
use aoc_gate::{
    BuildChecks, BuildJob, Change, ChangeKind, Checkout, Error, Gate, Github, Intake, Mutant,
    Other, PuzzleJob, RunOutput, Sandbox,
};
use factory_core::{HASAMI_ACCOUNT, ResultComment, Verdict};

static N: AtomicUsize = AtomicUsize::new(0);

fn tmp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!(
        "b06-{}-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst),
        name
    ));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

const BASE: &str = "0123456789abcdef0123456789abcdef01234567";
const C1: &str = "89abcdef0123456789abcdef0123456789abcdef";
const C2: &str = "1111111111111111111111111111111111111111";
const C3: &str = "2222222222222222222222222222222222222222";
const TEST_PATH: &str = "crates/aoc-gate/tests/b06_gate.rs";

// ---------- synthetic pages ----------

fn page(main: &str) -> String {
    format!(
        "<!DOCTYPE html>\n<html lang=\"en-us\"><head><title>Day 7 - Advent of Code 2026</title></head>\n\
         <body><main>\n{main}\n</main></body></html>\n"
    )
}
fn right() -> String {
    page("<article><p>That's the right answer!  You are one gold star closer to restoring the invented lighthouse.</p></article>")
}
fn too_high() -> String {
    page("<article><p>That's not the right answer; your answer is <span>too high</span>.  If you're stuck, make sure you're using the full input data.</p></article>")
}
fn wrong() -> String {
    page("<article><p>That's not the right answer.  Please wait one minute before trying again. (You guessed 12.)</p></article>")
}
fn wait() -> String {
    page("<article><p>You gave an answer too recently; you have to wait after submitting an answer before trying again.  You have 2m 30s left to wait. </p></article>")
}
fn unknown() -> String {
    page("<article><p>The invented lighthouse keeper shrugs and says nothing useful.</p></article>")
}

// ---------- fakes ----------

#[derive(Clone)]
struct FakeFetch {
    answer_page: Arc<Mutex<String>>,
    seen: Arc<Mutex<Vec<Request>>>,
}

impl FakeFetch {
    fn answering(body: String) -> Self {
        FakeFetch { answer_page: Arc::new(Mutex::new(body)), seen: Arc::default() }
    }
    fn posts(&self) -> Vec<Request> {
        self.seen.lock().unwrap().iter().filter(|r| r.method == Method::Post).cloned().collect()
    }
    fn answers(&self) -> Vec<String> {
        self.posts()
            .iter()
            .map(|r| r.form.iter().find(|(k, _)| k == "answer").unwrap().1.clone())
            .collect()
    }
}

impl Fetch for FakeFetch {
    fn send(&self, request: &Request) -> Result<Response, AocError> {
        self.seen.lock().unwrap().push(request.clone());
        match request.method {
            Method::Post => Ok(Response { status: 200, body: self.answer_page.lock().unwrap().clone() }),
            Method::Get => Err(AocError::Transport("the gate must not fetch".into())),
        }
    }
}

fn client(f: &FakeFetch) -> Client<FakeFetch> {
    Client::new(f.clone(), "tok-0123456789", "agent-factory-gate/0.1 (contact: author@example.invalid)")
}

#[derive(Default)]
struct FakeSandbox {
    /// What the binary at a commit prints.
    prints: HashMap<String, String>,
    build_fails: Vec<String>,
    built: RefCell<Vec<(String, String)>>,
    ran: RefCell<Vec<(String, String, String, Duration)>>,
}

impl FakeSandbox {
    fn printing(pairs: &[(&str, &str)]) -> Self {
        FakeSandbox {
            prints: pairs.iter().map(|(c, o)| (c.to_string(), o.to_string())).collect(),
            ..Default::default()
        }
    }
}

impl Sandbox for FakeSandbox {
    fn build(&self, commit: &str, rig: &str) -> Result<f64, Error> {
        self.built.borrow_mut().push((commit.into(), rig.into()));
        if self.build_fails.iter().any(|c| c == commit) {
            return Err(Error::Build("error[E0425]".into()));
        }
        Ok(12.5)
    }
    fn run(&self, commit: &str, rig: &str, input: &str, limit: Duration) -> Result<RunOutput, Error> {
        self.ran.borrow_mut().push((commit.into(), rig.into(), input.into(), limit));
        match self.prints.get(commit) {
            Some(out) => Ok(RunOutput { stdout: out.clone(), seconds: 0.75 }),
            None => Err(Error::Host("no such binary".into())),
        }
    }
}

#[derive(Default)]
struct FakeGithub {
    comments: RefCell<Vec<(u64, String)>>,
    merged: RefCell<Vec<(String, String)>>,
    closed: RefCell<Vec<u64>>,
    opened: RefCell<Vec<(String, String)>>,
}

impl Github for FakeGithub {
    fn post_comment(&self, issue: u64, body: &str) -> Result<(), Error> {
        self.comments.borrow_mut().push((issue, body.into()));
        Ok(())
    }
    fn merge_pr(&self, branch: &str, title: &str) -> Result<(), Error> {
        self.merged.borrow_mut().push((branch.into(), title.into()));
        Ok(())
    }
    fn close_issue(&self, issue: u64) -> Result<(), Error> {
        self.closed.borrow_mut().push(issue);
        Ok(())
    }
    fn open_issue(&self, title: &str, body: &str) -> Result<(), Error> {
        self.opened.borrow_mut().push((title.into(), body.into()));
        Ok(())
    }
}

impl FakeGithub {
    fn verdicts(&self) -> Vec<Verdict> {
        self.comments
            .borrow()
            .iter()
            .map(|(_, b)| Verdict::parse(HASAMI_ACCOUNT, b).expect("a comment the gate writes is a verdict"))
            .collect()
    }
}

#[derive(Default)]
struct FakeIntake {
    days: RefCell<Vec<u8>>,
}
impl Intake for FakeIntake {
    fn run_part2(&self, day: u8) -> Result<(), Error> {
        self.days.borrow_mut().push(day);
        Ok(())
    }
}

// ---------- puzzle path ----------

fn puzzle_result(commit: &str, answer: &str) -> ResultComment {
    ResultComment {
        kind: "puzzle".into(),
        part: Some(1),
        rig: "rig-a".into(),
        branch: "solve/day-07-rig-a".into(),
        base: BASE.into(),
        commit: commit.into(),
        answer: Some(answer.into()),
        tests: None,
    }
}

fn puzzle_job(commit: &str, answer: &str) -> PuzzleJob {
    PuzzleJob {
        issue: 12,
        day: 7,
        part: 1,
        result: puzzle_result(commit, answer),
        input: "3\n1\n4\n".into(),
        limit: Duration::from_secs(60),
        others: vec![],
    }
}

fn gate() -> (Gate, PathBuf) {
    let dir = tmp("state");
    (Gate::new(dir.clone()), dir)
}

#[test]
fn accepted_answer_is_submitted_then_merged_and_part_two_opened() {
    let (gate, _dir) = gate();
    let fetch = FakeFetch::answering(right());
    let sandbox = FakeSandbox::printing(&[(C1, "42\n"), (C2, "42"), (C3, "41")]);
    let gh = FakeGithub::default();
    let intake = FakeIntake::default();
    let mut job = puzzle_job(C1, "42");
    job.others = vec![
        Other { rig: "rig-b".into(), commit: C2.into() },
        Other { rig: "rig-c".into(), commit: C3.into() },
    ];

    let out = gate.check_puzzle(&client(&fetch), &sandbox, &gh, &intake, &job).unwrap();

    assert!(out.submitted && !out.stopped);
    let v = out.verdict.expect("a verdict");
    assert_eq!((v.result.as_str(), v.commit.as_str(), v.answer.as_deref()), ("accepted", C1, Some("42")));
    assert_eq!(gh.verdicts(), vec![v]);
    assert_eq!(gh.comments.borrow()[0].0, 12);

    let posts = fetch.posts();
    assert_eq!(posts.len(), 1);
    assert_eq!(posts[0].url, "https://adventofcode.com/2026/day/7/answer");
    assert_eq!(
        posts[0].form,
        vec![("level".to_string(), "1".to_string()), ("answer".to_string(), "42".to_string())]
    );

    assert_eq!(gh.merged.borrow().len(), 1);
    assert_eq!(gh.merged.borrow()[0].0, "solve/day-07-rig-a");
    assert_eq!(*gh.closed.borrow(), vec![12]);
    assert_eq!(*intake.days.borrow(), vec![7]);

    let mut scores: Vec<(String, bool)> = out.scores.iter().map(|s| (s.rig.clone(), s.correct)).collect();
    scores.sort();
    assert_eq!(scores, vec![("rig-b".to_string(), true), ("rig-c".to_string(), false)]);
}

#[test]
fn the_gate_runs_its_own_copy_of_the_input_and_records_times_apart() {
    let (gate, _dir) = gate();
    let fetch = FakeFetch::answering(right());
    let sandbox = FakeSandbox::printing(&[(C1, "42")]);
    let job = puzzle_job(C1, "42");

    let out = gate
        .check_puzzle(&client(&fetch), &sandbox, &FakeGithub::default(), &FakeIntake::default(), &job)
        .unwrap();

    assert_eq!(*sandbox.built.borrow(), vec![(C1.to_string(), "rig-a".to_string())]);
    let ran = sandbox.ran.borrow();
    assert_eq!(ran[0], (C1.into(), "rig-a".into(), "3\n1\n4\n".into(), Duration::from_secs(60)));
    assert_eq!(out.build_seconds, 12.5);
    assert_eq!(out.run_seconds, 0.75);
}

#[test]
fn a_rebuilt_binary_that_prints_a_different_answer_is_a_mismatch() {
    let (gate, _dir) = gate();
    let fetch = FakeFetch::answering(right());
    let sandbox = FakeSandbox::printing(&[(C1, "99\n")]);
    let gh = FakeGithub::default();
    let intake = FakeIntake::default();

    let out = gate
        .check_puzzle(&client(&fetch), &sandbox, &gh, &intake, &puzzle_job(C1, "42"))
        .unwrap();

    assert!(!out.submitted);
    assert_eq!(out.verdict.unwrap().result, "mismatch");
    assert_eq!(gh.verdicts().len(), 1);
    assert_eq!(gh.verdicts()[0].commit, C1);
    assert!(fetch.posts().is_empty(), "nothing is submitted on a mismatch");
    assert!(gh.merged.borrow().is_empty() && gh.closed.borrow().is_empty());
    assert!(intake.days.borrow().is_empty());
}

#[test]
fn a_failed_build_is_build_failed_and_nothing_is_submitted() {
    let (gate, _dir) = gate();
    let fetch = FakeFetch::answering(right());
    let mut sandbox = FakeSandbox::printing(&[(C1, "42")]);
    sandbox.build_fails = vec![C1.into()];
    let gh = FakeGithub::default();

    let out = gate
        .check_puzzle(&client(&fetch), &sandbox, &gh, &FakeIntake::default(), &puzzle_job(C1, "42"))
        .unwrap();

    assert_eq!(out.verdict.unwrap().result, "build-failed");
    assert!(!out.submitted && fetch.posts().is_empty());
    assert!(gh.merged.borrow().is_empty());
}

#[test]
fn a_part_already_accepted_is_never_submitted_or_merged_twice() {
    let (gate, _dir) = gate();
    let fetch = FakeFetch::answering(right());
    let sandbox = FakeSandbox::printing(&[(C1, "42")]);
    let gh = FakeGithub::default();
    let intake = FakeIntake::default();
    let job = puzzle_job(C1, "42");

    gate.check_puzzle(&client(&fetch), &sandbox, &gh, &intake, &job).unwrap();
    let again = gate.check_puzzle(&client(&fetch), &sandbox, &gh, &intake, &job).unwrap();

    assert!(!again.submitted);
    assert_eq!(fetch.posts().len(), 1, "one submission in all");
    assert_eq!(gh.merged.borrow().len(), 1);
    assert_eq!(intake.days.borrow().len(), 1);

    // Another rig's answer for the same part after acceptance is not submitted either.
    let sandbox2 = FakeSandbox::printing(&[(C2, "43")]);
    let later = gate
        .check_puzzle(&client(&fetch), &sandbox2, &gh, &intake, &puzzle_job(C2, "43"))
        .unwrap();
    assert!(!later.submitted);
    assert_eq!(fetch.posts().len(), 1);
}

#[test]
fn too_high_wrong_and_wait_become_verdict_words() {
    for (page, word, wait_seconds) in [
        (too_high(), "too-high", None),
        (wrong(), "wrong", None),
        (wait(), "wait", Some(150)),
    ] {
        let (gate, _dir) = gate();
        let fetch = FakeFetch::answering(page);
        let sandbox = FakeSandbox::printing(&[(C1, "42")]);
        let gh = FakeGithub::default();
        let intake = FakeIntake::default();

        let out = gate
            .check_puzzle(&client(&fetch), &sandbox, &gh, &intake, &puzzle_job(C1, "42"))
            .unwrap();

        assert!(out.submitted, "{word}");
        let v = out.verdict.unwrap();
        assert_eq!(v.result, word);
        assert_eq!(v.wait_seconds, wait_seconds, "{word}");
        assert_eq!(v.answer.as_deref(), Some("42"));
        assert!(gh.merged.borrow().is_empty() && gh.closed.borrow().is_empty(), "{word}");
        assert!(intake.days.borrow().is_empty(), "{word}");
        assert!(!out.stopped, "{word}");
        // The verdict never carries the response page's text.
        for (_, body) in gh.comments.borrow().iter() {
            assert!(!body.contains("<") && !body.contains("lighthouse") && !body.contains("guessed"));
        }
    }
}

#[test]
fn each_wrong_submission_is_counted_and_the_fifth_stops_the_line() {
    let (gate, dir) = gate();
    let fetch = FakeFetch::answering(wrong());
    let gh = FakeGithub::default();
    let intake = FakeIntake::default();
    let commits = [
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
        "cccccccccccccccccccccccccccccccccccccccc",
        "dddddddddddddddddddddddddddddddddddddddd",
        "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee",
        "ffffffffffffffffffffffffffffffffffffffff",
    ];
    let sandbox = FakeSandbox::printing(&[
        (commits[0], "1"),
        (commits[1], "2"),
        (commits[2], "3"),
        (commits[3], "4"),
        (commits[4], "5"),
        (commits[5], "6"),
    ]);

    for i in 0..4 {
        let out = gate
            .check_puzzle(&client(&fetch), &sandbox, &gh, &intake, &puzzle_job(commits[i], &(i + 1).to_string()))
            .unwrap();
        assert!(out.submitted && !out.stopped, "wrong submission {}", i + 1);
        assert_eq!(gate.wrong_submissions(7, 1), (i + 1) as u32);
        assert!(!dir.join("STOP").exists());
    }
    let fifth = gate
        .check_puzzle(&client(&fetch), &sandbox, &gh, &intake, &puzzle_job(commits[4], "5"))
        .unwrap();
    assert!(fifth.submitted && fifth.stopped);
    assert_eq!(gate.wrong_submissions(7, 1), 5);
    assert!(dir.join("STOP").exists());

    // While STOP exists the gate does nothing at all.
    let before = gh.comments.borrow().len();
    let sixth = gate
        .check_puzzle(&client(&fetch), &sandbox, &gh, &intake, &puzzle_job(commits[5], "6"))
        .unwrap();
    assert!(sixth.stopped && !sixth.submitted && sixth.verdict.is_none());
    assert_eq!(fetch.answers(), vec!["1", "2", "3", "4", "5"]);
    assert_eq!(gh.comments.borrow().len(), before);
}

#[test]
fn wrong_submissions_are_counted_per_part() {
    let (gate, _dir) = gate();
    let fetch = FakeFetch::answering(wrong());
    let sandbox = FakeSandbox::printing(&[(C1, "42")]);
    gate.check_puzzle(&client(&fetch), &sandbox, &FakeGithub::default(), &FakeIntake::default(), &puzzle_job(C1, "42"))
        .unwrap();
    assert_eq!(gate.wrong_submissions(7, 1), 1);
    assert_eq!(gate.wrong_submissions(7, 2), 0);
    assert_eq!(gate.wrong_submissions(8, 1), 0);
}

#[test]
fn an_unknown_response_stops_the_line_with_no_verdict_and_no_merge() {
    let (gate, dir) = gate();
    let fetch = FakeFetch::answering(unknown());
    let sandbox = FakeSandbox::printing(&[(C1, "42")]);
    let gh = FakeGithub::default();
    let intake = FakeIntake::default();

    let out = gate
        .check_puzzle(&client(&fetch), &sandbox, &gh, &intake, &puzzle_job(C1, "42"))
        .unwrap();

    assert!(out.submitted && out.stopped);
    assert!(dir.join("STOP").exists());
    assert!(gh.merged.borrow().is_empty() && gh.closed.borrow().is_empty());
    assert!(intake.days.borrow().is_empty());
    for v in gh.verdicts() {
        assert_ne!(v.result, "accepted");
    }
    assert_eq!(gate.wrong_submissions(7, 1), 0, "an unknown page is not a wrong answer");

    // The next job finds STOP and sends nothing.
    let next = gate
        .check_puzzle(&client(&fetch), &sandbox, &gh, &intake, &puzzle_job(C1, "42"))
        .unwrap();
    assert!(next.stopped && !next.submitted);
    assert_eq!(fetch.posts().len(), 1);
}

#[test]
fn an_answer_that_fails_its_pattern_is_never_submitted() {
    let (gate, _dir) = gate();
    let fetch = FakeFetch::answering(right());
    let sandbox = FakeSandbox::printing(&[(C1, "4 2; rm -rf /")]);
    let out = gate
        .check_puzzle(
            &client(&fetch),
            &sandbox,
            &FakeGithub::default(),
            &FakeIntake::default(),
            &puzzle_job(C1, "4 2; rm -rf /"),
        )
        .map(|o| o.submitted);
    assert!(matches!(out, Ok(false) | Err(_)));
    assert!(fetch.posts().is_empty());
}

// ---------- build path ----------

struct FakeChecks {
    head: String,
    changes: Vec<Change>,
    red_passes: bool,
    builds: bool,
    green: bool,
    survivors: Vec<Mutant>,
    calls: RefCell<Vec<String>>,
    mutant_crates: RefCell<Vec<Vec<String>>>,
}

impl FakeChecks {
    fn good() -> Self {
        FakeChecks {
            head: BASE.into(),
            changes: vec![
                add("crates/aoc-gate/Cargo.toml"),
                add("crates/aoc-gate/src/lib.rs"),
                add(TEST_PATH),
                modify("Cargo.toml"),
                modify("Cargo.lock"),
            ],
            red_passes: false,
            builds: true,
            green: true,
            survivors: vec![],
            calls: RefCell::default(),
            mutant_crates: RefCell::default(),
        }
    }
    fn with(mut self, extra: Change) -> Self {
        self.changes.push(extra);
        self
    }
    fn called(&self, what: &str) -> bool {
        self.calls.borrow().iter().any(|c| c == what)
    }
}

fn add(p: &str) -> Change {
    Change { path: p.into(), kind: ChangeKind::Added }
}
fn modify(p: &str) -> Change {
    Change { path: p.into(), kind: ChangeKind::Modified }
}
fn delete(p: &str) -> Change {
    Change { path: p.into(), kind: ChangeKind::Deleted }
}

impl BuildChecks for FakeChecks {
    fn main_head(&self) -> Result<String, Error> {
        self.calls.borrow_mut().push("head".into());
        Ok(self.head.clone())
    }
    fn changes(&self, base: &str, commit: &str) -> Result<Vec<Change>, Error> {
        assert_eq!((base, commit), (BASE, C1));
        self.calls.borrow_mut().push("changes".into());
        Ok(self.changes.clone())
    }
    fn acceptance_passes(&self, checkout: Checkout, tests: &[String]) -> Result<bool, Error> {
        assert_eq!(tests, [TEST_PATH.to_string()]);
        match checkout {
            Checkout::BaseWithTests => {
                self.calls.borrow_mut().push("red".into());
                Ok(self.red_passes)
            }
            Checkout::Commit => {
                self.calls.borrow_mut().push("green-tests".into());
                Ok(self.green)
            }
        }
    }
    fn workspace_builds(&self, commit: &str) -> Result<bool, Error> {
        assert_eq!(commit, C1);
        self.calls.borrow_mut().push("builds".into());
        Ok(self.builds)
    }
    fn workspace_passes(&self, commit: &str) -> Result<bool, Error> {
        assert_eq!(commit, C1);
        self.calls.borrow_mut().push("workspace".into());
        Ok(self.green)
    }
    fn mutants(&self, commit: &str, crates: &[String]) -> Result<Vec<Mutant>, Error> {
        assert_eq!(commit, C1);
        self.calls.borrow_mut().push("mutants".into());
        self.mutant_crates.borrow_mut().push(crates.to_vec());
        Ok(self.survivors.clone())
    }
}

fn build_job() -> BuildJob {
    BuildJob {
        issue: 40,
        id: "B-06".into(),
        title: "B-06: The gate, puzzle and build paths".into(),
        result: ResultComment {
            kind: "build".into(),
            part: None,
            rig: "rig-a".into(),
            branch: "build/b-06".into(),
            base: BASE.into(),
            commit: C1.into(),
            answer: None,
            tests: Some(TEST_PATH.into()),
        },
    }
}

fn run_build(checks: &FakeChecks, job: &BuildJob) -> (aoc_gate::BuildOutcome, FakeGithub, PathBuf) {
    let (gate, dir) = gate();
    let gh = FakeGithub::default();
    let out = gate.check_build(checks, &gh, job).unwrap();
    (out, gh, dir)
}

fn result_word(out: &aoc_gate::BuildOutcome) -> String {
    out.verdict.as_ref().expect("a verdict").result.clone()
}

#[test]
fn a_red_then_green_build_is_merged_in_place_of_submitting() {
    let checks = FakeChecks::good();
    let (out, gh, _dir) = run_build(&checks, &build_job());

    assert_eq!(result_word(&out), "accepted");
    assert!(out.merged && !out.stopped);
    assert_eq!(out.verdict.as_ref().unwrap().commit, C1);
    assert_eq!(out.verdict.as_ref().unwrap().answer, None);
    assert_eq!(gh.verdicts().len(), 1);
    assert_eq!(gh.comments.borrow()[0].0, 40);
    assert_eq!(gh.merged.borrow().len(), 1);
    assert_eq!(gh.merged.borrow()[0].0, "build/b-06");
    assert_eq!(*gh.closed.borrow(), vec![40]);
    assert!(checks.called("red") && checks.called("builds") && checks.called("workspace"));
}

#[test]
fn acceptance_tests_that_pass_on_the_base_commit_are_not_red() {
    let mut checks = FakeChecks::good();
    checks.red_passes = true;
    let (out, gh, _dir) = run_build(&checks, &build_job());

    assert_eq!(result_word(&out), "not-red");
    assert!(!out.merged);
    assert!(gh.merged.borrow().is_empty() && gh.closed.borrow().is_empty());
    assert!(!checks.called("workspace"));
}

#[test]
fn a_workspace_that_does_not_build_or_pass_is_not_merged() {
    let mut checks = FakeChecks::good();
    checks.builds = false;
    let (out, gh, _dir) = run_build(&checks, &build_job());
    assert_eq!(result_word(&out), "build-failed");
    assert!(!out.merged && gh.merged.borrow().is_empty() && gh.closed.borrow().is_empty());

    let mut checks = FakeChecks::good();
    checks.green = false;
    let (out, gh, _dir) = run_build(&checks, &build_job());
    assert_eq!(result_word(&out), "tests-failed");
    assert!(!out.merged && gh.merged.borrow().is_empty() && gh.closed.borrow().is_empty());
}

#[test]
fn main_having_moved_past_the_base_is_a_mismatch() {
    let mut checks = FakeChecks::good();
    checks.head = C2.into();
    let (out, gh, _dir) = run_build(&checks, &build_job());
    assert_eq!(result_word(&out), "mismatch");
    assert!(!out.merged && gh.merged.borrow().is_empty());
    assert!(!checks.called("red") && !checks.called("workspace"));
}

#[test]
fn a_branch_that_changes_what_runs_on_the_hosts_is_out_of_scope() {
    for path in [
        "seed/factory.sh",
        "images/build/Dockerfile",
        "docs/plan.md",
        "docs/decisions/ADR-0001.md",
        "CLAUDE.md",
        "AGENTS.md",
        ".github/workflows/ci.yml",
        ".gitignore",
        "config/litellm.yaml",
    ] {
        for change in [add(path), modify(path), delete(path)] {
            let checks = FakeChecks::good().with(change);
            let (out, gh, _dir) = run_build(&checks, &build_job());
            assert_eq!(result_word(&out), "out-of-scope", "{path}");
            assert!(!out.merged && gh.merged.borrow().is_empty() && gh.closed.borrow().is_empty());
            assert!(!checks.called("red") && !checks.called("workspace"), "{path}");
        }
    }
}

#[test]
fn only_b11_may_delete_seed() {
    let checks = FakeChecks::good().with(delete("seed/gate.sh"));
    let mut job = build_job();
    job.id = "B-11".into();
    let (out, _gh, _dir) = run_build(&checks, &job);
    assert_eq!(result_word(&out), "accepted");

    let checks = FakeChecks::good().with(delete("seed/gate.sh"));
    let (out, _gh, _dir) = run_build(&checks, &build_job());
    assert_eq!(result_word(&out), "out-of-scope");
}

#[test]
fn paths_that_only_look_like_protected_ones_are_in_scope() {
    for path in ["crates/aoc-gate/src/seed/mod.rs", "crates/aoc-gate/docs.rs", "crates/x/src/CLAUDE.md.rs"] {
        let checks = FakeChecks::good().with(add(path));
        let (out, _gh, _dir) = run_build(&checks, &build_job());
        assert_eq!(result_word(&out), "accepted", "{path}");
    }
}

#[test]
fn a_build_that_changes_an_earlier_issues_acceptance_test_is_out_of_scope() {
    for change in [
        modify("crates/acceptance/tests/b02_acceptance_suite.rs"),
        delete("crates/poller/tests/b03_pollers.rs"),
    ] {
        let checks = FakeChecks::good().with(change);
        let (out, gh, _dir) = run_build(&checks, &build_job());
        assert_eq!(result_word(&out), "out-of-scope");
        assert!(!out.merged && gh.merged.borrow().is_empty());
    }
    // Adding test files is fine.
    let checks = FakeChecks::good().with(add("crates/aoc-gate/tests/extra.rs"));
    let (out, _gh, _dir) = run_build(&checks, &build_job());
    assert_eq!(result_word(&out), "accepted");
}

#[test]
fn b15_may_replace_earlier_acceptance_tests() {
    let mut job = build_job();
    job.id = "B-15".into();
    let checks = FakeChecks::good().with(modify("crates/acceptance/tests/b02_acceptance_suite.rs"));
    let (out, _gh, _dir) = run_build(&checks, &job);
    assert_eq!(result_word(&out), "accepted");
}

#[test]
fn mutants_run_on_the_crates_the_build_changed_and_survivors_are_recorded() {
    let survivor = Mutant {
        file: "crates/aoc-gate/src/lib.rs".into(),
        line: 120,
        description: "replace >= with > in check_limit".into(),
    };
    let mut checks = FakeChecks::good();
    checks.survivors = vec![survivor.clone()];
    let (out, gh, dir) = run_build(&checks, &build_job());

    // The merge goes ahead.
    assert_eq!(result_word(&out), "accepted");
    assert!(out.merged);
    assert_eq!(gh.merged.borrow().len(), 1);

    // Only the crate the build changed is mutated: not the workspace root files.
    assert_eq!(*checks.mutant_crates.borrow(), vec![vec!["aoc-gate".to_string()]]);

    // The report is in the outcome and in the gate's record.
    assert_eq!(out.survivors, vec![survivor]);
    let record = fs::read_to_string(dir.join("gate.jsonl")).expect("the gate writes its record");
    assert!(record.contains("B-06"), "record: {record}");
    assert!(record.contains("crates/aoc-gate/src/lib.rs"), "record: {record}");
    assert!(record.contains("accepted"), "record: {record}");
}

#[test]
fn a_survivor_in_a_bound_gets_a_hardening_issue_and_a_clean_run_gets_none() {
    let mut checks = FakeChecks::good();
    checks.survivors = vec![Mutant {
        file: "crates/acceptance/src/bounds.rs".into(),
        line: 33,
        description: "replace < with <= in Bounds::admits".into(),
    }];
    checks.changes.push(modify("crates/acceptance/src/bounds.rs"));
    let (out, gh, _dir) = run_build(&checks, &build_job());
    assert!(out.merged);
    assert_eq!(gh.opened.borrow().len(), 1, "one hardening issue");
    let (title, body) = gh.opened.borrow()[0].clone();
    assert!(title.contains("B-06") || body.contains("B-06"));
    assert!(body.contains("crates/acceptance/src/bounds.rs"));
    let mut crates = checks.mutant_crates.borrow()[0].clone();
    crates.sort();
    assert_eq!(crates, vec!["acceptance".to_string(), "aoc-gate".to_string()]);

    let clean = FakeChecks::good();
    let (out, gh, _dir) = run_build(&clean, &build_job());
    assert!(out.merged && out.survivors.is_empty());
    assert!(gh.opened.borrow().is_empty());
}

#[test]
fn a_stopped_line_makes_the_build_path_do_nothing() {
    let (gate, dir) = gate();
    fs::write(dir.join("STOP"), "").unwrap();
    let checks = FakeChecks::good();
    let gh = FakeGithub::default();
    let out = gate.check_build(&checks, &gh, &build_job()).unwrap();
    assert!(out.stopped && !out.merged && out.verdict.is_none());
    assert!(checks.calls.borrow().is_empty());
    assert!(gh.comments.borrow().is_empty() && gh.merged.borrow().is_empty());
}

#[test]
fn a_merged_build_is_not_merged_again_on_a_retry() {
    let (gate, _dir) = gate();
    let checks = FakeChecks::good();
    let gh = FakeGithub::default();
    gate.check_build(&checks, &gh, &build_job()).unwrap();
    let again = gate.check_build(&checks, &gh, &build_job()).unwrap();
    assert_eq!(gh.merged.borrow().len(), 1);
    assert_eq!(gh.closed.borrow().len(), 1);
    assert!(!again.merged);
}
