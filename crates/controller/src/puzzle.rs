//! The puzzle path: a solver's binary checked against the validator's suite
//! only through containers, hasami's rejections turned into bounds, and a
//! result comment only for an answer that passes the whole suite.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use acceptance::{Bounds, CaseResult, OUTPUT_CAP, Outcome, Rejection, Report, Suite};
use factory_core::{ResultComment, SCOTT_ACCOUNT, Verdict};
use factory_core::thread::is_answer;

use crate::Error;
use crate::runner::solver_container_command;

/// Records a `too-high`, `too-low` or `wrong` verdict that names its answer as
/// that rejection. Every other verdict changes nothing.
pub fn apply_verdict(bounds: &mut Bounds, verdict: &Verdict) {
    let rejection = match verdict.result.as_str() {
        "too-high" => Rejection::TooHigh,
        "too-low" => Rejection::TooLow,
        "wrong" => Rejection::Wrong,
        _ => return,
    };
    if let Some(answer) = &verdict.answer {
        bounds.record(rejection, answer);
    }
}

/// The result comment for a solver's answer, or `None` unless the report
/// passed with the real input checked against the bounds and the comment
/// round-trips through its parser (so every field fits its pattern).
pub fn puzzle_result(
    report: &Report,
    rig: &str,
    part: u8,
    branch: &str,
    base: &str,
    commit: &str,
    answer: &str,
) -> Option<ResultComment> {
    if !report.passed() || report.real.is_none() || !is_answer(answer) {
        return None;
    }
    let comment = ResultComment {
        kind: "puzzle".into(),
        part: Some(part),
        rig: rig.into(),
        branch: branch.into(),
        base: base.into(),
        commit: commit.into(),
        answer: Some(answer.into()),
        tests: None,
    };
    let parsed = ResultComment::parse(SCOTT_ACCOUNT, &comment.render()).ok()?;
    (parsed == comment).then_some(comment)
}

static CASE: AtomicU64 = AtomicU64::new(0);

/// Runs `binary` on every case of `suite`, and on `real_input` when given,
/// each in a fresh container of `image` with no network and an empty
/// environment, stopped at `limit`. The real answer is checked against the
/// suite's bounds. Returns the report and the real answer's trimmed output.
/// The binary never runs on the host.
pub fn run_suite_in_container(
    image: &str,
    binary: &Path,
    suite: &Suite,
    limit: Duration,
    memory_mb: u64,
    real_input: Option<&str>,
) -> Result<(Report, Option<String>), Error> {
    let binary = std::path::absolute(binary).map_err(|e| Error::io(binary.display(), e))?;
    let mut results = Vec::with_capacity(suite.cases.len());
    for case in &suite.cases {
        let outcome = match execute(image, &binary, &case.input, limit, memory_mb)? {
            Ok(out) if out.trim() == case.expected.trim() => Outcome::Pass,
            Ok(_) => Outcome::Wrong,
            Err(outcome) => outcome,
        };
        results.push(CaseResult { name: case.name.clone(), outcome });
    }
    let mut answer = None;
    let real = match real_input {
        None => None,
        Some(input) => {
            let outcome = match execute(image, &binary, input, limit, memory_mb)? {
                Ok(out) if out.trim().is_empty() => Outcome::Wrong,
                Ok(out) => {
                    let out = out.trim().to_string();
                    let ok = suite.bounds.check(&out).is_ok();
                    answer = Some(out);
                    if ok { Outcome::Pass } else { Outcome::OutOfBounds }
                }
                Err(outcome) => outcome,
            };
            Some(CaseResult { name: "real".into(), outcome })
        }
    };
    Ok((Report { results, real }, answer))
}

/// Docker's own exit codes: the daemon failed, or the command could not start.
fn docker_failed(code: Option<i32>) -> bool {
    matches!(code, Some(125))
}

