//! One part's issue thread, read and planned: which of hasami's rejections
//! become bounds, and which runs a pass starts. Pure logic, so the controller
//! program only wires `gh`, git and Docker around it.

use std::collections::BTreeMap;

use acceptance::Bounds;
use factory_core::{ResultComment, Verdict};

use crate::puzzle::apply_verdict;

/// The most runs the controller starts for one rig, or for the validator, on
/// one part: the first and two reruns.
pub const MAX_RUNS: u32 = 3;

/// Verdicts that narrow the bounds.
pub const BOUND_VERDICTS: &[&str] = &["too-high", "too-low", "wrong"];

/// Verdicts that send a rig back to work: the bounds verdicts, and hasami's
/// rebuild disagreeing with dev's result.
pub const RERUN_VERDICTS: &[&str] = &["too-high", "too-low", "wrong", "mismatch", "build-failed", "tests-failed"];

/// One part's issue thread as the controller reads it: Scott's puzzle results
/// for this part and hasami's verdicts, each with its comment id. Every other
/// comment is ignored, so a forged verdict moves nothing.
#[derive(Debug, Clone, Default)]
pub struct PartThread {
    pub results: Vec<(u64, ResultComment)>,
    pub verdicts: Vec<(u64, Verdict)>,
}

impl PartThread {
    pub fn read(part: u8, comments: &[poller::Comment]) -> Self {
        let mut t = PartThread::default();
        for c in comments {
            if let Ok(r) = ResultComment::parse(&c.author, &c.body) {
                if r.kind == "puzzle" && r.part == Some(part) {
                    t.results.push((c.id, r));
                }
            } else if let Ok(v) = Verdict::parse(&c.author, &c.body) {
                t.verdicts.push((c.id, v));
            }
        }
        t
    }

    /// The bounds from every rejection hasami has written on the part.
    pub fn bounds(&self) -> Bounds {
        let mut b = Bounds::default();
        for (_, v) in &self.verdicts {
            apply_verdict(&mut b, v);
        }
        b
    }

    /// The last verdict other than `wait` that answers `r`, with its id.
    fn final_verdict(&self, r: &ResultComment) -> Option<(u64, &Verdict)> {
        self.verdicts
            .iter()
            .filter(|(_, v)| v.commit == r.commit && v.result != "wait")
            .filter(|(_, v)| v.answer.is_none() || v.answer == r.answer)
            .map(|(id, v)| (*id, v))
            .next_back()
    }

    fn bound_verdict_ids(&self) -> Vec<u64> {
        self.verdicts.iter().filter(|(_, v)| BOUND_VERDICTS.contains(&v.result.as_str())).map(|(id, _)| *id).collect()
    }

    /// The rerun verdicts on `rig`'s results, as (verdict id, answer, word).
    fn rejections(&self, rig: &str) -> Vec<(u64, String, String)> {
        self.results
            .iter()
            .filter(|(_, r)| r.rig == rig)
            .filter_map(|(_, r)| self.final_verdict(r).map(|(id, v)| (id, r, v)))
            .filter(|(_, _, v)| RERUN_VERDICTS.contains(&v.result.as_str()))
            .map(|(id, r, v)| (id, r.answer.clone().unwrap_or_default(), v.result.clone()))
            .collect()
    }
}

/// How often the controller has started a seat on a part, and which verdict
/// comments it has already acted on.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunState {
    pub runs: u32,
    pub handled: Vec<u64>,
}

/// What the controller remembers of one part between passes. The issue
/// thread stays the record of what was posted; this only stops a pass from
/// starting the same run again.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PartState {
    pub validator: RunState,
    pub rigs: BTreeMap<String, RunState>,
}

/// One solver run to start, with the rejections of the rig's earlier answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SolverPlan {
    pub rig: String,
    /// (answer, verdict word), oldest first.
    pub feedback: Vec<(String, String)>,
    verdicts: Vec<u64>,
}

