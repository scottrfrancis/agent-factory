//! Starting a run: the [`Runner`] Strategy and its Docker implementation.
//!
//! The rig container gets the workspace read-write, the puzzle read-only, the
//! internal network whose only other member is the LiteLLM proxy, and exactly
//! two environment variables: the rig's proxy key and the proxy's base URL.
//! Nothing else from the controller's environment enters it: no `GH_TOKEN`, no
//! gh config and no Docker socket. An omp rig also gets its config overlay
//! ([`omp_config`]), mounted read-only at [`RIG_OMP`], and a writable home at
//! [`RIG_OMP_HOME`] holding its models file ([`omp_models_yml`]).

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use factory_core::Rig;
use serde_json::Value;

use crate::Error;
use crate::prompts::OMP_LSP;
use crate::remote::RIG_OMP_HOME;
use crate::stream::{Counters, StreamReader};

/// The internal network a rig container on dev joins, shared only with the proxy.
pub const NETWORK: &str = "af-rigs";
/// The proxy's address inside [`NETWORK`].
pub const PROXY_IN_NETWORK: &str = "http://litellm:4000";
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
/// The directory of an omp run's directory that holds its config overlay. It is a directory,
/// so the overlay stays out of the run's pushed files, which are the top-level files only.
pub const OMP_DIR: &str = "omp";
/// The overlay's file name, in [`OMP_DIR`] and under [`RIG_OMP`].
pub const OMP_CONFIG_FILE: &str = "config.yml";
/// Where an omp run's [`OMP_DIR`] is mounted, read-only.
pub const RIG_OMP: &str = "/omp";
/// The directory of an omp run's directory mounted writable at [`RIG_OMP_HOME`], omp's home: omp
/// writes a native addon there when it starts, and reads [`OMP_MODELS_FILE`] from it (B-79).
pub const OMP_HOME_DIR: &str = "omp-home";
/// omp's models file, in [`OMP_HOME_DIR`] and under [`RIG_OMP_HOME`] ([`omp_models_yml`]).
pub const OMP_MODELS_FILE: &str = "agent/models.yml";
/// The tools an omp rig is offered: no `web_search`, no `eval`, whose browser reaches the web,
/// and no `task`, so the line is a single agent (docs/plan.md#line-g-on-bladerunner14).
pub const OMP_TOOLS: &str = "read,edit,write,bash,grep,glob,todo";
/// The flag that keeps omp's language server off, which every omp seat passes unless its model sets
/// `lsp = true` (B-101).
pub const NO_LSP: &str = "--no-lsp";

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

/// The harnesses the Docker runner starts, each by its own arguments ([`harness_args`]): the
/// Strategy behind every seat takes a rig class on any of them (B-88).
pub const HARNESSES: [&str; 4] = ["claude-code", "pi", "codex", "omp"];

/// A run's wall-clock limit and token budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub wall: Duration,
    pub token_budget: u64,
}

impl Limits {
    /// A run's limits from a rig's or a role's limits in `config/rigs.toml` (B-88).
    pub fn of(l: &factory_core::rigs::Limits) -> Limits {
        Limits { wall: Duration::from_secs(l.wall_seconds), token_budget: l.tokens }
    }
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
    /// Stopped from outside, by a reset or a signal (B-82): the flag the runner was given with
    /// `with_stop` was set.
    Stopped,
}

