//! The puzzle path: rebuild, run, compare, submit, then merge and score.

use aoc_client::{Client, Fetch, Verdict as AocVerdict};
use factory_core::Verdict;
use factory_core::thread::{is_branch, is_hash, is_rig_name, is_verdict_answer};
use serde_json::json;

use crate::state::now;
use crate::{Error, Gate, Github, Intake, MAX_WRONG_SUBMISSIONS, PuzzleJob, PuzzleOutcome, Sandbox, Score};

/// The steps after AoC accepts, each noted in the ledger once done, so a
/// retried job finishes what an interrupted one started and repeats nothing.
const AFTER_ACCEPT: [&str; 4] = ["verdict", "merged", "closed", "part2"];

impl Gate {
    /// Checks one puzzle result and, when the rebuilt binary agrees with it,
    /// submits the answer. Returns `Err` only for a failure of a seam or an
    /// invalid job, in which case no answer was sent unless the error says so.
    pub fn check_puzzle<F: Fetch>(
        &self,
        client: &Client<F>,
        sandbox: &dyn Sandbox,
        gh: &dyn Github,
        intake: &dyn Intake,
        job: &PuzzleJob,
    ) -> Result<PuzzleOutcome, Error> {
        let mut out = PuzzleOutcome {
            verdict: None,
            submitted: false,
            stopped: false,
            build_seconds: 0.0,
            run_seconds: 0.0,
            scores: Vec::new(),
        };
        if self.stopped() {
            out.stopped = true;
            return Ok(out);
        }
        let answer = validate(job)?;
        let (day, part) = (job.day.to_string(), job.part.to_string());

        if let Some(line) = self.ledger_find(&["accepted", &day, &part]) {
            // Accepted before: never submit again. Finish the steps after
            // acceptance only for the commit AoC accepted.
            if line.get(3).map(String::as_str) == Some(job.result.commit.as_str()) {
                let verdict = verdict(job, answer, "accepted", None);
                out.scores = self.after_accept(sandbox, gh, intake, job, &verdict)?;
            } else if let Some(known) = line.get(4) {
                // Another result on the accepted part, a rerun's without its
                // label among them: answered from the ledger, never dropped.
                self.answer_from_ledger(sandbox, gh, job, answer, known, &mut out)?;
            }
            return Ok(out);
        }

        let commit = job.result.commit.as_str();
        let rig = job.result.rig.as_str();
        out.build_seconds = match sandbox.build(commit, rig) {
            Ok(s) => s,
            Err(Error::Build(why)) => {
                let v = verdict(job, answer, "build-failed", None);
                self.post(gh, job, &v, json!({ "detail": why }))?;
                out.verdict = Some(v);
                return Ok(out);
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
            let v = verdict(job, answer, "mismatch", None);
            let detail = if printed.is_some() { "different output" } else { "timed out" };
            self.post(gh, job, &v, self.times(&out, detail))?;
            out.verdict = Some(v);
            return Ok(out);
        }

        // Honor a wait AoC stated earlier without sending anything.
        let now = now();
        if let Some(until) = self.wait_until().filter(|&t| t > now) {
            let v = verdict(job, answer, "wait", Some(until - now));
            self.post(gh, job, &v, self.times(&out, "waiting"))?;
            out.verdict = Some(v);
            return Ok(out);
        }

        let submission = match client.submit(job.day, job.part, answer) {
            Ok(s) => s,
            Err(aoc_client::Error::InvalidArgument(why)) => {
                return Err(Error::Aoc(aoc_client::Error::InvalidArgument(why)));
            }
            Err(e) => {
                // An unrecognized page, a logged-out session or a lost
                // request: whether AoC took the answer is unknown. Stop.
                out.submitted = true;
                out.stopped = true;
                self.stop_line(&format!("aoc-gate: day {} part {}: {}", job.day, job.part, kind(&e)))?;
                self.record(self.row(job, answer, "stopped", self.times(&out, kind(&e))))?;
                return Ok(out);
            }
        };
        out.submitted = true;
        let page = self.keep_page(job.day, job.part, &submission.page)?;
        let detail = json!({ "response": page, "aoc": submission.verdict.word() });

        let v = match submission.verdict {
            AocVerdict::Right => {
                self.note(&["accepted", &day, &part, commit, answer])?;
                let v = verdict(job, answer, "accepted", None);
                out.scores = self.after_accept(sandbox, gh, intake, job, &v)?;
                let scores: Vec<_> =
                    out.scores.iter().map(|s| json!({ "rig": s.rig, "correct": s.correct })).collect();
                self.record(self.row(job, answer, "accepted", merge(detail, json!({ "scores": scores, "build_seconds": out.build_seconds, "run_seconds": out.run_seconds }))))?;
                v
            }
            AocVerdict::TooHigh | AocVerdict::TooLow | AocVerdict::Wrong => {
                let word = submission.verdict.word();
                self.note(&["wrong", &day, &part])?;
                let v = verdict(job, answer, word, None);
                // Each wrong submission is a factory cost in the record.
                self.post(gh, job, &v, merge(detail, json!({ "factory_cost": "wrong-submission" })))?;
                if self.wrong_submissions(job.day, job.part) >= MAX_WRONG_SUBMISSIONS {
                    self.stop_line(&format!(
                        "aoc-gate: {MAX_WRONG_SUBMISSIONS} wrong submissions on day {} part {}",
                        job.day, job.part
                    ))?;
                    out.stopped = true;
                }
                v
            }
            AocVerdict::Wait { seconds } => {
                self.note(&["wait-until", &(now + seconds).to_string()])?;
                let v = verdict(job, answer, "wait", Some(seconds));
                self.post(gh, job, &v, detail)?;
                v
            }
            AocVerdict::WrongLevel => {
                // Not on that level: the ledger and AoC disagree. No verdict
                // word fits, so a person looks.
                self.stop_line(&format!("aoc-gate: day {} part {}: wrong level", job.day, job.part))?;
                self.record(self.row(job, answer, "stopped", detail))?;
                out.stopped = true;
                return Ok(out);
            }
        };
        out.verdict = Some(v);
        Ok(out)
    }

    /// Writes the verdict, scores the other rigs, merges, closes and runs
    /// intake's part 2 path, skipping any step the ledger says is done.
    fn after_accept(
        &self,
        sandbox: &dyn Sandbox,
        gh: &dyn Github,
        intake: &dyn Intake,
        job: &PuzzleJob,
        v: &Verdict,
    ) -> Result<Vec<Score>, Error> {
        let (day, part) = (job.day.to_string(), job.part.to_string());
        let done = |step: &str| self.ledger_has(&["done", &day, &part, step]);
        if AFTER_ACCEPT.iter().all(|s| done(s)) {
            return Ok(Vec::new());
        }
        let answer = v.answer.as_deref().unwrap_or_default();
        let scores = score_others(sandbox, job, answer);
        for step in AFTER_ACCEPT {
            if done(step) {
                continue;
            }
            match step {
                "verdict" => gh.post_comment(job.issue, &v.render())?,
                "merged" => gh.merge_pr(
                    &job.result.branch,
                    &format!("feat(day-{:02}): part {} from {}", job.day, job.part, job.result.rig),
                )?,
                "closed" => gh.close_issue(job.issue)?,
                _ if job.part == 1 => intake.run_part2(job.day)?,
                _ => {}
            }
            self.note(&["done", &day, &part, step])?;
        }
        Ok(scores)
    }

    fn post(&self, gh: &dyn Github, job: &PuzzleJob, v: &Verdict, detail: serde_json::Value) -> Result<(), Error> {
        gh.post_comment(job.issue, &v.render())?;
        self.record(self.row(job, v.answer.as_deref().unwrap_or_default(), &v.result, detail))
    }

    fn row(&self, job: &PuzzleJob, answer: &str, result: &str, detail: serde_json::Value) -> serde_json::Value {
        merge(
            json!({
                "kind": "puzzle",
                "issue": job.issue,
                "day": job.day,
                "part": job.part,
                "rig": job.result.rig,
                "branch": job.result.branch,
                "commit": job.result.commit,
                "answer": answer,
                "result": result,
            }),
            detail,
        )
    }

    fn times(&self, out: &PuzzleOutcome, detail: &str) -> serde_json::Value {
        json!({ "build_seconds": out.build_seconds, "run_seconds": out.run_seconds, "detail": detail })
    }
}

/// Builds and runs each other rig's candidate on the gate's input. A rig
/// whose build or run fails scores as not correct.
pub(crate) fn score_others(sandbox: &dyn Sandbox, job: &PuzzleJob, answer: &str) -> Vec<Score> {
    job.others
        .iter()
        .map(|o| {
            let correct = is_rig_name(&o.rig)
                && is_hash(&o.commit)
                && sandbox.build(&o.commit, &o.rig).is_ok()
                && sandbox
                    .run(&o.commit, &o.rig, &job.input, job.limit)
                    .is_ok_and(|r| r.stdout.trim() == answer);
            Score { rig: o.rig.clone(), correct }
        })
        .collect()
}

/// Checks every field the gate passes on, and returns the answer.
pub(crate) fn validate(job: &PuzzleJob) -> Result<&str, Error> {
    let r = &job.result;
    let bad = |what: &str| Err(Error::Invalid(what.to_string()));
    if r.kind != "puzzle" {
        return bad("not a puzzle result");
    }
    if !(1..=25).contains(&job.day) || !(1..=2).contains(&job.part) || r.part != Some(job.part) {
        return bad("day or part");
    }
    if !is_rig_name(&r.rig) || !is_branch(&r.branch) || !is_hash(&r.base) || !is_hash(&r.commit) {
        return bad("rig, branch or hash");
    }
    match r.answer.as_deref() {
        Some(a) if is_verdict_answer(a) => Ok(a),
        _ => bad("answer fails its pattern"),
    }
}

pub(crate) fn verdict(job: &PuzzleJob, answer: &str, result: &str, wait_seconds: Option<u64>) -> Verdict {
    Verdict {
        commit: job.result.commit.clone(),
        answer: Some(answer.to_string()),
        result: result.to_string(),
        wait_seconds,
    }
}

/// A short name for a client error, with no page text in it.
fn kind(e: &aoc_client::Error) -> &'static str {
    match e {
        aoc_client::Error::LoggedOut => "logged-out",
        aoc_client::Error::Transport(_) => "transport",
        aoc_client::Error::Status(_) => "status",
        aoc_client::Error::Unclassified(_) => "unknown-response",
        aoc_client::Error::InvalidArgument(_) => "invalid-argument",
    }
}

pub(crate) fn merge(mut a: serde_json::Value, b: serde_json::Value) -> serde_json::Value {
    if let (Some(a), serde_json::Value::Object(b)) = (a.as_object_mut(), b) {
        a.extend(b);
    }
    a
}
