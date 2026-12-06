//! Reruns (docs/plan.md#gate): a result on a part AoC already accepted is
//! answered from the gate's ledger and never contacts AoC.
//!
//! [`Gate::check_rerun`] takes a result on an issue labelled `rerun`, which
//! `aoc-intake rerun DD P` opened. The gate rebuilds and runs the named
//! commit as usual, compares the printed answer with the answer its ledger
//! records as accepted for the day and part, and posts `accepted`,
//! `too-high`, `too-low` or `wrong`, as it does for a dry run. A rerun never
//! counts toward the line stop. Once a part 1 rerun is accepted, the gate
//! scores the other rigs, closes the issue and runs `aoc-intake rerun DD 2`,
//! naming the rigs a rerun limited by `rig:<name>` labels names (B-56).
//!
//! [`Gate::check_puzzle`] answers an unlabelled result on an accepted part
//! the same way through [`Gate::answer_from_ledger`], so no issue waits for a
//! verdict that never comes.
//!
//! A rerun keeps its own ledger facts, keyed by its issue, since a part may
//! be rerun more than once: `rerun-accepted <issue> <commit>` and
//! `rerun-done <issue> <step>`.

use aoc_client::{Client, Fetch};
use factory_core::Verdict;
use serde_json::json;

use crate::dryrun::judge;
use crate::puzzle::{merge, score_others, validate, verdict};
use crate::{Error, Gate, Github, PuzzleJob, PuzzleOutcome, Sandbox, Score};

/// Intake's rerun path: `aoc-intake rerun DD P`, which opens a fresh issue
/// for an accepted part.
pub trait RerunIntake {
    fn run_rerun(&self, day: u8, part: u8) -> Result<(), Error>;

    /// `aoc-intake rerun DD P RIG...`, a rerun limited to `rigs` (B-56). With
    /// no rigs it is [`RerunIntake::run_rerun`]. An intake that does not
    /// override it cannot name a rig, so it refuses a list rather than rerun
    /// every rig.
    fn run_rerun_rigs(&self, day: u8, part: u8, rigs: &[String]) -> Result<(), Error> {
        if rigs.is_empty() {
            return self.run_rerun(day, part);
        }
        Err(Error::Host(format!("this intake cannot limit a rerun to {rigs:?}")))
    }
}

/// A rerun's steps after it is accepted, each noted in the ledger once done.
const AFTER_ACCEPT: [&str; 3] = ["verdict", "closed", "part2"];

impl Gate {
    /// Checks the result of an issue labelled `rerun`. The client is never
    /// used; it is taken so a caller cannot tell a rerun by its seams.
    pub fn check_rerun<F: Fetch>(
        &self,
        client: &Client<F>,
        sandbox: &dyn Sandbox,
        gh: &dyn Github,
        intake: &dyn RerunIntake,
        job: &PuzzleJob,
    ) -> Result<PuzzleOutcome, Error> {
        self.check_rerun_rigs(client, sandbox, gh, intake, job, &[])
    }

    /// [`Gate::check_rerun`] for a rerun limited to `rigs`, the rigs its
    /// issue's `rig:<name>` labels name in their order (B-56): once part 1 is
    /// accepted, part 2's rerun is opened for the same rigs.
    pub fn check_rerun_rigs<F: Fetch>(
        &self,
        _client: &Client<F>,
        sandbox: &dyn Sandbox,
        gh: &dyn Github,
        intake: &dyn RerunIntake,
        job: &PuzzleJob,
        rigs: &[String],
    ) -> Result<PuzzleOutcome, Error> {
        let mut out = PuzzleOutcome::empty();
        if self.stopped() {
            out.stopped = true;
            return Ok(out);
        }
        let answer = validate(job)?;
        let issue = job.issue.to_string();
        let commit = job.result.commit.as_str();
        if self.ledger_has(&["rerun-accepted", &issue, commit]) {
            // Accepted before: finish only the steps an earlier run left.
            let v = verdict(job, answer, "accepted", None);
            out.scores = self.rerun_after_accept(sandbox, gh, intake, job, rigs, &v)?;
            return Ok(out);
        }
        let known = self
            .accepted_answer(job.day, job.part)
            .ok_or_else(|| Error::Invalid("rerun of a part the ledger holds no accepted answer for".into()))?;
        let Some(word) = self.rebuild_and_judge(sandbox, gh, job, answer, &known, true, &mut out)? else {
            return Ok(out);
        };
        let v = verdict(job, answer, word, None);
        if word == "accepted" {
            self.note(&["rerun-accepted", &issue, commit])?;
            out.scores = self.rerun_after_accept(sandbox, gh, intake, job, rigs, &v)?;
            let scores: Vec<_> = out.scores.iter().map(|s| json!({ "rig": s.rig, "correct": s.correct })).collect();
            self.ledger_record(job, answer, word, true, merge(times(&out, "ledger answer"), json!({ "scores": scores })))?;
        } else {
            self.ledger_post(gh, job, &v, true, times(&out, "ledger answer"))?;
        }
        out.verdict = Some(v);
        Ok(out)
    }

    /// Answers an unlabelled result on a part the ledger records as accepted
    /// with `known`, the accepted answer: rebuild, run, compare and post the
    /// verdict. Nothing is submitted, merged, closed or opened.
    pub(crate) fn answer_from_ledger(
        &self,
        sandbox: &dyn Sandbox,
        gh: &dyn Github,
        job: &PuzzleJob,
        answer: &str,
        known: &str,
        out: &mut PuzzleOutcome,
    ) -> Result<(), Error> {
        if let Some(word) = self.rebuild_and_judge(sandbox, gh, job, answer, known, false, out)? {
            let v = verdict(job, answer, word, None);
            self.ledger_post(gh, job, &v, false, times(out, "ledger answer"))?;
            out.verdict = Some(v);
        }
        Ok(())
    }

