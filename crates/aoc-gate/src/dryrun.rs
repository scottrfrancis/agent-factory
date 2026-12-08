//! The dry run's verdict (docs/plan.md#dry-run): rebuild and run as for any
//! puzzle, then compare with the known answer from `answers.json` in place of
//! submitting. Nothing goes to AoC.
//!
//! A dry run keeps its own ledger facts (`dry-accepted`, `dry-done`), so it
//! never blocks or counts toward the live part of the same day: no wrong
//! submission, no line stop, no star. Every row it adds to `gate.jsonl`
//! carries `"dry_run": true` and the year.

use std::cmp::Ordering;

use aoc_client::{Client, Fetch};
use factory_core::Verdict;
use factory_core::thread::{is_branch, is_hash, is_rig_name, is_verdict_answer};
use serde_json::json;

use crate::puzzle::{merge, score_others, split_named, verdict};
use crate::{DryRunJob, Error, Gate, Github, PuzzleJob, PuzzleOutcome, Sandbox};

/// The dry run's steps after a known-answer match, each noted once done.
const AFTER_ACCEPT: [&str; 4] = ["verdict", "merged", "closed", "part2"];

/// Intake's dry-run part 2 path: opens the part 2 issue from `puzzle.md`.
pub trait DryRunIntake {
    fn run_part2(&self, year: u16, day: u8) -> Result<(), Error>;
}

/// Reads one part's known answer from `answers.json`, an object
/// `{"part1": "<answer>", "part2": "<answer>"}` of strings.
pub fn known_answer(json: &str, part: u8) -> Result<String, Error> {
    let bad = |why: &str| Error::Invalid(format!("answers.json: {why}"));
    if !(1..=2).contains(&part) {
        return Err(bad("part is not 1 or 2"));
    }
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| bad("not JSON"))?;
    let obj = v.as_object().ok_or_else(|| bad("not an object"))?;
    let a = obj
        .get(&format!("part{part}"))
        .ok_or_else(|| bad("no answer for the part"))?
        .as_str()
        .ok_or_else(|| bad("the answer is not a string"))?;
    if is_verdict_answer(a) { Ok(a.to_string()) } else { Err(bad("not an answer")) }
}

/// The verdict word for `answer` against the known answer: `accepted` when
/// equal, `too-high` or `too-low` when both are decimal integers, else `wrong`.
pub fn judge(answer: &str, known: &str) -> &'static str {
    if answer == known {
        return "accepted";
    }
    match compare_integers(answer, known) {
        Some(Ordering::Greater) => "too-high",
        Some(Ordering::Less) => "too-low",
        // Equal in value but not in text, such as `007` and `7`: not the answer.
        Some(Ordering::Equal) => "wrong",
        None => "wrong",
    }
}

/// Compares two decimal integers of any length by sign, length and digits.
/// `None` when either is not one.
fn compare_integers(a: &str, b: &str) -> Option<Ordering> {
    let (neg_a, mag_a) = split_integer(a)?;
    let (neg_b, mag_b) = split_integer(b)?;
    let zero_a = mag_a == "0";
    let zero_b = mag_b == "0";
    let neg_a = neg_a && !zero_a;
    let neg_b = neg_b && !zero_b;
    let by_magnitude = mag_a.len().cmp(&mag_b.len()).then_with(|| mag_a.cmp(mag_b));
    Some(match (neg_a, neg_b) {
        (false, true) => Ordering::Greater,
        (true, false) => Ordering::Less,
        (false, false) => by_magnitude,
        (true, true) => by_magnitude.reverse(),
    })
}

