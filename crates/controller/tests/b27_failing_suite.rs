//! B-27 acceptance tests (docs/plan.md#controller): when every seat of a pass
//! has finished and no rig's answer passes the suite, the controller acts on
//! the suite's own results.
//!
//! The API these tests pin down, all exported from the `controller` crate:
//!
//! - `FailedCase { case, input, expected, printed }`: one suite case a rig's
//!   binary failed.
//! - `RunState` gains `answer: Option<String>` (the rig's last answer on the
//!   real input) and `failed: Vec<FailedCase>`; `PartState` gains
//!   `stuck: bool` (the stuck comment is written). All three survive
//!   `PartState::to_json` and `from_json`.
//! - `plan_failure(&mut PartState, revised: bool) -> FailureStep` decides the
//!   next step and records the runs it starts (the validator's and the rigs')
//!   in the state. `revised` says the validator has already rechecked the
//!   suite and the binaries were checked against the revised suite again.
//! - `FailureStep::Recheck(Vec<RecheckCase>)`: rerun the validator;
//!   `FailureStep::Rerun(Vec<RigRerun>)`: rerun rigs with their own failing
//!   cases; `FailureStep::Stuck(String)`: the one stuck comment's body;
//!   `FailureStep::Idle`: start nothing.

use controller::{FailedCase, FailureStep, MAX_RUNS, PartState, RecheckCase, RigRerun, plan_failure};

fn rigs() -> Vec<String> {
    vec!["rig-a".into(), "rig-b".into(), "rig-c".into()]
}

fn case(name: &str, expected: &str, printed: &str) -> FailedCase {
    FailedCase {
        case: name.into(),
        input: format!("input of {name}\n"),
        expected: expected.into(),
        printed: printed.into(),
    }
}

/// A state after the first pass in which each (rig, answer, failed cases) finished.
fn state(seats: &[(&str, &str, Vec<FailedCase>)]) -> PartState {
    let mut s = PartState::after_first_pass(&rigs());
    for (rig, answer, failed) in seats {
        let seat = s.rigs.get_mut(*rig).unwrap();
        seat.answer = Some((*answer).to_string());
        seat.failed = failed.clone();
    }
    s
}

fn reruns(step: FailureStep) -> Vec<RigRerun> {
    match step {
        FailureStep::Rerun(r) => r,
        other => panic!("expected Rerun, got {other:?}"),
    }
}

fn recheck(step: FailureStep) -> Vec<RecheckCase> {
    match step {
        FailureStep::Recheck(r) => r,
        other => panic!("expected Recheck, got {other:?}"),
    }
}

#[test]
fn rigs_that_agree_send_the_failing_cases_to_the_validator() {
    let f = vec![case("03", "7", "8")];
    let mut s = state(&[("rig-a", "99", f.clone()), ("rig-b", "99", f.clone()), ("rig-c", "99", f)]);
    let cases = recheck(plan_failure(&mut s, false));
    assert_eq!(cases.len(), 1, "{cases:?}");
    let c = &cases[0];
    assert_eq!(c.case, "03");
    assert_eq!(c.input, "input of 03\n");
    assert_eq!(c.expected, "7");
    let mut printed = c.printed.clone();
    printed.sort();
    assert_eq!(
        printed,
        vec![
            ("rig-a".to_string(), "8".to_string()),
            ("rig-b".to_string(), "8".to_string()),
            ("rig-c".to_string(), "8".to_string())
        ]
    );
}

#[test]
fn the_recheck_starts_no_solver_and_counts_as_a_validator_run() {
    let f = vec![case("03", "7", "8")];
    let mut s = state(&[("rig-a", "99", f.clone()), ("rig-b", "99", f)]);
    let before = s.clone();
    recheck(plan_failure(&mut s, false));
    assert_eq!(s.validator.runs, before.validator.runs + 1);
    for r in rigs() {
        assert_eq!(s.rigs[&r].runs, before.rigs[&r].runs, "{r} reran");
    }
}

