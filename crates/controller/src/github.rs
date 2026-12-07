//! The controller's side of the issue thread on GitHub.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use factory_core::{AgreedResult, ResultComment, SCOTT_ACCOUNT};
use serde_json::Value;

use crate::Error;

/// The issue-thread calls the controller makes with Scott's gh login.
pub trait Github {
    /// Every comment on the issue, oldest first.
    fn comments(&self, issue: u64) -> Result<Vec<poller::Comment>, Error>;
    fn post_comment(&self, issue: u64, body: &str) -> Result<(), Error>;
}

/// Whether [`post_result`] wrote a comment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Posted {
    New,
    AlreadyThere,
}

/// Posts the result comment unless Scott's account already posted an
/// identical result on the issue, so a restart never comments twice. The
/// issue, not the controller's memory, is the record of what was posted.
pub fn post_result<G: Github + ?Sized>(gh: &G, issue: u64, comment: &ResultComment) -> Result<Posted, Error> {
    let body = comment.render();
    let parsed = ResultComment::parse(SCOTT_ACCOUNT, &body).map_err(|e| Error::Format(e.to_string()))?;
    if &parsed != comment {
        return Err(Error::Format("the comment does not round-trip".into()));
    }
    let already = gh.comments(issue)?.iter().any(|c| {
        c.author == SCOTT_ACCOUNT && ResultComment::parse(&c.author, &c.body).is_ok_and(|r| &r == comment)
    });
    if already {
        return Ok(Posted::AlreadyThere);
    }
    gh.post_comment(issue, &body)?;
    Ok(Posted::New)
}

/// Posts the one result comment of an agreed answer, naming its lines (B-66),
/// unless Scott's account already posted the same result on the issue, as
/// [`post_result`] does for one line's.
pub fn post_agreed<G: Github + ?Sized>(gh: &G, issue: u64, agreed: &AgreedResult) -> Result<Posted, Error> {
    let body = agreed.render();
    let parsed = AgreedResult::parse(SCOTT_ACCOUNT, &body).map_err(|e| Error::Format(e.to_string()))?;
    if &parsed != agreed {
        return Err(Error::Format("the comment does not round-trip".into()));
    }
    let already = gh.comments(issue)?.iter().any(|c| {
        c.author == SCOTT_ACCOUNT && AgreedResult::parse(&c.author, &c.body).is_ok_and(|r| &r == agreed)
    });
    if already {
        return Ok(Posted::AlreadyThere);
    }
    gh.post_comment(issue, &body)?;
    Ok(Posted::New)
}

/// Posts the stuck comment unless Scott's account already wrote one on the
/// issue, so a restart that lost the state file's `stuck` never writes it
/// twice. The comment is found by [`crate::part::STUCK_HEADLINE`].
pub fn post_stuck<G: Github + ?Sized>(gh: &G, issue: u64, body: &str) -> Result<Posted, Error> {
    let already = gh
        .comments(issue)?
        .iter()
        .any(|c| c.author == SCOTT_ACCOUNT && c.body.starts_with(crate::part::STUCK_HEADLINE));
    if already {
        return Ok(Posted::AlreadyThere);
    }
    gh.post_comment(issue, body)?;
    Ok(Posted::New)
}

/// [`Github`] through the `gh` CLI and the login it already holds.
#[derive(Debug, Clone)]
pub struct GhCli {
    /// `owner/name`.
    pub repo: String,
    /// The executable to run, `gh` unless a test names another.
    program: PathBuf,
    /// Where a failed call's standard error is appended, if anywhere.
    log: Option<PathBuf>,
}

impl GhCli {
    pub fn new(repo: &str) -> Self {
        GhCli { repo: repo.into(), program: PathBuf::from("gh"), log: None }
    }

    /// Runs `program` in place of `gh`.
    pub fn with_program(mut self, program: impl Into<PathBuf>) -> Self {
        self.program = program.into();
        self
    }

    /// Appends a failed call's standard error to `path`.
    pub fn with_log(mut self, path: impl Into<PathBuf>) -> Self {
        self.log = Some(path.into());
        self
    }

    fn gh(&self, args: &[&str], stdin: Option<&str>) -> Result<String, Error> {
        let spawn = || {
            Command::new(&self.program)
                .args(args)
                .stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() })
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
        };
        let mut child = spawn_retrying_busy(spawn).map_err(|e| Error::Github(format!("gh: {e}")))?;
        if let Some(text) = stdin {
            let mut pipe = child.stdin.take().expect("stdin is piped");
            // A program that exits without reading its input closes the pipe;
            // its exit status and standard error tell the story, so a write
            // error here is not the error to report.
            let _ = pipe.write_all(text.as_bytes());
        }
        let out = child.wait_with_output().map_err(|e| Error::Github(format!("gh: {e}")))?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            let stderr = stderr.trim_end();
            let what = format!("gh {} exited {}", args.first().unwrap_or(&""), out.status);
            if let Some(log) = &self.log {
                append_log(log, &what, stderr);
            }
            return Err(Error::Github(if stderr.is_empty() { what } else { format!("{what}: {stderr}") }));
        }
        String::from_utf8(out.stdout).map_err(|_| Error::Github("gh printed invalid UTF-8".into()))
    }
}

/// Starts a program, trying again for a moment while exec reports the file
/// busy (`ETXTBSY`): another thread's fork can briefly hold a just-written
/// program open for writing, and that is no failure of the program.
fn spawn_retrying_busy<T>(mut spawn: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    const ETXTBSY: i32 = 26;
    let mut tries = 0;
    loop {
        match spawn() {
            Err(e) if e.raw_os_error() == Some(ETXTBSY) && tries < 50 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            other => return other,
        }
    }
}