/// One case in one container: `Ok(stdout)` on exit 0, `Err(outcome)` for a
/// failing binary, and the outer `Err` when Docker itself failed.
fn execute(
    image: &str,
    binary: &Path,
    input: &str,
    limit: Duration,
    memory_mb: u64,
) -> Result<Result<String, Outcome>, Error> {
    let n = CASE.fetch_add(1, Ordering::SeqCst);
    let name = format!("af-solver-{}-{n}", std::process::id());
    let dir: PathBuf = std::env::temp_dir().join(&name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).map_err(|e| Error::io(dir.display(), e))?;
    fs::write(dir.join("input.txt"), input).map_err(|e| Error::io(dir.display(), e))?;
    let result = execute_in(image, &name, binary, &dir, limit, memory_mb);
    let _ = fs::remove_dir_all(&dir);
    result
}

fn execute_in(
    image: &str,
    name: &str,
    binary: &Path,
    dir: &Path,
    limit: Duration,
    memory_mb: u64,
) -> Result<Result<String, Outcome>, Error> {
    let argv = solver_container_command(image, name, binary, dir, memory_mb, limit);
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut child = Command::new(&argv[0])
        .args(&argv[1..])
        .env_clear()
        .env("PATH", &path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| Error::Executor(format!("docker run: {e}")))?;
    let stdout = child.stdout.take().expect("stdout is piped");
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut capped = stdout.take(OUTPUT_CAP as u64 + 1);
        let mut out = Vec::new();
        let _ = capped.read_to_end(&mut out);
        let _ = std::io::copy(&mut capped.into_inner(), &mut std::io::sink());
        let _ = tx.send(out);
    });
    // Container start-up is not the binary's time, so allow a grace period
    // before stopping the whole container; the CPU limit inside still holds.
    let deadline = Instant::now() + limit + Duration::from_secs(5);
    let status = loop {
        if let Some(s) = child.try_wait().map_err(|e| Error::Executor(format!("docker run: {e}")))? {
            break s;
        }
        if Instant::now() >= deadline {
            let stop = acceptance::container_stop_command(name);
            let _ = Command::new(&stop[0])
                .args(&stop[1..])
                .env_clear()
                .env("PATH", &path)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            let _ = child.kill();
            let _ = child.wait();
            return Ok(Err(Outcome::TimedOut));
        }
        thread::sleep(Duration::from_millis(10));
    };
    if docker_failed(status.code()) {
        return Err(Error::Executor(format!("docker run exited {status}")));
    }
    if !status.success() {
        return Ok(Err(Outcome::Crashed));
    }
    let Ok(out) = rx.recv_timeout(Duration::from_secs(5)) else {
        return Ok(Err(Outcome::TimedOut));
    };
    if out.len() > OUTPUT_CAP {
        return Ok(Err(Outcome::OutputTooLarge));
    }
    Ok(Ok(String::from_utf8_lossy(&out).into_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_passing_report_without_the_real_input_is_not_commented() {
        let report = Report {
            results: vec![CaseResult { name: "01".into(), outcome: Outcome::Pass }],
            real: None,
        };
        let h = "0123456789abcdef0123456789abcdef01234567";
        assert!(puzzle_result(&report, "rig-a", 1, "solve/x", h, h, "1").is_none());
    }

    #[test]
    fn a_bad_rig_branch_or_hash_is_not_commented() {
        let report = Report {
            results: vec![],
            real: Some(CaseResult { name: "real".into(), outcome: Outcome::Pass }),
        };
        let h = "0123456789abcdef0123456789abcdef01234567";
        assert!(puzzle_result(&report, "rig-a", 1, "solve/x", h, h, "1").is_some());
        assert!(puzzle_result(&report, "Rig A", 1, "solve/x", h, h, "1").is_none());
        assert!(puzzle_result(&report, "rig-a", 1, "main", h, h, "1").is_none());
        assert!(puzzle_result(&report, "rig-a", 3, "solve/x", h, h, "1").is_none());
        assert!(puzzle_result(&report, "rig-a", 1, "solve/x", "HEAD", h, "1").is_none());
    }

    #[test]
    fn docker_failures_are_not_crashes() {
        assert!(docker_failed(Some(125)));
        assert!(!docker_failed(Some(1)));
        assert!(!docker_failed(None));
    }
}
