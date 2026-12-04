//! The build path (docs/plan.md#how-a-build-issue-runs): which build issue
//! runs next, the red check on the base commit, the check that the solver
//! left the acceptance tests alone, the rerun cap and the `STOP` file.

use std::fs;
use std::io::{self, Write};
use std::path::Path;

use factory_core::thread::is_test_path;
use factory_core::{BuildIssue, HASAMI_ACCOUNT, ResultComment, SCOTT_ACCOUNT, Verdict};

use crate::Error;

/// Appends both streams of one cargo run to the run's log file, creating it
/// when missing. Standard output comes first, because `cargo test` prints a
/// failing test's message there, then standard error, where the compiler's
/// errors go. Both are written byte for byte, and earlier content is kept.
pub fn append_cargo_output(log: &Path, stdout: &[u8], stderr: &[u8]) -> Result<(), Error> {
    let context = || format!("cargo log {}", log.display());
    let mut f = fs::OpenOptions::new().create(true).append(true).open(log).map_err(|e| Error::io(context(), e))?;
    let mut record = Vec::with_capacity(stdout.len() + stderr.len());
    record.extend_from_slice(stdout);
    record.extend_from_slice(stderr);
    f.write_all(&record).map_err(|e| Error::io(context(), e))?;
    f.flush().map_err(|e| Error::io(context(), e))
}

/// Runs a build's acceptance tests at a commit.
pub trait TestExecutor {
    /// Do the acceptance tests pass at `commit`?
    fn passes(&self, commit: &str, tests: &[String]) -> Result<bool, Error>;
}

fn check_test_paths(tests: &[String]) -> Result<(), Error> {
    if tests.is_empty() {
        return Err(Error::NoTests);
    }
    match tests.iter().find(|t| !is_test_path(t)) {
        Some(bad) => Err(Error::TestPath(bad.clone())),
        None => Ok(()),
    }
}

/// `Ok` only when the acceptance tests fail on `base`. Tests that pass are
/// [`Error::NotRed`]; an executor failure, no tests or a path that is not an
/// acceptance test path is some other error, never red.
pub fn verify_red<E: TestExecutor + ?Sized>(exec: &E, base: &str, tests: &[String]) -> Result<(), Error> {
    check_test_paths(tests)?;
    if exec.passes(base, tests)? { Err(Error::NotRed) } else { Ok(()) }
}

/// True when every test path holds the same bytes under both roots. A file
/// missing from either tree is a change.
pub fn tests_unchanged(base_root: &Path, work_root: &Path, tests: &[String]) -> Result<bool, Error> {
    check_test_paths(tests)?;
    let read = |root: &Path, rel: &str| -> Result<Option<Vec<u8>>, Error> {
        let path = root.join(rel);
        match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(Error::io(path.display(), e)),
            // A symlink in place of the test is a change, whatever it points at.
            Ok(m) if !m.file_type().is_file() => return Ok(None),
            Ok(_) => {}
        }
        fs::read(&path).map(Some).map_err(|e| Error::io(path.display(), e))
    };
    for t in tests {
        match (read(base_root, t)?, read(work_root, t)?) {
            (Some(a), Some(b)) if a == b => {}
            _ => return Ok(false),
        }
    }
    Ok(true)
}

/// True unless `stop_dir/STOP` exists.
pub fn may_start_run(stop_dir: &Path) -> bool {
    !poller::stop_requested(stop_dir)
}

/// What to do after a failed rerun.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rerun {
    Again,
    StopLine,
}

/// The most reruns of a build issue that may fail before the line stops.
pub const MAX_FAILED_RERUNS: u32 = 3;

/// `Again` below three failed reruns, `StopLine` from three.
pub fn rerun_decision(failed_reruns: u32) -> Rerun {
    if failed_reruns < MAX_FAILED_RERUNS { Rerun::Again } else { Rerun::StopLine }
}

/// One build issue as `gh` lists it, with its comments in thread order.
#[derive(Debug, Clone)]
pub struct IssueView {
    pub number: u64,
    pub title: String,
    pub open: bool,
    pub author: String,
    pub body: String,
    pub comments: Vec<poller::Comment>,
}