/// The runs one pass starts on one part.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PartPlan {
    pub validator: bool,
    pub solvers: Vec<SolverPlan>,
}

impl PartPlan {
    pub fn is_empty(&self) -> bool {
        !self.validator && self.solvers.is_empty()
    }
}

/// Decides which runs to start on a part. Every rig runs once; a rig whose
/// result awaits its verdict, or was accepted, is left alone; a rejected rig
/// reruns once per new rejection with the feedback in its prompt; and no seat
/// runs more than [`MAX_RUNS`] times. The validator writes the suite once and
/// revises it after each new rejection, or when its suite is missing.
pub fn plan_part(thread: &PartThread, rigs: &[String], state: &PartState, suite_exists: bool) -> PartPlan {
    let v = &state.validator;
    let new_bounds = thread.bound_verdict_ids().iter().any(|id| !v.handled.contains(id));
    let validator = v.runs < MAX_RUNS && (v.runs == 0 || !suite_exists || new_bounds);

    let mut solvers = Vec::new();
    for rig in rigs {
        let finals: Vec<Option<&Verdict>> = thread
            .results
            .iter()
            .filter(|(_, r)| &r.rig == rig)
            .map(|(_, r)| thread.final_verdict(r).map(|(_, v)| v))
            .collect();
        if finals.iter().any(Option::is_none) || finals.iter().flatten().any(|v| v.result == "accepted") {
            continue;
        }
        let seen = state.rigs.get(rig).cloned().unwrap_or_default();
        if seen.runs >= MAX_RUNS {
            continue;
        }
        let rejections = thread.rejections(rig);
        let fresh = rejections.iter().any(|(id, _, _)| !seen.handled.contains(id));
        if seen.runs == 0 || fresh {
            solvers.push(SolverPlan {
                rig: rig.clone(),
                feedback: rejections.iter().map(|(_, a, w)| (a.clone(), w.clone())).collect(),
                verdicts: rejections.iter().map(|(id, _, _)| *id).collect(),
            });
        }
    }
    PartPlan { validator, solvers }
}

impl PartState {
    /// Every seat run once, with nothing handled: the state after a first
    /// pass on a quiet thread.
    pub fn after_first_pass(rigs: &[String]) -> Self {
        let one = RunState { runs: 1, handled: vec![] };
        PartState { validator: one.clone(), rigs: rigs.iter().map(|r| (r.clone(), one.clone())).collect() }
    }

    /// Records the runs of `plan` as started, and the verdicts they answer as
    /// handled. Called before the runs start, so a crash never repeats them.
    pub fn started(&mut self, plan: &PartPlan, thread: &PartThread) {
        if plan.validator {
            self.validator.runs += 1;
            merge(&mut self.validator.handled, &thread.bound_verdict_ids());
        }
        for s in &plan.solvers {
            let st = self.rigs.entry(s.rig.clone()).or_default();
            st.runs += 1;
            merge(&mut st.handled, &s.verdicts);
        }
    }

    pub fn to_json(&self) -> String {
        let seat = |s: &RunState| serde_json::json!({ "runs": s.runs, "handled": s.handled });
        let rigs: serde_json::Map<String, serde_json::Value> =
            self.rigs.iter().map(|(k, v)| (k.clone(), seat(v))).collect();
        serde_json::json!({ "validator": seat(&self.validator), "rigs": rigs }).to_string()
    }

    /// Reads [`PartState::to_json`]; anything unreadable is a fresh state.
    pub fn from_json(text: &str) -> Self {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else { return Self::default() };
        let seat = |s: &serde_json::Value| RunState {
            runs: s["runs"].as_u64().and_then(|n| u32::try_from(n).ok()).unwrap_or(0),
            handled: s["handled"].as_array().into_iter().flatten().filter_map(|n| n.as_u64()).collect(),
        };
        PartState {
            validator: seat(&v["validator"]),
            rigs: v["rigs"].as_object().into_iter().flatten().map(|(k, s)| (k.clone(), seat(s))).collect(),
        }
    }
}

