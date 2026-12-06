//! Starting a run: the [`Runner`] Strategy and its Docker implementation.
//!
//! The rig container gets the workspace read-write, the puzzle read-only, the
//! internal network whose only other member is the LiteLLM proxy, and exactly
//! two environment variables: the rig's proxy key and the proxy's base URL.
//! Nothing else from the controller's environment enters it: no `GH_TOKEN`, no
//! gh config and no Docker socket.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use factory_core::Rig;

use crate::Error;
use crate::stream::{Counters, StreamReader};

/// Where the workspace is mounted in a rig container, and its working directory.
pub const RIG_WORKSPACE: &str = "/work";
/// Where the puzzle text and input are mounted, read-only.
pub const RIG_PUZZLE: &str = "/puzzle";
/// The prompt file [`DockerRunner::run`] reads from its run directory.
pub const PROMPT_FILE: &str = "prompt.md";
/// The event stream [`DockerRunner::run`] writes to its run directory.
pub const STREAM_FILE: &str = "stream.jsonl";
/// The harness's stderr, written beside the stream.
pub const STDERR_FILE: &str = "stderr.log";

/// One rig container.
#[derive(Debug, Clone)]
pub struct RunSpec {
    /// The container's name, so the whole container can be stopped.
    pub name: String,
    pub image: String,
    pub rig: Rig,
    /// Mounted read-write at [`RIG_WORKSPACE`].
    pub workspace: PathBuf,
    /// The puzzle text and input, mounted read-only at [`RIG_PUZZLE`].
    pub puzzle_dir: Option<PathBuf>,
    /// The internal network shared only with the proxy.
    pub network: String,
    pub proxy_key: String,
    pub proxy_base_url: String,
}

/// A run's wall-clock limit and token budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub wall: Duration,
    pub token_budget: u64,
}

/// How a run ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunStatus {
    /// The harness exited by itself.
    Finished,
    /// Stopped at the wall-clock limit.
    WallClock,
    /// Stopped once its tokens passed the budget.
    TokenBudget,
}

/// A run's status and the counters read from its stream.
#[derive(Debug, Clone)]
pub struct RunResult {
    pub status: RunStatus,
    pub counters: Counters,
}

/// The Strategy that starts a run. A Docker runner and an AX runner are
/// interchangeable behind it.
pub trait Runner {
    fn run(&self, spec: &RunSpec, limits: &Limits) -> Result<RunResult, Error>;
}

/// Which limit a run has reached, if any. The wall clock wins when both hold.
pub fn check_limits(limits: &Limits, elapsed: Duration, tokens_used: u64) -> Option<RunStatus> {
    if elapsed >= limits.wall {
        Some(RunStatus::WallClock)
    } else if tokens_used > limits.token_budget {
        Some(RunStatus::TokenBudget)
    } else {
        None
    }
}

/// The container that runs a solver's binary on one case: the acceptance
/// runner's container command, with no network and an empty environment.
pub fn solver_container_command(
    image: &str,
    name: &str,
    binary: &Path,
    case_dir: &Path,
    memory_mb: u64,
    limit: Duration,
) -> Vec<String> {
    acceptance::container_command(image, name, binary, case_dir, memory_mb, limit)
}

/// Starts each run as a fresh one-shot `docker run` and stops it with
/// `docker kill` at its limits.
#[derive(Debug, Clone)]
pub struct DockerRunner {
    /// Holds [`PROMPT_FILE`] and receives [`STREAM_FILE`] and [`STDERR_FILE`].
    run_dir: Option<PathBuf>,
    memory: String,
    cpus: String,
    /// The prompt layers' flags for the harness (docs/plan.md#prompt-layers),
    /// placed among its own arguments.
    layer_flags: Vec<String>,
    /// A directory mounted read-only at [`crate::prompts::RIG_LAYERS`], holding
    /// the file a Claude Code seat appends to its system prompt.
    layers_dir: Option<PathBuf>,
}

impl Default for DockerRunner {
    fn default() -> Self {
        Self::new()
    }
}

impl DockerRunner {
    /// A runner with the default limits and no run directory: it builds
    /// commands, and [`Runner::run`] refuses to start without a run directory.
    pub fn new() -> Self {
        Self { run_dir: None, memory: "8g".into(), cpus: "6".into(), layer_flags: Vec::new(), layers_dir: None }
    }

    /// A runner for one run, reading its prompt from `run_dir/prompt.md` and
    /// writing the stream to `run_dir/stream.jsonl`.
    pub fn for_run(run_dir: impl Into<PathBuf>) -> Self {
        Self { run_dir: Some(run_dir.into()), ..Self::new() }
    }

