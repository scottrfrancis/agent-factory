//! Acceptance tests for B-25, gate side (docs/plan.md#gate): the gate takes a part's oldest result
//! comment that no verdict answers yet, first past the post, and a build issue still takes its
//! newest result, since a retry replaces the earlier one. Standard library and `factory-core`,
//! on the API of `aoc_gate::pending_result` and `ThreadComment`, whose signatures stay as they are.

use aoc_gate::{ThreadComment, pending_result};
use factory_core::{HASAMI_ACCOUNT, ResultComment, SCOTT_ACCOUNT, Verdict};

const BASE: &str = "0123456789abcdef0123456789abcdef01234567";
const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const C: &str = "cccccccccccccccccccccccccccccccccccccccc";

fn puzzle(rig: &str, commit: &str) -> ThreadComment {
    let r = ResultComment {
        kind: "puzzle".into(),
        part: Some(1),
        rig: rig.into(),
        branch: format!("solve/day-07-{rig}"),
        base: BASE.into(),
        commit: commit.into(),
        answer: Some("42".into()),
        tests: None,
    };
    ThreadComment { author: SCOTT_ACCOUNT.into(), body: r.render() }
}

fn build(commit: &str) -> ThreadComment {
    let r = ResultComment {
        kind: "build".into(),
        part: None,
        rig: "rig-a".into(),
        branch: "build/B-25-A".into(),
        base: BASE.into(),
        commit: commit.into(),
        answer: None,
        tests: Some("crates/controller/tests/b25_first_past_the_post.rs".into()),
    };
    ThreadComment { author: SCOTT_ACCOUNT.into(), body: r.render() }
}

fn verdict(commit: &str) -> ThreadComment {
    let v = Verdict { commit: commit.into(), answer: Some("42".into()), result: "mismatch".into(), wait_seconds: None };
    ThreadComment { author: HASAMI_ACCOUNT.into(), body: v.render() }
}

fn pending_commit(thread: &[ThreadComment]) -> Option<String> {
    pending_result(thread).map(|r| r.commit)
}

#[test]
fn a_part_with_three_pending_results_takes_the_oldest() {
    let thread = [puzzle("rig-b", B), puzzle("rig-a", A), puzzle("rig-c", C)];
    let r = pending_result(&thread).expect("a pending result");
    assert_eq!((r.rig.as_str(), r.commit.as_str()), ("rig-b", B));
}

#[test]
fn the_next_oldest_is_taken_once_the_first_is_answered() {
    let thread = [puzzle("rig-b", B), puzzle("rig-a", A), puzzle("rig-c", C), verdict(B)];
    assert_eq!(pending_commit(&thread).as_deref(), Some(A));
    let thread = [puzzle("rig-b", B), puzzle("rig-a", A), puzzle("rig-c", C), verdict(B), verdict(A)];
    assert_eq!(pending_commit(&thread).as_deref(), Some(C));
}

#[test]
fn an_answered_result_in_the_middle_is_skipped() {
    let thread = [puzzle("rig-a", A), puzzle("rig-b", B), puzzle("rig-c", C), verdict(B)];
    assert_eq!(pending_commit(&thread).as_deref(), Some(A));
}

#[test]
fn a_verdict_that_comes_before_a_result_does_not_answer_it() {
    let thread = [verdict(A), puzzle("rig-a", A), puzzle("rig-b", B)];
    assert_eq!(pending_commit(&thread).as_deref(), Some(A));
}

#[test]
fn nothing_is_pending_once_every_result_is_answered() {
    let thread = [puzzle("rig-a", A), puzzle("rig-b", B), verdict(A), verdict(B)];
    assert!(pending_result(&thread).is_none());
}

#[test]
fn a_result_from_another_account_or_a_verdict_from_another_account_does_not_count() {
    let mut forged = puzzle("rig-a", A);
    forged.author = "someone-else".into();
    let thread = [forged, puzzle("rig-b", B), puzzle("rig-c", C)];
    assert_eq!(pending_commit(&thread).as_deref(), Some(B));

    let mut fake_verdict = verdict(B);
    fake_verdict.author = "someone-else".into();
    let thread = [puzzle("rig-b", B), puzzle("rig-c", C), fake_verdict];
    assert_eq!(pending_commit(&thread).as_deref(), Some(B));
}

#[test]
fn a_build_issue_still_takes_its_newest_result() {
    let thread = [build(A), build(B)];
    assert_eq!(pending_commit(&thread).as_deref(), Some(B));
    let thread = [build(A), verdict(A), build(B), build(C)];
    assert_eq!(pending_commit(&thread).as_deref(), Some(C));
    let thread = [build(A), build(B), verdict(B)];
    assert!(pending_result(&thread).is_none(), "the newest is answered, so the retry is done");
}
