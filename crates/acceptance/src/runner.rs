//! The runner: runs a binary once per case, in a fresh working directory
//! holding the case's input as `input.txt`, with a time limit.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use crate::{Case, Error, Suite};

/// How one case ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Exit 0 and the expected output.
    Pass,
    /// Exit 0 and some other output.
    Wrong,
    /// Killed at the time limit.
    TimedOut,
    /// A non-zero exit or a signal.
    Crashed,
}

/// One case's result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaseResult {
    pub name: String,
    pub outcome: Outcome,
}

/// Every case's result, in case order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub results: Vec<CaseResult>,
}

impl Report {
    /// True when every case passed.
    pub fn passed(&self) -> bool {
        self.results.iter().all(|r| r.outcome == Outcome::Pass)
    }
}

static RUN: AtomicU64 = AtomicU64::new(0);

fn fresh_dir() -> Result<PathBuf, Error> {
    let dir = std::env::temp_dir().join(format!(
        "acceptance-run-{}-{}",
        std::process::id(),
        RUN.fetch_add(1, Ordering::SeqCst)
    ));
    if dir.exists() {
        fs::remove_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
    }
    fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
    Ok(dir)
}

/// Runs `binary` with no arguments on every case of `suite`, killing it after
/// `limit`. An error means the runner itself failed, not the binary.
pub fn run_suite(binary: &Path, suite: &Suite, limit: Duration) -> Result<Report, Error> {
    let binary = std::path::absolute(binary).map_err(|e| Error::io(binary, e))?;
    let mut results = Vec::with_capacity(suite.cases.len());
    for case in &suite.cases {
        let dir = fresh_dir()?;
        let outcome = run_case(&binary, case, &dir, limit);
        let _ = fs::remove_dir_all(&dir);
        results.push(CaseResult { name: case.name.clone(), outcome: outcome? });
    }
    Ok(Report { results })
}

fn run_case(binary: &Path, case: &Case, dir: &Path, limit: Duration) -> Result<Outcome, Error> {
    let input = dir.join("input.txt");
    fs::write(&input, &case.input).map_err(|e| Error::io(&input, e))?;

    let mut child = Command::new(binary)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| Error::io(binary, e))?;

    // Drain stdout on a thread so a chatty binary cannot block on a full pipe.
    let mut stdout = child.stdout.take().expect("stdout is piped");
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut out = Vec::new();
        let _ = stdout.read_to_end(&mut out);
        let _ = tx.send(out);
    });

    let deadline = Instant::now() + limit;
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| Error::io(binary, e))? {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(Outcome::TimedOut);
        }
        thread::sleep(Duration::from_millis(5));
    };
    if !status.success() {
        return Ok(Outcome::Crashed);
    }
    // The binary has exited; a grandchild could still hold the pipe open, so
    // the rest of the limit bounds this wait too.
    let remaining = deadline.saturating_duration_since(Instant::now());
    let Ok(out) = rx.recv_timeout(remaining) else {
        return Ok(Outcome::TimedOut);
    };
    let out = String::from_utf8_lossy(&out);
    Ok(if out.trim() == case.expected.trim() { Outcome::Pass } else { Outcome::Wrong })
}