    /// The same runner, passing the harness `flags` built from the seat's
    /// prompt layers, with `layers_dir` mounted read-only at
    /// [`crate::prompts::RIG_LAYERS`] when a flag names a file there.
    pub fn with_layers(mut self, flags: Vec<String>, layers_dir: Option<PathBuf>) -> Self {
        self.layer_flags = flags;
        self.layers_dir = layers_dir;
        self
    }

    /// The argv, program first, of the rig container. The prompt goes in on
    /// stdin, so it never appears in the argv.
    pub fn command(&self, spec: &RunSpec) -> Vec<String> {
        let (key_var, url_var) = proxy_vars(&spec.rig);
        let mut argv: Vec<String> = [
            "docker", "run", "--rm", "-i", "--name", &spec.name, "--network", &spec.network,
            "--memory", &self.memory, "--cpus", &self.cpus, "--cap-drop", "ALL",
            "--security-opt", "no-new-privileges", "--workdir", RIG_WORKSPACE,
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        argv.push("--mount".into());
        argv.push(format!("type=bind,src={},dst={RIG_WORKSPACE}", spec.workspace.display()));
        if let Some(p) = &spec.puzzle_dir {
            argv.push("--mount".into());
            argv.push(format!("type=bind,src={},dst={RIG_PUZZLE},readonly", p.display()));
        }
        if let Some(d) = &self.layers_dir {
            argv.push("--mount".into());
            argv.push(format!("type=bind,src={},dst={},readonly", d.display(), crate::prompts::RIG_LAYERS));
        }
        argv.push("--env".into());
        argv.push(format!("{key_var}={}", spec.proxy_key));
        argv.push("--env".into());
        argv.push(format!("{url_var}={}", spec.proxy_base_url));
        argv.push(spec.image.clone());
        let mut args = harness_args(&spec.rig).unwrap_or_default();
        // Codex reads its prompt from the trailing `-`, so its flags go before it.
        let at = if args.last().is_some_and(|a| a == "-") { args.len() - 1 } else { args.len() };
        args.splice(at..at, self.layer_flags.iter().cloned());
        argv.extend(args);
        argv
    }

    /// The argv that stops the whole container.
    pub fn stop_command(&self, name: &str) -> Vec<String> {
        vec!["docker".into(), "kill".into(), name.into()]
    }
}

/// The two variables a rig's harness reads to reach the proxy. Codex on the `litellm` provider
/// reads `LITELLM_API_KEY`, as images/puzzle/codex-config.toml names it.
fn proxy_vars(rig: &Rig) -> (&'static str, &'static str) {
    if rig.harness == "claude-code" || rig.provider == "anthropic" {
        ("ANTHROPIC_API_KEY", "ANTHROPIC_BASE_URL")
    } else if rig.provider == "litellm" {
        // pi's `litellm` provider in images/puzzle/pi-models.json.
        ("LITELLM_API_KEY", "LITELLM_BASE_URL")
    } else {
        ("OPENAI_API_KEY", "OPENAI_BASE_URL")
    }
}

/// The harness run headless with streaming output, reading its prompt on stdin.
fn harness_args(rig: &Rig) -> Result<Vec<String>, Error> {
    let args: Vec<&str> = match rig.harness.as_str() {
        "claude-code" => vec![
            "claude", "-p", "--model", &rig.model, "--output-format", "stream-json", "--verbose",
            "--dangerously-skip-permissions", "--bare",
        ],
        "pi" => vec!["pi", "-p", "--mode", "json", "--provider", &rig.provider, "--model", &rig.model],
        // Codex reads the proxy, its only provider, from images/puzzle/codex-config.toml, and the
        // prompt from stdin (`-`); `--json` writes its events as JSONL.
        "codex" => vec!["codex", "exec", "--json", "--model", &rig.model, "--skip-git-repo-check", "-"],
        other => return Err(Error::UnknownHarness(other.to_string())),
    };
    Ok(args.into_iter().map(String::from).collect())
}

impl Runner for DockerRunner {
    fn run(&self, spec: &RunSpec, limits: &Limits) -> Result<RunResult, Error> {
        self.run_observed(spec, limits, &mut |_| {})
    }
}

impl DockerRunner {
    /// [`Runner::run`], passing each line of the event stream to `on_line` as it arrives, so the
    /// Control Tower can count a run in progress.
    pub fn run_observed(&self, spec: &RunSpec, limits: &Limits, on_line: &mut dyn FnMut(&str)) -> Result<RunResult, Error> {
        harness_args(&spec.rig)?;
        let argv = self.command(spec);
        self.run_argv_observed(&argv, &spec.name, limits, on_line)
    }

