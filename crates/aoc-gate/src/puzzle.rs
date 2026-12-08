//! The puzzle path: rebuild, run, compare, submit, then merge and score.
//! [`Gate::finish_accepted`] finishes an accepted part whose steps after
//! acceptance an earlier pass did not all run, with no request to AoC.

use aoc_client::{Client, Fetch, Verdict as AocVerdict};
use factory_core::{ResultComment, Verdict};
use factory_core::thread::{is_branch, is_hash, is_rig_name, is_verdict_answer};
use serde_json::json;

use crate::state::now;
use crate::{
    Error, Gate, Github, Intake, MAX_WRONG_SUBMISSIONS, MERGE_FAILED, PuzzleJob, PuzzleOutcome, Sandbox, Score,
    ThreadComment,
};

/// The steps after AoC accepts, each noted in the ledger once done, so a
/// retried job finishes what an interrupted one started and repeats nothing.
/// A failed merge is the one step that holds back none after it.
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
        self.check_puzzle_named(client, sandbox, gh, intake, job, &[])
    }

    /// [`Gate::check_puzzle`] for a result that names the lines that printed
    /// its answer (B-66): once AoC accepts it, each other line in `named` is
    /// scored correct without a build, since it printed the answer the gate
    /// checked, and the rest of `job.others` by their own results.
    pub fn check_puzzle_named<F: Fetch>(
        &self,
        client: &Client<F>,
        sandbox: &dyn Sandbox,
        gh: &dyn Github,
        intake: &dyn Intake,
        job: &PuzzleJob,
        named: &[String],
    ) -> Result<PuzzleOutcome, Error> {
        let mut out = PuzzleOutcome::empty();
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
                self.after_accept(sandbox, gh, intake, job, named, &verdict, &mut out)?;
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
                self.after_accept(sandbox, gh, intake, job, named, &v, &mut out)?;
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

    /// The result comment of an accepted part whose steps after acceptance
    /// the ledger does not all mark done: the result from Scott's account on
    /// `comments` that names the commit of the ledger's `accepted` line.
    /// `None` when the part is not accepted, is finished, or the thread holds
    /// no such result. [`Gate::finish_accepted`] finishes it.
    pub fn unfinished_result(&self, day: u8, part: u8, comments: &[ThreadComment]) -> Option<ResultComment> {
        let (d, p) = (day.to_string(), part.to_string());
        let line = self.ledger_find(&["accepted", &d, &p])?;
        let commit = line.get(3)?;
        if self.finished(&d, &p) {
            return None;
        }
        comments
            .iter()
            .filter_map(|c| ResultComment::parse(&c.author, &c.body).ok())
            .find(|r| r.kind == "puzzle" && r.part == Some(part) && &r.commit == commit)
    }

    /// Finishes an accepted part whose steps after acceptance an earlier pass
    /// did not all run (docs/plan.md#gate): posts the verdict if it is
    /// missing, merges, closes the issue and, on part 1, opens part 2,
    /// skipping each step the ledger marks done. It sends nothing to AoC and
    /// starts no container, so the other rigs are not scored. A job whose
    /// commit is not the one the ledger records as accepted is left alone.
    pub fn finish_accepted(&self, gh: &dyn Github, intake: &dyn Intake, job: &PuzzleJob) -> Result<PuzzleOutcome, Error> {
        let mut out = PuzzleOutcome::empty();
        if self.stopped() {
            out.stopped = true;
            return Ok(out);
        }
        let answer = validate(job)?;
        let (day, part) = (job.day.to_string(), job.part.to_string());
        let accepted = self.ledger_find(&["accepted", &day, &part]);
        if accepted.as_ref().and_then(|l| l.get(3)) != Some(&job.result.commit) || self.finished(&day, &part) {
            return Ok(out);
        }
        let v = verdict(job, answer, "accepted", None);
        let posts = !self.ledger_has(&["done", &day, &part, "verdict"]);
        out.merge_failed = self.steps_after_accept(gh, intake, job, &v)?;
        if posts {
            out.verdict = Some(v);
        }
        Ok(out)
    }

    /// Scores the other rigs, then runs the steps after acceptance that the
    /// ledger does not mark done.
    #[allow(clippy::too_many_arguments)]
    fn after_accept(
        &self,
        sandbox: &dyn Sandbox,
        gh: &dyn Github,
        intake: &dyn Intake,
        job: &PuzzleJob,
        named: &[String],
        v: &Verdict,
        out: &mut PuzzleOutcome,
    ) -> Result<(), Error> {
        if self.finished(&job.day.to_string(), &job.part.to_string()) {
            return Ok(());
        }
        let (mut scores, others) = split_named(job, named);
        let rest = PuzzleJob { others, ..job.clone() };
        scores.extend(score_others(sandbox, &rest, v.answer.as_deref().unwrap_or_default()));
        out.scores = scores;
        out.merge_failed = self.steps_after_accept(gh, intake, job, v)?;
        Ok(())
    }

    /// Writes the verdict, merges, closes and runs intake's part 2 path,
    /// skipping any step the ledger says is done. A failed merge holds back
    /// none of the steps after it: the record logs it with the branch and the
    /// error, which names the PR, `merged` stays undone so a later pass
    /// retries it, and the return is `true`.
    fn steps_after_accept(&self, gh: &dyn Github, intake: &dyn Intake, job: &PuzzleJob, v: &Verdict) -> Result<bool, Error> {
        let (day, part) = (job.day.to_string(), job.part.to_string());
        let mut merge_failed = false;
        for step in AFTER_ACCEPT {
            if self.ledger_has(&["done", &day, &part, step]) {
                continue;
            }
            match step {
                "verdict" => gh.post_comment(job.issue, &v.render())?,
                "merged" => {
                    let title = format!("feat(day-{:02}): part {} from {}", job.day, job.part, job.result.rig);
                    if let Err(e) = gh.merge_pr(&job.result.branch, &title) {
                        let answer = v.answer.as_deref().unwrap_or_default();
                        self.record(self.row(job, answer, MERGE_FAILED, json!({ "detail": e.to_string() })))?;
                        merge_failed = true;
                        continue;
                    }
                }
                "closed" => gh.close_issue(job.issue)?,
                _ if job.part == 1 => intake.run_part2(job.day)?,
                _ => {}
            }
            self.note(&["done", &day, &part, step])?;
        }
        Ok(merge_failed)
    }

    /// Whether the ledger marks every step after acceptance done for the part.
    fn finished(&self, day: &str, part: &str) -> bool {
        AFTER_ACCEPT.iter().all(|s| self.ledger_has(&["done", day, part, s]))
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

/// The other lines a result names (B-66), each scored correct once, since it
/// printed the answer the gate checked, and the job's other candidates left
/// to score by their own results. The submitted line is in neither.
pub(crate) fn split_named(job: &PuzzleJob, named: &[String]) -> (Vec<Score>, Vec<crate::Other>) {
    let mut scores: Vec<Score> = Vec::new();
    for rig in named.iter().filter(|r| **r != job.result.rig) {
        if !scores.iter().any(|s| &s.rig == rig) {
            scores.push(Score { rig: rig.clone(), correct: true });
        }
    }
    let others = job.others.iter().filter(|o| !named.contains(&o.rig)).cloned().collect();
    (scores, others)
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

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use factory_core::SCOTT_ACCOUNT;

    use super::*;
    use crate::{LEDGER_FILE, MERGE_FAILED, RECORD_FILE};

    const BASE: &str = "0123456789abcdef0123456789abcdef01234567";
    const C1: &str = "89abcdef0123456789abcdef0123456789abcdef";
    const C2: &str = "1111111111111111111111111111111111111111";
    const BRANCH: &str = "solve/day-07-part-1-rig-a-i12-r1";
    const PR: &str = "https://github.com/scottrfrancis/agent-factory-data/pull/9";

    static N: AtomicUsize = AtomicUsize::new(0);

    #[derive(Default)]
    struct FakeGithub {
        calls: RefCell<Vec<String>>,
        merge_fails: bool,
    }

    impl Github for FakeGithub {
        fn post_comment(&self, issue: u64, _body: &str) -> Result<(), Error> {
            self.calls.borrow_mut().push(format!("comment {issue}"));
            Ok(())
        }
        fn merge_pr(&self, branch: &str, _title: &str) -> Result<(), Error> {
            self.calls.borrow_mut().push(format!("merge {branch}"));
            if self.merge_fails { Err(Error::Host(format!("gh pr merge {PR} failed"))) } else { Ok(()) }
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

    fn result(rig: &str, branch: &str, commit: &str) -> ResultComment {
        ResultComment {
            kind: "puzzle".into(),
            part: Some(1),
            rig: rig.into(),
            branch: branch.into(),
            base: BASE.into(),
            commit: commit.into(),
            answer: Some("42".into()),
            tests: None,
        }
    }

    fn comment(author: &str, r: &ResultComment) -> ThreadComment {
        ThreadComment { author: author.into(), body: r.render() }
    }

    fn job(commit: &str) -> PuzzleJob {
        PuzzleJob {
            issue: 12,
            day: 7,
            part: 1,
            result: result("rig-a", BRANCH, commit),
            input: String::new(),
            limit: Duration::from_secs(60),
            others: Vec::new(),
        }
    }

    /// A gate whose ledger holds `lines`.
    fn gate(lines: &[&str]) -> (Gate, PathBuf) {
        let dir = std::env::temp_dir().join(format!("aoc-gate-finish-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
        fs::write(dir.join(LEDGER_FILE), text).unwrap();
        (Gate::new(dir.clone()), dir)
    }

    fn ledger(dir: &PathBuf) -> Vec<String> {
        fs::read_to_string(dir.join(LEDGER_FILE)).unwrap_or_default().lines().map(String::from).collect()
    }

    #[test]
    fn the_unfinished_result_is_the_one_from_scott_that_names_the_accepted_commit() {
        let accepted = format!("accepted 7 1 {C1} 42");
        let (gate, _dir) = gate(&[&accepted, "done 7 1 verdict"]);
        let thread = [
            comment(SCOTT_ACCOUNT, &result("rig-b", "solve/day-07-part-1-rig-b-i12-r1", C2)),
            comment("someone-else", &result("rig-a", "solve/forged", C1)),
            comment(SCOTT_ACCOUNT, &result("rig-a", BRANCH, C1)),
        ];
        let r = gate.unfinished_result(7, 1, &thread).expect("the accepted commit's result");
        assert_eq!((r.rig.as_str(), r.branch.as_str(), r.commit.as_str()), ("rig-a", BRANCH, C1));
        assert!(gate.unfinished_result(7, 2, &thread).is_none(), "part 2 is not accepted");
    }

    #[test]
    fn a_finished_part_an_unaccepted_part_and_a_thread_without_the_commit_have_no_unfinished_result() {
        let thread = [comment(SCOTT_ACCOUNT, &result("rig-a", BRANCH, C1))];
        let accepted = format!("accepted 7 1 {C1} 42");
        let finished = ["done 7 1 verdict", "done 7 1 merged", "done 7 1 closed", "done 7 1 part2"];
        let (done, _dir) = gate(&[&[accepted.as_str()][..], &finished[..]].concat());
        assert!(done.unfinished_result(7, 1, &thread).is_none(), "every step done");
        let (none, _dir) = gate(&[]);
        assert!(none.unfinished_result(7, 1, &thread).is_none(), "not accepted");
        let other = format!("accepted 7 1 {C2} 42");
        let (elsewhere, _dir) = gate(&[&other]);
        assert!(elsewhere.unfinished_result(7, 1, &thread).is_none(), "no result names the accepted commit");
    }

    #[test]
    fn finishing_posts_a_missing_verdict_and_runs_every_step_after_it() {
        let accepted = format!("accepted 7 1 {C1} 42");
        let (gate, dir) = gate(&[&accepted]);
        let (gh, intake) = (FakeGithub::default(), FakeIntake::default());
        let out = gate.finish_accepted(&gh, &intake, &job(C1)).unwrap();
        assert!(!out.merge_failed && !out.submitted);
        assert_eq!(out.verdict.map(|v| (v.result, v.commit)), Some(("accepted".to_string(), C1.to_string())));
        assert_eq!(*gh.calls.borrow(), vec!["comment 12".to_string(), format!("merge {BRANCH}"), "close 12".into()]);
        assert_eq!(*intake.days.borrow(), vec![7]);
        for step in ["verdict", "merged", "closed", "part2"] {
            assert!(ledger(&dir).contains(&format!("done 7 1 {step}")), "{step}: {:?}", ledger(&dir));
        }
    }

    #[test]
    fn a_failed_merge_is_logged_with_the_branch_and_the_pr_and_the_steps_after_it_still_run() {
        let accepted = format!("accepted 7 1 {C1} 42");
        let (gate, dir) = gate(&[&accepted, "done 7 1 verdict"]);
        let gh = FakeGithub { merge_fails: true, ..FakeGithub::default() };
        let intake = FakeIntake::default();
        let out = gate.finish_accepted(&gh, &intake, &job(C1)).unwrap();
        assert!(out.merge_failed);
        assert!(out.verdict.is_none(), "the verdict was posted already");
        assert_eq!(*gh.calls.borrow(), vec![format!("merge {BRANCH}"), "close 12".into()]);
        assert_eq!(*intake.days.borrow(), vec![7]);
        assert!(!ledger(&dir).contains(&"done 7 1 merged".to_string()), "{:?}", ledger(&dir));

        let record = fs::read_to_string(dir.join(RECORD_FILE)).unwrap_or_default();
        let rows: Vec<serde_json::Value> = record.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(rows.len(), 1, "{record}");
        assert_eq!(rows[0]["result"], MERGE_FAILED);
        assert_eq!(rows[0]["branch"], BRANCH);
        assert_eq!(rows[0]["issue"], 12);
        assert!(rows[0]["detail"].as_str().unwrap_or_default().contains(PR), "{record}");
    }

    #[test]
    fn finishing_leaves_a_result_on_another_commit_alone() {
        let accepted = format!("accepted 7 1 {C1} 42");
        let (gate, dir) = gate(&[&accepted, "done 7 1 verdict"]);
        let before = ledger(&dir);
        let (gh, intake) = (FakeGithub::default(), FakeIntake::default());
        let out = gate.finish_accepted(&gh, &intake, &job(C2)).unwrap();
        assert!(!out.merge_failed);
        assert!(gh.calls.borrow().is_empty() && intake.days.borrow().is_empty());
        assert_eq!(ledger(&dir), before);
    }

    #[test]
    fn the_other_named_lines_score_correct_without_a_build_and_leave_the_rest_to_their_own_results() {
        let mut j = job(C1);
        j.others = vec![
            crate::Other { rig: "rig-b".into(), commit: C2.into() },
            crate::Other { rig: "rig-c".into(), commit: C2.into() },
        ];
        let named = ["rig-a".to_string(), "rig-b".to_string(), "rig-d".to_string()];
        let (scored, others) = split_named(&j, &named);
        assert_eq!(
            scored,
            vec![Score { rig: "rig-b".into(), correct: true }, Score { rig: "rig-d".into(), correct: true }],
            "the submitted line is not scored, and each other named line once"
        );
        assert_eq!(others, vec![crate::Other { rig: "rig-c".into(), commit: C2.into() }]);
        let (scored, others) = split_named(&j, &[]);
        assert!(scored.is_empty());
        assert_eq!(others, j.others, "a result without rigs: scores the others by their own results");
    }

    /// A sandbox whose every binary prints `print`, keeping each build as `<rig> <commit>`.
    struct FakeSandbox {
        print: String,
        builds: RefCell<Vec<String>>,
    }

    impl Sandbox for FakeSandbox {
        fn build(&self, commit: &str, rig: &str) -> Result<f64, Error> {
            self.builds.borrow_mut().push(format!("{rig} {commit}"));
            Ok(0.0)
        }
        fn run(&self, _commit: &str, _rig: &str, _input: &str, _limit: Duration) -> Result<crate::RunOutput, Error> {
            Ok(crate::RunOutput { stdout: self.print.clone(), seconds: 0.0 })
        }
    }

    #[test]
    fn after_acceptance_a_named_line_is_scored_once_and_its_own_older_result_is_not_rebuilt() {
        // rig-b printed 42 beside rig-a, and has an older result of its own on the thread.
        let (gate, _dir) = gate(&[]);
        let mut j = job(C1);
        j.others = vec![
            crate::Other { rig: "rig-b".into(), commit: C2.into() },
            crate::Other { rig: "rig-c".into(), commit: C2.into() },
        ];
        let named = ["rig-a".to_string(), "rig-b".to_string()];
        let sandbox = FakeSandbox { print: "42\n".into(), builds: RefCell::default() };
        let (gh, intake) = (FakeGithub::default(), FakeIntake::default());
        let mut out = PuzzleOutcome::empty();
        gate.after_accept(&sandbox, &gh, &intake, &j, &named, &verdict(&j, "42", "accepted", None), &mut out).unwrap();
        assert_eq!(out.scores, vec![Score { rig: "rig-b".into(), correct: true }, Score { rig: "rig-c".into(), correct: true }]);
        assert_eq!(*sandbox.builds.borrow(), vec![format!("rig-c {C2}")], "only the line the comment does not name is built");
    }

    #[test]
    fn merge_failed_is_never_a_verdict_word() {
        assert!(!factory_core::thread::VERDICT_RESULTS.contains(&MERGE_FAILED));
        let v = Verdict { commit: C1.into(), answer: Some("42".into()), result: MERGE_FAILED.into(), wait_seconds: None };
        assert!(Verdict::parse(factory_core::HASAMI_ACCOUNT, &v.render()).is_err());
    }
}