#[test]
fn two_agreeing_rigs_are_enough_and_a_third_that_differs_is_not_in_the_recheck() {
    let mut s = state(&[
        ("rig-a", "99", vec![case("01", "5", "6"), case("04", "1", "2")]),
        ("rig-b", "99", vec![case("01", "5", "6")]),
        ("rig-c", "100", vec![case("02", "3", "4")]),
    ]);
    let cases = recheck(plan_failure(&mut s, false));
    let names: Vec<&str> = cases.iter().map(|c| c.case.as_str()).collect();
    assert!(names.contains(&"01"), "{names:?}");
    assert!(!names.contains(&"02"), "rig-c's own case is not in dispute: {names:?}");
    let one = cases.iter().find(|c| c.case == "01").unwrap();
    assert!(one.printed.iter().all(|(rig, _)| rig != "rig-c"), "{one:?}");
    assert_eq!(one.printed.len(), 2);
}

#[test]
fn rigs_that_differ_rerun_each_with_its_own_failing_cases() {
    let a = vec![case("01", "5", "6")];
    let b = vec![case("02", "3", "4"), case("05", "9", "0")];
    let mut s = state(&[("rig-a", "10", a.clone()), ("rig-b", "11", b.clone()), ("rig-c", "12", vec![case("07", "1", "2")])]);
    let mut r = reruns(plan_failure(&mut s, false));
    r.sort_by(|x, y| x.rig.cmp(&y.rig));
    assert_eq!(r.len(), 3);
    assert_eq!(r[0].rig, "rig-a");
    assert_eq!(r[0].cases, a, "a rig sees only its own cases");
    assert_eq!(r[1].rig, "rig-b");
    assert_eq!(r[1].cases, b);
    assert_eq!(r[2].cases, vec![case("07", "1", "2")]);
}

#[test]
fn differing_answers_do_not_start_the_validator() {
    let mut s = state(&[("rig-a", "10", vec![case("01", "5", "6")]), ("rig-b", "11", vec![case("01", "5", "7")])]);
    let before = s.validator.runs;
    let _ = reruns(plan_failure(&mut s, false));
    assert_eq!(s.validator.runs, before);
}

#[test]
fn a_rerun_counts_toward_the_seats_three_runs() {
    let mut s = state(&[("rig-a", "10", vec![case("01", "5", "6")]), ("rig-b", "11", vec![case("01", "5", "7")])]);
    reruns(plan_failure(&mut s, false));
    assert_eq!(s.rigs["rig-a"].runs, 2);
    assert_eq!(s.rigs["rig-b"].runs, 2);
    reruns(plan_failure(&mut s, false));
    assert_eq!(s.rigs["rig-a"].runs, MAX_RUNS);
}

#[test]
fn a_rig_with_no_run_left_is_not_rerun_while_another_is() {
    let mut s = state(&[("rig-a", "10", vec![case("01", "5", "6")]), ("rig-b", "11", vec![case("01", "5", "7")])]);
    s.rigs.get_mut("rig-a").unwrap().runs = MAX_RUNS;
    let r = reruns(plan_failure(&mut s, false));
    assert_eq!(r.iter().map(|x| x.rig.as_str()).collect::<Vec<_>>(), ["rig-b"]);
    assert_eq!(s.rigs["rig-a"].runs, MAX_RUNS);
}

#[test]
fn a_shared_answer_that_fails_the_revised_suite_too_reruns_every_failing_rig() {
    let fa = vec![case("03", "7", "8")];
    let mut s = state(&[("rig-a", "99", fa.clone()), ("rig-b", "99", fa.clone())]);
    // The validator's revision kept case 03; the binaries still fail it.
    let mut r = reruns(plan_failure(&mut s, true));
    r.sort_by(|x, y| x.rig.cmp(&y.rig));
    assert_eq!(r.len(), 2);
    assert_eq!(r[0].cases, fa);
    assert_eq!(r[1].cases, fa);
}

