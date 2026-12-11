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

use acceptance::{Bounds, Case, CaseResult, OUTPUT_CAP, Outcome, Rejection, Report, Suite};
use factory_core::{ResultComment, SCOTT_ACCOUNT, Verdict};
use factory_core::thread::is_answer;

use crate::Error;
use crate::part::{FailedCase, REAL_CASE};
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
    run_suite_with_failures(image, binary, suite, limit, memory_mb, real_input).map(|(r, a, _)| (r, a))
}

/// As [`run_suite_in_container`], and also returns each case the binary
/// failed with what it printed, for the part's state file
/// (docs/plan.md#controller).
pub fn run_suite_with_failures(
    image: &str,
    binary: &Path,
    suite: &Suite,
    limit: Duration,
    memory_mb: u64,
    real_input: Option<&str>,
) -> Result<(Report, Option<String>, Vec<FailedCase>), Error> {
    run_suite_timed(image, binary, suite, limit, memory_mb, real_input).map(|(r, a, f, _)| (r, a, f))
}

/// As [`run_suite_with_failures`], and also returns how long the binary's
/// run on the real input took, container start included, for the record's
/// solution runtime (docs/plan.md#record). `None` without a real input.
pub fn run_suite_timed(
    image: &str,
    binary: &Path,
    suite: &Suite,
    limit: Duration,
    memory_mb: u64,
    real_input: Option<&str>,
) -> Result<(Report, Option<String>, Vec<FailedCase>, Option<Duration>), Error> {
    let binary = std::path::absolute(binary).map_err(|e| Error::io(binary.display(), e))?;
    let mut results = Vec::with_capacity(suite.cases.len());
    let mut failed = Vec::new();
    for case in &suite.cases {
        let ran = execute(image, &binary, &case.input, limit, memory_mb)?;
        let outcome = match &ran {
            Ok(out) if out.trim() == case.expected.trim() => Outcome::Pass,
            Ok(_) => Outcome::Wrong,
            Err(outcome) => *outcome,
        };
        failed.extend(failed_case(case, outcome, &ran));
        results.push(CaseResult { name: case.name.clone(), outcome });
    }
    let mut answer = None;
    let mut took = None;
    let real = match real_input {
        None => None,
        Some(input) => {
            let started = std::time::Instant::now();
            let ran = execute(image, &binary, input, limit, memory_mb)?;
            took = Some(started.elapsed());
            let outcome = match &ran {
                Ok(out) if out.trim().is_empty() => Outcome::Wrong,
                Ok(out) => {
                    let out = out.trim().to_string();
                    let ok = suite.bounds.check(&out).is_ok();
                    answer = Some(out);
                    if ok { Outcome::Pass } else { Outcome::OutOfBounds }
                }
                Err(outcome) => *outcome,
            };
            failed.extend(failed_real(outcome, &ran));
            Some(CaseResult { name: REAL_CASE.into(), outcome })
        }
    };
    Ok((Report { results, real }, answer, failed, took))
}

/// The most of a binary's output the state file keeps for a failed case.
pub const PRINTED_CAP: usize = 4096;

/// What a binary printed, or how it ended when it printed nothing usable.
fn printed(outcome: Outcome, ran: &Result<String, Outcome>) -> String {
    match (outcome, ran) {
        (Outcome::TimedOut, _) => "(nothing: stopped at the time limit)".into(),
        (Outcome::Crashed, _) => "(nothing: exited with an error)".into(),
        (Outcome::OutputTooLarge, _) => "(more than 1 MiB of output)".into(),
        (_, Ok(out)) if out.trim().is_empty() => "(nothing)".into(),
        (_, Ok(out)) => {
            let out = out.trim();
            match out.char_indices().nth(PRINTED_CAP) {
                Some((i, _)) => format!("{}... (cut at {PRINTED_CAP} characters)", &out[..i]),
                None => out.to_string(),
            }
        }
        (_, Err(_)) => "(nothing)".into(),
    }
}

/// The failed case for a suite case that did not pass, with what the binary
/// printed, or `None` when it passed.
pub fn failed_case(case: &Case, outcome: Outcome, ran: &Result<String, Outcome>) -> Option<FailedCase> {
    (outcome != Outcome::Pass).then(|| FailedCase {
        case: case.name.clone(),
        input: case.input.clone(),
        expected: case.expected.trim().to_string(),
        printed: printed(outcome, ran),
    })
}