/// The controller's next step on the build issues.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildAction {
    /// Nothing to run.
    Idle,
    /// hasami owes a verdict or a merge on this build.
    Wait { id: String },
    /// Too many failed verdicts: stop the line.
    Stop { id: String, reason: String },
    /// Run this build; `attempt` starts at 1, and `verdict` is the last
    /// failing verdict, for the solver's prompt.
    Run { issue: u64, id: String, title: String, spec: String, attempt: u32, verdict: Option<String> },
}

/// Verdict words that fail a build result.
const BUILD_FAILURES: &[&str] = &["mismatch", "build-failed", "tests-failed", "not-red", "out-of-scope"];

enum Event {
    Result(ResultComment),
    Verdict(Verdict),
}

struct Build {
    view: IssueView,
    issue: BuildIssue,
    events: Vec<Event>,
}

impl Build {
    fn waiting_on_gate(&self) -> bool {
        matches!(self.events.last(), Some(Event::Result(_)))
    }
    fn last_verdict(&self) -> Option<&str> {
        match self.events.last() {
            Some(Event::Verdict(v)) => Some(&v.result),
            _ => None,
        }
    }
    fn failures(&self) -> Vec<&str> {
        self.events
            .iter()
            .filter_map(|e| match e {
                Event::Verdict(v) if BUILD_FAILURES.contains(&v.result.as_str()) => Some(v.result.as_str()),
                _ => None,
            })
            .collect()
    }
}

/// The thread's build results from Scott's account, and hasami's verdicts on
/// the result just before each. Anything else is ignored (data-diode list
/// control).
fn events(comments: &[poller::Comment]) -> Vec<Event> {
    let mut out: Vec<Event> = Vec::new();
    for c in comments {
        if let Ok(r) = ResultComment::parse(&c.author, &c.body) {
            if r.kind == "build" {
                out.push(Event::Result(r));
            }
        } else if let Ok(v) = Verdict::parse(&c.author, &c.body) {
            let answers_last = matches!(out.last(), Some(Event::Result(r)) if r.commit == v.commit);
            let known = v.result == "accepted" || BUILD_FAILURES.contains(&v.result.as_str());
            if answers_last && known {
                out.push(Event::Verdict(v));
            }
        }
    }
    out
}

/// One build at a time, in id order, once its dependencies have merged.
pub fn next_build_action(issues: &[IssueView]) -> BuildAction {
    debug_assert!(SCOTT_ACCOUNT != HASAMI_ACCOUNT);
    let mut builds: Vec<Build> = issues
        .iter()
        .filter_map(|v| {
            let issue = BuildIssue::parse(&v.author, &v.body).ok()?;
            Some(Build { events: events(&v.comments), view: v.clone(), issue })
        })
        .collect();
    builds.sort_by(|a, b| a.issue.id.cmp(&b.issue.id));
    let done: Vec<&str> = builds
        .iter()
        .filter(|b| !b.view.open && b.last_verdict() == Some("accepted"))
        .map(|b| b.issue.id.as_str())
        .collect();
    if let Some(b) = builds
        .iter()
        .find(|b| b.view.open && (b.waiting_on_gate() || b.last_verdict() == Some("accepted")))
    {
        return BuildAction::Wait { id: b.issue.id.clone() };
    }
    for b in &builds {
        if !b.view.open || !b.issue.depends_on.iter().all(|d| done.contains(&d.as_str())) {
            continue;
        }
        let failures = b.failures();
        let n = failures.len() as u32;
        if n > 0 && rerun_decision(n - 1) == Rerun::StopLine {
            return BuildAction::Stop {
                id: b.issue.id.clone(),
                reason: format!("{n} failed verdicts"),
            };
        }
        return BuildAction::Run {
            issue: b.view.number,
            id: b.issue.id.clone(),
            title: b.view.title.clone(),
            spec: b.issue.spec.clone(),
            attempt: n + 1,
            verdict: failures.last().map(|s| s.to_string()),
        };
    }
    BuildAction::Idle
}

#[cfg(test)]
mod tests {
    use super::*;

    const H1: &str = "0123456789abcdef0123456789abcdef01234567";
    const H2: &str = "89abcdef0123456789abcdef0123456789abcdef";