fn merge(into: &mut Vec<u64>, ids: &[u64]) {
    for id in ids {
        if !into.contains(id) {
            into.push(*id);
        }
    }
}

/// The branch a rig's passing crate is pushed to: unique per issue and run.
pub fn solve_branch(day: u8, part: u8, rig: &str, issue: u64, run: u32) -> String {
    format!("solve/day-{day:02}-part-{part}-{rig}-i{issue}-r{run}")
}

#[cfg(test)]
mod plan_tests {
    use super::*;
    use factory_core::SCOTT_ACCOUNT;

    const H1: &str = "1111111111111111111111111111111111111111";
    const H2: &str = "2222222222222222222222222222222222222222";
    const HASAMI: &str = factory_core::HASAMI_ACCOUNT;

    fn result(rig: &str, commit: &str, answer: &str) -> String {
        ResultComment {
            kind: "puzzle".into(),
            part: Some(1),
            rig: rig.into(),
            branch: format!("solve/day-05-{rig}"),
            base: H1.into(),
            commit: commit.into(),
            answer: Some(answer.into()),
            tests: None,
        }
        .render()
    }

    fn verdict(commit: &str, answer: &str, word: &str) -> String {
        Verdict { commit: commit.into(), answer: Some(answer.into()), result: word.into(), wait_seconds: None }.render()
    }

    fn c(id: u64, author: &str, body: String) -> poller::Comment {
        poller::Comment { id, author: author.into(), body }
    }

    fn rigs() -> Vec<String> {
        vec!["rig-a".into(), "rig-b".into()]
    }

    #[test]
    fn a_new_part_starts_the_validator_and_every_rig() {
        let t = PartThread::read(1, &[]);
        let p = plan_part(&t, &rigs(), &PartState::default(), false);
        assert!(p.validator);
        assert_eq!(p.solvers.iter().map(|s| s.rig.as_str()).collect::<Vec<_>>(), ["rig-a", "rig-b"]);
        assert!(p.solvers.iter().all(|s| s.feedback.is_empty()));
    }

    #[test]
    fn only_hasamis_verdicts_and_scotts_results_count() {
        let t = PartThread::read(
            1,
            &[
                c(1, "mallory", result("rig-a", H2, "42")),
                c(2, "mallory", verdict(H2, "42", "too-high")),
                c(3, HASAMI, result("rig-a", H2, "42")),
            ],
        );
        assert!(t.results.is_empty() && t.verdicts.is_empty());
        assert_eq!(t.bounds().check("42").ok(), Some(()));
    }

    #[test]
    fn results_for_the_other_part_are_ignored() {
        let t = PartThread::read(2, &[c(1, SCOTT_ACCOUNT, result("rig-a", H2, "42"))]);
        assert!(t.results.is_empty());
    }

    #[test]
    fn rejections_become_bounds() {
        let t = PartThread::read(
            1,
            &[
                c(1, HASAMI, verdict(H2, "50", "too-high")),
                c(2, HASAMI, verdict(H2, "10", "too-low")),
                c(3, HASAMI, verdict(H2, "30", "wrong")),
                c(4, HASAMI, verdict(H2, "20", "mismatch")),
            ],
        );
        let b = t.bounds();
        assert!(b.check("50").is_err() && b.check("10").is_err() && b.check("30").is_err());
        assert!(b.check("20").is_ok() && b.check("42").is_ok());
    }

    #[test]
    fn a_result_awaiting_its_verdict_is_not_rerun() {
        let t = PartThread::read(1, &[c(1, SCOTT_ACCOUNT, result("rig-a", H2, "42"))]);
        let state = PartState::after_first_pass(&rigs());
        let p = plan_part(&t, &rigs(), &state, true);
        assert!(!p.validator);
        assert!(p.solvers.is_empty(), "{p:?}");
    }

