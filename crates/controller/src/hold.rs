//! The rejection hold (B-66, docs/plan.md#controller), decided here as pure functions so the
//! puzzle pass only wires `gh` and the seats around them.
//!
//! The pattern is a manufacturing quality hold. AoC's rejection is a nonconformance: the
//! controller writes it on the traveler as one `factory-feedback v1` comment per rejection
//! ([`missing_feedback`]), and every later seat reads the same words from the newest one
//! ([`feedback_text`]). The lot is held while rework runs: every idle line starts once in the
//! new round ([`lines_to_start`]), a running line finishes blind and then starts, and the
//! validator rechecks its examples ([`validator_rechecks`]). The hold is released when inspection
//! passes again ([`hold_ends`]): the recheck has ended and two lines agree inside the new bounds,
//! the vote of N-version programming ([`agreements`]). A rerun issue is never held.

use acceptance::{Bounds, Rejection as Word};
use factory_core::Feedback;
use factory_core::thread::REJECTION_RESULTS;

use crate::part::{MAX_RUNS, PartPlan, PartState, PartThread, Quorum, RunState, consensus};

/// One rejection on a part's thread: the verdict's comment id, the rejected answer, AoC's word
/// for it, and the lines the rejected result named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rejection {
    pub id: u64,
    pub answer: String,
    pub word: String,
    pub lines: Vec<String>,
}

/// The rejections on the part, oldest first: each `too-high`, `too-low` or `wrong` verdict that
/// answers a result of the part. A verdict on no result of the part rejects nothing of it.
pub fn rejections(thread: &PartThread) -> Vec<Rejection> {
    thread
        .verdicts
        .iter()
        .filter(|(_, v)| REJECTION_RESULTS.contains(&v.result.as_str()))
        .filter_map(|(id, v)| {
            let (rid, r) = thread.results.iter().rev().find(|(rid, r)| rid < id && r.commit == v.commit)?;
            let answer = v.answer.clone().or_else(|| r.answer.clone())?;
            Some(Rejection { id: *id, answer, word: v.result.clone(), lines: thread.lines_of(*rid) })
        })
        .collect()
}

/// The feedback comment for rejection number `round` (1 for the first) among `rejections`, with
/// the bounds after it, written at `time`; `None` when there is no such rejection.
pub fn feedback(rejections: &[Rejection], round: usize, time: &str) -> Option<Feedback> {
    let r = rejections.get(round.checked_sub(1)?)?;
    let mut bounds = Bounds::default();
    let mut wrong: Vec<String> = Vec::new();
    for earlier in &rejections[..round] {
        match earlier.word.as_str() {
            "too-high" => bounds.record(Word::TooHigh, &earlier.answer),
            "too-low" => bounds.record(Word::TooLow, &earlier.answer),
            _ if !wrong.contains(&earlier.answer) => wrong.push(earlier.answer.clone()),
            _ => {}
        }
    }
    Some(Feedback {
        round: u32::try_from(round).ok()?,
        rejected: r.answer.clone(),
        result: r.word.clone(),
        low: bounds.low_bound(),
        high: bounds.high_bound(),
        wrong,
        lines: r.lines.clone(),
        time: time.to_string(),
    })
}

/// The feedback comments the thread still lacks: one for each rejection after the ones already
/// written, so a thread read by many passes gets one comment per rejection.
pub fn missing_feedback(thread: &PartThread, time: &str) -> Vec<Feedback> {
    let all = rejections(thread);
    let written = thread.feedbacks.len();
    (written + 1..=all.len()).filter_map(|k| feedback(&all, k, time)).collect()
}

/// The part's feedback round: the round of the newest `factory-feedback v1` comment, 0 before
/// any. Every row records the round its run started in.
pub fn round(thread: &PartThread) -> u32 {
    thread.feedbacks.iter().map(|(_, f)| f.round).max().unwrap_or(0)
}

/// The newest feedback comment on the thread, from which every seat's `{feedback}` is rendered.
pub fn newest(thread: &PartThread) -> Option<&Feedback> {
    thread.feedbacks.iter().map(|(_, f)| f).max_by_key(|f| f.round)
}

