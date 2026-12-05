//! Acceptance tests for B-18: the gate's verdict from known answers (docs/plan.md#dry-run).
//! Standard library plus the workspace crates `aoc-client`, `factory-core` and `serde_json`.
//!
//! The spec names no Rust items, so these tests fix the additions to `aoc_gate`. B-06's types
//! stay as they are (its tests build `PuzzleJob` by literal).
//!
//! * `aoc_gate::known_answer(json: &str, part: u8) -> Result<String, Error>`: reads
//!   `answers.json`, an object `{"part1": "<answer>", "part2": "<answer>"}` of strings. An
//!   error for bad JSON, a part other than 1 or 2, a missing part, or a value that is not an
//!   answer (`factory_core::thread::is_answer`).
//! * `aoc_gate::DryRunIntake`: `fn run_part2(&self, year: u16, day: u8) -> Result<(), Error>`,
//!   intake's dry-run part 2 path.
//! * `aoc_gate::DryRunJob`, pub fields: `job: PuzzleJob`, `year: u16`, `known: String` (the
//!   known answer for the job's part).
//! * `Gate::check_dry_run<F: Fetch>(&self, client: &Client<F>, sandbox: &dyn Sandbox,
//!   gh: &dyn Github, intake: &dyn DryRunIntake, job: &DryRunJob) -> Result<PuzzleOutcome, Error>`.
//!
//! The gate rebuilds and runs the commit as for a puzzle. It then compares the printed answer
//! with `known` in place of submitting: `accepted` when equal, else `too-high` or `too-low` when
//! both are decimal integers (compared by sign, length and digits, never through a fixed-width
//! integer), else `wrong`. A dry run sends no request (`submitted` is false), keeps its own
//! ledger facts apart from the live ones, never counts toward `wrong_submissions` or the line
//! stop, and marks every row it adds to `gate.jsonl` with `"dry_run": true`. After `accepted` it
//! merges, closes, scores the other rigs against `known`, and for part 1 runs the dry-run intake.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use aoc_client::{Client, Error as AocError, Fetch, Method, Request, Response};
use aoc_gate::{
    DryRunIntake, DryRunJob, Error, Gate, Github, Intake, Other, PuzzleJob, RunOutput, Sandbox,
    known_answer,
};
use factory_core::{HASAMI_ACCOUNT, ResultComment, Verdict};

static N: AtomicUsize = AtomicUsize::new(0);
const BASE: &str = "0123456789abcdef0123456789abcdef01234567";
const C1: &str = "89abcdef0123456789abcdef0123456789abcdef";
const C2: &str = "1111111111111111111111111111111111111111";
const C3: &str = "2222222222222222222222222222222222222222";

