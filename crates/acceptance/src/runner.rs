//! The runner: runs a binary once per case, in a fresh working directory
//! holding the case's input as `input.txt`, with a time limit and an output
//! cap, then runs it on the real input and checks that answer against the
//! suite's bounds.
//!
//! [`run_suite`] and [`run_suite_with_real`] start `binary` as given. To keep a
//! solution off the host, the caller passes a launcher that runs it in the
//! container that [`crate::container_command`] describes.

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use crate::{Error, Suite};

/// The most stdout a binary may print: 1 MiB. Output beyond it is never a
/// pass.
pub const OUTPUT_CAP: usize = 1024 * 1024;

/// How one case ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Exit 0 and the expected output (for the real input: an answer inside
    /// the bounds).
    Pass,
    /// Exit 0 and some other output, or no output for the real input.
    Wrong,
    /// Killed at the time limit.
    TimedOut,
    /// A non-zero exit or a signal.
    Crashed,
    /// Stdout over [`OUTPUT_CAP`].
    OutputTooLarge,
    /// The real answer is out of range or already rejected.
    OutOfBounds,
}

/// One case's result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaseResult {
    pub name: String,
    pub outcome: Outcome,
}

/// Every case's result, in case order, and the real input's result when the
/// suite ran with one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub results: Vec<CaseResult>,
    /// `None` from [`run_suite`]; `Some`, named `real`, from
    /// [`run_suite_with_real`].
    pub real: Option<CaseResult>,
}

impl Report {
    /// True when every case passed and the real answer, if any, is inside the
    /// bounds.
    pub fn passed(&self) -> bool {
        self.results.iter().chain(&self.real).all(|r| r.outcome == Outcome::Pass)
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
        let outcome = match execute(&binary, &case.input, limit)? {
            Exec::Exited(out) if out.trim() == case.expected.trim() => Outcome::Pass,
            Exec::Exited(_) => Outcome::Wrong,
            Exec::Failed(outcome) => outcome,
        };
        results.push(CaseResult { name: case.name.clone(), outcome });
    }
    Ok(Report { results, real: None })
}

/// Runs every case like [`run_suite`], then runs `binary` once more on
/// `real_input` and checks its trimmed output with the suite's bounds. A real
/// answer out of range or already rejected is [`Outcome::OutOfBounds`] and
/// fails the report.
pub fn run_suite_with_real(
    binary: &Path,
    suite: &Suite,
    limit: Duration,
    real_input: &str,
) -> Result<Report, Error> {
    let mut report = run_suite(binary, suite, limit)?;
    let binary = std::path::absolute(binary).map_err(|e| Error::io(binary, e))?;
    let outcome = match execute(&binary, real_input, limit)? {
        Exec::Exited(out) if out.trim().is_empty() => Outcome::Wrong,
        Exec::Exited(out) => match suite.bounds.check(&out) {
            Ok(()) => Outcome::Pass,
            Err(_) => Outcome::OutOfBounds,
        },
        Exec::Failed(outcome) => outcome,
    };
    report.real = Some(CaseResult { name: "real".to_string(), outcome });
    Ok(report)
}

/// How one execution ended: exit 0 with its stdout, or a failing outcome.
enum Exec {
    Exited(String),
    Failed(Outcome),
}

/// Runs `binary` in a fresh directory holding `input` as `input.txt`.
fn execute(binary: &Path, input: &str, limit: Duration) -> Result<Exec, Error> {
    let dir = fresh_dir()?;
    let result = execute_in(binary, input, &dir, limit);
    let _ = fs::remove_dir_all(&dir);
    result
}

fn execute_in(binary: &Path, input: &str, dir: &Path, limit: Duration) -> Result<Exec, Error> {
    let input_path = dir.join("input.txt");
    fs::write(&input_path, input).map_err(|e| Error::io(&input_path, e))?;

    let mut child = Command::new(binary)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| Error::io(binary, e))?;

    // Read stdout on a thread so a chatty binary cannot block on a full pipe.
    // It keeps at most one byte over the cap and discards the rest.
    let stdout = child.stdout.take().expect("stdout is piped");
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut capped = stdout.take(OUTPUT_CAP as u64 + 1);
        let mut out = Vec::new();
        let _ = capped.read_to_end(&mut out);
        let _ = io::copy(&mut capped.into_inner(), &mut io::sink());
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
            return Ok(Exec::Failed(Outcome::TimedOut));
        }
        thread::sleep(Duration::from_millis(5));
    };
    if !status.success() {
        return Ok(Exec::Failed(Outcome::Crashed));
    }
    // The binary has exited; a grandchild could still hold the pipe open, so
    // the rest of the limit bounds this wait too.
    let remaining = deadline.saturating_duration_since(Instant::now());
    let Ok(out) = rx.recv_timeout(remaining) else {
        return Ok(Exec::Failed(Outcome::TimedOut));
    };
    if out.len() > OUTPUT_CAP {
        return Ok(Exec::Failed(Outcome::OutputTooLarge));
    }
    Ok(Exec::Exited(String::from_utf8_lossy(&out).into_owned()))
}