/// The words every solver of a round reads in its `{feedback}`, from the newest feedback
/// comment: the rejected answer, AoC's word for it and the bounds after it.
pub fn feedback_text(f: &Feedback) -> String {
    let mut text = format!(
        "AoC rejected the answer {} as {} (feedback round {}; the lines that printed it: {}).",
        f.rejected,
        f.result,
        f.round,
        f.lines.join(", ")
    );
    let range: Vec<String> = [f.low.as_ref().map(|l| format!("above {l}")), f.high.as_ref().map(|h| format!("below {h}"))]
        .into_iter()
        .flatten()
        .collect();
    if !range.is_empty() {
        text.push_str(&format!(" The answer must be {}.", range.join(" and ")));
    }
    if !f.wrong.is_empty() {
        text.push_str(&format!(" AoC has called these answers wrong: {}.", f.wrong.join(", ")));
    }
    text.push_str(" Re-read the puzzle and check your solution against its examples before you answer again.");
    text
}

/// The lines to start in `round`: each seated line not `running` with a run left, never
/// `budget-out` or a dropout, that has not started in this round yet. A line that never ran
/// starts too. So every idle line starts at once with the feedback, whether or not the rejection
/// rules its own answer out, a running line starts when it ends, and no line runs twice in a
/// round.
pub fn lines_to_start(seated: &[String], state: &PartState, round: u32, running: &[String]) -> Vec<String> {
    seated
        .iter()
        .filter(|rig| !running.contains(rig))
        .filter(|rig| {
            let s = state.rigs.get(*rig).cloned().unwrap_or_default();
            s.runs < MAX_RUNS && !s.budget_out && !s.dropout && (s.runs == 0 || s.round < round)
        })
        .cloned()
        .collect()
}

/// Whether a line has run in feedback `round` of a held part, so it does not run again until
/// the next rejection opens a new round. Before any rejection no part is held.
pub fn ran_in_round(seat: &RunState, round: u32) -> bool {
    round > 0 && seat.runs > 0 && seat.round >= round
}

/// Drops from `plan` every line that has run in feedback `round` of a held part: a line runs at
/// most once in a round, its reruns on a `mismatch`, `build-failed` or `tests-failed` verdict
/// included. The validator's recheck keeps its own rule ([`validator_rechecks`]).
pub fn one_run_per_round(plan: &mut PartPlan, state: &PartState, round: u32) {
    plan.solvers.retain(|p| !state.rigs.get(&p.rig).is_some_and(|s| ran_in_round(s, round)));
}

/// Whether the validator starts its recheck of the examples for `round` (B-29): once per round
/// after a rejection, within its run limit, unless it is running or `budget-out`.
pub fn validator_rechecks(state: &PartState, round: u32, running: bool) -> bool {
    let v = &state.validator;
    round > 0 && !running && v.round < round && v.runs < MAX_RUNS && !v.budget_out
}

/// Whether a result posted after the newest rejection still awaits its verdict, so a rejection
/// may yet arrive and the round keeps reading the thread.
pub fn awaiting_verdict(thread: &PartThread) -> bool {
    let after = rejections(thread).last().map_or(0, |r| r.id);
    thread.results.iter().filter(|(id, _)| *id > after).any(|(_, r)| thread.final_verdict(r).is_none())
}

/// Whether a held part may ship an agreed answer: the validator's recheck has ended. A part with
/// no rejection is not held.
pub fn hold_ends(held: bool, recheck_running: bool) -> bool {
    !held || !recheck_running
}

/// An agreed answer to comment once (B-66): `first` is the line whose branch and commit the
/// comment names, and `lines` every line that printed the answer, in the order they printed it.
/// `commented` says the thread already holds its result since the newest rejection, so a line
/// that printed it later adds no comment and only takes a consensus row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Agreement {
    pub answer: String,
    pub first: String,
    pub lines: Vec<String>,
    pub commented: bool,
}

/// The lines an agreed answer's one comment names: `rig:` is the first line in the order they
/// printed it whose crate was `pushed`, so one refused push never stops the answer reaching the
/// gate (B-49), and `rigs:` every line that agrees. `None` when no agreeing line's push
/// succeeded: nothing is commented, and the vote is tried again.
pub fn comment_lines(a: &Agreement, pushed: &[String]) -> Option<(String, Vec<String>)> {
    let first = a.lines.iter().find(|l| pushed.contains(l))?;
    Some((first.clone(), a.lines.clone()))
}

