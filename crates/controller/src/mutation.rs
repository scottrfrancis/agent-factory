//! The mutation report on dev (docs/plan.md#controller).
//!
//! A passing suite proves only that the tests pass. After a build's
//! acceptance tests pass, [`post_then_mutate`] posts the result comment
//! first, so hasami's gate starts at once, and then runs `cargo mutants` on
//! the lines the build changed: `--in-diff` with the diff from the base commit
//! to the solver's commit, `--jobs 3` and the workspace's `mutants` profile,
//! in a container with no network, stopped at [`MUTATION_LIMIT`] with its
//! partial report kept. A survivor in a parser, a bound or the runner gets one
//! hardening issue, by the rule and in the format of `factory_core::mutants`.
//!
//! Every effect sits behind [`MutationHost`], beside the [`Github`] seam, so
//! the order of the pass is tested with fakes and `main.rs` wires git, Docker
//! and `gh` into it.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use factory_core::ResultComment;
use factory_core::mutants::{Mutant, critical, hardening_issue, parse_missed};
use serde_json::{Value, json};

use crate::{Error, Github, post_result};

/// How long one mutation run may take before it is stopped.
pub const MUTATION_LIMIT: Duration = Duration::from_secs(15 * 60);
/// Parallel mutants, each in its own build directory.
pub const MUTATION_JOBS: u32 = 3;
/// The cargo profile the mutants build with: the workspace's, without debug information.
pub const MUTATION_PROFILE: &str = "mutants";

/// The arguments after `cargo` for a diff-only run. A diff run names no
/// crates: the diff decides what is mutated.
pub fn mutants_args(diff_file: &str) -> Vec<String> {
    [
        "mutants",
        "--in-diff",
        diff_file,
        "--jobs",
        &MUTATION_JOBS.to_string(),
        &format!("--profile={MUTATION_PROFILE}"),
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// The arguments after `git` that print the full diff from `base` to `commit`.
pub fn diff_args(base: &str, commit: &str) -> Vec<String> {
    ["diff", "--no-color", "--no-ext-diff", base, commit].iter().map(|s| s.to_string()).collect()
}

/// The `docker run` argv, program first, that runs `cargo mutants` on
/// `workspace` with the diff in `diff_file`. The workspace is mounted at its
/// own path, so the diff's path and the report's paths read the same inside
/// and out, and the report lands in `<workspace>/target/mutants.out/`. The
/// container has no network, builds offline from the vendored dependency set,
/// and gets nothing from the host: no environment, no Docker socket, no gh
/// config. `timeout` inside the container stops the run at `limit`, and
/// `cargo mutants` keeps what it found so far.
pub fn container_command(image: &str, name: &str, workspace: &Path, diff_file: &Path, limit: Duration) -> Vec<String> {
    let ws = workspace.display().to_string();
    let diff = diff_file.display().to_string();
    let mut argv: Vec<String> = vec![
        "docker".into(),
        "run".into(),
        "--rm".into(),
        "--name".into(),
        name.into(),
        "--network".into(),
        "none".into(),
        "--memory".into(),
        "8g".into(),
        "--mount".into(),
        format!("type=bind,src={ws},dst={ws}"),
    ];
    if !diff_file.starts_with(workspace) {
        argv.push("--mount".into());
        argv.push(format!("type=bind,src={diff},dst={diff},readonly"));
    }
    argv.extend(
        ["--workdir", &ws, "--env", "CARGO_NET_OFFLINE=true", image, "timeout", "--signal=INT"]
            .iter()
            .map(|s| s.to_string()),
    );
    argv.push(format!("{}s", limit.as_secs().max(1)));
    argv.push("cargo".into());
    argv.extend(mutants_args(&diff));
    argv.push("--output".into());
    argv.push(format!("{ws}/target"));
    argv
}

/// What a process printed and whether it was stopped at its limit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limited {
    pub stdout: String,
    pub timed_out: bool,
}

/// Runs `program` with a clean environment apart from `PATH`, kills it at
/// `limit`, and keeps what it printed on stdout either way.
pub fn run_with_limit(program: &str, args: &[&str], limit: Duration) -> Result<Limited, Error> {
    let mut child = Command::new(program)
        .args(args)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|e| Error::io(program, e))?;
    let mut pipe = child.stdout.take().expect("stdout is piped");
    let buf = Arc::new(Mutex::new(Vec::new()));
    let reader = {
        let buf = Arc::clone(&buf);
        thread::spawn(move || {
            let mut chunk = [0u8; 8192];
            while let Ok(n) = pipe.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                buf.lock().expect("stdout buffer").extend_from_slice(&chunk[..n]);
            }
        })
    };
    let started = Instant::now();
    let timed_out = loop {
        if child.try_wait().map_err(|e| Error::io(program, e))?.is_some() {
            break false;
        }
        if started.elapsed() >= limit {
            let _ = child.kill();
            let _ = child.wait();
            break true;
        }
        thread::sleep(Duration::from_millis(50));
    };
    // A grandchild may still hold the pipe after a kill: wait briefly, then
    // keep what was read.
    let grace = Instant::now();
    while !reader.is_finished() && (!timed_out || grace.elapsed() < Duration::from_secs(2)) {
        thread::sleep(Duration::from_millis(10));
    }
    if reader.is_finished() {
        let _ = reader.join();
    }
    let stdout = String::from_utf8_lossy(&buf.lock().expect("stdout buffer")).into_owned();
    Ok(Limited { stdout, timed_out })
}

