//! Acceptance tests for B-22: the controller's retries (docs/plan.md#controller). Standard
//! library only, plus the workspace crates `factory-core` and `poller`.
//!
//! The spec names no Rust items, so these tests fix the new public API of the `controller` crate
//! (all re-exported at the crate root):
//!
//! * `controller::Remote`, trait, object safe: `fn remote_head(&self, branch: &str) ->
//!   Result<Option<String>, Error>` (the commit `origin` holds on the branch, `None` when the
//!   branch is absent) and `fn push(&self, branch: &str, commit: &str, lease: Option<&str>) ->
//!   Result<(), Error>` (`lease` is the head the push expects `origin` to hold; `None` means the
//!   branch must be new; a push whose lease does not match is an `Err`).
//! * `controller::Pushed`: `New`, `Replaced`; `Debug + PartialEq`.
//! * `controller::push_branch(remote: &R, branch: &str, commit: &str) -> Result<Pushed, Error>`:
//!   reads the head with `remote_head` just before pushing. An absent branch is pushed with no
//!   lease (`New`). A branch that holds an earlier commit is replaced with the lease naming
//!   that head (`Replaced`). A failed push, a failed lease included, is an `Err`, which the
//!   caller counts as a local failure.
//! * `controller::push_command(branch: &str, commit: &str, lease: Option<&str>) -> Vec<String>`:
//!   the argv of the real push, `git` first. With a lease it holds
//!   `--force-with-lease=refs/heads/<branch>:<lease>` and never a bare `--force` or `-f`;
//!   without one it holds no force flag at all. It names `origin` and pushes
//!   `<commit>:refs/heads/<branch>`.
//! * `controller::retry_allowed(comments: &[poller::Comment], branch: &str) -> bool`: false when
//!   Scott's account has already posted a result comment for that branch on the issue.
//! * `controller::COMMENT_RETRY_DELAY: Duration`: 30 seconds.
//! * `controller::post_result_with_retry(gh: &G, issue: u64, comment: &ResultComment,
//!   sleep: &mut dyn FnMut(Duration)) -> Result<Posted, Error>`: as `post_result`, but when the
//!   call fails it calls `sleep(COMMENT_RETRY_DELAY)` once and tries once more. A second failure
//!   is the `Err`.
//! * `controller::github::GhCli` keeps its `repo` field and gains `GhCli::new(repo: &str)`,
//!   `with_program(self, program: impl Into<PathBuf>) -> Self` (the executable to run instead of
//!   `gh`) and `with_log(self, path: impl Into<PathBuf>) -> Self`. When a `gh` call exits
//!   non-zero, its standard error is appended to the log file, earlier content kept, and the
//!   returned `Error` text carries it too, for the run record.

use std::cell::{Cell, RefCell};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::Duration;

use controller::github::GhCli;
use controller::{
    COMMENT_RETRY_DELAY, Error, Github, Posted, Pushed, Remote, post_result_with_retry, push_branch, push_command,
    retry_allowed,
};
use factory_core::{ResultComment, SCOTT_ACCOUNT};

const H1: &str = "0123456789abcdef0123456789abcdef01234567";
const H2: &str = "89abcdef0123456789abcdef0123456789abcdef";
const H3: &str = "fedcba9876543210fedcba9876543210fedcba98";
const BRANCH: &str = "build/B-22-A";

// ---- push under a lease -------------------------------------------------------------------

struct FakeRemote {
    head: RefCell<Option<String>>,
    /// Moves the branch to this commit right after `remote_head` answers: someone else pushed.
    move_after_read: RefCell<Option<String>>,
    calls: RefCell<Vec<String>>,
    leases: RefCell<Vec<Option<String>>>,
}

impl FakeRemote {
    fn new(head: Option<&str>) -> Self {
        FakeRemote {
            head: RefCell::new(head.map(String::from)),
            move_after_read: RefCell::new(None),
            calls: RefCell::new(vec![]),
            leases: RefCell::new(vec![]),
        }
    }
}

impl Remote for FakeRemote {
    fn remote_head(&self, branch: &str) -> Result<Option<String>, Error> {
        assert_eq!(branch, BRANCH);
        self.calls.borrow_mut().push("read".into());
        let answer = self.head.borrow().clone();
        if let Some(m) = self.move_after_read.borrow_mut().take() {
            *self.head.borrow_mut() = Some(m);
        }
        Ok(answer)
    }