    /// Rebuilds and runs the commit. When the build fails or the binary
    /// prints another answer than the comment, posts that verdict and returns
    /// `None`; else returns the verdict word against `known`.
    #[allow(clippy::too_many_arguments)]
    fn rebuild_and_judge(
        &self,
        sandbox: &dyn Sandbox,
        gh: &dyn Github,
        job: &PuzzleJob,
        answer: &str,
        known: &str,
        rerun: bool,
        out: &mut PuzzleOutcome,
    ) -> Result<Option<&'static str>, Error> {
        let (commit, rig) = (job.result.commit.as_str(), job.result.rig.as_str());
        out.build_seconds = match sandbox.build(commit, rig) {
            Ok(s) => s,
            Err(Error::Build(why)) => {
                let v = verdict(job, answer, "build-failed", None);
                self.ledger_post(gh, job, &v, rerun, json!({ "detail": why }))?;
                out.verdict = Some(v);
                return Ok(None);
            }
            Err(e) => return Err(e),
        };
        let printed = match sandbox.run(commit, rig, &job.input, job.limit) {
            Ok(run) => {
                out.run_seconds = run.seconds;
                Some(run.stdout)
            }
            Err(Error::Timeout(_)) => None,
            Err(e) => return Err(e),
        };
        if printed.as_deref().map(str::trim) != Some(answer) {
            let detail = if printed.is_some() { "different output" } else { "timed out" };
            let v = verdict(job, answer, "mismatch", None);
            self.ledger_post(gh, job, &v, rerun, times(out, detail))?;
            out.verdict = Some(v);
            return Ok(None);
        }
        Ok(Some(judge(answer, known)))
    }

    /// Posts the verdict, scores the other rigs, closes the issue and, for
    /// part 1, runs `aoc-intake rerun DD 2` with the same `rigs`, skipping
    /// any step already done.
    fn rerun_after_accept(
        &self,
        sandbox: &dyn Sandbox,
        gh: &dyn Github,
        intake: &dyn RerunIntake,
        job: &PuzzleJob,
        rigs: &[String],
        v: &Verdict,
    ) -> Result<Vec<Score>, Error> {
        let issue = job.issue.to_string();
        let done = |step: &str| self.ledger_has(&["rerun-done", &issue, step]);
        if AFTER_ACCEPT.iter().all(|s| done(s)) {
            return Ok(Vec::new());
        }
        let scores = score_others(sandbox, job, v.answer.as_deref().unwrap_or_default());
        for step in AFTER_ACCEPT {
            if done(step) {
                continue;
            }
            match step {
                "verdict" => gh.post_comment(job.issue, &v.render())?,
                "closed" => gh.close_issue(job.issue)?,
                _ if job.part == 1 => intake.run_rerun_rigs(job.day, 2, rigs)?,
                _ => {}
            }
            self.note(&["rerun-done", &issue, step])?;
        }
        Ok(scores)
    }

    fn ledger_post(
        &self,
        gh: &dyn Github,
        job: &PuzzleJob,
        v: &Verdict,
        rerun: bool,
        detail: serde_json::Value,
    ) -> Result<(), Error> {
        gh.post_comment(job.issue, &v.render())?;
        self.ledger_record(job, v.answer.as_deref().unwrap_or_default(), &v.result, rerun, detail)
    }

    /// A row in `gate.jsonl` for a verdict from the ledger. The flags go last
    /// so no detail can overwrite them.
    fn ledger_record(
        &self,
        job: &PuzzleJob,
        answer: &str,
        result: &str,
        rerun: bool,
        detail: serde_json::Value,
    ) -> Result<(), Error> {
        let row = json!({
            "kind": "puzzle",
            "issue": job.issue,
            "day": job.day,
            "part": job.part,
            "rig": job.result.rig,
            "branch": job.result.branch,
            "commit": job.result.commit,
            "answer": answer,
            "result": result,
        });
        self.record(merge(merge(row, detail), json!({ "rerun": rerun, "from_ledger": true })))
    }
}

fn times(out: &PuzzleOutcome, detail: &str) -> serde_json::Value {
    json!({ "build_seconds": out.build_seconds, "run_seconds": out.run_seconds, "detail": detail })
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// An intake that knows only the plain rerun, as B-42's did.
    #[derive(Default)]
    struct PlainIntake {
        reruns: RefCell<Vec<(u8, u8)>>,
    }

    impl RerunIntake for PlainIntake {
        fn run_rerun(&self, day: u8, part: u8) -> Result<(), Error> {
            self.reruns.borrow_mut().push((day, part));
            Ok(())
        }
    }

    #[test]
    fn an_intake_that_names_no_rig_runs_a_plain_rerun_for_no_rigs_and_refuses_a_list() {
        let intake = PlainIntake::default();
        intake.run_rerun_rigs(7, 2, &[]).unwrap();
        assert_eq!(*intake.reruns.borrow(), vec![(7, 2)]);
        assert!(intake.run_rerun_rigs(7, 2, &["rig-a".to_string()]).is_err());
        assert_eq!(*intake.reruns.borrow(), vec![(7, 2)], "a list never becomes a rerun of every rig");
    }
}