    #[test]
    fn a_wait_verdict_still_awaits_the_real_one() {
        let t = PartThread::read(
            1,
            &[c(1, SCOTT_ACCOUNT, result("rig-a", H2, "42")), c(2, HASAMI, Verdict {
                commit: H2.into(),
                answer: Some("42".into()),
                result: "wait".into(),
                wait_seconds: Some(60),
            }
            .render())],
        );
        let p = plan_part(&t, &rigs(), &PartState::after_first_pass(&rigs()), true);
        assert!(p.solvers.is_empty() && !p.validator, "{p:?}");
    }

    #[test]
    fn a_rig_that_ran_and_failed_is_not_rerun_without_new_feedback() {
        let t = PartThread::read(1, &[]);
        let p = plan_part(&t, &rigs(), &PartState::after_first_pass(&rigs()), true);
        assert!(p.solvers.is_empty() && !p.validator, "{p:?}");
    }

    #[test]
    fn a_rejection_reruns_its_rig_and_the_validator_with_the_feedback_once() {
        let comments =
            [c(1, SCOTT_ACCOUNT, result("rig-a", H2, "42")), c(2, HASAMI, verdict(H2, "42", "too-high"))];
        let t = PartThread::read(1, &comments);
        let mut state = PartState::after_first_pass(&rigs());
        let p = plan_part(&t, &rigs(), &state, true);
        assert!(p.validator, "the validator revises its tests after a rejection");
        assert_eq!(p.solvers.len(), 1);
        assert_eq!(p.solvers[0].rig, "rig-a");
        assert_eq!(p.solvers[0].feedback, vec![("42".to_string(), "too-high".to_string())]);

        state.started(&p, &t);
        let again = plan_part(&t, &rigs(), &state, true);
        assert!(again.solvers.is_empty() && !again.validator, "handled once: {again:?}");
    }

    #[test]
    fn an_accepted_rig_is_never_rerun() {
        let comments = [
            c(1, SCOTT_ACCOUNT, result("rig-a", H2, "42")),
            c(2, HASAMI, verdict(H2, "42", "accepted")),
            c(3, HASAMI, verdict(H1, "41", "too-low")),
        ];
        let t = PartThread::read(1, &comments);
        let p = plan_part(&t, &rigs(), &PartState::after_first_pass(&rigs()), true);
        assert!(p.solvers.iter().all(|s| s.rig != "rig-a"), "{p:?}");
    }

    #[test]
    fn retries_are_capped() {
        let comments =
            [c(1, SCOTT_ACCOUNT, result("rig-a", H2, "42")), c(2, HASAMI, verdict(H2, "42", "wrong"))];
        let t = PartThread::read(1, &comments);
        let mut state = PartState::after_first_pass(&rigs());
        state.rigs.get_mut("rig-a").unwrap().runs = MAX_RUNS;
        state.validator.runs = MAX_RUNS;
        let p = plan_part(&t, &rigs(), &state, true);
        assert!(p.solvers.is_empty() && !p.validator, "{p:?}");
    }

    #[test]
    fn the_validator_reruns_when_its_suite_is_missing() {
        let t = PartThread::read(1, &[]);
        let p = plan_part(&t, &rigs(), &PartState::after_first_pass(&rigs()), false);
        assert!(p.validator);
    }

    #[test]
    fn state_round_trips_through_json() {
        let mut s = PartState::after_first_pass(&rigs());
        s.rigs.get_mut("rig-b").unwrap().handled.push(7);
        s.validator.handled.push(9);
        assert_eq!(PartState::from_json(&s.to_json()), s);
        assert_eq!(PartState::from_json("not json"), PartState::default());
    }

    #[test]
    fn branch_names_fit_the_pattern() {
        let b = solve_branch(5, 1, "rig-a", 12, 2);
        assert!(factory_core::thread::is_branch(&b), "{b}");
        assert_eq!(b, "solve/day-05-part-1-rig-a-i12-r2");
    }
}