/// The sign and the digits without leading zeros (`"0"` for zero).
fn split_integer(s: &str) -> Option<(bool, &str)> {
    let (neg, digits) = match s.strip_prefix('-') {
        Some(d) => (true, d),
        None => (false, s),
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let trimmed = digits.trim_start_matches('0');
    Some((neg, if trimmed.is_empty() { "0" } else { trimmed }))
}

impl Gate {
    /// Checks one dry-run result: rebuild, run, compare with the known
    /// answer, and after a match merge, close, score the other rigs and, for
    /// part 1, open part 2 through the dry-run intake. The client is never
    /// used; it is taken so a caller cannot tell a dry run by its seams.
    pub fn check_dry_run<F: Fetch>(
        &self,
        client: &Client<F>,
        sandbox: &dyn Sandbox,
        gh: &dyn Github,
        intake: &dyn DryRunIntake,
        dry: &DryRunJob,
    ) -> Result<PuzzleOutcome, Error> {
        self.check_dry_run_named(client, sandbox, gh, intake, dry, &[])
    }

    /// [`Gate::check_dry_run`] for a result that names the lines that
    /// printed its answer (B-66): after a match each other named line is
    /// scored correct without a build, as on a live part.
    pub fn check_dry_run_named<F: Fetch>(
        &self,
        _client: &Client<F>,
        sandbox: &dyn Sandbox,
        gh: &dyn Github,
        intake: &dyn DryRunIntake,
        dry: &DryRunJob,
        named: &[String],
    ) -> Result<PuzzleOutcome, Error> {
        let mut out = PuzzleOutcome::empty();
        if self.stopped() {
            out.stopped = true;
            return Ok(out);
        }
        let answer = validate(dry)?;
        let job = &dry.job;
        let (year, day, part) = (dry.year.to_string(), job.day.to_string(), job.part.to_string());
        let commit = job.result.commit.as_str();
        let rig = job.result.rig.as_str();

        if let Some(line) = self.ledger_find(&["dry-accepted", &year, &day, &part]) {
            if line.get(4).map(String::as_str) == Some(commit) {
                let v = verdict(job, answer, "accepted", None);
                out.scores = self.dry_after_accept(sandbox, gh, intake, dry, named, &v)?;
            }
            return Ok(out);
        }

        out.build_seconds = match sandbox.build(commit, rig) {
            Ok(s) => s,
            Err(Error::Build(why)) => {
                let v = verdict(job, answer, "build-failed", None);
                self.dry_post(gh, dry, &v, json!({ "detail": why }))?;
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
        let times = |detail: &str| {
            json!({ "build_seconds": out.build_seconds, "run_seconds": out.run_seconds, "detail": detail })
        };
        if printed.as_deref().map(str::trim) != Some(answer) {
            let detail = if printed.is_some() { "different output" } else { "timed out" };
            let v = verdict(job, answer, "mismatch", None);
            self.dry_post(gh, dry, &v, times(detail))?;
            out.verdict = Some(v);
            return Ok(out);
        }

        let word = judge(answer, &dry.known);
        let v = verdict(job, answer, word, None);
        if word == "accepted" {
            self.note(&["dry-accepted", &year, &day, &part, commit])?;
            out.scores = self.dry_after_accept(sandbox, gh, intake, dry, named, &v)?;
            let scores: Vec<_> = out.scores.iter().map(|s| json!({ "rig": s.rig, "correct": s.correct })).collect();
            self.dry_record(dry, answer, word, merge(times("known answer"), json!({ "scores": scores })))?;
        } else {
            self.dry_post(gh, dry, &v, times("known answer"))?;
        }
        out.verdict = Some(v);
        Ok(out)
    }

    /// The steps after a match, each skipped when the ledger says it is done.
    fn dry_after_accept(
        &self,
        sandbox: &dyn Sandbox,
        gh: &dyn Github,
        intake: &dyn DryRunIntake,
        dry: &DryRunJob,
        named: &[String],
        v: &Verdict,
    ) -> Result<Vec<crate::Score>, Error> {
        let job = &dry.job;
        let (year, day, part) = (dry.year.to_string(), job.day.to_string(), job.part.to_string());
        let done = |step: &str| self.ledger_has(&["dry-done", &year, &day, &part, step]);
        if AFTER_ACCEPT.iter().all(|s| done(s)) {
            return Ok(Vec::new());
        }
        let (mut scores, others) = split_named(job, named);
        scores.extend(score_others(sandbox, &PuzzleJob { others, ..job.clone() }, &dry.known));
        for step in AFTER_ACCEPT {
            if done(step) {
                continue;
            }
            match step {
                "verdict" => gh.post_comment(job.issue, &v.render())?,
                "merged" => gh.merge_pr(
                    &job.result.branch,
                    &format!("feat(dryrun-{}-day-{:02}): part {} from {}", dry.year, job.day, job.part, job.result.rig),
                )?,
                "closed" => gh.close_issue(job.issue)?,
                _ if job.part == 1 => intake.run_part2(dry.year, job.day)?,
                _ => {}
            }
            self.note(&["dry-done", &year, &day, &part, step])?;
        }
        Ok(scores)
    }

    fn dry_post(&self, gh: &dyn Github, dry: &DryRunJob, v: &Verdict, detail: serde_json::Value) -> Result<(), Error> {
        gh.post_comment(dry.job.issue, &v.render())?;
        self.dry_record(dry, v.answer.as_deref().unwrap_or_default(), &v.result, detail)
    }

    fn dry_record(&self, dry: &DryRunJob, answer: &str, result: &str, detail: serde_json::Value) -> Result<(), Error> {
        let job = &dry.job;
        let row = json!({
            "kind": "puzzle",
            "issue": job.issue,
            "year": dry.year,
            "day": job.day,
            "part": job.part,
            "rig": job.result.rig,
            "branch": job.result.branch,
            "commit": job.result.commit,
            "answer": answer,
            "result": result,
        });
        // The flag goes last so no detail can overwrite it.
        self.record(merge(merge(row, detail), json!({ "dry_run": true })))
    }
}

/// Checks every field the gate passes on, and returns the answer. A dry
/// run's answer may be a negative whole number, which only a verdict carries.
fn validate(dry: &DryRunJob) -> Result<&str, Error> {
    let job = &dry.job;
    let r = &job.result;
    let bad = |what: &str| Err(Error::Invalid(what.to_string()));
    if !(2015..=2025).contains(&dry.year) {
        return bad("year");
    }
    if r.kind != "puzzle" {
        return bad("not a puzzle result");
    }
    if !(1..=25).contains(&job.day) || !(1..=2).contains(&job.part) || r.part != Some(job.part) {
        return bad("day or part");
    }
    if !is_rig_name(&r.rig) || !is_branch(&r.branch) || !is_hash(&r.base) || !is_hash(&r.commit) {
        return bad("rig, branch or hash");
    }
    if !is_verdict_answer(&dry.known) {
        return bad("known answer fails its pattern");
    }
    match r.answer.as_deref() {
        Some(a) if is_verdict_answer(a) => Ok(a),
        _ => bad("answer fails its pattern"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_same_text_is_accepted_and_numbers_compare_by_value() {
        assert_eq!(judge("007", "7"), "wrong");
        assert_eq!(judge("-0", "0"), "wrong");
        assert_eq!(judge("-0", "1"), "too-low");
        assert_eq!(judge("010", "9"), "too-high");
    }

    use std::cell::RefCell;
    use std::time::Duration;

    use factory_core::ResultComment;

    use crate::{Other, RunOutput, Score};

    const C1: &str = "89abcdef0123456789abcdef0123456789abcdef";
    const C2: &str = "1111111111111111111111111111111111111111";

    /// Fakes of the seams, keeping each call: every binary prints 42.
    #[derive(Default)]
    struct Fakes {
        calls: RefCell<Vec<String>>,
    }

    impl Sandbox for Fakes {
        fn build(&self, commit: &str, rig: &str) -> Result<f64, Error> {
            self.calls.borrow_mut().push(format!("build {rig} {commit}"));
            Ok(0.0)
        }
        fn run(&self, _commit: &str, _rig: &str, _input: &str, _limit: Duration) -> Result<RunOutput, Error> {
            Ok(RunOutput { stdout: "42\n".into(), seconds: 0.0 })
        }
    }

    impl Github for Fakes {
        fn post_comment(&self, issue: u64, _body: &str) -> Result<(), Error> {
            self.calls.borrow_mut().push(format!("comment {issue}"));
            Ok(())
        }
        fn merge_pr(&self, branch: &str, _title: &str) -> Result<(), Error> {
            self.calls.borrow_mut().push(format!("merge {branch}"));
            Ok(())
        }
        fn close_issue(&self, issue: u64) -> Result<(), Error> {
            self.calls.borrow_mut().push(format!("close {issue}"));
            Ok(())
        }
        fn open_issue(&self, title: &str, _body: &str) -> Result<(), Error> {
            self.calls.borrow_mut().push(format!("open {title}"));
            Ok(())
        }
    }

    impl DryRunIntake for Fakes {
        fn run_part2(&self, year: u16, day: u8) -> Result<(), Error> {
            self.calls.borrow_mut().push(format!("part2 {year} {day}"));
            Ok(())
        }
    }

    #[test]
    fn after_a_dry_runs_match_a_named_line_is_scored_once_and_its_own_older_result_is_not_rebuilt() {
        let dir = std::env::temp_dir().join(format!("aoc-gate-dry-named-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let gate = Gate::new(dir);
        let result = ResultComment {
            kind: "puzzle".into(),
            part: Some(1),
            rig: "rig-a".into(),
            branch: "solve/day-07-part-1-rig-a-i12-r1".into(),
            base: C2.into(),
            commit: C1.into(),
            answer: Some("42".into()),
            tests: None,
        };
        let job = PuzzleJob {
            issue: 12,
            day: 7,
            part: 1,
            result,
            input: String::new(),
            limit: Duration::from_secs(60),
            others: vec![Other { rig: "rig-b".into(), commit: C2.into() }, Other { rig: "rig-c".into(), commit: C2.into() }],
        };
        let dry = DryRunJob { job, year: 2025, known: "42".into() };
        let fakes = Fakes::default();
        let named = ["rig-a".to_string(), "rig-b".to_string()];
        let v = verdict(&dry.job, "42", "accepted", None);
        let scores = gate.dry_after_accept(&fakes, &fakes, &fakes, &dry, &named, &v).unwrap();
        assert_eq!(scores, vec![Score { rig: "rig-b".into(), correct: true }, Score { rig: "rig-c".into(), correct: true }]);
        let builds: Vec<String> = fakes.calls.borrow().iter().filter(|c| c.starts_with("build ")).cloned().collect();
        assert_eq!(builds, vec![format!("build rig-c {C2}")], "only the line the comment does not name is built");
    }

    #[test]
    fn a_negative_known_answer_reads_back() {
        assert_eq!(known_answer("{\"part1\": \"-3\"}", 1).unwrap(), "-3");
        assert!(known_answer("{\"part1\": \"--3\"}", 1).is_err());
        assert!(known_answer("{\"part1\": 42}", 1).is_err());
    }
}