    fn issue(number: u64, id: &str, deps: &str, open: bool, comments: Vec<(&str, String)>) -> IssueView {
        IssueView {
            number,
            title: format!("{id}: thing"),
            open,
            author: SCOTT_ACCOUNT.into(),
            body: format!("factory-build v1\nid: {id}\nspec: docs/plan.md#x\ndepends-on: {deps}"),
            comments: comments
                .into_iter()
                .enumerate()
                .map(|(i, (a, b))| poller::Comment { id: i as u64 + 1, author: a.into(), body: b })
                .collect(),
        }
    }

    fn result(commit: &str) -> (&'static str, String) {
        let r = ResultComment {
            kind: "build".into(),
            part: None,
            rig: "rig-a".into(),
            branch: "build/B-05-1".into(),
            base: H1.into(),
            commit: commit.into(),
            answer: None,
            tests: Some("crates/x/tests/a.rs".into()),
        };
        (SCOTT_ACCOUNT, r.render())
    }

    fn verdict(commit: &str, word: &str) -> (&'static str, String) {
        let v = Verdict { commit: commit.into(), answer: None, result: word.into(), wait_seconds: None };
        (HASAMI_ACCOUNT, v.render())
    }

    #[test]
    fn the_first_open_build_whose_dependencies_merged_runs() {
        let issues = vec![
            issue(2, "B-02", "B-01", true, vec![]),
            issue(1, "B-01", "none", false, vec![result(H1), verdict(H1, "accepted")]),
            issue(3, "B-03", "B-04", true, vec![]),
        ];
        assert!(matches!(next_build_action(&issues), BuildAction::Run { issue: 2, attempt: 1, .. }));
    }

    #[test]
    fn a_result_without_a_verdict_waits() {
        let issues = vec![issue(1, "B-01", "none", true, vec![result(H1)])];
        assert_eq!(next_build_action(&issues), BuildAction::Wait { id: "B-01".into() });
    }

    #[test]
    fn a_rejected_build_reruns_with_its_verdict_and_stops_after_three_failed_reruns() {
        let mut c = vec![result(H1), verdict(H1, "tests-failed")];
        let issues = vec![issue(1, "B-01", "none", true, c.clone())];
        assert_eq!(
            next_build_action(&issues),
            BuildAction::Run {
                issue: 1,
                id: "B-01".into(),
                title: "B-01: thing".into(),
                spec: "docs/plan.md#x".into(),
                attempt: 2,
                verdict: Some("tests-failed".into()),
            }
        );
        for _ in 0..3 {
            c.push(result(H2));
            c.push(verdict(H2, "mismatch"));
        }
        let issues = vec![issue(1, "B-01", "none", true, c)];
        assert!(matches!(next_build_action(&issues), BuildAction::Stop { .. }));
    }

    #[test]
    fn comments_from_other_accounts_and_verdicts_on_other_commits_are_ignored() {
        let (_, body) = verdict(H1, "tests-failed");
        let issues = vec![issue(
            1,
            "B-01",
            "none",
            true,
            vec![("mallory", result(H1).1), result(H1), verdict(H2, "accepted"), ("mallory", body)],
        )];
        assert_eq!(next_build_action(&issues), BuildAction::Wait { id: "B-01".into() });
    }

    #[test]
    fn an_issue_from_another_account_is_not_a_build() {
        let mut i = issue(1, "B-01", "none", true, vec![]);
        i.author = "mallory".into();
        assert_eq!(next_build_action(&[i]), BuildAction::Idle);
    }

    #[test]
    fn a_symlinked_test_is_a_change() {
        let root = std::env::temp_dir().join(format!("b05-unit-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (base, work) = (root.join("base"), root.join("work"));
        for r in [&base, &work] {
            fs::create_dir_all(r.join("crates/x/tests")).unwrap();
        }
        fs::write(base.join("crates/x/tests/a.rs"), "t").unwrap();
        std::os::unix::fs::symlink(base.join("crates/x/tests/a.rs"), work.join("crates/x/tests/a.rs")).unwrap();
        let tests = vec!["crates/x/tests/a.rs".to_string()];
        assert!(!tests_unchanged(&base, &work, &tests).unwrap());
        assert!(tests_unchanged(&base, &work, &["../a.rs".to_string()]).is_err());
        let _ = fs::remove_dir_all(&root);
    }
}