/// Whether the flag a runner was given with `with_stop` is set.
pub(crate) fn stop_set(stop: &Option<Arc<AtomicBool>>) -> bool {
    stop.as_ref().is_some_and(|s| s.load(Ordering::SeqCst))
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
    /// The container's labels, each `key=value`, by which a line runner finds its containers (B-82).
    labels: Vec<String>,
    /// Set from outside to stop the run, as a line's reset or a `SIGTERM` does (B-82).
    stop: Option<Arc<AtomicBool>>,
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
        Self {
            run_dir: None,
            memory: "8g".into(),
            cpus: "6".into(),
            layer_flags: Vec::new(),
            layers_dir: None,
            labels: Vec::new(),
            stop: None,
        }
    }

    /// A runner for one run, reading its prompt from `run_dir/prompt.md` and
    /// writing the stream to `run_dir/stream.jsonl`.
    pub fn for_run(run_dir: impl Into<PathBuf>) -> Self {
        Self { run_dir: Some(run_dir.into()), ..Self::new() }
    }

    /// The same runner, passing the harness `flags` built from the seat's
    /// prompt layers, with `layers_dir` mounted read-only at
    /// [`crate::prompts::RIG_LAYERS`] when a flag names a file there. An
    /// [`OMP_LSP`] first among the flags is not passed: it starts omp without
    /// [`NO_LSP`] (B-101).
    pub fn with_layers(mut self, flags: Vec<String>, layers_dir: Option<PathBuf>) -> Self {
        self.layer_flags = flags;
        self.layers_dir = layers_dir;
        self
    }

    /// The same runner, giving the container `labels`, each `key=value`.
    pub fn with_labels(mut self, labels: Vec<String>) -> Self {
        self.labels = labels;
        self
    }

    /// The same runner, stopping the container with `docker kill` once `stop` is set, and
    /// ending the run as [`RunStatus::Stopped`].
    pub fn with_stop(mut self, stop: Arc<AtomicBool>) -> Self {
        self.stop = Some(stop);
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
        for label in &self.labels {
            argv.push("--label".into());
            argv.push(label.clone());
        }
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
        if let Some(d) = self.run_dir.as_ref().filter(|_| spec.rig.harness == "omp") {
            argv.push("--mount".into());
            argv.push(format!("type=bind,src={},dst={RIG_OMP},readonly", d.join(OMP_DIR).display()));
            argv.push("--mount".into());
            argv.push(format!("type=bind,src={},dst={RIG_OMP_HOME}", d.join(OMP_HOME_DIR).display()));
        }
        argv.push("--env".into());
        argv.push(format!("{key_var}={}", spec.proxy_key));
        argv.push("--env".into());
        argv.push(format!("{url_var}={}", spec.proxy_base_url));
        argv.push(spec.image.clone());
        let mut args = harness_args(&spec.rig).unwrap_or_default();
        // An omp seat whose model sets `lsp = true` starts with its language server (B-101).
        let flags = match self.layer_flags.split_first() {
            Some((first, rest)) if first == OMP_LSP => {
                args.retain(|a| a != NO_LSP);
                rest
            }
            _ => &self.layer_flags[..],
        };
        // Codex reads its prompt from the trailing `-`, so its flags go before it.
        let at = if args.last().is_some_and(|a| a == "-") { args.len() - 1 } else { args.len() };
        args.splice(at..at, flags.iter().cloned());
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

/// The harness run headless with streaming output, reading its prompt on stdin. `af-remote`
/// starts pi and Claude Code on BladeRunner14 with the same command (B-68).
pub(crate) fn harness_args(rig: &Rig) -> Result<Vec<String>, Error> {
    let model_ref = format!("{}/{}", rig.provider, rig.model);
    let config = format!("{RIG_OMP}/{OMP_CONFIG_FILE}");
    let args: Vec<&str> = match rig.harness.as_str() {
        "claude-code" => vec![
            "claude", "-p", "--model", &rig.model, "--output-format", "stream-json", "--verbose",
            "--dangerously-skip-permissions", "--bare",
        ],
        "pi" => vec!["pi", "-p", "--mode", "json", "--provider", &rig.provider, "--model", &rig.model],
        // Codex reads the proxy, its only provider, from images/puzzle/codex-config.toml, and the
        // prompt from stdin (`-`); `--json` writes its events as JSONL.
        "codex" => vec!["codex", "exec", "--json", "--model", &rig.model, "--skip-git-repo-check", "-"],
        // omp (oh-my-pi) with no session, extension, skill or rule of its own, no language server
        // unless the layer flags say so (B-101), the tools of [`OMP_TOOLS`], and the overlay of
        // [`omp_config`]; the prompt comes on stdin.
        "omp" => vec![
            "omp", "-p", "--mode", "json", "--no-session", "--no-title", NO_LSP, "--offline", "--no-extensions",
            "--no-skills", "--no-rules", "--tools", OMP_TOOLS, "--model", &model_ref, "--config", &config,
        ],
        other => return Err(Error::UnknownHarness(other.to_string())),
    };
    Ok(args.into_iter().map(String::from).collect())
}

/// A YAML double-quoted scalar holding `s`: a JSON string, which YAML reads as the same text.
fn yaml_string(s: &str) -> String {
    Value::String(s.to_string()).to_string()
}

/// The config overlay an omp run reads with `--config` (docs/plan.md#line-g-on-bladerunner14),
/// as block-style YAML. Edits replace text (`edit.mode: replace`), since Qwen models fail omp's
/// default hashline edits; tool calls are approved without asking (`yolo`), since the container
/// is the sandbox; and the rig's provider is declared at `spec.proxy_base_url`, the model
/// server's address on the rig's network, with the rig's model. `apiKey` names the variable
/// that holds the key, as pi's provider file does, so the overlay holds no secret.
pub fn omp_config(spec: &RunSpec) -> String {
    format!("edit:\n  mode: replace\ntools:\n  approvalMode: yolo\n{}", omp_models_yml(spec))
}

/// omp's `agent/models.yml` for a run (B-79): one OpenAI-compatible provider, named as the rig's
/// `provider` so `--model` finds it, at `spec.proxy_base_url`, serving the rig's model alone.
/// `apiKey` names the variable [`DockerRunner::command`] sets to the key, so the file holds no
/// secret. On dev the address is the proxy's, which makes the proxy omp's only provider.
pub fn omp_models_yml(spec: &RunSpec) -> String {
    let (key_var, _) = proxy_vars(&spec.rig);
    format!(
        "providers:\n  {}:\n    baseUrl: {}\n    api: openai-completions\n    apiKey: {}\n    models:\n      - id: {}\n",
        yaml_string(&spec.rig.provider),
        yaml_string(&spec.proxy_base_url),
        yaml_string(key_var),
        yaml_string(&spec.rig.model),
    )
}

/// Writes `text` to `path`, creating its directory first.
fn write_with_parents(path: &Path, text: &str) -> Result<(), Error> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| Error::io(dir.display(), e))?;
    }
    fs::write(path, text).map_err(|e| Error::io(path.display(), e))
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
        let mut argv = self.command(spec);
        if spec.rig.harness == "omp" {
            // omp stops itself at the wall limit, as the runner would stop it.
            argv.extend(["--max-time".to_string(), limits.wall.as_secs().to_string()]);
            if let Some(dir) = &self.run_dir {
                write_with_parents(&dir.join(OMP_DIR).join(OMP_CONFIG_FILE), &omp_config(spec))?;
                write_with_parents(&dir.join(OMP_HOME_DIR).join(OMP_MODELS_FILE), &omp_models_yml(spec))?;
            }
        }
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
            let stopped = || stop_set(&self.stop).then_some(RunStatus::Stopped);
            if let Some(stop) = check_limits(limits, started.elapsed(), reader.counters.tokens).or_else(stopped) {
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
    fn the_runner_starts_each_harness_it_names_and_no_other() {
        for h in HARNESSES {
            assert!(harness_args(&rig(h, "litellm")).is_ok(), "{h}");
        }
        assert!(harness_args(&rig("emacs", "litellm")).is_err());
    }

    #[test]
    fn a_runs_limits_are_its_configured_wall_seconds_and_tokens() {
        let l = factory_core::rigs::Limits { wall_seconds: 90, tokens: 7, ..factory_core::rigs::DEFAULT_LIMITS };
        assert_eq!(Limits::of(&l), Limits { wall: Duration::from_secs(90), token_budget: 7 });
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

    fn omp_spec() -> RunSpec {
        RunSpec {
            name: "af-rig-g".into(),
            image: "af-puzzle:omp".into(),
            rig: Rig { name: "rig-g".into(), harness: "omp".into(), model: "m".into(), provider: "llama".into(), effort: None },
            workspace: "/w".into(),
            puzzle_dir: None,
            network: "af-g".into(),
            proxy_key: "sk-secret".into(),
            proxy_base_url: "http://llama:8080/v1".into(),
        }
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("runner-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn an_omp_run_mounts_its_overlay_directory_read_only_where_config_names_it() {
        let dir = tmp("mount");
        let argv = DockerRunner::for_run(&dir).command(&omp_spec());
        let mount = format!("type=bind,src={},dst={RIG_OMP},readonly", dir.join(OMP_DIR).display());
        let at = argv.iter().position(|a| *a == mount).unwrap_or_else(|| panic!("{mount} not in {argv:?}"));
        assert_eq!(argv[at - 1], "--mount");
        let config = argv.iter().position(|a| a == "--config").expect("--config");
        assert_eq!(argv[config + 1], format!("{RIG_OMP}/{OMP_CONFIG_FILE}"));
        assert!(at < argv.iter().position(|a| a == "af-puzzle:omp").unwrap(), "a docker option, before the image");
    }

    #[test]
    fn another_harness_gets_no_overlay() {
        let mut s = omp_spec();
        s.rig.harness = "pi".into();
        let argv = DockerRunner::for_run(tmp("pi-mount")).command(&s);
        assert!(!argv.iter().any(|a| a.contains(RIG_OMP) || a == "--config" || a == "--max-time"), "{argv:?}");
    }

    #[test]
    fn an_omp_run_writes_its_overlay_before_it_starts() {
        let dir = tmp("write");
        let limits = Limits { wall: Duration::from_secs(1), token_budget: 1 };
        // No prompt file, so the run stops before any process starts.
        assert!(DockerRunner::for_run(&dir).run(&omp_spec(), &limits).is_err());
        assert_eq!(fs::read_to_string(dir.join(OMP_DIR).join(OMP_CONFIG_FILE)).unwrap(), omp_config(&omp_spec()));
    }

    #[test]
    fn the_overlay_names_the_variable_that_holds_the_key() {
        let text = omp_config(&omp_spec());
        assert!(text.contains("    apiKey: \"OPENAI_API_KEY\"\n"), "{text}");
        assert!(!text.contains("sk-secret"));
        let mut s = omp_spec();
        s.rig.provider = "litellm".into();
        assert!(omp_config(&s).contains("    apiKey: \"LITELLM_API_KEY\"\n"));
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