    fn push(&self, branch: &str, commit: &str, lease: Option<&str>) -> Result<(), Error> {
        assert_eq!(branch, BRANCH);
        self.calls.borrow_mut().push("push".into());
        self.leases.borrow_mut().push(lease.map(String::from));
        let mut head = self.head.borrow_mut();
        if head.as_deref() != lease {
            return Err(Error::Executor("stale info".into()));
        }
        *head = Some(commit.into());
        Ok(())
    }
}

#[test]
fn a_new_branch_is_pushed_without_a_lease() {
    let r = FakeRemote::new(None);
    assert_eq!(push_branch(&r, BRANCH, H1).unwrap(), Pushed::New);
    assert_eq!(*r.leases.borrow(), vec![None]);
    assert_eq!(r.head.borrow().as_deref(), Some(H1));
}

#[test]
fn a_retry_replaces_its_earlier_push_under_a_lease_naming_the_head_it_read() {
    let r = FakeRemote::new(Some(H1));
    assert_eq!(push_branch(&r, BRANCH, H2).unwrap(), Pushed::Replaced);
    assert_eq!(*r.leases.borrow(), vec![Some(H1.to_string())]);
    assert_eq!(r.head.borrow().as_deref(), Some(H2));
}

#[test]
fn the_head_is_read_just_before_the_push() {
    let r = FakeRemote::new(Some(H1));
    push_branch(&r, BRANCH, H2).unwrap();
    assert_eq!(*r.calls.borrow(), vec!["read", "push"]);
}

#[test]
fn a_lease_that_fails_because_the_branch_moved_is_an_error_and_leaves_the_branch_alone() {
    let r = FakeRemote::new(Some(H1));
    *r.move_after_read.borrow_mut() = Some(H3.into());
    assert!(push_branch(&r, BRANCH, H2).is_err());
    assert_eq!(*r.leases.borrow(), vec![Some(H1.to_string())]);
    assert_eq!(r.head.borrow().as_deref(), Some(H3));
}

#[test]
fn the_push_command_uses_force_with_lease_and_never_a_bare_force() {
    let argv = push_command(BRANCH, H2, Some(H1));
    assert_eq!(argv[0], "git");
    assert!(argv.contains(&"push".to_string()));
    assert!(argv.contains(&format!("--force-with-lease=refs/heads/{BRANCH}:{H1}")), "{argv:?}");
    assert!(!argv.iter().any(|a| a == "--force" || a == "-f" || a.starts_with("+")), "{argv:?}");
    assert!(argv.contains(&"origin".to_string()));
    assert!(argv.contains(&format!("{H2}:refs/heads/{BRANCH}")), "{argv:?}");
}

#[test]
fn the_push_command_for_a_new_branch_has_no_force_flag() {
    let argv = push_command(BRANCH, H1, None);
    assert!(argv.iter().all(|a| !a.contains("force") && a != "-f" && !a.starts_with("+")), "{argv:?}");
    assert!(argv.contains(&format!("{H1}:refs/heads/{BRANCH}")), "{argv:?}");
}

// ---- no retry once the result is posted ----------------------------------------------------

fn result(branch: &str, commit: &str) -> ResultComment {
    ResultComment {
        kind: "build".into(),
        part: None,
        rig: "rig-a".into(),
        branch: branch.into(),
        base: H1.into(),
        commit: commit.into(),
        answer: None,
        tests: Some("crates/controller/tests/b22_retries.rs".into()),
    }
}

fn comment(id: u64, author: &str, body: String) -> poller::Comment {
    poller::Comment { id, author: author.into(), body }
}

#[test]
fn a_retry_never_starts_for_an_attempt_whose_result_comment_is_posted() {
    let posted = vec![comment(1, SCOTT_ACCOUNT, result(BRANCH, H2).render())];
    assert!(!retry_allowed(&posted, BRANCH));
}

#[test]
fn a_retry_may_start_when_no_result_for_that_attempt_is_posted() {
    assert!(retry_allowed(&[], BRANCH));
    let other = vec![comment(1, SCOTT_ACCOUNT, result("build/B-22-B", H2).render())];
    assert!(retry_allowed(&other, BRANCH));
}

#[test]
fn a_result_comment_from_another_account_does_not_block_the_retry() {
    let forged = vec![comment(1, "mallory", result(BRANCH, H2).render())];
    assert!(retry_allowed(&forged, BRANCH));
}

