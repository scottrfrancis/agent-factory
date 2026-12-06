//! Acceptance tests for B-42, the gate's side (docs/plan.md#gate): a rerun is answered from the
//! gate's ledger and never contacts AoC. Standard library plus the workspace crates
//! `aoc-client`, `factory-core` and `serde_json`.
//!
//! The spec names no Rust items, so these tests fix the additions to `aoc_gate`. B-06's and
//! B-18's types stay as they are.
//!
//! * `aoc_gate::RerunIntake`: `fn run_rerun(&self, day: u8, part: u8) -> Result<(), Error>`,
//!   what `aoc-intake rerun DD P` does.
//! * `Gate::check_rerun<F: Fetch>(&self, client: &Client<F>, sandbox: &dyn Sandbox,
//!   gh: &dyn Github, intake: &dyn RerunIntake, job: &PuzzleJob) -> Result<PuzzleOutcome, Error>`
//!   checks the result of an issue labelled `rerun`. The job's `day`, `part` and `result` are the
//!   rerun issue's; the gate was told nothing of the label's source.
//!
//! The ledger is never written by these tests: each test lets the gate accept part 1 (or 2) live
//! through `check_puzzle`, so what the ledger keeps of the accepted answer is the gate's own
//! business.
//!
//! Behavior fixed:
//! * `check_rerun` rebuilds and runs the named commit as usual, then compares the printed answer
//!   with the answer the ledger records as accepted for the day and part, and posts `accepted`,
//!   `too-high`, `too-low` or `wrong` (numbers compared by sign, length and digits). It sends no
//!   request at all (no GET, no POST), reports `submitted` false, and never counts toward
//!   `wrong_submissions` or the line stop.
//! * After `accepted` on part 1 it scores the other rigs, closes the issue and runs the intake's
//!   `run_rerun(day, 2)`; after `accepted` on part 2 it runs no intake. A rejected rerun closes
//!   nothing and opens nothing.
//! * `check_puzzle` on a part the ledger records as accepted, for a result the gate has not
//!   answered, posts a verdict comment from the ledger the same way, and sends no request.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use aoc_client::{Client, Error as AocError, Fetch, Method, Request, Response};
use aoc_gate::{Error, Gate, Github, Intake, Other, PuzzleJob, RerunIntake, RunOutput, Sandbox};
use factory_core::{HASAMI_ACCOUNT, ResultComment, Verdict};

static N: AtomicUsize = AtomicUsize::new(0);
const BASE: &str = "0123456789abcdef0123456789abcdef01234567";
const C1: &str = "89abcdef0123456789abcdef0123456789abcdef";
const C2: &str = "1111111111111111111111111111111111111111";
const C3: &str = "2222222222222222222222222222222222222222";
const C4: &str = "3333333333333333333333333333333333333333";