    /// Runs a container from its full argv, program first, as
    /// [`DockerRunner::run_observed`] does: the prompt from the run
    /// directory on stdin, the stream into it, and `docker kill` of the
    /// container `name` at the limits. A seat whose mounts differ from a
    /// rig's, such as the explainer's, builds its own argv.
    pub fn run_argv_observed(
        &self,
        argv: &[String],
        name: &str,
        limits: &Limits,
        on_line: &mut dyn FnMut(&str),
    ) -> Result<RunResult, Error> {
        if argv.is_empty() {
            return Err(Error::Executor("an empty container command".into()));
        }
        let run_dir = self
            .run_dir
            .as_ref()
            .ok_or_else(|| Error::Executor("the Docker runner has no run directory".into()))?;
        let prompt_path = run_dir.join(PROMPT_FILE);
        let prompt = fs::read_to_string(&prompt_path).map_err(|e| Error::io(prompt_path.display(), e))?;
        let stream_path = run_dir.join(STREAM_FILE);
        let mut stream = fs::File::create(&stream_path).map_err(|e| Error::io(stream_path.display(), e))?;
        let stderr_path = run_dir.join(STDERR_FILE);
        let stderr = fs::File::create(&stderr_path).map_err(|e| Error::io(stderr_path.display(), e))?;

        let started = Instant::now();
        let mut child = Command::new(&argv[0])
            .args(&argv[1..])
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(stderr)
            .spawn()
            .map_err(|e| Error::Executor(format!("docker run: {e}")))?;

        let mut stdin = child.stdin.take().expect("stdin is piped");
        thread::spawn(move || {
            let _ = stdin.write_all(prompt.as_bytes());
        });
        let stdout = child.stdout.take().expect("stdout is piped");
        let (tx, rx) = mpsc::channel::<String>();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if tx.send(line).is_err() {
                    break;
                }
            }
        });

        let mut reader = StreamReader::default();
        let mut record = |reader: &mut StreamReader, line: String| -> Result<(), Error> {
            writeln!(stream, "{line}").map_err(|e| Error::io(stream_path.display(), e))?;
            reader.observe(&line);
            on_line(&line);
            Ok(())
        };
        let mut status = RunStatus::Finished;
        loop {
            match rx.recv_timeout(Duration::from_millis(250)) {
                Ok(line) => record(&mut reader, line)?,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
            if let Some(stop) = check_limits(limits, started.elapsed(), reader.counters.tokens) {
                status = stop;
                let stop_argv = self.stop_command(name);
                let _ = Command::new(&stop_argv[0])
                    .args(&stop_argv[1..])
                    .env_clear()
                    .env("PATH", std::env::var_os("PATH").unwrap_or_default())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
                let _ = child.kill();
                break;
            }
        }
        // Keep whatever the stream held up to the stop.
        while let Ok(line) = rx.try_recv() {
            record(&mut reader, line)?;
        }
        child.wait().map_err(|e| Error::Executor(format!("docker run: {e}")))?;
        Ok(RunResult { status, counters: reader.counters })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rig(harness: &str, provider: &str) -> Rig {
        Rig {
            name: "rig-c".into(),
            harness: harness.into(),
            model: "coder".into(),
            provider: provider.into(),
            effort: None,
        }
    }

    #[test]
    fn a_pi_rig_on_a_local_model_gets_openai_style_variables() {
        assert_eq!(proxy_vars(&rig("pi", "omlx")), ("OPENAI_API_KEY", "OPENAI_BASE_URL"));
        assert_eq!(proxy_vars(&rig("pi", "anthropic")), ("ANTHROPIC_API_KEY", "ANTHROPIC_BASE_URL"));
    }

    #[test]
    fn a_pi_rig_on_the_litellm_provider_gets_the_key_pi_reads_for_it() {
        // images/puzzle/pi-models.json: the `litellm` provider reads LITELLM_API_KEY.
        assert_eq!(proxy_vars(&rig("pi", "litellm")), ("LITELLM_API_KEY", "LITELLM_BASE_URL"));
    }

    #[test]
    fn an_unknown_harness_does_not_start() {
        let spec = RunSpec {
            name: "n".into(),
            image: "i".into(),
            rig: rig("opencode", "openai"),
            workspace: "/w".into(),
            puzzle_dir: None,
            network: "af-rigs".into(),
            proxy_key: "k".into(),
            proxy_base_url: "u".into(),
        };
        let limits = Limits { wall: Duration::from_secs(1), token_budget: 1 };
        let err = DockerRunner::for_run("/nonexistent").run(&spec, &limits).unwrap_err();
        assert!(matches!(err, Error::UnknownHarness(_)), "{err:?}");
    }

    #[test]
    fn a_runner_without_a_run_directory_does_not_start() {
        let spec = RunSpec {
            name: "n".into(),
            image: "i".into(),
            rig: rig("claude-code", "anthropic"),
            workspace: "/w".into(),
            puzzle_dir: None,
            network: "af-rigs".into(),
            proxy_key: "k".into(),
            proxy_base_url: "u".into(),
        };
        let limits = Limits { wall: Duration::from_secs(1), token_budget: 1 };
        assert!(DockerRunner::new().run(&spec, &limits).is_err());
    }
}