// ---- the comment retried once --------------------------------------------------------------

struct FlakyGh {
    /// How many `post_comment` calls fail before one succeeds.
    failures: Cell<u32>,
    attempts: Cell<u32>,
    posted: RefCell<Vec<String>>,
}

impl FlakyGh {
    fn new(failures: u32) -> Self {
        FlakyGh { failures: Cell::new(failures), attempts: Cell::new(0), posted: RefCell::new(vec![]) }
    }
}

impl Github for FlakyGh {
    fn comments(&self, _issue: u64) -> Result<Vec<poller::Comment>, Error> {
        Ok(self.posted.borrow().iter().enumerate().map(|(i, b)| comment(i as u64 + 1, SCOTT_ACCOUNT, b.clone())).collect())
    }
    fn post_comment(&self, _issue: u64, body: &str) -> Result<(), Error> {
        self.attempts.set(self.attempts.get() + 1);
        if self.failures.get() > 0 {
            self.failures.set(self.failures.get() - 1);
            return Err(Error::Github("gh issue comment exited 1".into()));
        }
        self.posted.borrow_mut().push(body.into());
        Ok(())
    }
}

#[test]
fn the_retry_delay_is_thirty_seconds() {
    assert_eq!(COMMENT_RETRY_DELAY, Duration::from_secs(30));
}

#[test]
fn a_comment_that_posts_the_first_time_never_waits() {
    let gh = FlakyGh::new(0);
    let mut sleeps = vec![];
    let r = post_result_with_retry(&gh, 5, &result(BRANCH, H2), &mut |d| sleeps.push(d));
    assert_eq!(r.unwrap(), Posted::New);
    assert!(sleeps.is_empty());
    assert_eq!(gh.attempts.get(), 1);
}

#[test]
fn a_comment_that_fails_once_succeeds_on_its_retry_thirty_seconds_later() {
    let gh = FlakyGh::new(1);
    let mut sleeps = vec![];
    let r = post_result_with_retry(&gh, 5, &result(BRANCH, H2), &mut |d| sleeps.push(d));
    assert_eq!(r.unwrap(), Posted::New);
    assert_eq!(sleeps, vec![Duration::from_secs(30)]);
    assert_eq!(gh.attempts.get(), 2);
    assert_eq!(gh.posted.borrow().len(), 1);
}

#[test]
fn a_comment_that_fails_twice_is_retried_once_and_then_an_error() {
    let gh = FlakyGh::new(5);
    let mut sleeps = vec![];
    let r = post_result_with_retry(&gh, 5, &result(BRANCH, H2), &mut |d| sleeps.push(d));
    assert!(r.is_err());
    assert_eq!(sleeps.len(), 1);
    assert_eq!(gh.attempts.get(), 2);
    assert!(gh.posted.borrow().is_empty());
}

// ---- gh's standard error reaches the log ---------------------------------------------------

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("b22-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn fake_gh(dir: &PathBuf, stderr: &str) -> PathBuf {
    let path = dir.join("gh");
    fs::write(&path, format!("#!/bin/sh\ncat >/dev/null\necho '{stderr}' >&2\nexit 1\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[test]
fn a_failed_comment_writes_gh_standard_error_to_the_log_and_the_error() {
    let dir = scratch("comment");
    let log = dir.join("run.log");
    fs::write(&log, "earlier line\n").unwrap();
    let gh = GhCli::new("o/r").with_program(fake_gh(&dir, "HTTP 502: bad gateway")).with_log(&log);
    let err = gh.post_comment(7, "body").unwrap_err();
    let text = fs::read_to_string(&log).unwrap();
    assert!(text.starts_with("earlier line\n"), "{text}");
    assert!(text.contains("HTTP 502: bad gateway"), "{text}");
    assert!(err.to_string().contains("HTTP 502: bad gateway"), "{err}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_failed_read_writes_gh_standard_error_to_the_log_too() {
    let dir = scratch("read");
    let log = dir.join("run.log");
    let gh = GhCli::new("o/r").with_program(fake_gh(&dir, "rate limit exceeded")).with_log(&log);
    let err = gh.comments(7).unwrap_err();
    assert!(fs::read_to_string(&log).unwrap().contains("rate limit exceeded"));
    assert!(err.to_string().contains("rate limit exceeded"), "{err}");
    let _ = fs::remove_dir_all(&dir);
}