/// The agreed answers as a seat ends: each answer two or more lines printed inside `bounds`
/// ([`consensus`]), in this round or an earlier one, marked `commented` when the thread holds a
/// result of it since the newest rejection. A result posted before a rejection never reaches AoC,
/// so an answer it carried is commented again. A line whose seat is still `running` counts toward agreement
/// with the answer it printed before, but the comment names a line that has ended as `first`.
/// Nothing ships while a held part's `recheck_running` ([`hold_ends`]).
/// Any two lines count here; [`agreements_under`] takes the part's [`Quorum`].
pub fn agreements(state: &PartState, bounds: &Bounds, thread: &PartThread, running: &[String], recheck_running: bool) -> Vec<Agreement> {
    agreements_under(state, bounds, thread, running, recheck_running, &Quorum::AnyTwo)
}

/// [`agreements`] under the part's `quorum` (B-70): an answer whose lines fall short of it is
/// left, commented on nothing, until a line that brings the quorum prints it too, in this round
/// or a later one. The one comment then names every line that printed it.
pub fn agreements_under(
    state: &PartState,
    bounds: &Bounds,
    thread: &PartThread,
    running: &[String],
    recheck_running: bool,
    quorum: &Quorum,
) -> Vec<Agreement> {
    let held = rejections(thread).last().map(|r| r.id);
    if !hold_ends(held.is_some(), recheck_running) {
        return Vec::new();
    }
    let after = held.unwrap_or(0);
    let mut out = Vec::new();
    for (answer, mut lines) in consensus(state) {
        if bounds.check(&answer).is_err() || !quorum.met(&lines) {
            continue;
        }
        let commented = thread.results.iter().any(|(id, r)| *id > after && r.answer.as_deref() == Some(answer.as_str()));
        lines.sort_by_key(|l| state.rigs.get(l).map_or(0, |s| s.printed));
        let Some(first) = lines.iter().find(|l| !running.contains(l)).cloned() else { continue };
        out.push(Agreement { answer, first, lines, commented });
    }
    out
}