/// What one mutation run left: `missed.txt`, partial when `timed_out`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MutationRun {
    pub missed: String,
    pub timed_out: bool,
}

/// The git, container and `gh` seam of the mutation pass.
pub trait MutationHost {
    /// The diff from `base` to `commit`.
    fn diff(&self, base: &str, commit: &str) -> Result<String, Error>;
    /// Runs `cargo mutants` on `commit` over `diff`, stopped at `limit`.
    fn run_mutants(&self, commit: &str, diff: &str, limit: Duration) -> Result<MutationRun, Error>;
    /// Opens an issue in the factory repo for Scott to review.
    fn open_issue(&self, title: &str, body: &str) -> Result<(), Error>;
}

/// The mutation report, the build's run record entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MutationReport {
    pub survivors: Vec<Mutant>,
    pub timed_out: bool,
}

impl MutationReport {
    pub fn to_json(&self) -> Value {
        let survivors: Vec<Value> = self
            .survivors
            .iter()
            .map(|m| json!({ "file": m.file, "line": m.line, "description": m.description }))
            .collect();
        json!({
            "survivors": survivors,
            "timed_out": self.timed_out,
            "limit_seconds": MUTATION_LIMIT.as_secs(),
        })
    }
}

/// Posts the result comment (once, per [`post_result`]), and only then takes
/// the base-to-commit diff, runs the mutants within [`MUTATION_LIMIT`] and
/// opens one hardening issue when any survivor is critical.
pub fn post_then_mutate<G: Github + ?Sized, H: MutationHost + ?Sized>(
    gh: &G,
    host: &H,
    issue: u64,
    id: &str,
    comment: &ResultComment,
) -> Result<MutationReport, Error> {
    post_result(gh, issue, comment)?;
    let diff = host.diff(&comment.base, &comment.commit)?;
    let run = host.run_mutants(&comment.commit, &diff, MUTATION_LIMIT)?;
    let survivors = parse_missed(&run.missed);
    let worst: Vec<&Mutant> = survivors.iter().filter(|m| critical(m)).collect();
    if !worst.is_empty() {
        let (title, body) = hardening_issue(id, &comment.commit, &worst);
        host.open_issue(&title, &body)?;
    }
    Ok(MutationReport { survivors, timed_out: run.timed_out })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_diff_outside_the_workspace_is_mounted_read_only() {
        let argv = container_command("img", "n", Path::new("/ws"), Path::new("/tmp/b.diff"), MUTATION_LIMIT);
        assert!(argv.iter().any(|a| a == "type=bind,src=/tmp/b.diff,dst=/tmp/b.diff,readonly"));
        assert!(argv.iter().any(|a| a == "900s"));
        let inside = container_command("img", "n", Path::new("/ws"), Path::new("/ws/target/b.diff"), MUTATION_LIMIT);
        assert!(!inside.iter().any(|a| a.contains("readonly")));
    }

    #[test]
    fn the_report_json_has_the_limit_in_seconds() {
        let r = MutationReport { survivors: vec![], timed_out: false };
        assert_eq!(r.to_json()["limit_seconds"], 900);
    }
}
