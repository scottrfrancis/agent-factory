//! The controller's retries (docs/plan.md#controller).
//!
//! A retry after a local failure owns its build branch: [`push_branch`]
//! reads the head `origin` holds just before it pushes, and replaces an
//! earlier try's commit only under a lease naming that head, so a branch that
//! moved in between is left alone and the push fails. A retry never starts
//! for an attempt whose result comment is posted ([`retry_allowed`]), and a
//! result comment that fails is tried once more after
//! [`COMMENT_RETRY_DELAY`] ([`post_result_with_retry`]).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use factory_core::{ResultComment, SCOTT_ACCOUNT};

use crate::{Error, Github, Posted, post_result};

/// The branch operations a push needs on `origin`.
pub trait Remote {
    /// The commit `origin` holds on `branch`, or `None` when it has no such branch.
    fn remote_head(&self, branch: &str) -> Result<Option<String>, Error>;
    /// Pushes `commit` to `branch`. `lease` is the head the push expects
    /// `origin` to hold; `None` means the branch must be new. A lease that
    /// does not match is an `Err`.
    fn push(&self, branch: &str, commit: &str, lease: Option<&str>) -> Result<(), Error>;
}

/// What [`push_branch`] did to the branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pushed {
    /// The branch was absent and now holds the commit.
    New,
    /// The branch held an earlier commit, replaced under a lease.
    Replaced,
}

/// Pushes `commit` to `branch`, reading the head just before: an absent
/// branch is pushed with no lease, and an earlier commit is replaced with the
/// lease naming the head read. A failed push is an `Err`, which the caller
/// counts as a local failure.
pub fn push_branch<R: Remote + ?Sized>(remote: &R, branch: &str, commit: &str) -> Result<Pushed, Error> {
    match remote.remote_head(branch)? {
        None => {
            remote.push(branch, commit, None)?;
            Ok(Pushed::New)
        }
        Some(head) => {
            remote.push(branch, commit, Some(&head))?;
            Ok(Pushed::Replaced)
        }
    }
}

/// The argv of the real push, `git` first. With a lease it carries
/// `--force-with-lease=refs/heads/<branch>:<lease>` and never a bare force;
/// without one it carries no force flag, so git refuses to overwrite.
pub fn push_command(branch: &str, commit: &str, lease: Option<&str>) -> Vec<String> {
    let mut argv: Vec<String> = vec!["git".into(), "push".into(), "--quiet".into(), "--porcelain".into()];
    if let Some(head) = lease {
        argv.push(format!("--force-with-lease=refs/heads/{branch}:{head}"));
    }
    argv.push("origin".into());
    argv.push(format!("{commit}:refs/heads/{branch}"));
    argv
}

/// [`Remote`] through the `git` CLI in a checkout whose `origin` is the remote.
#[derive(Debug, Clone)]
pub struct GitRemote {
    pub dir: PathBuf,
}

impl GitRemote {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        GitRemote { dir: dir.into() }
    }

    fn run(&self, argv: &[String]) -> Result<String, Error> {
        run_git(&self.dir, argv)
    }
}

fn run_git(dir: &Path, argv: &[String]) -> Result<String, Error> {
    let (program, args) = argv.split_first().ok_or_else(|| Error::Executor("empty command".into()))?;
    let out = Command::new(program)
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| Error::io(program, e))?;
    if !out.status.success() {
        return Err(Error::Executor(format!(
            "{} exited {}: {}",
            args.join(" "),
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Reads `git ls-remote origin refs/heads/<branch>` output: the commit, or
/// `None` when the branch is absent.
pub fn parse_ls_remote(text: &str, branch: &str) -> Option<String> {
    let want = format!("refs/heads/{branch}");
    text.lines().find_map(|line| {
        let mut parts = line.split_whitespace();
        let (commit, name) = (parts.next()?, parts.next()?);
        (name == want).then(|| commit.to_string())
    })
}

impl Remote for GitRemote {
    fn remote_head(&self, branch: &str) -> Result<Option<String>, Error> {
        let argv: Vec<String> =
            ["git", "ls-remote", "origin", &format!("refs/heads/{branch}")].iter().map(|s| s.to_string()).collect();
        Ok(parse_ls_remote(&self.run(&argv)?, branch))
    }

    fn push(&self, branch: &str, commit: &str, lease: Option<&str>) -> Result<(), Error> {
        self.run(&push_command(branch, commit, lease)).map(|_| ())
    }
}

/// Whether a retry may start on `branch`: false once Scott's account has
/// posted a result comment for that branch on the issue, since the attempt
/// then waits for its verdict.
pub fn retry_allowed(comments: &[poller::Comment], branch: &str) -> bool {
    !comments.iter().any(|c| {
        c.author == SCOTT_ACCOUNT && ResultComment::parse(&c.author, &c.body).is_ok_and(|r| r.branch == branch)
    })
}

/// How long [`post_result_with_retry`] waits before its one retry.
pub const COMMENT_RETRY_DELAY: Duration = Duration::from_secs(30);

/// [`post_result`], tried once more after [`COMMENT_RETRY_DELAY`] when it
/// fails. The second failure is the `Err`. Since `post_result` checks the
/// issue first, a retry after a call that did post does not comment twice.
pub fn post_result_with_retry<G: Github + ?Sized>(
    gh: &G,
    issue: u64,
    comment: &ResultComment,
    sleep: &mut dyn FnMut(Duration),
) -> Result<Posted, Error> {
    match post_result(gh, issue, comment) {
        Ok(p) => Ok(p),
        Err(Error::Format(e)) => Err(Error::Format(e)),
        Err(_) => {
            sleep(COMMENT_RETRY_DELAY);
            post_result(gh, issue, comment)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ls_remote_output_parses() {
        let text = "abc\trefs/heads/build/B-1-1\n";
        assert_eq!(parse_ls_remote(text, "build/B-1-1").as_deref(), Some("abc"));
        assert_eq!(parse_ls_remote(text, "build/B-1"), None);
        assert_eq!(parse_ls_remote("", "build/B-1-1"), None);
    }
}