/// A UTC time to the second, `YYYY-MM-DDTHH:MM:SSZ`, as a feedback comment's `time`.
pub fn utc_second(secs: u64) -> String {
    let full = crate::usage::utc_rfc3339(secs as f64);
    match full.rsplit_once('.') {
        Some((head, _)) => format!("{head}Z"),
        None => full,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::part::RunState;
    use factory_core::{HASAMI_ACCOUNT, ResultComment, SCOTT_ACCOUNT, Verdict};

    const H1: &str = "1111111111111111111111111111111111111111";
    const H2: &str = "2222222222222222222222222222222222222222";
    const H3: &str = "3333333333333333333333333333333333333333";

    fn result(rig: &str, rigs: Option<&str>, commit: &str, answer: &str) -> String {
        let r = ResultComment {
            kind: "puzzle".into(),
            part: Some(1),
            rig: rig.into(),
            branch: format!("solve/day-05-{rig}"),
            base: H1.into(),
            commit: commit.into(),
            answer: Some(answer.into()),
            tests: None,
        };
        factory_core::AgreedResult { result: r, rigs: rigs.map(|l| l.split(", ").map(String::from).collect()) }.render()
    }

    fn verdict(commit: &str, answer: &str, word: &str) -> String {
        Verdict { commit: commit.into(), answer: Some(answer.into()), result: word.into(), wait_seconds: None }.render()
    }

    fn c(id: u64, author: &str, body: String) -> poller::Comment {
        poller::Comment { id, author: author.into(), body }
    }

    fn rigs() -> Vec<String> {
        ["rig-a", "rig-b", "rig-c", "rig-d"].iter().map(|s| s.to_string()).collect()
    }

    /// 42 agreed by rig-a and rig-b and rejected too high, then 30 agreed by rig-c and rig-d and
    /// rejected too low, then `wrong` on a lone result.
    fn twice() -> Vec<poller::Comment> {
        vec![
            c(1, SCOTT_ACCOUNT, result("rig-a", Some("rig-a, rig-b"), H1, "42")),
            c(2, HASAMI_ACCOUNT, verdict(H1, "42", "too-high")),
            c(3, SCOTT_ACCOUNT, result("rig-c", Some("rig-c, rig-d"), H2, "30")),
            c(4, HASAMI_ACCOUNT, verdict(H2, "30", "too-low")),
            c(5, SCOTT_ACCOUNT, result("rig-b", None, H3, "abc")),
            c(6, HASAMI_ACCOUNT, verdict(H3, "abc", "wrong")),
            c(7, HASAMI_ACCOUNT, verdict(H1, "42", "mismatch")),
        ]
    }

    #[test]
    fn each_rejection_names_the_lines_of_the_result_it_answers() {
        let t = PartThread::read(1, &twice());
        let r = rejections(&t);
        assert_eq!(r.len(), 3, "{r:?}");
        assert_eq!((r[0].id, r[0].answer.as_str(), r[0].word.as_str()), (2, "42", "too-high"));
        assert_eq!(r[0].lines, ["rig-a", "rig-b"]);
        assert_eq!(r[1].lines, ["rig-c", "rig-d"]);
        assert_eq!(r[2].lines, ["rig-b"], "a result without rigs: names its rig");
        let stray = PartThread::read(1, &[c(1, HASAMI_ACCOUNT, verdict(H1, "42", "too-high"))]);
        assert!(rejections(&stray).is_empty(), "a verdict on no result of the part");
    }

    #[test]
    fn a_rejection_names_the_lines_of_the_result_on_its_commit_not_of_a_newer_result() {
        // 42 by rig-a and rig-b, then 30 by rig-c, then the verdict on 42: the rejection is 42's.
        let t = PartThread::read(
            1,
            &[
                c(1, SCOTT_ACCOUNT, result("rig-a", Some("rig-a, rig-b"), H1, "42")),
                c(2, SCOTT_ACCOUNT, result("rig-c", None, H2, "30")),
                c(3, HASAMI_ACCOUNT, verdict(H1, "42", "too-high")),
            ],
        );
        let r = rejections(&t);
        assert_eq!(r.len(), 1, "{r:?}");
        assert_eq!(r[0].lines, ["rig-a", "rig-b"], "{r:?}");
    }

    #[test]
    fn an_answer_called_wrong_twice_is_listed_once_in_the_feedback() {
        let t = PartThread::read(
            1,
            &[
                c(1, SCOTT_ACCOUNT, result("rig-a", None, H1, "abc")),
                c(2, HASAMI_ACCOUNT, verdict(H1, "abc", "wrong")),
                c(3, SCOTT_ACCOUNT, result("rig-b", None, H2, "abc")),
                c(4, HASAMI_ACCOUNT, verdict(H2, "abc", "wrong")),
            ],
        );
        let f = feedback(&rejections(&t), 2, "t").unwrap();
        assert_eq!(f.wrong, ["abc"], "{f:?}");
    }

    #[test]
    fn each_feedback_carries_the_bounds_after_its_rejection() {
        let r = rejections(&PartThread::read(1, &twice()));
        let one = feedback(&r, 1, "2026-12-07T05:00:00Z").unwrap();
        assert_eq!((one.round, one.rejected.as_str(), one.result.as_str()), (1, "42", "too-high"));
        assert_eq!((one.low, one.high.as_deref(), one.wrong.len()), (None, Some("42"), 0));
        assert_eq!(one.time, "2026-12-07T05:00:00Z");
        let two = feedback(&r, 2, "t").unwrap();
        assert_eq!((two.low.as_deref(), two.high.as_deref(), two.lines.clone()), (Some("30"), Some("42"), vec!["rig-c".to_string(), "rig-d".to_string()]));
        let three = feedback(&r, 3, "t").unwrap();
        assert_eq!((three.round, three.wrong.clone()), (3, vec!["abc".to_string()]));
        assert!(feedback(&r, 0, "t").is_none() && feedback(&r, 4, "t").is_none());
    }

    #[test]
    fn the_thread_lacks_only_the_feedback_not_written_yet() {
        let mut comments = twice();
        let t = PartThread::read(1, &comments);
        assert_eq!(missing_feedback(&t, "2026-12-07T05:00:00Z").iter().map(|f| f.round).collect::<Vec<_>>(), [1, 2, 3]);
        assert_eq!(round(&t), 0);
        let first = feedback(&rejections(&t), 1, "2026-12-07T05:00:00Z").unwrap();
        comments.push(c(8, SCOTT_ACCOUNT, first.render()));
        comments.push(c(9, "mallory", feedback(&rejections(&t), 2, "2026-12-07T05:00:00Z").unwrap().render()));
        let t = PartThread::read(1, &comments);
        assert_eq!(round(&t), 1, "a feedback from another account counts for nothing");
        assert_eq!(newest(&t), Some(&first));
        assert_eq!(missing_feedback(&t, "2026-12-07T05:00:00Z").iter().map(|f| f.round).collect::<Vec<_>>(), [2, 3]);
    }

    #[test]
    fn the_feedback_text_gives_the_answer_the_word_and_the_bounds() {
        let r = rejections(&PartThread::read(1, &twice()));
        let one = feedback_text(&feedback(&r, 1, "t").unwrap());
        assert!(one.contains("42") && one.contains("too-high") && one.contains("below 42") && one.contains("rig-a, rig-b"), "{one}");
        assert!(!one.contains("too-low") && !one.contains("above"), "{one}");
        let two = feedback_text(&feedback(&r, 2, "t").unwrap());
        assert!(two.contains("30") && two.contains("too-low") && two.contains("above 30 and below 42"), "{two}");
        let three = feedback_text(&feedback(&r, 3, "t").unwrap());
        assert!(three.contains("wrong: abc"), "{three}");
    }

    fn state(seats: &[(&str, u32, u32)]) -> PartState {
        let mut s = PartState::default();
        for (rig, runs, round) in seats {
            s.rigs.insert(rig.to_string(), RunState { runs: *runs, round: *round, ..RunState::default() });
        }
        s
    }

    #[test]
    fn every_idle_line_not_started_in_the_round_starts_once() {
        let s = state(&[("rig-a", 1, 0), ("rig-b", 2, 1), ("rig-c", 1, 0), ("rig-d", 1, 0)]);
        let running = vec!["rig-d".to_string()];
        assert_eq!(lines_to_start(&rigs(), &s, 1, &running), ["rig-a", "rig-c"], "rig-b ran in round 1, rig-d runs blind");
        assert_eq!(lines_to_start(&rigs(), &s, 1, &[]), ["rig-a", "rig-c", "rig-d"], "rig-d starts once it ends");
        assert!(lines_to_start(&rigs(), &state(&[("rig-a", 1, 0), ("rig-b", 1, 0), ("rig-c", 1, 0), ("rig-d", 1, 0)]), 0, &[]).is_empty(),
            "no rejection, no start");
        let fresh = lines_to_start(&rigs(), &PartState::default(), 0, &[]);
        assert_eq!(fresh, rigs(), "a line that never ran starts");
    }

    #[test]
    fn a_line_out_of_runs_budget_or_dropped_out_never_starts() {
        let mut s = state(&[("rig-a", MAX_RUNS, 0), ("rig-b", 1, 0), ("rig-c", 1, 0), ("rig-d", MAX_RUNS - 1, 0)]);
        s.rigs.get_mut("rig-b").unwrap().budget_out = true;
        s.rigs.get_mut("rig-c").unwrap().dropout = true;
        assert_eq!(lines_to_start(&rigs(), &s, 1, &[]), ["rig-d"]);
    }

    #[test]
    fn on_a_held_part_a_planned_rerun_of_a_line_that_ran_in_the_round_is_dropped() {
        use crate::part::{PartPlan, SolverPlan};
        let s = state(&[("rig-a", 1, 1), ("rig-b", 1, 0), ("rig-c", 2, 2)]);
        let mut plan = PartPlan {
            validator: true,
            solvers: ["rig-a", "rig-b", "rig-c", "rig-d"].iter().map(|r| SolverPlan::held(r)).collect(),
        };
        one_run_per_round(&mut plan, &s, 1);
        assert!(plan.validator, "the validator's recheck has its own rule");
        assert_eq!(plan.solvers.iter().map(|p| p.rig.as_str()).collect::<Vec<_>>(), ["rig-b", "rig-d"]);
        let mut open = PartPlan { validator: false, solvers: vec![SolverPlan::held("rig-a")] };
        one_run_per_round(&mut open, &s, 0);
        assert_eq!(open.solvers.len(), 1, "a part with no rejection is not held");
        assert!(ran_in_round(&s.rigs["rig-a"], 1) && !ran_in_round(&s.rigs["rig-b"], 1) && !ran_in_round(&RunState::default(), 1));
        assert!(!ran_in_round(&s.rigs["rig-a"], 0));
    }

    #[test]
    fn a_line_with_no_run_has_not_run_in_the_round_whatever_its_round_says() {
        let unrun = RunState { runs: 0, round: 1, ..RunState::default() };
        assert!(!ran_in_round(&unrun, 1));
    }

    #[test]
    fn the_validator_rechecks_once_per_round_within_its_runs() {
        let mut s = PartState::default();
        s.validator.runs = 1;
        assert!(validator_rechecks(&s, 1, false));
        assert!(!validator_rechecks(&s, 0, false), "no rejection");
        assert!(!validator_rechecks(&s, 1, true), "running");
        s.validator.round = 1;
        assert!(!validator_rechecks(&s, 1, false), "rechecked in this round");
        assert!(validator_rechecks(&s, 2, false));
        s.validator.runs = MAX_RUNS;
        assert!(!validator_rechecks(&s, 2, false), "out of runs");
        s.validator.runs = 1;
        s.validator.budget_out = true;
        assert!(!validator_rechecks(&s, 2, false), "budget-out");
    }

    #[test]
    fn only_a_result_after_the_newest_rejection_awaits_a_verdict() {
        let mut comments = twice();
        assert!(!awaiting_verdict(&PartThread::read(1, &comments)));
        comments.insert(0, c(0, SCOTT_ACCOUNT, result("rig-d", None, H2, "9")));
        assert!(!awaiting_verdict(&PartThread::read(1, &comments)), "a result before the hold never gets one");
        comments.push(c(10, SCOTT_ACCOUNT, result("rig-a", None, "4444444444444444444444444444444444444444", "35")));
        assert!(awaiting_verdict(&PartThread::read(1, &comments)));
        assert!(awaiting_verdict(&PartThread::read(1, &[c(1, SCOTT_ACCOUNT, result("rig-a", None, H1, "42"))])));
    }

    #[test]
    fn the_feedback_time_is_utc_to_the_second() {
        assert_eq!(utc_second(1_796_878_800), "2026-12-10T05:00:00Z");
        assert!(factory_core::thread::is_utc_second(&utc_second(0)));
    }

    #[test]
    fn a_hold_ends_only_once_the_recheck_has_ended() {
        assert!(hold_ends(false, true) && hold_ends(false, false) && hold_ends(true, false));
        assert!(!hold_ends(true, true));
    }

    fn answered(seats: &[(&str, &str, u64)]) -> PartState {
        let mut s = PartState::default();
        for (rig, answer, printed) in seats {
            s.rigs.insert(rig.to_string(), RunState { runs: 1, answer: Some(answer.to_string()), printed: *printed, ..RunState::default() });
        }
        s
    }

    #[test]
    fn an_agreed_answer_names_its_lines_in_the_order_they_printed_it() {
        let s = answered(&[("rig-a", "42", 3), ("rig-b", "42", 1), ("rig-c", "42", 2), ("rig-d", "9", 4)]);
        let a = agreements(&s, &Bounds::default(), &PartThread::default(), &[], false);
        assert_eq!(
            a,
            vec![Agreement { answer: "42".into(), first: "rig-b".into(), lines: vec!["rig-b".into(), "rig-c".into(), "rig-a".into()], commented: false }]
        );
        let running = vec!["rig-b".to_string()];
        let a = agreements(&s, &Bounds::default(), &PartThread::default(), &running, false);
        assert_eq!(a[0].first, "rig-c", "a running line is named but not first");
        assert_eq!(a[0].lines, ["rig-b", "rig-c", "rig-a"]);
        let only = answered(&[("rig-a", "42", 1), ("rig-b", "42", 2)]);
        assert!(agreements(&only, &Bounds::default(), &PartThread::default(), &["rig-a".into(), "rig-b".into()], false).is_empty());
    }

    #[test]
    fn an_answer_outside_the_bounds_or_commented_since_the_newest_rejection_is_not_commented_again() {
        let s = answered(&[("rig-a", "30", 1), ("rig-b", "30", 2), ("rig-c", "42", 3), ("rig-d", "42", 4)]);
        let mut comments = vec![
            c(1, SCOTT_ACCOUNT, result("rig-a", Some("rig-a, rig-b"), H2, "30")),
            c(2, SCOTT_ACCOUNT, result("rig-c", Some("rig-c, rig-d"), H1, "42")),
            c(3, HASAMI_ACCOUNT, verdict(H1, "42", "too-high")),
        ];
        let t = PartThread::read(1, &comments);
        let a = agreements(&s, &t.bounds(), &t, &[], false);
        assert_eq!(a.iter().map(|x| (x.answer.as_str(), x.commented)).collect::<Vec<_>>(), [("30", false)], "30 was commented before the rejection, so never sent");
        comments.push(c(4, SCOTT_ACCOUNT, result("rig-a", Some("rig-a, rig-b"), H3, "30")));
        let t = PartThread::read(1, &comments);
        assert_eq!(agreements(&s, &t.bounds(), &t, &[], false).iter().map(|x| (x.answer.as_str(), x.commented)).collect::<Vec<_>>(), [("30", true)]);
        let quiet = PartThread::read(1, &comments[..1]);
        assert_eq!(
            agreements(&s, &quiet.bounds(), &quiet, &[], false).iter().map(|x| (x.answer.as_str(), x.commented)).collect::<Vec<_>>(),
            [("30", true), ("42", false)]
        );
    }

    #[test]
    fn the_comment_names_the_first_line_in_print_order_whose_push_succeeded_and_every_agreeing_line() {
        let a = Agreement {
            answer: "42".into(),
            first: "rig-b".into(),
            lines: vec!["rig-b".into(), "rig-a".into(), "rig-c".into()],
            commented: false,
        };
        let pushed = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        assert_eq!(comment_lines(&a, &pushed(&["rig-c", "rig-a"])), Some(("rig-a".to_string(), a.lines.clone())), "print order, not push order");
        assert_eq!(comment_lines(&a, &pushed(&["rig-b", "rig-c"])), Some(("rig-b".to_string(), a.lines.clone())));
        assert_eq!(comment_lines(&a, &pushed(&["rig-d"])), None, "a line that does not agree");
        assert_eq!(comment_lines(&a, &[]), None, "no push succeeded: no comment");
    }

    /// rig-a and rig-b on one model, rig-c on another; rig-d on none `config/rigs.toml` names.
    fn two_models() -> Quorum {
        let models = [("rig-a", "claude-opus-5-5"), ("rig-b", "claude-opus-5-5"), ("rig-c", "coder")];
        Quorum::TwoModels(models.iter().map(|(r, m)| (r.to_string(), m.to_string())).collect())
    }

    #[test]
    fn under_two_models_lines_on_one_model_wait_for_a_line_on_another_model() {
        let pair = answered(&[("rig-a", "42", 1), ("rig-b", "42", 2), ("rig-c", "9", 3)]);
        let quiet = PartThread::default();
        assert!(agreements_under(&pair, &Bounds::default(), &quiet, &[], false, &two_models()).is_empty(), "one model");
        assert_eq!(agreements_under(&pair, &Bounds::default(), &quiet, &[], false, &Quorum::AnyTwo).len(), 1, "any two lines");
        let joined = answered(&[("rig-a", "42", 1), ("rig-b", "42", 2), ("rig-c", "42", 3)]);
        let a = agreements_under(&joined, &Bounds::default(), &quiet, &[], false, &two_models());
        assert_eq!(a.len(), 1, "{a:?}");
        assert_eq!((a[0].first.as_str(), a[0].lines.clone()), ("rig-a", vec!["rig-a".to_string(), "rig-b".into(), "rig-c".into()]));
        let unnamed = answered(&[("rig-a", "42", 1), ("rig-d", "42", 2)]);
        assert!(agreements_under(&unnamed, &Bounds::default(), &quiet, &[], false, &two_models()).is_empty(), "rig-d names no model");
    }

    #[test]
    fn nothing_ships_on_a_held_part_while_the_recheck_runs() {
        let s = answered(&[("rig-a", "30", 1), ("rig-b", "30", 2)]);
        let comments = vec![c(1, SCOTT_ACCOUNT, result("rig-c", None, H1, "42")), c(2, HASAMI_ACCOUNT, verdict(H1, "42", "too-high"))];
        let t = PartThread::read(1, &comments);
        assert!(agreements(&s, &t.bounds(), &t, &[], true).is_empty());
        assert_eq!(agreements(&s, &t.bounds(), &t, &[], false).len(), 1);
        assert_eq!(agreements(&s, &Bounds::default(), &PartThread::default(), &[], true).len(), 1, "a part with no rejection is not held");
    }
}