fn tmp() -> PathBuf {
    let p = std::env::temp_dir().join(format!("b18-gate-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

#[derive(Clone, Default)]
struct FakeFetch {
    seen: Arc<Mutex<Vec<Request>>>,
}
impl Fetch for FakeFetch {
    fn send(&self, request: &Request) -> Result<Response, AocError> {
        self.seen.lock().unwrap().push(request.clone());
        match request.method {
            Method::Post => Ok(Response {
                status: 200,
                body: "<!DOCTYPE html><html><body><main><article><p>That's the right answer!  You are one gold star closer to restoring the invented lighthouse.</p></article></main></body></html>".into(),
            }),
            Method::Get => Err(AocError::Transport("no fetch".into())),
        }
    }
}
fn client(f: &FakeFetch) -> Client<FakeFetch> {
    Client::new(f.clone(), "tok-0123456789", "agent-factory-gate/0.1 (contact: author@example.invalid)")
}

#[derive(Default)]
struct FakeSandbox {
    prints: HashMap<String, String>,
}
impl FakeSandbox {
    fn printing(pairs: &[(&str, &str)]) -> Self {
        FakeSandbox { prints: pairs.iter().map(|(c, o)| (c.to_string(), o.to_string())).collect() }
    }
}
impl Sandbox for FakeSandbox {
    fn build(&self, _commit: &str, _rig: &str) -> Result<f64, Error> {
        Ok(1.0)
    }
    fn run(&self, commit: &str, _rig: &str, _input: &str, _limit: Duration) -> Result<RunOutput, Error> {
        match self.prints.get(commit) {
            Some(out) => Ok(RunOutput { stdout: out.clone(), seconds: 0.5 }),
            None => Err(Error::Host("no such binary".into())),
        }
    }
}

#[derive(Default)]
struct FakeGithub {
    comments: RefCell<Vec<(u64, String)>>,
    merged: RefCell<Vec<String>>,
    closed: RefCell<Vec<u64>>,
}
impl Github for FakeGithub {
    fn post_comment(&self, issue: u64, body: &str) -> Result<(), Error> {
        self.comments.borrow_mut().push((issue, body.into()));
        Ok(())
    }
    fn merge_pr(&self, branch: &str, _title: &str) -> Result<(), Error> {
        self.merged.borrow_mut().push(branch.into());
        Ok(())
    }
    fn close_issue(&self, issue: u64) -> Result<(), Error> {
        self.closed.borrow_mut().push(issue);
        Ok(())
    }
    fn open_issue(&self, _title: &str, _body: &str) -> Result<(), Error> {
        Ok(())
    }
}
impl FakeGithub {
    fn verdicts(&self) -> Vec<Verdict> {
        self.comments
            .borrow()
            .iter()
            .map(|(_, b)| Verdict::parse(HASAMI_ACCOUNT, b).expect("a verdict"))
            .collect()
    }
}

#[derive(Default)]
struct FakeDryIntake {
    calls: RefCell<Vec<(u16, u8)>>,
}
impl DryRunIntake for FakeDryIntake {
    fn run_part2(&self, year: u16, day: u8) -> Result<(), Error> {
        self.calls.borrow_mut().push((year, day));
        Ok(())
    }
}

#[derive(Default)]
struct FakeLiveIntake {
    days: RefCell<Vec<u8>>,
}
impl Intake for FakeLiveIntake {
    fn run_part2(&self, day: u8) -> Result<(), Error> {
        self.days.borrow_mut().push(day);
        Ok(())
    }
}

fn result(commit: &str, part: u8, answer: &str) -> ResultComment {
    ResultComment {
        kind: "puzzle".into(),
        part: Some(part),
        rig: "rig-a".into(),
        branch: "solve/day-05-rig-a".into(),
        base: BASE.into(),
        commit: commit.into(),
        answer: Some(answer.into()),
        tests: None,
    }
}

fn puzzle_job(commit: &str, part: u8, answer: &str) -> PuzzleJob {
    PuzzleJob {
        issue: 9,
        day: 5,
        part,
        result: result(commit, part, answer),
        input: "3\n1\n".into(),
        limit: Duration::from_secs(60),
        others: vec![],
    }
}

fn dry_job(answer: &str, part: u8, known: &str) -> DryRunJob {
    DryRunJob { job: puzzle_job(C1, part, answer), year: 2023, known: known.into() }
}

/// Runs a part 1 dry run whose binary prints `answer` against `known`; returns the verdict word.
fn word(answer: &str, known: &str) -> String {
    let gate = Gate::new(tmp());
    let fetch = FakeFetch::default();
    let sandbox = FakeSandbox::printing(&[(C1, answer)]);
    let gh = FakeGithub::default();
    let out = gate
        .check_dry_run(&client(&fetch), &sandbox, &gh, &FakeDryIntake::default(), &dry_job(answer, 1, known))
        .unwrap();
    assert!(!out.submitted && !out.stopped);
    assert!(fetch.seen.lock().unwrap().is_empty(), "a dry run sends no request");
    let v = out.verdict.expect("a verdict");
    assert_eq!(gh.verdicts(), vec![v.clone()]);
    assert_eq!((v.commit.as_str(), v.answer.as_deref()), (C1, Some(answer)));
    v.result
}

#[test]
fn each_verdict_comes_from_the_known_answer() {
    assert_eq!(word("42", "42"), "accepted");
    assert_eq!(word("43", "42"), "too-high");
    assert_eq!(word("41", "42"), "too-low");
    assert_eq!(word("-5", "42"), "too-low");
    assert_eq!(word("7", "-9"), "too-high");
    assert_eq!(word("abc", "42"), "wrong");
    assert_eq!(word("42", "abc"), "wrong");
    assert_eq!(word("abd", "abc"), "wrong");
    assert_eq!(word("abc", "abc"), "accepted");
    assert_eq!(word("1,2", "1,3"), "wrong");
}

#[test]
fn numbers_compare_by_length_and_digits_not_text_or_width() {
    assert_eq!(word("100", "99"), "too-high");
    assert_eq!(word("9", "10"), "too-low");
    assert_eq!(word("9223372036854775808", "9223372036854775807"), "too-high");
    assert_eq!(word("18446744073709551616", "18446744073709551617"), "too-low");
    assert_eq!(word("-100", "-99"), "too-low");
    assert_eq!(word("-9", "-10"), "too-high");
}

#[test]
fn an_accepted_part_one_is_merged_closed_scored_and_opens_part_two_from_text() {
    let gate = Gate::new(tmp());
    let fetch = FakeFetch::default();
    let sandbox = FakeSandbox::printing(&[(C1, "42\n"), (C2, "42"), (C3, "41")]);
    let (gh, dry_intake) = (FakeGithub::default(), FakeDryIntake::default());
    let mut job = dry_job("42", 1, "42");
    job.job.others = vec![
        Other { rig: "rig-b".into(), commit: C2.into() },
        Other { rig: "rig-c".into(), commit: C3.into() },
    ];

    let out = gate.check_dry_run(&client(&fetch), &sandbox, &gh, &dry_intake, &job).unwrap();

    assert!(!out.submitted);
    assert!(fetch.seen.lock().unwrap().is_empty());
    assert_eq!(*gh.merged.borrow(), vec!["solve/day-05-rig-a".to_string()]);
    assert_eq!(*gh.closed.borrow(), vec![9]);
    assert_eq!(*dry_intake.calls.borrow(), vec![(2023, 5)]);
    let mut scores: Vec<_> = out.scores.iter().map(|s| (s.rig.clone(), s.correct)).collect();
    scores.sort();
    assert_eq!(scores, vec![("rig-b".to_string(), true), ("rig-c".to_string(), false)]);
}

#[test]
fn an_accepted_part_two_opens_nothing_more() {
    let gate = Gate::new(tmp());
    let fetch = FakeFetch::default();
    let sandbox = FakeSandbox::printing(&[(C1, "1000")]);
    let (gh, dry_intake) = (FakeGithub::default(), FakeDryIntake::default());
    let out = gate.check_dry_run(&client(&fetch), &sandbox, &gh, &dry_intake, &dry_job("1000", 2, "1000")).unwrap();
    assert_eq!(out.verdict.unwrap().result, "accepted");
    assert_eq!(gh.merged.borrow().len(), 1);
    assert_eq!(*gh.closed.borrow(), vec![9]);
    assert!(dry_intake.calls.borrow().is_empty());
}

#[test]
fn a_rejected_answer_merges_nothing_and_opens_no_part_two() {
    let gate = Gate::new(tmp());
    let fetch = FakeFetch::default();
    let sandbox = FakeSandbox::printing(&[(C1, "43")]);
    let (gh, dry_intake) = (FakeGithub::default(), FakeDryIntake::default());
    gate.check_dry_run(&client(&fetch), &sandbox, &gh, &dry_intake, &dry_job("43", 1, "42")).unwrap();
    assert!(gh.merged.borrow().is_empty() && gh.closed.borrow().is_empty());
    assert!(dry_intake.calls.borrow().is_empty());
}

#[test]
fn a_binary_that_prints_another_answer_is_a_mismatch() {
    let gate = Gate::new(tmp());
    let fetch = FakeFetch::default();
    let sandbox = FakeSandbox::printing(&[(C1, "41")]);
    let (gh, dry_intake) = (FakeGithub::default(), FakeDryIntake::default());
    // dev commented 42 and 42 is the known answer, but the rebuilt binary prints 41.
    let out = gate.check_dry_run(&client(&fetch), &sandbox, &gh, &dry_intake, &dry_job("42", 1, "42")).unwrap();
    assert_eq!(out.verdict.unwrap().result, "mismatch");
    assert!(gh.merged.borrow().is_empty());
    assert!(dry_intake.calls.borrow().is_empty());
}

#[test]
fn dry_run_wrong_answers_never_count_or_stop_the_line() {
    let dir = tmp();
    let gate = Gate::new(dir.clone());
    let fetch = FakeFetch::default();
    let sandbox = FakeSandbox::printing(&[(C1, "43")]);
    let (gh, dry_intake) = (FakeGithub::default(), FakeDryIntake::default());
    for _ in 0..6 {
        let out = gate.check_dry_run(&client(&fetch), &sandbox, &gh, &dry_intake, &dry_job("43", 1, "42")).unwrap();
        assert!(!out.stopped);
    }
    assert_eq!(gate.wrong_submissions(5, 1), 0);
    assert!(!dir.join("STOP").exists());
}

#[test]
fn a_dry_run_leaves_the_live_part_open_to_submission() {
    let gate = Gate::new(tmp());
    let fetch = FakeFetch::default();
    let sandbox = FakeSandbox::printing(&[(C1, "42")]);
    let (gh, dry_intake) = (FakeGithub::default(), FakeDryIntake::default());
    gate.check_dry_run(&client(&fetch), &sandbox, &gh, &dry_intake, &dry_job("42", 1, "42")).unwrap();

    let live_gh = FakeGithub::default();
    let live_intake = FakeLiveIntake::default();
    let out = gate
        .check_puzzle(&client(&fetch), &sandbox, &live_gh, &live_intake, &puzzle_job(C1, 1, "42"))
        .unwrap();
    assert!(out.submitted, "the dry run's accepted fact must not block the live submission");
    assert_eq!(fetch.seen.lock().unwrap().iter().filter(|r| r.method == Method::Post).count(), 1);
}

#[test]
fn repeating_an_accepted_dry_run_does_not_merge_or_open_part_two_twice() {
    let gate = Gate::new(tmp());
    let fetch = FakeFetch::default();
    let sandbox = FakeSandbox::printing(&[(C1, "42")]);
    let (gh, dry_intake) = (FakeGithub::default(), FakeDryIntake::default());
    for _ in 0..2 {
        gate.check_dry_run(&client(&fetch), &sandbox, &gh, &dry_intake, &dry_job("42", 1, "42")).unwrap();
    }
    assert_eq!(gh.merged.borrow().len(), 1);
    assert_eq!(dry_intake.calls.borrow().len(), 1);
}

#[test]
fn every_record_row_is_marked_dry_run() {
    let dir = tmp();
    let gate = Gate::new(dir.clone());
    let fetch = FakeFetch::default();
    let sandbox = FakeSandbox::printing(&[(C1, "43")]);
    let (gh, dry_intake) = (FakeGithub::default(), FakeDryIntake::default());
    gate.check_dry_run(&client(&fetch), &sandbox, &gh, &dry_intake, &dry_job("43", 1, "42")).unwrap();
    let sandbox = FakeSandbox::printing(&[(C1, "42")]);
    gate.check_dry_run(&client(&fetch), &sandbox, &gh, &dry_intake, &dry_job("42", 1, "42")).unwrap();

    let text = fs::read_to_string(dir.join("gate.jsonl")).expect("the gate records dry runs");
    let rows: Vec<serde_json::Value> = text.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert!(!rows.is_empty());
    for r in rows {
        assert_eq!(r["dry_run"], serde_json::Value::Bool(true), "{r}");
    }
}

#[test]
fn a_stop_file_stops_a_dry_run_too() {
    let dir = tmp();
    fs::write(dir.join("STOP"), "x\n").unwrap();
    let gate = Gate::new(dir);
    let fetch = FakeFetch::default();
    let sandbox = FakeSandbox::printing(&[(C1, "42")]);
    let (gh, dry_intake) = (FakeGithub::default(), FakeDryIntake::default());
    let out = gate.check_dry_run(&client(&fetch), &sandbox, &gh, &dry_intake, &dry_job("42", 1, "42")).unwrap();
    assert!(out.stopped && out.verdict.is_none());
    assert!(gh.comments.borrow().is_empty() && gh.merged.borrow().is_empty());
}

#[test]
fn a_known_answer_comes_from_answers_json() {
    let json = "{\"part1\": \"42\", \"part2\": \"9223372036854775808\"}";
    assert_eq!(known_answer(json, 1).unwrap(), "42");
    assert_eq!(known_answer(json, 2).unwrap(), "9223372036854775808");
    assert!(known_answer(json, 3).is_err());
    assert!(known_answer(json, 0).is_err());
    assert!(known_answer("{\"part1\": \"42\"}", 2).is_err());
    assert!(known_answer("not json", 1).is_err());
    assert!(known_answer("{\"part1\": \"a b\"}", 1).is_err());
    assert!(known_answer("{\"part1\": \"\"}", 1).is_err());
}