#[test]
fn a_rig_without_failing_cases_is_not_rerun() {
    // rig-c printed no answer that failed anything (for example, it never built).
    let mut s = state(&[("rig-a", "10", vec![case("01", "5", "6")]), ("rig-b", "11", vec![case("01", "5", "7")])]);
    let r = reruns(plan_failure(&mut s, false));
    assert!(r.iter().all(|x| x.rig != "rig-c"), "{r:?}");
}

fn exhausted(seats: &[(&str, &str, Vec<FailedCase>)]) -> PartState {
    let mut s = state(seats);
    for seat in s.rigs.values_mut() {
        seat.runs = MAX_RUNS;
    }
    s.validator.runs = MAX_RUNS;
    s
}

#[test]
fn when_no_seat_has_a_run_left_the_controller_says_the_part_is_stuck() {
    let mut s = exhausted(&[
        ("rig-a", "1234", vec![case("01", "EXPECTED-ONE", "PRINTED-ONE")]),
        ("rig-b", "5678", vec![case("02", "EXPECTED-TWO", "PRINTED-TWO")]),
    ]);
    let FailureStep::Stuck(body) = plan_failure(&mut s, false) else { panic!("expected Stuck") };
    assert!(body.to_lowercase().contains("stuck"), "{body}");
    for needle in ["rig-a", "1234", "EXPECTED-ONE", "PRINTED-ONE", "rig-b", "5678", "EXPECTED-TWO", "PRINTED-TWO"] {
        assert!(body.contains(needle), "{needle} missing from {body}");
    }
}

#[test]
fn the_stuck_comment_is_written_once_and_nothing_more_starts() {
    let mut s = exhausted(&[("rig-a", "1", vec![case("01", "5", "6")]), ("rig-b", "2", vec![case("01", "5", "7")])]);
    assert!(matches!(plan_failure(&mut s, false), FailureStep::Stuck(_)));
    assert!(matches!(plan_failure(&mut s, false), FailureStep::Idle));
    assert!(matches!(plan_failure(&mut s, true), FailureStep::Idle));
    // A restart reads the state file and still stays quiet.
    let mut again = PartState::from_json(&s.to_json());
    assert!(matches!(plan_failure(&mut again, false), FailureStep::Idle));
}

#[test]
fn a_part_with_a_run_left_is_not_stuck() {
    let mut s = exhausted(&[("rig-a", "1", vec![case("01", "5", "6")]), ("rig-b", "2", vec![case("01", "5", "7")])]);
    s.rigs.get_mut("rig-b").unwrap().runs = MAX_RUNS - 1;
    let r = reruns(plan_failure(&mut s, false));
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].rig, "rig-b");
    assert!(!s.stuck);
}

#[test]
fn the_state_file_keeps_each_rigs_last_answer_and_failed_cases() {
    let mut s = state(&[("rig-a", "10", vec![case("01", "5", "6")]), ("rig-b", "11", vec![])]);
    s.stuck = true;
    let back = PartState::from_json(&s.to_json());
    assert_eq!(back, s);
    assert_eq!(back.rigs["rig-a"].answer.as_deref(), Some("10"));
    assert_eq!(back.rigs["rig-a"].failed, vec![case("01", "5", "6")]);
    assert!(back.stuck);
}

#[test]
fn an_older_state_file_without_the_new_fields_still_reads() {
    let s = PartState::from_json(r#"{"validator":{"runs":1,"handled":[]},"rigs":{"rig-a":{"runs":2,"handled":[3]}}}"#);
    assert_eq!(s.rigs["rig-a"].runs, 2);
    assert_eq!(s.rigs["rig-a"].answer, None);
    assert!(s.rigs["rig-a"].failed.is_empty());
    assert!(!s.stuck);
}