/// Appends a failed call and its standard error to the log, keeping what the
/// log already holds. A log that cannot be written does not hide the error,
/// which the caller still returns.
fn append_log(path: &Path, what: &str, stderr: &str) {
    let mut text = format!("{what}\n");
    for line in stderr.lines() {
        text.push_str(&format!("  {line}\n"));
    }
    let _ = OpenOptions::new().create(true).append(true).open(path).and_then(|mut f| f.write_all(text.as_bytes()));
}

/// Reads one comment per line, as `--jq '.[] | {id, author: .user.login, body}'` prints them.
pub fn parse_comment_lines(text: &str) -> Result<Vec<poller::Comment>, Error> {
    let mut out = Vec::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let v: Value = serde_json::from_str(line).map_err(|e| Error::Github(format!("comment JSON: {e}")))?;
        let (Some(id), Some(author), Some(body)) =
            (v["id"].as_u64(), v["author"].as_str(), v["body"].as_str())
        else {
            return Err(Error::Github("a comment lacks id, author or body".into()));
        };
        out.push(poller::Comment { id, author: author.into(), body: body.into() });
    }
    Ok(out)
}

impl Github for GhCli {
    fn comments(&self, issue: u64) -> Result<Vec<poller::Comment>, Error> {
        let path = format!("repos/{}/issues/{issue}/comments", self.repo);
        let text = self.gh(
            &["api", "--paginate", &path, "--jq", ".[] | {id, author: .user.login, body}"],
            None,
        )?;
        parse_comment_lines(&text)
    }

    fn post_comment(&self, issue: u64, body: &str) -> Result<(), Error> {
        let n = issue.to_string();
        self.gh(&["issue", "comment", &n, "--repo", &self.repo, "--body-file", "-"], Some(body))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_busy_executable_is_tried_again_and_other_errors_are_not() {
        let mut n = 0;
        let r = spawn_retrying_busy(|| {
            n += 1;
            if n < 3 { Err(std::io::Error::from_raw_os_error(26)) } else { Ok(n) }
        });
        assert_eq!(r.unwrap(), 3);
        let mut m = 0;
        let r: std::io::Result<()> = spawn_retrying_busy(|| {
            m += 1;
            Err(std::io::Error::from(std::io::ErrorKind::NotFound))
        });
        assert!(r.is_err());
        assert_eq!(m, 1);
    }

    #[test]
    fn comment_lines_parse() {
        let text = "{\"id\":7,\"author\":\"a\",\"body\":\"x\\ny\"}\n\n{\"id\":8,\"author\":\"b\",\"body\":\"\"}\n";
        let c = parse_comment_lines(text).unwrap();
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].body, "x\ny");
        assert!(parse_comment_lines("{\"id\":\"x\"}").is_err());
    }

    struct Fake {
        comments: Vec<poller::Comment>,
        posted: std::cell::RefCell<Vec<String>>,
    }

    impl Github for Fake {
        fn comments(&self, _: u64) -> Result<Vec<poller::Comment>, Error> {
            let mut all = self.comments.clone();
            for (i, body) in self.posted.borrow().iter().enumerate() {
                all.push(poller::Comment { id: 100 + i as u64, author: SCOTT_ACCOUNT.into(), body: body.clone() });
            }
            Ok(all)
        }
        fn post_comment(&self, _: u64, body: &str) -> Result<(), Error> {
            self.posted.borrow_mut().push(body.into());
            Ok(())
        }
    }

    #[test]
    fn the_stuck_comment_is_posted_once() {
        let body = format!("{} rig-a 1", crate::part::STUCK_HEADLINE);
        let gh = Fake { comments: vec![], posted: Default::default() };
        assert_eq!(post_stuck(&gh, 1, &body).unwrap(), Posted::New);
        assert_eq!(post_stuck(&gh, 1, &body).unwrap(), Posted::AlreadyThere);
        assert_eq!(gh.posted.borrow().len(), 1);
    }

    fn agreed(commit: &str) -> AgreedResult {
        let result = ResultComment {
            kind: "puzzle".into(),
            part: Some(1),
            rig: "rig-a".into(),
            branch: "solve/day-05-part-1-rig-a-i12-r1".into(),
            base: "1".repeat(40),
            commit: commit.into(),
            answer: Some("42".into()),
            tests: None,
        };
        AgreedResult { result, rigs: Some(vec!["rig-a".into(), "rig-b".into()]) }
    }

    #[test]
    fn an_agreed_result_is_posted_once_with_its_lines() {
        let gh = Fake { comments: vec![], posted: Default::default() };
        let a = agreed(&"2".repeat(40));
        assert_eq!(post_agreed(&gh, 1, &a).unwrap(), Posted::New);
        assert_eq!(post_agreed(&gh, 1, &a).unwrap(), Posted::AlreadyThere);
        assert_eq!(*gh.posted.borrow(), vec![a.render()]);
        assert!(gh.posted.borrow()[0].contains("\nrigs: rig-a, rig-b\n"));
        assert_eq!(post_agreed(&gh, 1, &agreed(&"3".repeat(40))).unwrap(), Posted::New, "another commit is another result");
        let mut bad = agreed(&"4".repeat(40));
        bad.rigs = Some(vec!["rig-b".into()]);
        assert!(matches!(post_agreed(&gh, 1, &bad), Err(Error::Format(_))), "a comment that does not round-trip");
    }

    #[test]
    fn only_scotts_stuck_comment_counts() {
        let body = format!("{} rig-a 1", crate::part::STUCK_HEADLINE);
        let forged = poller::Comment { id: 1, author: "mallory".into(), body: body.clone() };
        let gh = Fake { comments: vec![forged], posted: Default::default() };
        assert_eq!(post_stuck(&gh, 1, &body).unwrap(), Posted::New);
    }
}