/// The failed case standing for the real input, when the binary printed no
/// answer there or one the bounds rule out. Its input is left out: the rig
/// has it at `/puzzle/input.txt`.
fn failed_real(outcome: Outcome, ran: &Result<String, Outcome>) -> Option<FailedCase> {
    (outcome != Outcome::Pass).then(|| FailedCase {
        case: REAL_CASE.into(),
        input: String::new(),
        expected: "an answer inside the bounds, that AoC has not already rejected".into(),
        printed: printed(outcome, ran),
    })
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

/// The line `puzzle.md` holds in place of intake's `Input:` line, a link into the private data
/// repo that no seat can reach (B-73).
pub const NO_DOWNLOAD: &str = "Your puzzle input is /puzzle/input.txt. It is complete and exact: there is nothing to download.";

/// The issue's text as a seat reads it in `puzzle.md`, for the validator and every solver
/// (B-73), and as a rendered item's bundle holds it (B-83). Intake's `Input:` line is replaced
/// in place by [`NO_DOWNLOAD`], and emphasised code loses its `*` ([`plain_code`]). Lines
/// between ``` fences are kept as they are, and every line keeps its ending. The issue's own
/// text is unchanged.
pub fn seat_puzzle_md(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut fenced = false;
    for line in text.split_inclusive('\n') {
        let body = line.strip_suffix('\n').unwrap_or(line);
        let body = body.strip_suffix('\r').unwrap_or(body);
        let fence = body.trim_start().starts_with("```");
        if fenced || fence {
            out.push_str(body);
        } else if is_input_line(body) {
            out.push_str(NO_DOWNLOAD);
        } else {
            out.push_str(&plain_code(body));
        }
        out.push_str(&line[body.len()..]);
        fenced ^= fence;
    }
    out
}

/// Whether `line` is intake's `Input:` line: `Input: ` and a link, with nothing after it.
fn is_input_line(line: &str) -> bool {
    line.strip_prefix("Input: ").is_some_and(|url| url.starts_with("https://") && !url.contains(char::is_whitespace))
}

/// `line` with the `*` taken off emphasised code (B-73): emphasis that wraps an inline code span,
/// `` *`x`* ``, and a span that holds only emphasised text, `` `*x*` ``, both become `` `x` ``
/// for any non-empty `x`. Emphasis on prose, and a span that holds a lone `*`, stay.
fn plain_code(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(open) = rest.find('`') {
        let Some(len) = rest[open + 1..].find('`') else { break };
        let close = open + 1 + len;
        let (before, span, after) = (&rest[..open], &rest[open + 1..close], &rest[close + 1..]);
        let wrapped = !span.is_empty() && before.ends_with('*') && after.starts_with('*');
        let inner = span.strip_prefix('*').and_then(|s| s.strip_suffix('*')).filter(|x| !x.is_empty()).unwrap_or(span);
        out.push_str(if wrapped { &before[..before.len() - 1] } else { before });
        out.push('`');
        out.push_str(inner);
        out.push('`');
        rest = if wrapped { &after[1..] } else { after };
    }
    out.push_str(rest);
    out
}

/// Reads a regular file, refusing a symlink.
pub fn read_regular(path: &Path) -> Result<String, String> {
    let meta = fs::symlink_metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !meta.file_type().is_file() {
        return Err(format!("{} is not a regular file", path.display()));
    }
    fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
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

#[cfg(test)]
mod failure_tests {
    use super::*;

    fn case() -> Case {
        Case { name: "03".into(), input: "1 2\n".into(), expected: "7\n".into() }
    }

    #[test]
    fn a_passing_case_is_not_a_failure() {
        assert_eq!(failed_case(&case(), Outcome::Pass, &Ok("7\n".into())), None);
    }

    #[test]
    fn a_wrong_case_keeps_its_input_the_expected_and_the_printed_output() {
        let f = failed_case(&case(), Outcome::Wrong, &Ok("8\n".into())).unwrap();
        assert_eq!(f, FailedCase { case: "03".into(), input: "1 2\n".into(), expected: "7".into(), printed: "8".into() });
    }

    #[test]
    fn a_binary_that_printed_nothing_usable_says_how_it_ended() {
        let t = failed_case(&case(), Outcome::TimedOut, &Err(Outcome::TimedOut)).unwrap();
        assert!(t.printed.contains("time limit"), "{}", t.printed);
        let c = failed_case(&case(), Outcome::Crashed, &Err(Outcome::Crashed)).unwrap();
        assert!(c.printed.contains("error"), "{}", c.printed);
        let e = failed_case(&case(), Outcome::Wrong, &Ok("  \n".into())).unwrap();
        assert_eq!(e.printed, "(nothing)");
    }

    #[test]
    fn long_output_is_cut_for_the_state_file() {
        let f = failed_case(&case(), Outcome::Wrong, &Ok("9".repeat(PRINTED_CAP * 2))).unwrap();
        assert!(f.printed.len() < PRINTED_CAP + 100, "{}", f.printed.len());
        assert!(f.printed.starts_with("999"));
    }

    #[test]
    fn an_answer_out_of_bounds_is_the_real_case() {
        assert_eq!(failed_real(Outcome::Pass, &Ok("42".into())), None);
        let f = failed_real(Outcome::OutOfBounds, &Ok("42\n".into())).unwrap();
        assert_eq!(f.case, REAL_CASE);
        assert_eq!(f.printed, "42");
        assert!(f.input.is_empty());
    }
}