fn tmp() -> PathBuf {
    let p = std::env::temp_dir().join(format!("b42-gate-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

#[derive(Clone, Default)]
struct FakeFetch {
    seen: Arc<Mutex<Vec<Request>>>,
}
impl FakeFetch {
    fn count(&self) -> usize {
        self.seen.lock().unwrap().len()
    }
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
    /// The verdicts posted on `issue`.
    fn verdicts_on(&self, issue: u64) -> Vec<Verdict> {
        self.comments
            .borrow()
            .iter()
            .filter(|(i, _)| *i == issue)
            .map(|(_, b)| Verdict::parse(HASAMI_ACCOUNT, b).expect("a verdict"))
            .collect()
    }
}

#[derive(Default)]
struct FakeIntake {
    days: RefCell<Vec<u8>>,
    reruns: RefCell<Vec<(u8, u8)>>,
}
impl Intake for FakeIntake {
    fn run_part2(&self, day: u8) -> Result<(), Error> {
        self.days.borrow_mut().push(day);
        Ok(())
    }
}
impl RerunIntake for FakeIntake {
    fn run_rerun(&self, day: u8, part: u8) -> Result<(), Error> {
        self.reruns.borrow_mut().push((day, part));
        Ok(())
    }
}

fn job(issue: u64, part: u8, commit: &str, answer: &str) -> PuzzleJob {
    PuzzleJob {
        issue,
        day: 5,
        part,
        result: ResultComment {
            kind: "puzzle".into(),
            part: Some(part),
            rig: "rig-a".into(),
            branch: format!("solve/day-05-part-{part}-rig-a-i{issue}-r1"),
            base: BASE.into(),
            commit: commit.into(),
            answer: Some(answer.into()),
            tests: None,
        },
        input: "3\n1\n".into(),
        limit: Duration::from_secs(60),
        others: vec![],
    }
}

/// A gate whose ledger says AoC accepted `answer` for day 5, `part`: the gate accepts it live,
/// through issue 9 and commit C1.
fn accepted_gate(part: u8, answer: &str) -> (Gate, PathBuf, FakeFetch) {
    let dir = tmp();
    let gate = Gate::new(dir.clone());
    let fetch = FakeFetch::default();
    let sandbox = FakeSandbox::printing(&[(C1, answer)]);
    let out = gate
        .check_puzzle(&client(&fetch), &sandbox, &FakeGithub::default(), &FakeIntake::default(), &job(9, part, C1, answer))
        .unwrap();
    assert!(out.submitted, "the seed acceptance goes to AoC once");
    assert_eq!(fetch.count(), 1);
    (gate, dir, fetch)
}

/// The verdict word of a part 1 rerun (issue 20, commit C2) that prints `printed`, when the
/// ledger accepted `accepted`.
fn rerun_word(accepted: &str, printed: &str) -> String {
    let (gate, _dir, fetch) = accepted_gate(1, accepted);
    let (gh, intake) = (FakeGithub::default(), FakeIntake::default());
    let sandbox = FakeSandbox::printing(&[(C2, printed)]);
    let out = gate.check_rerun(&client(&fetch), &sandbox, &gh, &intake, &job(20, 1, C2, printed)).unwrap();
    assert!(!out.submitted && !out.stopped);
    assert_eq!(fetch.count(), 1, "a rerun sends no request to AoC");
    let v = out.verdict.expect("a verdict");
    assert_eq!(gh.verdicts_on(20), vec![v.clone()]);
    assert_eq!((v.commit.as_str(), v.answer.as_deref()), (C2, Some(printed)));
    v.result
}

#[test]
fn a_rerun_that_prints_the_accepted_answer_is_accepted_without_a_request_to_aoc() {
    let (gate, _dir, fetch) = accepted_gate(1, "42");
    let (gh, intake) = (FakeGithub::default(), FakeIntake::default());
    let sandbox = FakeSandbox::printing(&[(C2, "42\n")]);

    let out = gate.check_rerun(&client(&fetch), &sandbox, &gh, &intake, &job(20, 1, C2, "42")).unwrap();

    assert!(!out.submitted && !out.stopped);
    assert_eq!(fetch.count(), 1, "no request after the seed acceptance, a GET included");
    let v = out.verdict.expect("a verdict");
    assert_eq!((v.result.as_str(), v.commit.as_str(), v.answer.as_deref()), ("accepted", C2, Some("42")));
    assert_eq!(gh.verdicts_on(20), vec![v]);
    assert!(out.build_seconds > 0.0 && out.run_seconds > 0.0, "the commit is rebuilt and run");
    assert_eq!(gate.wrong_submissions(5, 1), 0);
}

#[test]
fn each_wrong_rerun_is_answered_from_the_ledger_answer() {
    assert_eq!(rerun_word("42", "43"), "too-high");
    assert_eq!(rerun_word("42", "41"), "too-low");
    assert_eq!(rerun_word("42", "abc"), "wrong");
    assert_eq!(rerun_word("100", "99"), "too-low");
    assert_eq!(rerun_word("9", "10"), "too-high");
    assert_eq!(rerun_word("9223372036854775807", "9223372036854775808"), "too-high");
    assert_eq!(rerun_word("-9", "-10"), "too-low");
    assert_eq!(rerun_word("abc", "abd"), "wrong");
}

#[test]
fn a_wrong_rerun_never_counts_or_stops_the_line_and_changes_nothing() {
    let (gate, dir, fetch) = accepted_gate(1, "42");
    let (gh, intake) = (FakeGithub::default(), FakeIntake::default());
    let sandbox = FakeSandbox::printing(&[(C2, "43")]);
    for i in 0..6 {
        let out = gate.check_rerun(&client(&fetch), &sandbox, &gh, &intake, &job(20 + i, 1, C2, "43")).unwrap();
        assert!(!out.stopped);
        assert_eq!(out.verdict.unwrap().result, "too-high");
    }
    assert_eq!(gate.wrong_submissions(5, 1), 0);
    assert!(!dir.join("STOP").exists());
    assert!(gh.closed.borrow().is_empty() && gh.merged.borrow().is_empty());
    assert!(intake.reruns.borrow().is_empty() && intake.days.borrow().is_empty());
    assert_eq!(fetch.count(), 1);

    // The live line is still open: the next real submission is not blocked by the reruns.
    let (live_gate, _d, live_fetch) = accepted_gate(2, "7");
    assert_eq!(live_gate.wrong_submissions(5, 2), 0);
    assert_eq!(live_fetch.count(), 1);
}

#[test]
fn a_rebuilt_binary_that_prints_another_answer_than_the_comment_is_a_mismatch() {
    let (gate, _dir, fetch) = accepted_gate(1, "42");
    let (gh, intake) = (FakeGithub::default(), FakeIntake::default());
    let sandbox = FakeSandbox::printing(&[(C2, "41")]);
    let out = gate.check_rerun(&client(&fetch), &sandbox, &gh, &intake, &job(20, 1, C2, "42")).unwrap();
    assert_eq!(out.verdict.unwrap().result, "mismatch");
    assert!(gh.closed.borrow().is_empty());
    assert!(intake.reruns.borrow().is_empty());
    assert_eq!(fetch.count(), 1);
}

#[test]
fn an_accepted_part_1_rerun_scores_the_others_closes_the_issue_and_opens_part_2s_rerun() {
    let (gate, _dir, fetch) = accepted_gate(1, "42");
    let (gh, intake) = (FakeGithub::default(), FakeIntake::default());
    let sandbox = FakeSandbox::printing(&[(C2, "42"), (C3, "42"), (C4, "41")]);
    let mut j = job(20, 1, C2, "42");
    j.others = vec![
        Other { rig: "rig-b".into(), commit: C3.into() },
        Other { rig: "rig-c".into(), commit: C4.into() },
    ];

    let out = gate.check_rerun(&client(&fetch), &sandbox, &gh, &intake, &j).unwrap();

    assert_eq!(out.verdict.unwrap().result, "accepted");
    let mut scores: Vec<_> = out.scores.iter().map(|s| (s.rig.clone(), s.correct)).collect();
    scores.sort();
    assert_eq!(scores, vec![("rig-b".to_string(), true), ("rig-c".to_string(), false)]);
    assert_eq!(*gh.closed.borrow(), vec![20]);
    assert_eq!(*intake.reruns.borrow(), vec![(5, 2)], "`aoc-intake rerun 5 2`");
    assert!(intake.days.borrow().is_empty(), "a rerun never takes intake's live part 2 path");
    assert_eq!(fetch.count(), 1);
}

#[test]
fn an_accepted_part_2_rerun_closes_its_issue_and_opens_nothing_more() {
    let (gate, _dir, fetch) = accepted_gate(2, "1000");
    let (gh, intake) = (FakeGithub::default(), FakeIntake::default());
    let sandbox = FakeSandbox::printing(&[(C2, "1000")]);
    let out = gate.check_rerun(&client(&fetch), &sandbox, &gh, &intake, &job(21, 2, C2, "1000")).unwrap();
    assert_eq!(out.verdict.unwrap().result, "accepted");
    assert_eq!(*gh.closed.borrow(), vec![21]);
    assert!(intake.reruns.borrow().is_empty() && intake.days.borrow().is_empty());
    assert_eq!(fetch.count(), 1);
}

#[test]
fn a_rerun_answers_with_the_ledger_answer_of_its_own_part() {
    // Part 1 accepted 42 and part 2 accepted 1000: a part 2 rerun printing 42 is wrong for part 2.
    let (gate, _dir, fetch) = accepted_gate(1, "42");
    let sandbox = FakeSandbox::printing(&[(C2, "42"), (C3, "1000")]);
    let gh = FakeGithub::default();
    gate.check_puzzle(
        &client(&fetch),
        &FakeSandbox::printing(&[(C3, "1000")]),
        &FakeGithub::default(),
        &FakeIntake::default(),
        &job(10, 2, C3, "1000"),
    )
    .unwrap();
    let before = fetch.count();
    let out = gate.check_rerun(&client(&fetch), &sandbox, &gh, &FakeIntake::default(), &job(21, 2, C2, "42")).unwrap();
    assert_eq!(out.verdict.unwrap().result, "too-low");
    assert_eq!(fetch.count(), before);
}

#[test]
fn a_stop_file_stops_a_rerun_too() {
    let (gate, dir, fetch) = accepted_gate(1, "42");
    fs::write(dir.join("STOP"), "x\n").unwrap();
    let (gh, intake) = (FakeGithub::default(), FakeIntake::default());
    let sandbox = FakeSandbox::printing(&[(C2, "42")]);
    let out = gate.check_rerun(&client(&fetch), &sandbox, &gh, &intake, &job(20, 1, C2, "42")).unwrap();
    assert!(out.stopped && out.verdict.is_none());
    assert!(gh.comments.borrow().is_empty() && gh.closed.borrow().is_empty());
    assert!(intake.reruns.borrow().is_empty());
}

#[test]
fn an_unlabelled_result_for_an_accepted_part_is_answered_from_the_ledger() {
    let (gate, _dir, fetch) = accepted_gate(1, "42");
    let (gh, intake) = (FakeGithub::default(), FakeIntake::default());
    // Another rig's result on issue 30, which reached the gate without the `rerun` label.
    let sandbox = FakeSandbox::printing(&[(C2, "43")]);
    let out = gate.check_puzzle(&client(&fetch), &sandbox, &gh, &intake, &job(30, 1, C2, "43")).unwrap();

    assert!(!out.submitted && !out.stopped);
    assert_eq!(fetch.count(), 1, "no request to AoC");
    let v = out.verdict.expect("never silently dropped");
    assert_eq!((v.result.as_str(), v.commit.as_str(), v.answer.as_deref()), ("too-high", C2, Some("43")));
    assert_eq!(gh.verdicts_on(30), vec![v]);
    assert_eq!(gate.wrong_submissions(5, 1), 0, "it is not a wrong submission");
}

#[test]
fn an_unlabelled_result_that_matches_the_ledger_is_accepted_and_each_word_is_available() {
    for (printed, want) in [("42", "accepted"), ("41", "too-low"), ("nope", "wrong")] {
        let (gate, _dir, fetch) = accepted_gate(1, "42");
        let (gh, intake) = (FakeGithub::default(), FakeIntake::default());
        let sandbox = FakeSandbox::printing(&[(C2, printed)]);
        let out = gate.check_puzzle(&client(&fetch), &sandbox, &gh, &intake, &job(30, 1, C2, printed)).unwrap();
        assert_eq!(out.verdict.expect("a verdict").result, want, "{printed}");
        assert_eq!(gh.verdicts_on(30).len(), 1);
        assert_eq!(fetch.count(), 1);
        assert_eq!(gate.wrong_submissions(5, 1), 0);
    }
}

#[test]
fn a_part_that_is_not_accepted_is_still_submitted() {
    let dir = tmp();
    let gate = Gate::new(dir);
    let fetch = FakeFetch::default();
    let sandbox = FakeSandbox::printing(&[(C2, "42")]);
    let out = gate
        .check_puzzle(&client(&fetch), &sandbox, &FakeGithub::default(), &FakeIntake::default(), &job(30, 1, C2, "42"))
        .unwrap();
    assert!(out.submitted);
    assert_eq!(fetch.count(), 1);
}
