//! `af-remote`, the forced command on BladeRunner14's SSH key for dev
//! (docs/plan.md#line-g-on-bladerunner14, ADR-0014). Like hasami's helpers it takes no free
//! arguments: sshd puts the client's request in `SSH_ORIGINAL_COMMAND`, which must be one of the
//! four [`Request`]s exactly.
//!
//! - `run` reads the seat's bundle from standard input and checks it whole before it writes
//!   anything: the five members, the paths and `seat.json` ([`SeatFile`]). It refuses the seat
//!   while the laptop's own `llama-qwen36` service holds the GPU, starts the model container on
//!   the internal network `af-g` if it is not running and waits for its health, then runs the
//!   rig's container and copies its events to standard output line by line. A hangup, a
//!   standard output that is gone, or a parent that is gone ends the session, and the rig's
//!   container is killed with it. Once the command wrapping the rig has ended, `docker inspect`
//!   says whether the rig's container exists; when it does not, the rig never started.
//! - `collect NAME` writes the run's workspace and the container's own times as a tar, then
//!   deletes the run's directory and container. Without a container NAME it fails and keeps
//!   the run's directory.
//! - `stop` stops the model container. `versions` prints omp's version, the llama.cpp image and
//!   the model file's SHA-256, while a model container runs, its kind, and pi's and Claude Code's
//!   versions in the rig's image when they can be read.
//!
//! A seat runs omp, pi or Claude Code, as its `seat.json` names it (B-68), each from the rig's
//! image against the model server on `af-g` ([`rig_argv`]); a seat that names none runs omp.
//!
//! A seat's `seat.json` may carry the model server's settings and omp's (B-65), which the helper
//! checks with the rest before it starts anything ([`Seat`]). A `llama` server is llama.cpp with
//! the seat's `args` after the helper's own flags and its `env` as `-e`; a `relay` server is the
//! relay script built into the helper ([`RELAY_JS`]) on the rig's image, which adds the laptop's
//! vLLM key to each request to its `upstream`. A seat without `server` gets the runbook's
//! settings. The model container carries the hash of its settings as a label, and a running one
//! whose settings differ from the seat's is removed and started again with the seat's.
//!
//! A seat whose `seat.json` holds a `plan` object runs as two units in series (B-71,
//! [`two_units`]): the plan unit with its own server, omp settings, prompt, layers and wall limit;
//! then, once the workspace is put back as it was but for `PLAN.md` and `TESTS.md` and an
//! `af_unit` line is printed, the build unit with the seat's own, on what is left of the seat's
//! wall. A plan unit that writes no `PLAN.md` ends the seat. Each unit finds its half of the
//! recipe in the workspace as `AGENTS.md` and `CLAUDE.md`, and `collect` returns each unit's
//! start and end in `times.json`'s `units` list.
//!
//! Each run and the model's life are wrapped in `systemd-inhibit`, so the laptop stays awake.
//! Exit status: [`DONE`], [`FAILED`], [`REFUSED`], [`MODEL_FAILED`], [`GPU_BUSY`] or
//! [`NOT_STARTED`]; a refusal or a failure prints nothing on standard output, and every note
//! goes to standard error.

use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use factory_core::Rig;
use serde_json::{Value, json};

use crate::prompts::{APPEND_FILE, OMP_REMOTE_KEYS, SYSTEM_PROMPT_WORDS, Sha256, system_prompt_flag};
use crate::remote::{
    BUILD_UNIT, Harness, LLAMA_IMAGE, MODEL_ALIAS, MODEL_CONTAINER, MODEL_PORT, NETWORK, PLAN_MEMBER, PLAN_UNIT, PROVIDER,
    RECIPE_FILES, RIG_IMAGE, RIG_OMP_HOME, Request, SeatFile, THINKING_DEFAULT, Versions, is_version_word,
};
use crate::runner::{NO_LSP, OMP_TOOLS, RIG_PUZZLE, RIG_WORKSPACE, harness_args};
use crate::tar;

pub const DONE: u8 = 0;
pub const FAILED: u8 = 1;
pub const REFUSED: u8 = 2;
pub const MODEL_FAILED: u8 = 3;
pub const GPU_BUSY: u8 = 4;
/// The rig never ran: its container does not exist once the command wrapping it has ended, or
/// its `docker run` exited 125 to 127.
pub const NOT_STARTED: u8 = 5;

/// The laptop's own model service, which holds the GPU while it runs.
pub const GPU_SERVICE: &str = "llama-qwen36";
/// Where the model file is mounted in the model container.
const MODEL_IN_CONTAINER: &str = "/models/model.gguf";
/// The overlay omp reads with `--config`, in the run's `omp` directory.
const OMP_OVERLAY: &str = "config.yml";
/// The largest bundle `run` reads.
const MAX_BUNDLE: u64 = 1 << 30;
/// How long the model may take to answer its health check when `AF_REMOTE_MODEL_WAIT_SECONDS`
/// is not set: it loads 20-odd GB.
const DEFAULT_MODEL_WAIT: u64 = 600;
/// How long a run may go past its own wall limit before the helper kills it, in case the
/// session that should end it never does.
const WALL_GRACE: Duration = Duration::from_secs(60);
/// The bundle's top-level members.
const MEMBERS: [&str; 5] = ["seat.json", "prompt.md", "work", "puzzle", "layers"];
/// The runbook's llama.cpp settings with one slot, which a seat without `server` gets.
const FIXED_ARGS: [&str; 15] = [
    "--n-cpu-moe", "41", "--flash-attn", "on", "--spec-type", "draft-mtp", "--spec-draft-n-max", "3", "--ctx-size", "131072",
    "--parallel", "1", "--jinja", "--alias", MODEL_ALIAS,
];
/// The llama-server flags the helper owns, which a seat's `args` may not name, alone or as
/// `--flag=value`.
pub const OWNED_FLAGS: [&str; 5] = ["--model", "-m", "--host", "--port", "--api-key"];
/// What every `env` name of a llama seat starts with.
pub const ENV_PREFIX: &str = "LLAMA_ARG_";
/// The tools a seat may give omp: the default list, `eval`, whose browser has no route out of
/// `af-g`, and omp 19.1.1's other default tools (B-102). Two of its defaults stay out:
/// `web_search` needs the network, which the rig does not have, and `ask` needs a person at the
/// keyboard.
pub const OMP_TOOL_CHOICES: [&str; 14] = [
    "read", "edit", "write", "bash", "grep", "glob", "todo", "eval", "find", "task", "wait", "lsp", "ast_edit", "debug",
];
/// The sections of omp's overlay a seat may set.
pub const OVERLAY_SECTIONS: [&str; 2] = ["edit", "compaction"];
/// The model container's labels: the hash of its settings, and its kind.
pub const SETTINGS_LABEL: &str = "af.settings";
pub const KIND_LABEL: &str = "af.kind";
/// The relay, built in: it forwards each request to `UPSTREAM` with `VLLM_API_KEY` as a bearer
/// token, listening on [`MODEL_PORT`].
pub const RELAY_JS: &str = include_str!("relay.js");
/// Where the relay script is written, under the helper's home, and mounted in its container.
const RELAY_FILE: &str = "relay.js";
const RELAY_IN_CONTAINER: &str = "/relay/relay.js";
/// The laptop's vLLM key file, under its user's home: the relay's `--env-file`.
const RELAY_KEY: &str = ".config/llm/vllm.env";
/// The image's pi models file (`images/puzzle/pi-models.json`), whose providers a pi seat keeps.
pub const IMAGE_PI_MODELS: &str = include_str!("../../../images/puzzle/pi-models.json");
/// A pi seat's models file, written in the run's directory, and where it is mounted over the
/// image's.
const PI_MODELS: &str = "pi-models.json";
const RIG_PI_MODELS: &str = "/home/rig/.pi/agent/models.json";
/// The key a harness sends to the model server, which checks none and must never get a real one.
const PLACEHOLDER_KEY: &str = "none";
/// The paths of `work` the plan unit hands to the build unit as it left them (B-71).
pub const HAND_OFF: [&str; 2] = ["PLAN.md", "TESTS.md"];
/// Where `run` keeps a two-unit seat's units' times in its run directory, for `collect`.
const UNITS_FILE: &str = "units.json";

/// What the helper reads from its environment, and nothing else.
#[derive(Debug, Clone, Default)]
pub struct Env {
    /// `SSH_ORIGINAL_COMMAND`.
    pub request: Option<String>,
    /// `AF_REMOTE_HOME`: the run directories are `runs/<name>/` under it.
    pub home: Option<PathBuf>,
    /// `AF_REMOTE_MODEL_FILE`.
    pub model_file: Option<PathBuf>,
    /// `AF_REMOTE_MODEL_WAIT_SECONDS`.
    pub model_wait: Duration,
    /// The relay's key file, `$HOME/.config/llm/vllm.env`.
    pub relay_key: Option<PathBuf>,
}

impl Env {
    pub fn from_process() -> Env {
        let path = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
        Env {
            request: std::env::var("SSH_ORIGINAL_COMMAND").ok(),
            home: path("AF_REMOTE_HOME"),
            model_file: path("AF_REMOTE_MODEL_FILE"),
            model_wait: Duration::from_secs(
                std::env::var("AF_REMOTE_MODEL_WAIT_SECONDS").ok().and_then(|v| v.parse().ok()).unwrap_or(DEFAULT_MODEL_WAIT),
            ),
            relay_key: path("HOME").map(|h| h.join(RELAY_KEY)),
        }
    }
}

/// A note on standard error, which never fails the helper, even once the session is gone.
fn note(msg: &str) {
    let _ = writeln!(std::io::stderr(), "af-remote: {msg}");
}

/// Set by a hangup or a termination signal: the session has ended.
static HANGUP: AtomicBool = AtomicBool::new(false);

unsafe extern "C" {
    fn signal(signum: i32, handler: extern "C" fn(i32)) -> usize;
}

extern "C" fn on_signal(_: i32) {
    HANGUP.store(true, Ordering::SeqCst);
}

/// SIGHUP and SIGTERM, the same number on Linux and macOS.
const SIGHUP: i32 = 1;
const SIGTERM: i32 = 15;

fn install_signals() {
    // SAFETY: the handler only stores to an atomic, which is async-signal-safe.
    unsafe {
        signal(SIGHUP, on_signal);
        signal(SIGTERM, on_signal);
    }
}

/// The helper's entry point: the exit status.
pub fn main() -> u8 {
    install_signals();
    dispatch(&Env::from_process())
}

/// Runs the request in `env`.
pub fn dispatch(env: &Env) -> u8 {
    let Some(request) = env.request.as_deref().and_then(Request::parse) else {
        note(&format!("refused: {:?} is not a request", env.request.as_deref().unwrap_or("")));
        return REFUSED;
    };
    let Some(home) = env.home.as_deref() else {
        note("AF_REMOTE_HOME is not set");
        return FAILED;
    };
    match request {
        Request::Run => run(env, home),
        Request::Collect(name) => collect(home, &name),
        Request::Stop => stop(),
        Request::Versions => versions(env, home),
    }
}

// ---- docker and friends -------------------------------------------------------------------------

/// Runs `program` with `args`, its standard input closed and its standard error passed on.
/// Gives whether it exited 0 and what it printed, or `None` when it did not start.
fn call(program: &str, args: &[&str]) -> Option<(bool, String)> {
    let out = Command::new(program).args(args).stdin(Stdio::null()).stderr(Stdio::inherit()).output();
    match out {
        Ok(o) => Some((o.status.success(), String::from_utf8_lossy(&o.stdout).into_owned())),
        Err(e) => {
            note(&format!("{program}: {e}"));
            None
        }
    }
}

fn docker(args: &[&str]) -> Option<(bool, String)> {
    call("docker", args)
}

fn docker_ok(args: &[&str]) -> bool {
    docker(args).is_some_and(|(ok, _)| ok)
}

/// `systemd-inhibit`'s arguments that hold the laptop awake around a command, `why` saying for
/// what.
fn inhibit(why: &str) -> Vec<String> {
    ["systemd-inhibit", "--what=sleep:idle", "--who=af-remote", &format!("--why={why}"), "--mode=block"]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

/// Whether `systemctl is-active`, which exited 0 or not and printed `out`, says the unit holds
/// the GPU: it runs, starts or stops. `None` when it could not say, such as without a user bus,
/// which leaves the GPU's state unknown.
pub fn gpu_state(ok: bool, out: &str) -> Option<bool> {
    match out.trim() {
        "active" | "activating" | "reloading" | "deactivating" | "refreshing" => Some(true),
        "inactive" | "failed" | "unknown" | "maintenance" => Some(false),
        _ if ok => Some(true),
        _ => None,
    }
}

/// Whether the laptop's own model service holds the GPU; `None` when that cannot be told.
fn gpu_busy() -> Option<bool> {
    let (ok, out) = call("systemctl", &["--user", "is-active", GPU_SERVICE])?;
    let state = gpu_state(ok, &out);
    if state.is_none() {
        note(&format!("systemctl could not say whether {GPU_SERVICE} runs: {:?}", out.trim()));
    }
    state
}

/// Whether the model container is running: `Some(true)` running, `Some(false)` there but not
/// running, `None` not there.
fn model_running() -> Option<bool> {
    match docker(&["container", "inspect", "--format", "{{.State.Running}}", MODEL_CONTAINER]) {
        Some((true, out)) => Some(out.trim() == "true"),
        _ => None,
    }
}

/// What `docker container inspect` says of the model container.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelState {
    pub running: bool,
    /// Its labels, or `None` when the inspect does not show its config.
    pub labels: Option<BTreeMap<String, String>>,
}

/// The model container's state from `docker container inspect`'s JSON; `None` when it holds no
/// container.
pub fn model_state(inspect: &str) -> Option<ModelState> {
    let v: Value = serde_json::from_str(inspect).ok()?;
    let c = v.get(0)?;
    let labels = c.get("Config").map(|config| {
        config["Labels"]
            .as_object()
            .map(|m| m.iter().filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string()))).collect())
            .unwrap_or_default()
    });
    Some(ModelState { running: c["State"]["Running"].as_bool() == Some(true), labels })
}

/// Whether a seat whose settings hash is `settings` keeps the model container as it is: it runs
/// and carries that hash. An inspect that does not show the container's config says nothing of
/// its settings, and a running container is kept, as before B-65.
pub fn keeps(state: &ModelState, settings: &str) -> bool {
    state.running && state.labels.as_ref().is_none_or(|l| l.get(SETTINGS_LABEL).is_some_and(|h| h == settings))
}

/// The kind `versions` reports for a model container: its kind label while it runs, `llama`
/// when it has none.
pub fn server_kind(state: &ModelState) -> Option<String> {
    state.running.then(|| state.labels.as_ref().and_then(|l| l.get(KIND_LABEL).cloned()).unwrap_or_else(|| "llama".into()))
}

/// The model container as `docker container inspect` shows it, `None` when there is none. A
/// container whose inspect cannot be read is one that does not run, with unknown labels.
fn model_inspect() -> Option<ModelState> {
    match docker(&["container", "inspect", MODEL_CONTAINER]) {
        Some((true, out)) => Some(model_state(&out).unwrap_or(ModelState { running: false, labels: None })),
        _ => None,
    }
}

/// The llama.cpp container's argv after `docker`, without its labels: detached, on the internal
/// network alone, with the GPU and the model file read-only, and each of the seat's `env`
/// entries as `-e`. The image's own flags come first, then the seat's `args`, or the runbook's
/// settings with one slot for a seat without `server`.
pub fn llama_argv(model_file: &Path, settings: Option<(&[String], &[(String, String)])>) -> Vec<String> {
    let mount = format!("type=bind,src={},dst={MODEL_IN_CONTAINER},readonly", model_file.display());
    let port = MODEL_PORT.to_string();
    let mut argv: Vec<String> =
        ["run", "-d", "--name", MODEL_CONTAINER, "--network", NETWORK, "--gpus", "all", "--mount", &mount].iter().map(|s| s.to_string()).collect();
    for (k, v) in settings.map_or(&[][..], |(_, env)| env) {
        argv.push("-e".into());
        argv.push(format!("{k}={v}"));
    }
    argv.extend([LLAMA_IMAGE, "--model", MODEL_IN_CONTAINER, "--host", "0.0.0.0", "--port", &port].iter().map(|s| s.to_string()));
    match settings {
        Some((args, _)) => argv.extend(args.iter().cloned()),
        None => argv.extend(FIXED_ARGS.iter().map(|s| s.to_string())),
    }
    argv
}

/// The relay container's argv after `docker`, without its labels: named and listening as the
/// llama.cpp container is, on the internal network, the rig's image running the built-in relay
/// with the key from `key_file` and the upstream in `UPSTREAM`. No GPU and no capability; the key
/// is never in the argv.
pub fn relay_argv(upstream: &str, key_file: &Path, script: &Path) -> Vec<String> {
    let mount = format!("type=bind,src={},dst={RELAY_IN_CONTAINER},readonly", script.display());
    let key = key_file.display().to_string();
    let up = format!("UPSTREAM={upstream}");
    [
        "run", "-d", "--name", MODEL_CONTAINER, "--network", NETWORK, "--cap-drop", "ALL", "--security-opt", "no-new-privileges",
        "--env-file", &key, "-e", &up, "--mount", &mount, RIG_IMAGE, "node", RELAY_IN_CONTAINER,
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// `argv` with the model container's labels after `run -d`: the SHA-256 of the rest of the argv,
/// its settings, and `kind`.
pub fn labelled(argv: Vec<String>, kind: &str) -> Vec<String> {
    let hash = crate::prompts::sha256_hex(argv.join("\0").as_bytes());
    let labels = ["--label".to_string(), format!("{SETTINGS_LABEL}={hash}"), "--label".to_string(), format!("{KIND_LABEL}={kind}")];
    let mut out = argv;
    let at = out.len().min(2);
    out.splice(at..at, labels);
    out
}

/// The settings hash an argv of [`labelled`] carries.
pub fn settings_label(argv: &[String]) -> Option<&str> {
    let prefix = format!("{SETTINGS_LABEL}=");
    argv.windows(2).find_map(|w| if w[0] == "--label" { w[1].strip_prefix(&prefix) } else { None })
}

/// The model's health check after `docker`: `curl` from the model's own image, since the rig's
/// image has none, on the internal network.
pub fn health_argv() -> Vec<String> {
    let url = format!("http://{MODEL_CONTAINER}:{MODEL_PORT}/health");
    ["run", "--rm", "--network", NETWORK, "--entrypoint", "curl", LLAMA_IMAGE, "-fsS", "-o", "/dev/null", "--max-time", "5", &url]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

/// The rig container's argv after `docker`: on the internal network alone, with no key, no GPU
/// and no capability, the workspace writable and the puzzle and the layers read-only, running
/// the seat's harness headless with the prompt on standard input. Only the harness's own part
/// differs: omp's writable `.omp`, pi's models file read-only over the image's, or Claude Code's
/// environment ([`claude_env`]); then the command of [`harness_command`].
pub fn rig_argv(dir: &Path, seat: &Seat, appended: bool) -> Vec<String> {
    unit_argv(dir, &dir.join("layers"), seat, appended)
}

/// [`rig_argv`] with the layers from `layers`, for a unit of a two-unit seat (B-71).
pub fn unit_argv(dir: &Path, layers: &Path, seat: &Seat, appended: bool) -> Vec<String> {
    let (file, d) = (&seat.file, dir.display());
    let mut argv: Vec<String> = [
        "run", "-i", "--name", &file.run, "--network", NETWORK, "--memory", "8g", "--cpus", "4", "--cap-drop", "ALL",
        "--security-opt", "no-new-privileges", "--workdir", RIG_WORKSPACE,
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let mut mounts = vec![
        format!("type=bind,src={d}/work,dst={RIG_WORKSPACE}"),
        format!("type=bind,src={d}/puzzle,dst={RIG_PUZZLE},readonly"),
        format!("type=bind,src={},dst={},readonly", layers.display(), crate::prompts::RIG_LAYERS),
    ];
    match file.harness {
        Harness::Omp => mounts.push(format!("type=bind,src={d}/omp,dst={RIG_OMP_HOME}")),
        Harness::Pi => mounts.push(format!("type=bind,src={d}/{PI_MODELS},dst={RIG_PI_MODELS},readonly")),
        Harness::ClaudeCode => {}
    }
    for m in mounts {
        argv.push("--mount".into());
        argv.push(m);
    }
    if file.harness == Harness::ClaudeCode {
        for (k, v) in claude_env(&file.model) {
            argv.push("-e".into());
            argv.push(format!("{k}={v}"));
        }
    }
    argv.push(RIG_IMAGE.into());
    argv.extend(harness_command(seat, appended));
    argv
}

/// The command the rig's image runs for the seat, after the image:
///
/// - omp with the seat's tools, the provider of `models.yml` and the overlay, without its language
///   server unless the seat's `omp.lsp` is true (B-101), then the adapters from the layers file,
///   with `--system-prompt` in place of `--append-system-prompt` when the seat's
///   `omp.system_prompt` is `replace` (B-100), the thinking setting unless it is `default`, and
///   the wall limit;
/// - pi or Claude Code as the Docker runner starts them on dev ([`harness_args`]), pi on the
///   [`PROVIDER`] provider, then the adapters from the layers file: pi's
///   `--append-system-prompt`, then its `--thinking` unless it is `default`, and Claude Code's
///   `--append-system-prompt-file`, since its `--append-system-prompt` would append the path as
///   text. Claude Code takes no thinking word: its own setting is `effort`.
pub fn harness_command(seat: &Seat, appended: bool) -> Vec<String> {
    let file = &seat.file;
    let layers_file = format!("{}/{APPEND_FILE}", crate::prompts::RIG_LAYERS);
    let thinking = (file.thinking != THINKING_DEFAULT).then(|| ["--thinking".to_string(), file.thinking.clone()]);
    let mut cmd: Vec<String> = match file.harness {
        Harness::Omp => {
            let model = format!("{PROVIDER}/{}", file.model);
            let config = format!("{RIG_OMP_HOME}/{OMP_OVERLAY}");
            let tools = seat.omp.tools.as_ref().map_or_else(|| OMP_TOOLS.to_string(), |t| t.join(","));
            let mut cmd: Vec<String> = [
                "omp", "-p", "--mode", "json", "--no-session", "--no-title", NO_LSP, "--offline", "--no-extensions",
                "--no-skills", "--no-rules", "--tools", &tools, "--model", &model, "--config", &config,
            ]
            .iter()
            .map(|s| s.to_string())
            .collect();
            if seat.omp.lsp {
                cmd.retain(|a| a != NO_LSP);
            }
            cmd
        }
        Harness::Pi | Harness::ClaudeCode => {
            let harness = file.harness.word().to_string();
            let rig = Rig { name: file.run.clone(), harness, model: file.model.clone(), provider: PROVIDER.into(), effort: None };
            harness_args(&rig).unwrap_or_default()
        }
    };
    if appended {
        let flag = match file.harness {
            Harness::ClaudeCode => "--append-system-prompt-file",
            Harness::Omp => system_prompt_flag(seat.omp.replace_system_prompt),
            Harness::Pi => system_prompt_flag(false),
        };
        cmd.extend([flag.to_string(), layers_file]);
    }
    match file.harness {
        Harness::Omp => {
            cmd.extend(thinking.into_iter().flatten());
            cmd.extend(["--max-time".to_string(), file.wall_seconds.to_string()]);
        }
        Harness::Pi => cmd.extend(thinking.into_iter().flatten()),
        Harness::ClaudeCode => {}
    }
    cmd
}

/// The model server's address on `af-g`.
fn server_url() -> String {
    format!("http://{MODEL_CONTAINER}:{MODEL_PORT}")
}

/// A pi seat's models file: the image's providers as they are, and the [`PROVIDER`] provider at
/// the model server's OpenAI endpoint on `af-g`, serving the seat's model, with a placeholder key.
pub fn pi_models_json(model: &str) -> String {
    let mut doc: serde_json::Map<String, Value> = serde_json::from_str(IMAGE_PI_MODELS).unwrap_or_default();
    let mut providers = match doc.remove("providers") {
        Some(Value::Object(p)) => p,
        _ => serde_json::Map::new(),
    };
    let llama = json!({
        "baseUrl": format!("{}/v1", server_url()),
        "api": "openai-completions",
        "apiKey": PLACEHOLDER_KEY,
        "models": [{ "id": model }],
    });
    providers.insert(PROVIDER.into(), llama);
    doc.insert("providers".into(), Value::Object(providers));
    Value::Object(doc).to_string()
}

/// A Claude Code seat's environment, each passed with its value: the model server's Anthropic
/// endpoint, a placeholder key, the seat's model as the small model too, so no call goes
/// elsewhere, and no non-essential traffic.
pub fn claude_env(model: &str) -> Vec<(&'static str, String)> {
    vec![
        ("ANTHROPIC_BASE_URL", server_url()),
        ("ANTHROPIC_API_KEY", PLACEHOLDER_KEY.into()),
        ("ANTHROPIC_DEFAULT_HAIKU_MODEL", model.into()),
        ("ANTHROPIC_SMALL_FAST_MODEL", model.into()),
        ("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1".into()),
    ]
}

/// omp's `agent/models.yml`: the provider at the model server's address on `af-g`, serving the
/// seat's model, with the seat's `contextWindow` and `maxTokens` when it sets them. The model
/// server holds no key the rig needs, so the key is a placeholder.
pub fn models_yml(model: &str, omp: &OmpSettings) -> String {
    let q = |s: &str| Value::String(s.to_string()).to_string();
    let mut text = format!(
        "providers:\n  {}:\n    baseUrl: {}\n    api: openai-completions\n    apiKey: {}\n    models:\n      - id: {}\n",
        q(PROVIDER),
        q(&format!("{}/v1", server_url())),
        q(PLACEHOLDER_KEY),
        q(model),
    );
    for (key, n) in [("contextWindow", omp.context_window), ("maxTokens", omp.max_tokens)] {
        if let Some(n) = n {
            text.push_str(&format!("        {key}: {n}\n"));
        }
    }
    text
}

/// The overlay omp reads with `--config`: edits replace text, since Qwen models fail omp's
/// hashline edits, and tool calls need no approval, since the container is the sandbox.
pub const OVERLAY: &str = "edit:\n  mode: replace\ntools:\n  approvalMode: yolo\n";

/// The overlay with a seat's `overlay` merged in, section by section, the seat's keys winning
/// inside each; `tools.approvalMode` stays `yolo`. Without one it is [`OVERLAY`].
pub fn overlay_yml(overlay: &serde_json::Map<String, Value>) -> String {
    let mut doc = json!({ "edit": { "mode": "replace" }, "tools": { "approvalMode": "yolo" } });
    for (section, keys) in overlay {
        let into = doc.as_object_mut().expect("an object").entry(section.clone()).or_insert_with(|| json!({}));
        if let (Some(into), Some(keys)) = (into.as_object_mut(), keys.as_object()) {
            into.extend(keys.iter().map(|(k, v)| (k.clone(), v.clone())));
        }
    }
    doc["tools"]["approvalMode"] = json!("yolo");
    let mut text = String::new();
    yaml_block(doc.as_object().expect("an object"), 0, &mut text);
    text
}

/// Block-style YAML of `map` at `indent`, its keys plain: [`OmpSettings::parse`] lets through
/// only plain keys.
fn yaml_block(map: &serde_json::Map<String, Value>, indent: usize, out: &mut String) {
    let pad = " ".repeat(indent);
    for (k, v) in map {
        match v.as_object() {
            Some(inner) if !inner.is_empty() => {
                out.push_str(&format!("{pad}{k}:\n"));
                yaml_block(inner, indent + 2, out);
            }
            _ => out.push_str(&format!("{pad}{k}: {}\n", yaml_scalar(v))),
        }
    }
}

/// A value on one line of YAML: a word YAML reads as that string bare, any other string quoted,
/// and everything else as its JSON, which YAML reads the same.
fn yaml_scalar(v: &Value) -> String {
    match v {
        Value::String(s) if is_plain_word(s) => s.clone(),
        other => other.to_string(),
    }
}

/// A string YAML reads as itself unquoted: a letter or `_`, then letters, digits, `_`, `-` and
/// `.`, and not a word YAML reads as a boolean or null.
fn is_plain_word(s: &str) -> bool {
    const SPECIAL: [&str; 9] = ["true", "false", "yes", "no", "on", "off", "y", "n", "null"];
    let mut b = s.bytes();
    b.next().is_some_and(|c| c.is_ascii_alphabetic() || c == b'_')
        && b.all(|c| c.is_ascii_alphanumeric() || b"_-.".contains(&c))
        && !SPECIAL.contains(&s.to_ascii_lowercase().as_str())
}

// ---- a seat's settings ---------------------------------------------------------------------------

/// The model server a seat asks for (B-65).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Server {
    /// llama.cpp with these arguments after the helper's own, and these `LLAMA_ARG_` variables.
    Llama { args: Vec<String>, env: Vec<(String, String)> },
    /// The relay to an `http` upstream.
    Relay { upstream: String },
}

impl Server {
    pub fn kind(&self) -> &'static str {
        match self {
            Server::Llama { .. } => "llama",
            Server::Relay { .. } => "relay",
        }
    }

    /// Checks `seat.json`'s `server`: a `kind` of `llama` or `relay`, and only that kind's keys,
    /// each checked. The error names what failed.
    pub fn parse(v: &Value) -> Result<Server, String> {
        let m = v.as_object().ok_or("seat.json: server is not an object")?;
        let kind = m.get("kind").and_then(Value::as_str).ok_or("seat.json: server has no kind")?;
        let keys: &[&str] = match kind {
            "llama" => &["kind", "args", "env"],
            "relay" => &["kind", "upstream"],
            _ => return Err(format!("seat.json: server kind {kind:?} is neither llama nor relay")),
        };
        if let Some(k) = m.keys().find(|k| !keys.contains(&k.as_str())) {
            return Err(format!("seat.json: server {k:?} is not a setting of a {kind} server"));
        }
        if kind == "relay" {
            let upstream = m.get("upstream").and_then(Value::as_str).ok_or("seat.json: a relay server needs an upstream")?;
            if !is_http_url(upstream) {
                return Err(format!("seat.json: server upstream {upstream:?} is not an http URL"));
            }
            return Ok(Server::Relay { upstream: upstream.to_string() });
        }
        let args = match m.get("args") {
            None => Vec::new(),
            Some(Value::Array(a)) => a
                .iter()
                .map(|x| x.as_str().filter(|s| !s.contains('\0')).map(str::to_string))
                .collect::<Option<Vec<String>>>()
                .ok_or("seat.json: server args are not all strings")?,
            Some(_) => return Err("seat.json: server args is not a list".into()),
        };
        if let Some(flag) = args.iter().find_map(|a| owned_flag(a)) {
            return Err(format!("seat.json: server args name {flag}, which af-remote owns"));
        }
        let env = match m.get("env") {
            None => Vec::new(),
            Some(Value::Object(e)) => e.iter().map(|(k, v)| env_entry(k, v)).collect::<Result<Vec<_>, String>>()?,
            Some(_) => return Err("seat.json: server env is not a table".into()),
        };
        Ok(Server::Llama { args, env })
    }
}

/// The flag of [`OWNED_FLAGS`] that `arg` is, alone or with `=value`.
fn owned_flag(arg: &str) -> Option<&'static str> {
    OWNED_FLAGS.into_iter().find(|f| arg.strip_prefix(f).is_some_and(|rest| rest.is_empty() || rest.starts_with('=')))
}

/// One `env` entry as `-e` takes it: a name of [`ENV_PREFIX`] and capitals, digits and `_`, and
/// a string, number or boolean.
fn env_entry(name: &str, v: &Value) -> Result<(String, String), String> {
    let rest = name.strip_prefix(ENV_PREFIX).unwrap_or_default();
    if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_') {
        return Err(format!("seat.json: server env {name:?} is not {ENV_PREFIX} and a name"));
    }
    let value = match v {
        Value::String(s) if !s.contains('\0') => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        _ => return Err(format!("seat.json: server env {name:?} is not a string, number or boolean")),
    };
    Ok((name.to_string(), value))
}

/// An `http://` URL with a host, in printable ASCII.
fn is_http_url(s: &str) -> bool {
    let Some(rest) = s.strip_prefix("http://") else { return false };
    let host = rest.split('/').next().unwrap_or_default();
    !host.is_empty()
        && host.bytes().all(|b| b.is_ascii_alphanumeric() || b".-:[]".contains(&b))
        && rest.bytes().all(|b| b.is_ascii_graphic())
}

/// omp's settings for a seat (B-65): the model's context window and reply cap for `models.yml`,
/// the tools in place of the default, the overlay's `edit` and `compaction` keys, whether omp
/// starts with its language server (B-101), and whether the layers replace its system prompt
/// (B-100).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OmpSettings {
    pub context_window: Option<u64>,
    pub max_tokens: Option<u64>,
    pub tools: Option<Vec<String>>,
    pub overlay: serde_json::Map<String, Value>,
    /// Whether omp starts with its language server, without `--no-lsp`; off unless the seat sets it.
    pub lsp: bool,
    /// Whether omp takes the layers file with `--system-prompt`, as its whole system prompt: the
    /// seat's `system_prompt` is `replace`. Off for `append` or no key.
    pub replace_system_prompt: bool,
}

impl OmpSettings {
    /// Checks `seat.json`'s `omp`: only [`OMP_REMOTE_KEYS`], the window and the cap whole numbers
    /// above 0, the tools a non-empty list of [`OMP_TOOL_CHOICES`], the overlay tables of
    /// [`OVERLAY_SECTIONS`] with plain keys, `lsp` a boolean, and `system_prompt` one of
    /// [`SYSTEM_PROMPT_WORDS`]. The error names what failed.
    pub fn parse(v: &Value) -> Result<OmpSettings, String> {
        let m = v.as_object().ok_or("seat.json: omp is not an object")?;
        if let Some(k) = m.keys().find(|k| !OMP_REMOTE_KEYS.contains(&k.as_str())) {
            return Err(format!("seat.json: omp {k:?} is not one of {OMP_REMOTE_KEYS:?}"));
        }
        let whole = |k: &str| match m.get(k) {
            None => Ok(None),
            Some(v) => v.as_u64().filter(|n| *n > 0).map(Some).ok_or(format!("seat.json: omp {k} is not a whole number above 0")),
        };
        let tools = match m.get("tools") {
            None => None,
            Some(Value::Array(a)) if !a.is_empty() => {
                let mut tools = Vec::new();
                for t in a {
                    let t = t.as_str().ok_or("seat.json: omp tools are not all strings")?;
                    if !OMP_TOOL_CHOICES.contains(&t) {
                        return Err(format!("seat.json: omp tools name {t:?}, which is not one of {OMP_TOOL_CHOICES:?}"));
                    }
                    tools.push(t.to_string());
                }
                Some(tools)
            }
            Some(_) => return Err("seat.json: omp tools is not a list of tools".into()),
        };
        let overlay = match m.get("overlay") {
            None => serde_json::Map::new(),
            Some(Value::Object(o)) => {
                for (section, keys) in o {
                    if !OVERLAY_SECTIONS.contains(&section.as_str()) {
                        return Err(format!("seat.json: omp overlay section {section:?} is not one of {OVERLAY_SECTIONS:?}"));
                    }
                    let keys = keys.as_object().ok_or_else(|| format!("seat.json: omp overlay {section} is not a table"))?;
                    plain_keys(keys)?;
                }
                o.clone()
            }
            Some(_) => return Err("seat.json: omp overlay is not a table".into()),
        };
        let lsp = match m.get("lsp") {
            None => false,
            Some(Value::Bool(b)) => *b,
            Some(_) => return Err("seat.json: omp lsp is not a boolean".into()),
        };
        let replace_system_prompt = match m.get("system_prompt") {
            None => false,
            Some(Value::String(s)) if SYSTEM_PROMPT_WORDS.contains(&s.as_str()) => s == "replace",
            Some(_) => return Err(format!("seat.json: omp system_prompt is not one of {SYSTEM_PROMPT_WORDS:?}")),
        };
        Ok(OmpSettings {
            context_window: whole("context_window")?,
            max_tokens: whole("max_tokens")?,
            tools,
            overlay,
            lsp,
            replace_system_prompt,
        })
    }
}

/// Checks that every key of `map`, and of each table in it, is plain: a letter, then letters,
/// digits, `_` and `-`.
fn plain_keys(map: &serde_json::Map<String, Value>) -> Result<(), String> {
    for (k, v) in map {
        let mut b = k.bytes();
        let plain = b.next().is_some_and(|c| c.is_ascii_alphabetic()) && b.all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-');
        if !plain {
            return Err(format!("seat.json: omp overlay key {k:?} is not a plain key"));
        }
        if let Some(inner) = v.as_object() {
            plain_keys(inner)?;
        }
    }
    Ok(())
}

/// A seat as the helper runs it: its `seat.json`, the server's and omp's settings checked from
/// it, and a two-unit seat's plan unit (B-71).
#[derive(Debug, Clone, PartialEq)]
pub struct Seat {
    pub file: SeatFile,
    pub server: Option<Server>,
    pub omp: OmpSettings,
    /// The plan unit, as a seat of its own: the seat with the `plan` object's thinking, wall
    /// limit, server and omp settings.
    pub plan: Option<Box<Seat>>,
}

impl Seat {
    /// Checks the seat's `server` and `omp`, and the plan unit's; absent, a unit gets the fixed
    /// settings and omp's defaults.
    pub fn from_file(file: SeatFile) -> Result<Seat, String> {
        let server = file.server.as_ref().map(Server::parse).transpose()?;
        let omp = file.omp.as_ref().map(OmpSettings::parse).transpose()?.unwrap_or_default();
        let plan = match &file.plan {
            Some(p) => {
                let unit = SeatFile {
                    thinking: p.thinking.clone(),
                    wall_seconds: p.wall_seconds,
                    server: p.server.clone(),
                    omp: p.omp.clone(),
                    plan: None,
                    ..file.clone()
                };
                Some(Box::new(Seat::from_file(unit).map_err(|e| format!("plan: {e}"))?))
            }
            None => None,
        };
        Ok(Seat { file, server, omp, plan })
    }
}

// ---- run -----------------------------------------------------------------------------------------

/// Checks a bundle's members and reads its `seat.json`: only the five members at the top, with
/// `seat.json` and `prompt.md` as files and the other three as directories, and the seat's
/// settings ([`Seat::from_file`]). A `plan` member ([`check_plan_entry`]) comes with a `plan`
/// object in `seat.json`, and neither comes alone (B-71).
pub fn check_bundle(entries: &[tar::Entry]) -> Result<Seat, String> {
    let mut seat = None;
    let mut seen = [false; 5];
    let (mut plan_member, mut plan_prompt) = (false, false);
    for e in entries {
        let top = e.path.split('/').next().unwrap_or_default();
        if top == PLAN_MEMBER {
            plan_member = true;
            plan_prompt |= check_plan_entry(e)?;
            continue;
        }
        let at = MEMBERS.iter().position(|m| *m == top).ok_or_else(|| format!("{:?} is not a bundle member", e.path))?;
        seen[at] = true;
        let file = matches!(e.kind, tar::Kind::File(..));
        match top {
            "seat.json" | "prompt.md" if e.path != top || !file => return Err(format!("{top} must be a file")),
            "work" | "puzzle" | "layers" if e.path == top && file => return Err(format!("{top} must be a directory")),
            _ => {}
        }
        if let ("seat.json", tar::Kind::File(data, _)) = (top, &e.kind) {
            seat = Some(String::from_utf8(data.clone()).map_err(|_| "seat.json is not UTF-8".to_string())?);
        }
    }
    if let Some(i) = seen.iter().position(|s| !s) {
        return Err(format!("the bundle has no {}", MEMBERS[i]));
    }
    let seat = SeatFile::parse(&seat.unwrap_or_default()).and_then(Seat::from_file)?;
    match (plan_member, seat.plan.is_some()) {
        (true, false) => Err("the bundle has a plan member and seat.json no plan object".into()),
        (false, true) => Err("seat.json has a plan object and the bundle no plan member".into()),
        (true, true) if !plan_prompt => Err("the plan member has no prompt.md".into()),
        _ => Ok(seat),
    }
}

/// Checks an entry of the `plan` member: the member and its `layers` are directories,
/// `prompt.md` is a file, and nothing else is there but under `layers`. Gives whether the entry
/// is `prompt.md`.
pub fn check_plan_entry(e: &tar::Entry) -> Result<bool, String> {
    let file = matches!(e.kind, tar::Kind::File(..));
    let rest = e.path.strip_prefix(PLAN_MEMBER).unwrap_or_default();
    match rest {
        "" | "/layers" if file => Err(format!("{} must be a directory", e.path)),
        "/prompt.md" if !file => Err("plan/prompt.md must be a file".into()),
        "/prompt.md" => Ok(true),
        "" | "/layers" => Ok(false),
        r if r.starts_with("/layers/") => Ok(false),
        _ => Err(format!("{:?} is not a member of plan", e.path)),
    }
}

/// Writes the run's directory from the bundle: the members, and the harness's own files for the
/// seat's first unit ([`harness_files`]).
fn lay_out(dir: &Path, entries: &[tar::Entry], seat: &Seat) -> Result<(), String> {
    fs::create_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    tar::extract(entries, dir)?;
    for d in ["work", "puzzle", "layers"] {
        fs::create_dir_all(dir.join(d)).map_err(|e| format!("{d}: {e}"))?;
    }
    harness_files(dir, seat.plan.as_deref().unwrap_or(seat))
}

/// The harness's own files in the run's directory, from a unit's settings: for omp, `omp/`
/// holding `agent/models.yml` and the overlay; for pi, its models file.
fn harness_files(dir: &Path, seat: &Seat) -> Result<(), String> {
    match seat.file.harness {
        Harness::Omp => {
            fs::create_dir_all(dir.join("omp/agent")).map_err(|e| format!("omp/agent: {e}"))?;
            fs::write(dir.join("omp/agent/models.yml"), models_yml(&seat.file.model, &seat.omp)).map_err(|e| e.to_string())?;
            fs::write(dir.join("omp").join(OMP_OVERLAY), overlay_yml(&seat.omp.overlay)).map_err(|e| e.to_string())
        }
        Harness::Pi => fs::write(dir.join(PI_MODELS), pi_models_json(&seat.file.model)).map_err(|e| e.to_string()),
        Harness::ClaudeCode => Ok(()),
    }
}

/// Reads all of `r` up to `cap` bytes: `None` when it holds more.
pub fn read_capped(r: impl Read, cap: u64) -> std::io::Result<Option<Vec<u8>>> {
    let mut bytes = Vec::new();
    r.take(cap + 1).read_to_end(&mut bytes)?;
    Ok((bytes.len() as u64 <= cap).then_some(bytes))
}

fn run(env: &Env, home: &Path) -> u8 {
    let bytes = match read_capped(std::io::stdin(), MAX_BUNDLE) {
        Ok(Some(b)) => b,
        Ok(None) => {
            note("refused: the bundle is too large");
            return REFUSED;
        }
        Err(e) => {
            note(&format!("the bundle could not be read: {e}"));
            return FAILED;
        }
    };
    let checked = tar::read(&bytes).and_then(|entries| check_bundle(&entries).map(|seat| (entries, seat)));
    let (entries, seat) = match checked {
        Ok(x) => x,
        Err(e) => {
            note(&format!("refused: {e}"));
            return REFUSED;
        }
    };
    let dir = home.join("runs").join(&seat.file.run);
    if fs::symlink_metadata(&dir).is_ok() {
        note(&format!("refused: run {} exists already", seat.file.run));
        return REFUSED;
    }
    match gpu_busy() {
        Some(false) => {}
        Some(true) => {
            note(&format!("the GPU is busy: {GPU_SERVICE} is active"));
            return GPU_BUSY;
        }
        None => return FAILED,
    }
    if let Err(e) = fs::create_dir_all(home.join("runs")).map_err(|e| e.to_string()).and_then(|()| lay_out(&dir, &entries, &seat)) {
        note(&format!("the run directory could not be written: {e}"));
        return FAILED;
    }
    if !docker_ok(&["network", "inspect", NETWORK]) && !docker_ok(&["network", "create", "--internal", NETWORK]) {
        note(&format!("the network {NETWORK} could not be created"));
        return FAILED;
    }
    if let Some(plan) = seat.plan.as_deref() {
        return two_units(env, home, &dir, &seat, plan, &entries);
    }
    if let Err(code) = model_up(env, home, seat.server.as_ref()) {
        return code;
    }
    rig(&dir, &dir, &seat, has_adapters(&entries))
}

/// Whether the bundle holds the adapters, `layers/append-system-prompt.md`.
pub fn has_adapters(entries: &[tar::Entry]) -> bool {
    has_adapters_in(entries, "layers")
}

/// Whether the bundle holds the adapters in `layers`, a unit's layers member.
fn has_adapters_in(entries: &[tar::Entry], layers: &str) -> bool {
    entries.iter().any(|e| e.path == format!("{layers}/{APPEND_FILE}"))
}

/// Runs a two-unit seat (B-71): the model server with the plan unit's settings, the plan unit on
/// `work` with its recipe there, and, once `work` is put back as it was but for [`HAND_OFF`] and
/// the `af_unit` line is printed, the build unit with the seat's own settings, its recipe in
/// `work` and the seat's wall less the time since the plan unit started. Without a `PLAN.md` the
/// seat ends there. Each unit's start and end go to the run's [`UNITS_FILE`].
fn two_units(env: &Env, home: &Path, dir: &Path, seat: &Seat, plan: &Seat, entries: &[tar::Entry]) -> u8 {
    let (work, plan_dir) = (dir.join("work"), dir.join(PLAN_MEMBER));
    if let Err(code) = model_up(env, home, plan.server.as_ref()) {
        return code;
    }
    let before = match recipe_into(&plan_dir.join("layers"), &work).and_then(|()| snapshot(&work).map_err(|e| e.to_string())) {
        Ok(b) => b,
        Err(e) => {
            note(&format!("the plan unit's workspace could not be laid out: {e}"));
            return FAILED;
        }
    };
    let mut units = Vec::new();
    let started = Instant::now();
    let status = unit(dir, &plan_dir, plan, has_adapters_in(entries, &format!("{PLAN_MEMBER}/layers")), PLAN_UNIT, &mut units);
    if status != DONE {
        return status;
    }
    let plan_md = work.join(HAND_OFF[0]).is_file();
    let restored = match restore(&work, &before, &HAND_OFF) {
        Ok(n) => n,
        Err(e) => {
            note(&format!("the workspace could not be put back after the plan unit: {e}"));
            return FAILED;
        }
    };
    let line = format!("{{\"type\":\"af_unit\",\"unit\":\"{BUILD_UNIT}\",\"plan_md\":{plan_md},\"restored\":{restored}}}\n");
    let mut o = std::io::stdout().lock();
    if o.write_all(line.as_bytes()).and_then(|()| o.flush()).is_err() {
        return FAILED;
    }
    drop(o);
    if !plan_md {
        note("the plan unit wrote no PLAN.md: the build unit does not run");
        return DONE;
    }
    // The build unit's container takes the seat's name, which the plan unit's holds.
    let _ = docker(&["rm", "-f", &seat.file.run]);
    if let Err(code) = model_up(env, home, seat.server.as_ref()) {
        return code;
    }
    if let Err(e) = harness_files(dir, seat).and_then(|()| recipe_into(&dir.join("layers"), &work)) {
        note(&format!("the build unit's workspace could not be laid out: {e}"));
        return FAILED;
    }
    let wall = build_wall(seat.file.wall_seconds, started.elapsed());
    let build = Seat { file: SeatFile { wall_seconds: wall, ..seat.file.clone() }, ..seat.clone() };
    unit(dir, dir, &build, has_adapters(entries), BUILD_UNIT, &mut units)
}

/// Runs one unit of a two-unit seat from `member`, its prompt and layers, and keeps its start
/// and end, as the helper's clock has them, in the run's [`UNITS_FILE`].
fn unit(dir: &Path, member: &Path, seat: &Seat, appended: bool, name: &str, units: &mut Vec<Value>) -> u8 {
    let started_at = epoch_now();
    let status = rig(dir, member, seat, appended);
    units.push(json!({ "name": name, "started_at": started_at, "ended_at": epoch_now() }));
    if let Err(e) = fs::write(dir.join(UNITS_FILE), Value::Array(units.clone()).to_string()) {
        note(&format!("{UNITS_FILE}: {e}"));
    }
    status
}

fn epoch_now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

/// The build unit's wall limit: the seat's less the whole seconds, rounded up, since the plan
/// unit started, so the seat's total stays inside its wall; at least a second.
pub fn build_wall(seat_wall: u64, since_plan: Duration) -> u64 {
    let spent = since_plan.as_secs() + u64::from(since_plan.subsec_nanos() > 0);
    seat_wall.saturating_sub(spent).max(1)
}

/// Copies a unit's half of the recipe from its layers into `work`, where the harness reads its
/// context files.
fn recipe_into(layers: &Path, work: &Path) -> Result<(), String> {
    for f in RECIPE_FILES {
        let from = layers.join(f);
        if from.is_file() {
            fs::copy(&from, work.join(f)).map_err(|e| format!("{f}: {e}"))?;
        }
    }
    Ok(())
}

/// What a path in `work` is, for putting the workspace back after the plan unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PathKind {
    Dir,
    File,
    Link,
}

/// What a path in `work` holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    Dir,
    /// A file's bytes and permission bits.
    File(Vec<u8>, u32),
    Link(PathBuf),
}

impl Node {
    fn kind(&self) -> PathKind {
        match self {
            Node::Dir => PathKind::Dir,
            Node::File(..) => PathKind::File,
            Node::Link(_) => PathKind::Link,
        }
    }

    /// What `path`, of kind `kind`, holds.
    fn read(path: &Path, kind: PathKind) -> std::io::Result<Node> {
        use std::os::unix::fs::PermissionsExt;
        Ok(match kind {
            PathKind::Dir => Node::Dir,
            PathKind::File => Node::File(fs::read(path)?, fs::symlink_metadata(path)?.permissions().mode() & 0o7777),
            PathKind::Link => Node::Link(fs::read_link(path)?),
        })
    }
}

/// Every path under `root`, relative to it, with its kind; links are not followed. A top-level
/// entry named in `skip` is left out, with everything under it.
fn kinds(root: &Path, skip: &[&str]) -> std::io::Result<BTreeMap<PathBuf, PathKind>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![PathBuf::new()];
    while let Some(rel) = stack.pop() {
        for entry in fs::read_dir(root.join(&rel))? {
            let entry = entry?;
            if rel.as_os_str().is_empty() && skip.iter().any(|s| entry.file_name() == *s) {
                continue;
            }
            let path = rel.join(entry.file_name());
            let t = entry.file_type()?;
            let kind = if t.is_symlink() {
                PathKind::Link
            } else if t.is_dir() {
                stack.push(path.clone());
                PathKind::Dir
            } else {
                PathKind::File
            };
            out.insert(path, kind);
        }
    }
    Ok(out)
}

/// Every path under `root`, relative to it, with what it holds: the workspace before the plan
/// unit runs.
pub fn snapshot(root: &Path) -> std::io::Result<BTreeMap<PathBuf, Node>> {
    snapshot_but(root, &[])
}

/// [`snapshot`] without the top-level entries named in `skip`, such as a graph node's `target/`
/// (B-78), which [`restore_but`] with the same `skip` then leaves as it finds it.
pub fn snapshot_but(root: &Path, skip: &[&str]) -> std::io::Result<BTreeMap<PathBuf, Node>> {
    kinds(root, skip)?.into_iter().map(|(p, k)| Node::read(&root.join(&p), k).map(|n| (p, n))).collect()
}

/// Puts `root` back as `before` holds it, but for the paths `keep` names: deletes what was
/// added, and writes back what was changed or deleted. Gives the number of files and links
/// deleted or put back; directories are not counted.
pub fn restore(root: &Path, before: &BTreeMap<PathBuf, Node>, keep: &[&str]) -> std::io::Result<u64> {
    restore_but(root, before, keep, &[])
}

/// [`restore`] for a graph's edge (B-78), leaving alone the top-level entries named in `skip`, as
/// [`snapshot_but`] left them out. A kept path keeps everything under it, and a directory that
/// holds a kept path stays, with what else it holds put back.
pub fn restore_but<K: AsRef<Path>>(root: &Path, before: &BTreeMap<PathBuf, Node>, keep: &[K], skip: &[&str]) -> std::io::Result<u64> {
    use std::os::unix::fs::PermissionsExt;
    let kept = |p: &Path| keep.iter().any(|k| p.starts_with(k));
    let now = kinds(root, skip)?;
    // A directory now on the way to a kept path: removing it whole would remove the kept path.
    let shelters = |p: &Path| now.get(p) == Some(&PathKind::Dir) && keep.iter().any(|k| k.as_ref().starts_with(p));
    let mut n = 0;
    // What was added, or is now another kind of path, deepest first.
    for (path, kind) in now.iter().rev() {
        if kept(path) || shelters(path) || before.get(path).map(Node::kind) == Some(*kind) {
            continue;
        }
        let full = root.join(path);
        if *kind == PathKind::Dir {
            fs::remove_dir_all(&full)?;
        } else {
            fs::remove_file(&full)?;
            n += 1;
        }
    }
    // What was changed or deleted, each directory before what it holds.
    for (path, node) in before {
        if kept(path) || (shelters(path) && node.kind() != PathKind::Dir) {
            continue;
        }
        let full = root.join(path);
        let there = now.get(path) == Some(&node.kind());
        match node {
            Node::Dir => {
                fs::create_dir_all(&full)?;
                continue;
            }
            _ if there && Node::read(&full, node.kind())? == *node => continue,
            _ if there => fs::remove_file(&full)?,
            _ => {}
        }
        match node {
            Node::File(data, mode) => {
                fs::write(&full, data)?;
                fs::set_permissions(&full, fs::Permissions::from_mode(*mode))?;
            }
            Node::Link(target) => std::os::unix::fs::symlink(target, &full)?,
            Node::Dir => {}
        }
        n += 1;
    }
    Ok(n)
}

/// The model container's labelled argv for a seat's server: the relay, or llama.cpp with the
/// seat's settings or the fixed ones.
fn model_container_argv(env: &Env, home: &Path, server: Option<&Server>) -> Vec<String> {
    match server {
        Some(Server::Relay { upstream }) => {
            let key = env.relay_key.clone().unwrap_or_default();
            labelled(relay_argv(upstream, &key, &home.join(RELAY_FILE)), "relay")
        }
        llama => {
            let model = env.model_file.clone().unwrap_or_default();
            let settings = match llama {
                Some(Server::Llama { args, env: vars }) => Some((args.as_slice(), vars.as_slice())),
                _ => None,
            };
            labelled(llama_argv(&model, settings), "llama")
        }
    }
}

/// Starts the model container for the seat's server unless one with the same settings is
/// running, held awake for its life, and waits for its health. A container with other
/// settings, or one that does not run, is removed first. A model that does not start, stops,
/// or never answers in time is [`MODEL_FAILED`], and a sick one is stopped.
fn model_up(env: &Env, home: &Path, server: Option<&Server>) -> Result<(), u8> {
    let argv = model_container_argv(env, home, server);
    let settings = settings_label(&argv).unwrap_or_default().to_string();
    match model_inspect() {
        Some(state) if keeps(&state, &settings) => {}
        state => {
            if state.is_some() {
                let _ = docker(&["rm", "-f", MODEL_CONTAINER]);
            }
            start_model(env, home, server, &argv)?;
            // The model's life: `docker wait` returns when the container stops.
            let mut hold = inhibit("line G's model is up");
            hold.extend(["docker".to_string(), "wait".to_string(), MODEL_CONTAINER.to_string()]);
            let spawned = Command::new(&hold[0])
                .args(&hold[1..])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .process_group(0)
                .spawn();
            if let Err(e) = spawned {
                note(&format!("the model's inhibitor did not start: {e}"));
            }
        }
    }
    let argv = health_argv();
    let args: Vec<&str> = argv.iter().map(String::as_str).collect();
    let probe = || {
        if docker_ok(&args) {
            Probe::Healthy
        } else if model_running() == Some(true) {
            Probe::Loading
        } else {
            Probe::Stopped
        }
    };
    match await_health(env.model_wait, Duration::from_secs(1), probe) {
        Ok(()) => Ok(()),
        Err(Unhealthy::HungUp) => Err(FAILED),
        Err(Unhealthy::Stopped) => {
            note("the model container stopped while it loaded");
            Err(MODEL_FAILED)
        }
        Err(Unhealthy::TimedOut) => {
            note("the model never answered its health check");
            let _ = docker(&["stop", MODEL_CONTAINER]);
            Err(MODEL_FAILED)
        }
    }
}

/// Starts the model container from `argv`: the relay with its script written to the helper's
/// home and joined to the `bridge` network to reach its upstream, or llama.cpp on the model file.
fn start_model(env: &Env, home: &Path, server: Option<&Server>, argv: &[String]) -> Result<(), u8> {
    let relay = matches!(server, Some(Server::Relay { .. }));
    if relay {
        if !env.relay_key.as_deref().is_some_and(Path::is_file) {
            note(&format!("the relay's key file $HOME/{RELAY_KEY} is not a file"));
            return Err(MODEL_FAILED);
        }
        if let Err(e) = fs::write(home.join(RELAY_FILE), RELAY_JS) {
            note(&format!("the relay script could not be written: {e}"));
            return Err(MODEL_FAILED);
        }
    } else if !env.model_file.as_deref().is_some_and(Path::is_file) {
        note("AF_REMOTE_MODEL_FILE is not a file");
        return Err(MODEL_FAILED);
    }
    for cmd in start_commands(argv, relay) {
        let args: Vec<&str> = cmd.iter().map(String::as_str).collect();
        if !docker_ok(&args) {
            note(&format!("the model container did not start: docker {} failed", args.iter().take(2).copied().collect::<Vec<_>>().join(" ")));
            let _ = docker(&["rm", "-f", MODEL_CONTAINER]);
            return Err(MODEL_FAILED);
        }
    }
    Ok(())
}

/// The `docker` commands that start the model container from its labelled `argv`: the run, and
/// for the relay, joining the `bridge` network, by which it reaches its upstream.
pub fn start_commands(argv: &[String], relay: bool) -> Vec<Vec<String>> {
    let mut cmds = vec![argv.to_vec()];
    if relay {
        cmds.push(["network", "connect", "bridge", MODEL_CONTAINER].map(String::from).to_vec());
    }
    cmds
}

/// What one look at the model finds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Probe {
    /// It answers its health check.
    Healthy,
    /// It runs but does not answer yet.
    Loading,
    /// Its container is not running.
    Stopped,
}

/// Why the model never became healthy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unhealthy {
    Stopped,
    TimedOut,
    /// The session ended while the helper waited.
    HungUp,
}

/// Looks at the model every `pause` until it is healthy, it stops, the session hangs up, or
/// `wait` has passed.
pub fn await_health(wait: Duration, pause: Duration, mut probe: impl FnMut() -> Probe) -> Result<(), Unhealthy> {
    let deadline = Instant::now() + wait;
    loop {
        match probe() {
            Probe::Healthy => return Ok(()),
            Probe::Stopped => return Err(Unhealthy::Stopped),
            Probe::Loading => {}
        }
        if HANGUP.load(Ordering::SeqCst) {
            return Err(Unhealthy::HungUp);
        }
        if Instant::now() >= deadline {
            return Err(Unhealthy::TimedOut);
        }
        thread::sleep(pause);
    }
}

/// Why the session has ended, if it has: a signal, a standard output that is gone, or a parent
/// that is gone.
fn session_gone(gone: &AtomicBool, parent: u32) -> Option<&'static str> {
    if HANGUP.load(Ordering::SeqCst) {
        Some("the session hung up")
    } else if gone.load(Ordering::SeqCst) {
        Some("standard output is gone")
    } else if std::os::unix::process::parent_id() != parent {
        Some("the session's process is gone")
    } else {
        None
    }
}

/// Why a run is ended from outside: its session has ended, or the run is past `deadline`.
fn ended(gone: &AtomicBool, parent: u32, deadline: Instant) -> Option<&'static str> {
    session_gone(gone, parent).or_else(|| (Instant::now() >= deadline).then_some("the run is past its wall limit"))
}

/// When the helper kills a run that is still going: its wall limit and a grace after `start`.
pub fn rig_deadline(start: Instant, wall_seconds: u64) -> Instant {
    start + Duration::from_secs(wall_seconds) + WALL_GRACE
}

/// Runs the rig's container, held awake, copying its events to standard output as they come:
/// the prompt and the layers from `member`, the run's directory or a unit's member in it.
fn rig(dir: &Path, member: &Path, seat: &Seat, appended: bool) -> u8 {
    let prompt = match fs::read(member.join("prompt.md")) {
        Ok(p) => p,
        Err(e) => {
            note(&format!("prompt.md: {e}"));
            return FAILED;
        }
    };
    let mut argv = inhibit("line G's seat");
    argv.push("docker".into());
    argv.extend(unit_argv(dir, &member.join("layers"), seat, appended));
    let parent = std::os::unix::process::parent_id();
    let seat = &seat.file;
    let deadline = rig_deadline(Instant::now(), seat.wall_seconds);
    let mut child: Child =
        match Command::new(&argv[0]).args(&argv[1..]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit()).spawn() {
            Ok(c) => c,
            Err(e) => {
                note(&format!("the rig did not start: {e}"));
                return FAILED;
            }
        };
    let mut stdin = child.stdin.take().expect("stdin is piped");
    thread::spawn(move || {
        let _ = stdin.write_all(&prompt);
    });
    let gone = Arc::new(AtomicBool::new(false));
    let out = child.stdout.take().expect("stdout is piped");
    let copier = {
        let gone = Arc::clone(&gone);
        thread::spawn(move || {
            let mut r = BufReader::new(out);
            let mut line = Vec::new();
            loop {
                line.clear();
                match r.read_until(b'\n', &mut line) {
                    Ok(0) | Err(_) => return,
                    Ok(_) => {}
                }
                if !line.ends_with(b"\n") {
                    line.push(b'\n');
                }
                let mut o = std::io::stdout().lock();
                if o.write_all(&line).and_then(|()| o.flush()).is_err() {
                    gone.store(true, Ordering::SeqCst);
                    return;
                }
            }
        })
    };
    let kill = |why: &str, child: &mut Child| {
        note(&format!("{why}: the rig's container {} is killed", seat.run));
        let _ = docker(&["kill", &seat.run]);
        let _ = child.kill();
        let _ = child.wait();
    };
    let status = loop {
        if let Some(why) = ended(&gone, parent, deadline) {
            kill(why, &mut child);
            return FAILED;
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(e) => {
                note(&format!("the rig: {e}"));
                kill("the rig cannot be watched", &mut child);
                return FAILED;
            }
        }
        thread::sleep(Duration::from_millis(100));
    };
    let _ = copier.join();
    // A docker client that died with the session, of a broken pipe say, leaves its container
    // running.
    if let Some(why) = session_gone(&gone, parent) {
        kill(why, &mut child);
        return FAILED;
    }
    // The wrapper can end without ever starting docker, as systemd-inhibit did on 2026-12-06,
    // so its status alone does not say whether the rig ran.
    rig_finish(status.code(), container_exists(&seat.run))
}

/// Docker's own word on a rig's `docker run` that exited by itself: 125 to 127 are Docker's
/// failures to start the container, [`FAILED`]; any other status is the harness's, [`DONE`].
/// [`rig_finish`] makes the first [`NOT_STARTED`].
pub fn rig_exit(code: Option<i32>) -> u8 {
    match code {
        Some(c @ 125..=127) => {
            note(&format!("docker run exited {c}: the rig's container did not start"));
            FAILED
        }
        _ => DONE,
    }
}

/// The helper's status once the command wrapping the rig has ended by itself, from that
/// command's exit and whether the seat's container exists afterwards: a container that is not
/// there, or Docker's own failure to start it ([`rig_exit`]), is a rig that never started,
/// [`NOT_STARTED`]. Any other end is a finish, whatever the harness's status.
pub fn rig_finish(code: Option<i32>, container: bool) -> u8 {
    if !container {
        note("the rig's container does not exist: the rig never started");
        return NOT_STARTED;
    }
    match rig_exit(code) {
        DONE => DONE,
        _ => NOT_STARTED,
    }
}

/// Whether the container `name` exists, running or not.
fn container_exists(name: &str) -> bool {
    docker_ok(&["container", "inspect", "--format", "{{.State.Status}}", name])
}

// ---- collect, stop, versions -------------------------------------------------------------------

/// Whether `docker inspect NAME`'s JSON says the container still runs.
pub fn still_running(inspect: &str) -> bool {
    serde_json::from_str::<Value>(inspect).ok().and_then(|v| v[0]["State"]["Running"].as_bool()) == Some(true)
}

/// The container's own start and end from `docker inspect NAME`'s JSON, in seconds since the
/// epoch; an end that is not after the start, such as a running container's zero time, is null.
pub fn container_times(inspect: &str) -> Value {
    let v: Value = serde_json::from_str(inspect).unwrap_or(Value::Null);
    let state = &v[0]["State"];
    let at = |k: &str| state[k].as_str().and_then(|s| crate::usage::parse_utc(s).ok());
    let started = at("StartedAt").filter(|s| *s > 0.0);
    let ended = at("FinishedAt").filter(|e| started.is_some_and(|s| *e >= s));
    json!({ "started_at": started, "ended_at": ended })
}

/// A two-unit seat's `times.json` (B-71): the `units` list, and the seat's own start and end as
/// the first unit's start and the last unit's end, which span both containers. A list without
/// them leaves the container's times as they are.
pub fn with_units(mut times: Value, units: Value) -> Value {
    let list = units.as_array().cloned().unwrap_or_default();
    let at = |u: Option<&Value>, k: &str| u.and_then(|u| u[k].as_f64());
    if let (Some(s), Some(e)) = (at(list.first(), "started_at"), at(list.last(), "ended_at")) {
        times["started_at"] = json!(s);
        times["ended_at"] = json!(e);
    }
    times["units"] = units;
    times
}

fn collect(home: &Path, name: &str) -> u8 {
    let dir = home.join("runs").join(name);
    let work = dir.join("work");
    if !fs::symlink_metadata(&work).is_ok_and(|m| m.is_dir()) {
        note(&format!("no run {name} to collect"));
        return FAILED;
    }
    let inspect = |name: &str| docker(&["inspect", name]).filter(|(ok, _)| *ok).map(|(_, out)| out);
    let Some(mut info) = inspect(name) else {
        note(&format!("no container {name} to collect: the run directory is kept"));
        return FAILED;
    };
    if still_running(&info) {
        note(&format!("the container {name} is still running: it is killed"));
        let _ = docker(&["kill", name]);
        info = inspect(name).unwrap_or_default();
    }
    let mut times = container_times(&info);
    if let Some(units) = fs::read_to_string(dir.join(UNITS_FILE)).ok().and_then(|t| serde_json::from_str(&t).ok()) {
        times = with_units(times, units);
    }
    let mut w = tar::Writer::new();
    let built = w.tree("work", &work).and_then(|()| w.file("times.json", times.to_string().as_bytes(), false));
    if let Err(e) = built {
        note(&format!("the workspace could not be read: {e}"));
        return FAILED;
    }
    let bytes = w.finish();
    let mut o = std::io::stdout().lock();
    if let Err(e) = o.write_all(&bytes).and_then(|()| o.flush()) {
        note(&format!("the workspace could not be sent: {e}"));
        return FAILED;
    }
    let _ = docker(&["rm", "-f", name]);
    if let Err(e) = fs::remove_dir_all(&dir) {
        note(&format!("{} was not deleted: {e}", dir.display()));
    }
    DONE
}

fn stop() -> u8 {
    let stopped = docker_ok(&["stop", MODEL_CONTAINER]);
    stop_status(stopped, model_running())
}

/// `stop`'s status: done once `docker stop` succeeded, or when there is no model container to
/// stop; a failure when one is there and did not stop.
pub fn stop_status(stopped: bool, model: Option<bool>) -> u8 {
    if stopped || model.is_none() {
        DONE
    } else {
        note("the model container did not stop");
        FAILED
    }
}

/// The model file's SHA-256, from `cache` while the file's path, size and time are those it was
/// hashed at, else hashed again and kept there.
pub fn model_sha256(model: &Path, cache: &Path) -> Result<String, String> {
    let meta = fs::metadata(model).map_err(|e| format!("{}: {e}", model.display()))?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    let key = format!("{} {} {}", meta.len(), mtime, model.display());
    if let Some(hex) = fs::read_to_string(cache).ok().and_then(|t| t.strip_prefix(&format!("{key}\n")).map(|h| h.trim().to_string()))
        && hex.len() == 64
    {
        return Ok(hex);
    }
    let mut f = fs::File::open(model).map_err(|e| format!("{}: {e}", model.display()))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).map_err(|e| format!("{}: {e}", model.display()))?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    let hex = h.hex();
    if let Err(e) = fs::write(cache, format!("{key}\n{hex}\n")) {
        note(&format!("{}: {e}", cache.display()));
    }
    Ok(hex)
}

/// What `<program> --version` printed in the rig's image, off any network: its first line.
fn rig_image_version(program: &str) -> Option<String> {
    Command::new("docker")
        .args(["run", "--rm", "--network", "none", RIG_IMAGE, program, "--version"])
        .stdin(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| crate::usage::version_line(&String::from_utf8_lossy(&o.stdout), &String::from_utf8_lossy(&o.stderr)))
}

/// The version in a harness's `--version` line: its first word holding a digit, when that word
/// passes the checked line's pattern. Claude Code prints `2.1.336 (Claude Code)`.
pub fn version_word(line: &str) -> Option<String> {
    line.split_whitespace().find(|w| w.bytes().any(|b| b.is_ascii_digit())).filter(|w| is_version_word(w)).map(str::to_string)
}

fn versions(env: &Env, home: &Path) -> u8 {
    let Some(model) = env.model_file.as_deref() else {
        note("AF_REMOTE_MODEL_FILE is not set");
        return FAILED;
    };
    let Some(omp) = rig_image_version("omp") else {
        note("omp --version printed no version");
        return FAILED;
    };
    // pi's and Claude Code's versions are for their seats' rows: one that cannot be read leaves
    // its line out and fails nothing.
    let harness = |program: &str| {
        let v = rig_image_version(program).and_then(|l| version_word(&l));
        if v.is_none() {
            note(&format!("{program} --version printed no version"));
        }
        v
    };
    let (pi, claude_code) = (harness("pi"), harness("claude"));
    if let Err(e) = fs::create_dir_all(home) {
        note(&format!("{}: {e}", home.display()));
    }
    let sha = match model_sha256(model, &home.join("model.sha256")) {
        Ok(s) => s,
        Err(e) => {
            note(&e);
            return FAILED;
        }
    };
    let server = model_inspect().as_ref().and_then(server_kind);
    let v = Versions { omp, llama_image: LLAMA_IMAGE.to_string(), model_sha256: sha, server, pi, claude_code };
    let text = v.render();
    if Versions::parse(&text).is_none() {
        note("a version fails its pattern");
        return FAILED;
    }
    let mut o = std::io::stdout().lock();
    if o.write_all(text.as_bytes()).and_then(|()| o.flush()).is_err() {
        return FAILED;
    }
    DONE
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("af-remote-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn seat_file(thinking: &str) -> SeatFile {
        SeatFile {
            run: "seat-1".into(),
            model: MODEL_ALIAS.into(),
            thinking: thinking.into(),
            wall_seconds: 600,
            harness: Harness::Omp,
            server: None,
            omp: None,
            plan: None,
        }
    }

    fn seat(thinking: &str) -> Seat {
        Seat::from_file(seat_file(thinking)).unwrap()
    }

    fn seat_as(harness: Harness, thinking: &str) -> Seat {
        Seat::from_file(SeatFile { harness, ..seat_file(thinking) }).unwrap()
    }

    fn strings(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    /// The argv before the rig image, and the command after it.
    fn split(argv: &[String]) -> (&[String], &[String]) {
        let at = argv.iter().position(|a| a == RIG_IMAGE).expect("the rig image");
        (&argv[..at], &argv[at + 1..])
    }

    /// Every value that follows `flag`.
    fn after<'a>(argv: &'a [String], flag: &str) -> Vec<&'a str> {
        argv.windows(2).filter(|w| w[0] == flag).map(|w| w[1].as_str()).collect()
    }

    const PI: [&str; 8] = ["pi", "-p", "--mode", "json", "--provider", "llama", "--model", MODEL_ALIAS];
    const CLAUDE: [&str; 9] =
        ["claude", "-p", "--model", MODEL_ALIAS, "--output-format", "stream-json", "--verbose", "--dangerously-skip-permissions", "--bare"];

    #[test]
    fn a_pi_seat_runs_pi_on_the_llama_provider_then_the_adapters_then_its_thinking() {
        let d = Path::new("/r");
        let argv = rig_argv(d, &seat_as(Harness::Pi, "low"), true);
        let tail = ["--append-system-prompt", "/layers/append-system-prompt.md", "--thinking", "low"];
        assert_eq!(split(&argv).1, strings(&[&PI[..], &tail[..]].concat()));
        assert_eq!(split(&rig_argv(d, &seat_as(Harness::Pi, THINKING_DEFAULT), false)).1, strings(&PI));
        assert_eq!(split(&rig_argv(d, &seat_as(Harness::Pi, "high"), false)).1, strings(&[&PI[..], &["--thinking", "high"][..]].concat()));
        let mounts = after(&argv, "--mount");
        assert!(mounts.contains(&"type=bind,src=/r/pi-models.json,dst=/home/rig/.pi/agent/models.json,readonly"), "{mounts:?}");
        assert!(!mounts.iter().any(|m| m.contains(RIG_OMP_HOME)), "no omp home: {mounts:?}");
        assert!(after(&argv, "-e").is_empty(), "no environment: {argv:?}");
    }

    #[test]
    fn a_claude_code_seat_runs_rig_as_command_with_the_adapters_file_and_the_laptops_server() {
        let d = Path::new("/r");
        let argv = rig_argv(d, &seat_as(Harness::ClaudeCode, "high"), true);
        let tail = ["--append-system-prompt-file", "/layers/append-system-prompt.md"];
        assert_eq!(split(&argv).1, strings(&[&CLAUDE[..], &tail[..]].concat()), "the thinking word is not Claude Code's");
        assert_eq!(split(&rig_argv(d, &seat_as(Harness::ClaudeCode, THINKING_DEFAULT), false)).1, strings(&CLAUDE));
        let env = format!("ANTHROPIC_BASE_URL=http://af-llama:8080 ANTHROPIC_API_KEY=none ANTHROPIC_DEFAULT_HAIKU_MODEL={MODEL_ALIAS} ANTHROPIC_SMALL_FAST_MODEL={MODEL_ALIAS} CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1");
        assert_eq!(after(split(&argv).0, "-e").join(" "), env);
        let mounts = after(&argv, "--mount");
        assert!(!mounts.iter().any(|m| m.contains(RIG_OMP_HOME) || m.contains("models.json")), "{mounts:?}");
    }

    #[test]
    fn every_harness_runs_in_the_rig_container_of_b55() {
        let d = Path::new("/r");
        let omp = rig_argv(d, &seat("high"), true);
        let head = &omp[..omp.iter().position(|a| a == "--mount").unwrap()];
        assert_eq!(head.join(" "), "run -i --name seat-1 --network af-g --memory 8g --cpus 4 --cap-drop ALL --security-opt no-new-privileges --workdir /work");
        let shared = ["type=bind,src=/r/work,dst=/work", "type=bind,src=/r/puzzle,dst=/puzzle,readonly", "type=bind,src=/r/layers,dst=/layers,readonly"];
        assert_eq!(after(&omp, "--mount"), [&shared[..], &["type=bind,src=/r/omp,dst=/home/rig/.omp"][..]].concat());
        for h in [Harness::Pi, Harness::ClaudeCode] {
            let argv = rig_argv(d, &seat_as(h, "high"), true);
            assert_eq!(argv[..head.len()], *head, "{h:?}");
            assert_eq!(after(&argv, "--mount")[..3], shared, "{h:?}");
            assert_eq!(argv.iter().filter(|a| *a == RIG_IMAGE).count(), 1, "{h:?}");
        }
    }

    #[test]
    fn pi_models_json_holds_the_images_providers_and_llama_at_af_llama() {
        let image: Value = serde_json::from_str(IMAGE_PI_MODELS).unwrap();
        let want = image["providers"].as_object().expect("the image's providers");
        assert!(!want.is_empty() && !want.contains_key(PROVIDER));
        let v: Value = serde_json::from_str(&pi_models_json("m-1")).unwrap();
        let got = v["providers"].as_object().unwrap();
        for (name, provider) in want {
            assert_eq!(got.get(name), Some(provider), "{name}");
        }
        assert_eq!(
            got[PROVIDER],
            json!({ "baseUrl": "http://af-llama:8080/v1", "api": "openai-completions", "apiKey": "none", "models": [{ "id": "m-1" }] })
        );
        assert_eq!(got.len(), want.len() + 1);
        assert_eq!(v.as_object().unwrap().len(), image.as_object().unwrap().len(), "nothing else: {v}");
    }

    #[test]
    fn the_run_directory_holds_omps_files_for_omp_and_the_models_file_for_pi() {
        let d = tmp("lay-out");
        let files = |h: Harness| {
            let dir = d.join(h.word());
            lay_out(&dir, &[], &seat_as(h, "high")).unwrap();
            for sub in ["work", "puzzle", "layers"] {
                assert!(dir.join(sub).is_dir(), "{h:?}: {sub}");
            }
            (dir.join("omp/agent/models.yml").is_file() && dir.join("omp/config.yml").is_file(), fs::read_to_string(dir.join("pi-models.json")).ok())
        };
        assert_eq!(files(Harness::Omp), (true, None));
        assert_eq!(files(Harness::Pi), (false, Some(pi_models_json(MODEL_ALIAS))));
        assert_eq!(files(Harness::ClaudeCode), (false, None));
    }

    #[test]
    fn a_harness_version_is_the_first_word_holding_a_digit() {
        assert_eq!(version_word("2.1.336 (Claude Code)").as_deref(), Some("2.1.336"));
        assert_eq!(version_word("0.73.1").as_deref(), Some("0.73.1"));
        assert_eq!(version_word("pi v0.73.1").as_deref(), Some("v0.73.1"));
        assert_eq!(version_word("omp/19.1.1").as_deref(), Some("omp/19.1.1"));
        assert_eq!(version_word("no version here"), None);
        assert_eq!(version_word(""), None);
        assert_eq!(version_word(&"1".repeat(201)), None, "too long for the checked line");
        assert_eq!(version_word(&"1".repeat(200)), Some("1".repeat(200)));
    }

    fn llama(args: &[&str], env: &[(&str, &str)]) -> Value {
        let env: serde_json::Map<String, Value> = env.iter().map(|(k, v)| (k.to_string(), json!(v))).collect();
        json!({ "kind": "llama", "args": args, "env": env })
    }

    /// The refusal of `server`, which names `offender`.
    fn server_refused(server: Value, offender: &str) {
        let e = Server::parse(&server).expect_err(&format!("refused: {server}"));
        assert!(e.contains(offender), "{e:?} names {offender:?}");
    }

    fn omp_refused(omp: Value, offender: &str) {
        let e = OmpSettings::parse(&omp).expect_err(&format!("refused: {omp}"));
        assert!(e.contains(offender), "{e:?} names {offender:?}");
    }

    #[test]
    fn a_llama_server_takes_args_and_llama_arg_env_and_neither_is_needed() {
        assert_eq!(Server::parse(&json!({ "kind": "llama" })), Ok(Server::Llama { args: vec![], env: vec![] }));
        let s = Server::parse(&llama(&["--ctx-size", "32768"], &[("LLAMA_ARG_FLASH_ATTN", "on"), ("LLAMA_ARG_N_PARALLEL", "2")])).unwrap();
        assert_eq!(
            s,
            Server::Llama {
                args: strings(&["--ctx-size", "32768"]),
                env: vec![("LLAMA_ARG_FLASH_ATTN".into(), "on".into()), ("LLAMA_ARG_N_PARALLEL".into(), "2".into())]
            }
        );
        assert_eq!(s.kind(), "llama");
        // TOML numbers and booleans are the variable's text.
        let s = Server::parse(&json!({ "kind": "llama", "env": { "LLAMA_ARG_A": 2, "LLAMA_ARG_B": true, "LLAMA_ARG_C": 0.5 } })).unwrap();
        assert_eq!(s, Server::Llama { args: vec![], env: vec![("LLAMA_ARG_A".into(), "2".into()), ("LLAMA_ARG_B".into(), "true".into()), ("LLAMA_ARG_C".into(), "0.5".into())] });
    }

    #[test]
    fn a_llama_server_naming_a_flag_af_remote_owns_or_another_variable_is_refused() {
        for flag in ["--model", "-m", "--host", "--port", "--api-key"] {
            server_refused(llama(&["--jinja", flag, "x"], &[]), flag);
            server_refused(llama(&[&format!("{flag}=x")], &[]), flag);
        }
        assert!(Server::parse(&llama(&["--models-dir", "--hostname", "--portal", "-mx", "--api-keys"], &[])).is_ok(), "only those flags");
        for name in ["PATH", "CUDA_VISIBLE_DEVICES", "LLAMA_ARGS", "llama_arg_x", "LLAMA_ARG_", "LLAMA_ARG_a", "LLAMA_ARG_X Y"] {
            server_refused(llama(&[], &[("LLAMA_ARG_OK", "1"), (name, "x")]), name);
        }
        server_refused(json!({ "kind": "llama", "args": ["--jinja", 5] }), "args");
        server_refused(json!({ "kind": "llama", "args": "--jinja" }), "args");
        server_refused(json!({ "kind": "llama", "args": ["a\u{0}b"] }), "args");
        server_refused(json!({ "kind": "llama", "env": ["LLAMA_ARG_X"] }), "env");
        server_refused(json!({ "kind": "llama", "env": { "LLAMA_ARG_X": ["a"] } }), "LLAMA_ARG_X");
        server_refused(json!({ "kind": "llama", "env": { "LLAMA_ARG_X": "a\u{0}" } }), "LLAMA_ARG_X");
        server_refused(json!({ "kind": "llama", "upstream": "http://h" }), "upstream");
    }

    #[test]
    fn a_server_kind_is_llama_or_relay_and_a_relays_upstream_is_an_http_url() {
        for kind in ["vllm", "Llama", "", "relay llama"] {
            server_refused(json!({ "kind": kind, "upstream": "http://h:8000" }), "kind");
        }
        server_refused(json!({ "upstream": "http://h:8000" }), "kind");
        server_refused(json!({ "kind": 1 }), "kind");
        server_refused(json!("llama"), "server");
        let r = Server::parse(&json!({ "kind": "relay", "upstream": "http://192.168.7.235:8000" })).unwrap();
        assert_eq!((r.kind(), r), ("relay", Server::Relay { upstream: "http://192.168.7.235:8000".into() }));
        for ok in ["http://upstream.test:8000/v1", "http://h", "http://[::1]:8000/"] {
            assert!(Server::parse(&json!({ "kind": "relay", "upstream": ok })).is_ok(), "{ok}");
        }
        for url in ["ftp://upstream.test/v1", "upstream.test:8000", "file:///etc/passwd", "", "javascript:alert(1)", "http://", "http:///x", "http://h x", "https://h", "http://h/\n"] {
            server_refused(json!({ "kind": "relay", "upstream": url }), "upstream");
        }
        server_refused(json!({ "kind": "relay" }), "upstream");
        server_refused(json!({ "kind": "relay", "upstream": 8000 }), "upstream");
        server_refused(json!({ "kind": "relay", "upstream": "http://h", "args": [] }), "args");
    }

    #[test]
    fn omps_settings_are_a_window_a_cap_a_tool_list_and_an_overlay() {
        let o = OmpSettings::parse(&json!({ "context_window": 65536, "max_tokens": 8192, "tools": ["read", "eval"], "overlay": { "edit": { "mode": "apply_patch" } } })).unwrap();
        assert_eq!((o.context_window, o.max_tokens), (Some(65536), Some(8192)));
        assert_eq!(o.tools, Some(strings(&["read", "eval"])));
        assert_eq!(Value::Object(o.overlay), json!({ "edit": { "mode": "apply_patch" } }));
        assert_eq!(OmpSettings::parse(&json!({})), Ok(OmpSettings::default()));
        for tool in ["read", "edit", "write", "bash", "grep", "glob", "todo", "eval"] {
            assert!(OmpSettings::parse(&json!({ "tools": [tool] })).is_ok(), "{tool}");
        }
        for tool in ["web_search", "ask", "bogus", "fetch", "READ", ""] {
            omp_refused(json!({ "tools": ["read", tool] }), &format!("{tool:?}"));
        }
        omp_refused(json!({ "tools": [] }), "tools");
        omp_refused(json!({ "tools": "read" }), "tools");
        omp_refused(json!({ "tools": [1] }), "tools");
        for k in ["context_window", "max_tokens"] {
            for bad in [json!(0), json!(-1), json!(1.5), json!("1")] {
                omp_refused(json!({ k: bad }), k);
            }
        }
        omp_refused(json!({ "thinking": "high" }), "thinking");
        omp_refused(json!([]), "omp");
    }

    #[test]
    fn an_overlay_sets_only_edit_and_compaction_with_plain_keys() {
        assert!(OmpSettings::parse(&json!({ "overlay": { "edit": { "mode": "replace" }, "compaction": { "threshold": 0.5, "x": { "y_z-1": [1] } } } })).is_ok());
        for section in ["tools", "model", "web"] {
            omp_refused(json!({ "overlay": { "edit": { "mode": "replace" }, section: {} } }), section);
        }
        omp_refused(json!({ "overlay": { "edit": "replace" } }), "edit");
        omp_refused(json!({ "overlay": "x" }), "overlay");
        for key in ["a b", "a:b", "", "-a", "1a", "a\nb"] {
            omp_refused(json!({ "overlay": { "compaction": { "nested": { key: 1 } } } }), &format!("{key:?}"));
        }
    }

    #[test]
    fn a_seat_is_checked_whole_from_its_seat_json() {
        let file = SeatFile { server: Some(json!({ "kind": "relay", "upstream": "http://h" })), omp: Some(json!({ "max_tokens": 5 })), ..seat_file("high") };
        let s = Seat::from_file(file.clone()).unwrap();
        assert_eq!(s.server, Some(Server::Relay { upstream: "http://h".into() }));
        assert_eq!(s.omp.max_tokens, Some(5));
        assert_eq!(s.file, file);
        assert!(Seat::from_file(SeatFile { server: Some(json!({ "kind": "x" })), ..seat_file("high") }).is_err());
        assert!(Seat::from_file(SeatFile { omp: Some(json!({ "tools": ["ask"] })), ..seat_file("high") }).is_err());
        assert_eq!(seat("high").server, None);
    }

    #[test]
    fn the_llama_container_has_its_own_flags_then_the_seats_args_or_the_fixed_settings() {
        let m = Path::new("/m.gguf");
        let fixed = llama_argv(m, None);
        let image = fixed.iter().position(|a| a == LLAMA_IMAGE).unwrap();
        assert_eq!(fixed[..image], strings(&["run", "-d", "--name", "af-llama", "--network", "af-g", "--gpus", "all", "--mount", "type=bind,src=/m.gguf,dst=/models/model.gguf,readonly"]));
        assert_eq!(fixed[image + 1..image + 7], strings(&["--model", "/models/model.gguf", "--host", "0.0.0.0", "--port", "8080"]));
        assert_eq!(fixed[image + 7..], FIXED_ARGS.map(String::from), "a seat without server: the runbook's settings");
        let args = strings(&["--ctx-size", "32768", "--jinja"]);
        let env = vec![("LLAMA_ARG_A".to_string(), "on".to_string()), ("LLAMA_ARG_B".to_string(), "2".to_string())];
        let tuned = llama_argv(m, Some((&args, &env)));
        let at = tuned.iter().position(|a| a == LLAMA_IMAGE).unwrap();
        assert_eq!(tuned[..at].join(" "), format!("{} -e LLAMA_ARG_A=on -e LLAMA_ARG_B=2", fixed[..image].join(" ")));
        assert_eq!(tuned[at + 1..at + 7], fixed[image + 1..image + 7], "the helper's own flags first");
        assert_eq!(tuned[at + 7..], args, "then the seat's, in place of the fixed ones");
        let bare = llama_argv(m, Some((&[], &[])));
        assert!(bare.ends_with(&strings(&["--port", "8080"])), "{bare:?}");
    }

    #[test]
    fn the_relay_runs_node_on_the_rig_image_with_the_key_file_and_the_upstream_and_no_gpu() {
        let argv = relay_argv("http://h:8000", Path::new("/home/u/.config/llm/vllm.env"), Path::new("/af/relay.js"));
        assert_eq!(
            argv,
            strings(&[
                "run", "-d", "--name", "af-llama", "--network", "af-g", "--cap-drop", "ALL", "--security-opt", "no-new-privileges",
                "--env-file", "/home/u/.config/llm/vllm.env", "-e", "UPSTREAM=http://h:8000",
                "--mount", "type=bind,src=/af/relay.js,dst=/relay/relay.js,readonly", "af-puzzle:omp", "node", "/relay/relay.js",
            ])
        );
        assert!(RELAY_JS.contains("process.env.UPSTREAM") && RELAY_JS.contains("process.env.VLLM_API_KEY"));
        assert!(RELAY_JS.contains("Bearer ${key}") && RELAY_JS.contains(".listen(8080, \"0.0.0.0\")"));
    }

    #[test]
    fn the_model_container_is_labelled_with_its_settings_hash_and_kind() {
        let m = Path::new("/m.gguf");
        let a = labelled(llama_argv(m, None), "llama");
        assert_eq!(a[..2], strings(&["run", "-d"]));
        assert_eq!(a[2..6], strings(&["--label", &format!("af.settings={}", settings_label(&a).unwrap()), "--label", "af.kind=llama"]));
        assert_eq!(settings_label(&a).map(str::len), Some(64));
        let unlabelled: Vec<String> = a[..2].iter().chain(&a[6..]).cloned().collect();
        assert_eq!(unlabelled, llama_argv(m, None), "the labels are all that is added");
        assert_eq!(settings_label(&a), settings_label(&labelled(llama_argv(m, None), "llama")), "the same settings, the same hash");
        let args = strings(&["--jinja"]);
        let other = labelled(llama_argv(m, Some((&args, &[]))), "llama");
        assert_ne!(settings_label(&a), settings_label(&other));
        let relay = labelled(relay_argv("http://h", Path::new("/k"), Path::new("/r")), "relay");
        assert!(has_label(&relay, "af.kind=relay"), "{relay:?}");
        assert_ne!(settings_label(&relay), settings_label(&labelled(relay_argv("http://g", Path::new("/k"), Path::new("/r")), "relay")));
        assert_eq!(settings_label(&strings(&["run", "--label", "x=1"])), None);
    }

    #[test]
    fn only_the_relay_joins_the_bridge_network_once_it_runs() {
        let argv = strings(&["run", "-d", "--name", "af-llama"]);
        assert_eq!(start_commands(&argv, false), vec![argv.clone()]);
        assert_eq!(start_commands(&argv, true), vec![argv.clone(), strings(&["network", "connect", "bridge", "af-llama"])]);
    }

    fn has_label(argv: &[String], label: &str) -> bool {
        argv.windows(2).any(|w| w[0] == "--label" && w[1] == label)
    }

    #[test]
    fn the_model_containers_state_and_labels_come_from_docker_inspect() {
        let state = model_state(r#"[{"State":{"Running":true},"Config":{"Labels":{"af.settings":"h1","af.kind":"relay","n":1}}}]"#).unwrap();
        assert!(state.running);
        assert_eq!(state.labels.as_ref().map(|l| l.len()), Some(2), "string labels only");
        assert!(keeps(&state, "h1") && !keeps(&state, "h2"));
        assert_eq!(server_kind(&state).as_deref(), Some("relay"));
        // Docker gives null labels for a container started without any: other settings.
        let none = model_state(r#"[{"State":{"Running":true},"Config":{"Labels":null}}]"#).unwrap();
        assert_eq!(none.labels, Some(BTreeMap::new()));
        assert!(!keeps(&none, "h1"));
        assert_eq!(server_kind(&none).as_deref(), Some("llama"), "llama when it has no kind");
        // An inspect without the container's config says nothing of its settings.
        let unknown = model_state(r#"[{"State":{"Running":true}}]"#).unwrap();
        assert_eq!(unknown.labels, None);
        assert!(keeps(&unknown, "h1"));
        let stopped = model_state(r#"[{"State":{"Running":false},"Config":{"Labels":{"af.settings":"h1"}}}]"#).unwrap();
        assert!(!keeps(&stopped, "h1"));
        assert_eq!(server_kind(&stopped), None, "no kind while it does not run");
        assert_eq!(model_state("not json"), None);
        assert_eq!(model_state("[]"), None);
    }

    #[test]
    fn models_yml_holds_the_window_and_the_cap_only_when_the_seat_sets_them() {
        let plain = models_yml(MODEL_ALIAS, &OmpSettings::default());
        assert!(!plain.contains("contextWindow") && !plain.contains("maxTokens"), "{plain}");
        let both = OmpSettings { context_window: Some(65536), max_tokens: Some(8192), ..OmpSettings::default() };
        assert_eq!(models_yml(MODEL_ALIAS, &both), format!("{plain}        contextWindow: 65536\n        maxTokens: 8192\n"));
        let one = OmpSettings { max_tokens: Some(4096), ..OmpSettings::default() };
        assert_eq!(models_yml(MODEL_ALIAS, &one), format!("{plain}        maxTokens: 4096\n"));
        let one = OmpSettings { context_window: Some(4096), ..OmpSettings::default() };
        assert_eq!(models_yml(MODEL_ALIAS, &one), format!("{plain}        contextWindow: 4096\n"));
    }

    #[test]
    fn an_overlay_merges_into_the_default_with_approval_mode_kept() {
        assert_eq!(overlay_yml(&serde_json::Map::new()), OVERLAY, "no overlay: today's file");
        let o = |v: Value| v.as_object().unwrap().clone();
        let merged = overlay_yml(&o(json!({ "edit": { "mode": "apply_patch", "fuzz": 2 }, "compaction": { "enabled": true, "threshold": 0.5 } })));
        assert_eq!(merged, "compaction:\n  enabled: true\n  threshold: 0.5\nedit:\n  fuzz: 2\n  mode: apply_patch\ntools:\n  approvalMode: yolo\n");
        let kept = overlay_yml(&o(json!({ "compaction": { "threshold": 0.7 } })));
        assert_eq!(kept, "compaction:\n  threshold: 0.7\nedit:\n  mode: replace\ntools:\n  approvalMode: yolo\n");
        // A value YAML would read as something else is quoted, and nesting is kept.
        let quoted = overlay_yml(&o(json!({ "compaction": { "a": "yes", "b": "1", "c": "two words", "d": [1, "x"], "e": { "f": null }, "g": {}, "h": "Off", "i": "" } })));
        assert!(quoted.starts_with("compaction:\n  a: \"yes\"\n  b: \"1\"\n  c: \"two words\"\n  d: [1,\"x\"]\n  e:\n    f: null\n  g: {}\n  h: \"Off\"\n  i: \"\"\n"), "{quoted}");
    }

    fn entry(path: &str, file: Option<&str>) -> tar::Entry {
        tar::Entry {
            path: path.into(),
            kind: file.map_or(tar::Kind::Dir, |t| tar::Kind::File(t.as_bytes().to_vec(), false)),
        }
    }

    fn good() -> Vec<tar::Entry> {
        let s = seat("high").file.render().unwrap();
        vec![
            entry("seat.json", Some(&s)),
            entry("prompt.md", Some("p")),
            entry("work", None),
            entry("puzzle/puzzle.md", Some("t")),
            entry("layers", None),
        ]
    }

    #[test]
    fn a_bundle_holds_the_five_members_each_of_its_kind() {
        assert_eq!(check_bundle(&good()), Ok(seat("high")), "a member implied by a file under it counts");
        for drop in 0..5 {
            let mut e = good();
            e.remove(drop);
            assert!(check_bundle(&e).is_err(), "without member {drop}");
        }
        let with = |extra: tar::Entry| {
            let mut e = good();
            e.push(extra);
            check_bundle(&e)
        };
        assert!(with(entry("evil.sh", Some("x"))).is_err(), "an extra member");
        assert!(with(entry("seat.json/x", Some("x"))).is_err(), "seat.json as a directory");
        assert!(with(entry("prompt.md", None)).is_err(), "prompt.md as a directory");
        assert!(with(entry("layers", Some("x"))).is_err(), "layers as a file");
        assert!(with(entry("work/a/b.rs", Some("x"))).is_ok());
        let mut bad = good();
        bad[0] = entry("seat.json", Some("{"));
        assert!(check_bundle(&bad).is_err());
    }

    #[test]
    fn a_seats_tool_list_replaces_the_default() {
        let d = Path::new("/r");
        assert!(has_pair(&rig_argv(d, &seat("high"), false), "--tools", OMP_TOOLS));
        let mut s = seat("high");
        s.omp.tools = Some(strings(&["read", "edit", "bash"]));
        let argv = rig_argv(d, &s, false);
        assert!(has_pair(&argv, "--tools", "read,edit,bash"), "{argv:?}");
        assert_eq!(argv.iter().filter(|a| *a == "--tools").count(), 1);
    }

    fn has_pair(argv: &[String], flag: &str, value: &str) -> bool {
        argv.windows(2).any(|w| w[0] == flag && w[1] == value)
    }

    #[test]
    fn the_rig_passes_the_adapters_and_thinking_only_when_there_are_any() {
        let d = Path::new("/r");
        let with = rig_argv(d, &seat("high"), true);
        let tail = with.join(" ");
        assert!(tail.contains("--append-system-prompt /layers/append-system-prompt.md"), "{tail}");
        assert!(tail.contains("--thinking high --max-time 600"), "{tail}");
        assert!(tail.contains("--model llama/qwen3.6-35b-a3b-mtp --config /home/rig/.omp/config.yml"), "{tail}");
        let without = rig_argv(d, &seat(THINKING_DEFAULT), false).join(" ");
        assert!(!without.contains("--append-system-prompt") && !without.contains("--thinking"), "{without}");
        assert!(without.ends_with("--max-time 600"), "{without}");
    }

    #[test]
    fn models_yml_declares_the_provider_on_the_internal_network() {
        let y = models_yml(MODEL_ALIAS, &OmpSettings::default());
        assert!(y.contains("  \"llama\":\n    baseUrl: \"http://af-llama:8080/v1\"\n"), "{y}");
        assert!(y.contains("      - id: \"qwen3.6-35b-a3b-mtp\"\n"), "{y}");
        assert!(OVERLAY.contains("mode: replace") && OVERLAY.contains("approvalMode: yolo"));
    }

    #[test]
    fn the_containers_times_come_from_docker_inspect() {
        let state = |s: &str, f: &str| format!(r#"[{{"State":{{"StartedAt":"{s}","FinishedAt":"{f}"}}}}]"#);
        let t = container_times(&state("2026-12-08T03:00:00.250Z", "2026-12-08T03:00:42.750123Z"));
        assert_eq!(t["started_at"].as_f64(), Some(1_796_698_800.25));
        assert!((t["ended_at"].as_f64().unwrap() - 1_796_698_842.750123).abs() < 1e-6);
        let running = container_times(&state("2026-12-08T03:00:00Z", "0001-01-01T00:00:00Z"));
        assert!(running["ended_at"].is_null() && running["started_at"].is_number());
        let never = container_times(&state("0001-01-01T00:00:00Z", "0001-01-01T00:00:00Z"));
        assert!(never["started_at"].is_null() && never["ended_at"].is_null());
        let epoch = container_times(&state("1970-01-01T00:00:00Z", "1970-01-01T00:00:01Z"));
        assert!(epoch["started_at"].is_null(), "no container started at the epoch: {epoch}");
        assert!(container_times("not json")["started_at"].is_null());
        let same = container_times(&state("2026-12-08T03:00:00Z", "2026-12-08T03:00:00Z"));
        assert_eq!(same["ended_at"], same["started_at"]);
    }

    #[test]
    fn the_model_hash_is_kept_until_the_file_changes() {
        let d = tmp("hash");
        let (model, cache) = (d.join("m.gguf"), d.join("model.sha256"));
        fs::write(&model, "abc").unwrap();
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(model_sha256(&model, &cache).unwrap(), abc);
        // A kept hash is used while the file is as it was hashed.
        let text = fs::read_to_string(&cache).unwrap();
        fs::write(&cache, text.replace(abc, &"0".repeat(64))).unwrap();
        assert_eq!(model_sha256(&model, &cache).unwrap(), "0".repeat(64));
        // A file of another size is hashed again.
        fs::write(&model, "abcd").unwrap();
        assert_eq!(model_sha256(&model, &cache).unwrap(), crate::prompts::sha256_hex(b"abcd"));
        assert!(model_sha256(&d.join("none"), &cache).is_err());
    }

    #[test]
    fn the_gpu_is_busy_while_the_service_runs_and_unknown_when_systemctl_cannot_say() {
        for out in ["active\n", "activating", "reloading", "deactivating"] {
            assert_eq!(gpu_state(out == "active\n", out), Some(true), "{out}");
        }
        for out in ["inactive\n", "failed", "unknown"] {
            assert_eq!(gpu_state(false, out), Some(false), "{out}");
        }
        assert_eq!(gpu_state(false, ""), None, "no user bus");
        assert_eq!(gpu_state(true, ""), Some(true), "exit 0 means active");
    }

    #[test]
    fn the_adapters_are_passed_only_when_the_bundle_holds_them() {
        assert!(!has_adapters(&good()));
        let mut with = good();
        with.push(entry("layers/append-system-prompt.md", Some("A")));
        assert!(has_adapters(&with));
    }

    #[test]
    fn a_bundle_over_its_cap_is_not_read() {
        assert_eq!(read_capped(&b"abcd"[..], 4).unwrap(), Some(b"abcd".to_vec()));
        assert_eq!(read_capped(&b"abcde"[..], 4).unwrap(), None);
        assert_eq!(read_capped(&b""[..], 4).unwrap(), Some(Vec::new()));
    }

    #[test]
    fn the_health_wait_ends_healthy_stopped_or_at_its_deadline() {
        let mut looks = 0;
        let ok = await_health(Duration::from_secs(30), Duration::from_millis(1), || {
            looks += 1;
            if looks < 3 { Probe::Loading } else { Probe::Healthy }
        });
        assert_eq!((ok, looks), (Ok(()), 3));
        let started = Instant::now();
        let mut looks = 0;
        let late = await_health(Duration::from_millis(200), Duration::from_millis(20), || {
            looks += 1;
            Probe::Loading
        });
        assert_eq!(late, Err(Unhealthy::TimedOut));
        assert!(started.elapsed() >= Duration::from_millis(200) && looks > 2, "it waits out its time: {looks}");
        let stopped = await_health(Duration::from_secs(30), Duration::from_millis(1), || Probe::Stopped);
        assert_eq!(stopped, Err(Unhealthy::Stopped));
    }

    #[test]
    fn only_dockers_own_failures_fail_a_finished_rig() {
        for c in [125, 126, 127] {
            assert_eq!(rig_exit(Some(c)), FAILED, "{c}");
        }
        for c in [Some(0), Some(1), Some(124), Some(128), Some(137), None] {
            assert_eq!(rig_exit(c), DONE, "{c:?}");
        }
    }

    #[test]
    fn a_rig_without_its_container_or_refused_by_docker_never_started() {
        // The rig ran: its container is there, and any status but Docker's own is the harness's.
        for c in [Some(0), Some(1), Some(124), Some(128), Some(137), None] {
            assert_eq!(rig_finish(c, true), DONE, "{c:?}");
        }
        // Docker's own failure to start the container, whether or not it left one behind.
        for c in [125, 126, 127] {
            assert_eq!(rig_finish(Some(c), true), NOT_STARTED, "{c}");
            assert_eq!(rig_finish(Some(c), false), NOT_STARTED, "{c}");
        }
        // No container: the wrapper ended without starting docker, whatever its own status.
        for c in [Some(0), Some(1), None] {
            assert_eq!(rig_finish(c, false), NOT_STARTED, "{c:?}");
        }
        assert!(![DONE, FAILED, REFUSED, MODEL_FAILED, GPU_BUSY].contains(&NOT_STARTED), "a status of its own");
    }

    #[test]
    fn a_running_container_is_seen_in_its_inspect() {
        assert!(still_running(r#"[{"State":{"Running":true}}]"#));
        assert!(!still_running(r#"[{"State":{"Running":false}}]"#));
        assert!(!still_running(""));
    }

    #[test]
    fn stop_fails_only_when_a_model_is_there_and_did_not_stop() {
        assert_eq!(stop_status(true, Some(false)), DONE, "stopped, the container stays");
        assert_eq!(stop_status(true, None), DONE);
        assert_eq!(stop_status(false, None), DONE, "nothing to stop");
        assert_eq!(stop_status(false, Some(true)), FAILED);
        assert_eq!(stop_status(false, Some(false)), FAILED);
    }

    #[test]
    fn an_unknown_request_is_refused_before_anything_else() {
        let env = Env { request: Some("shell".into()), ..Env::default() };
        assert_eq!(dispatch(&env), REFUSED);
        assert_eq!(dispatch(&Env::default()), REFUSED);
        let env = Env { request: Some("stop".into()), ..Env::default() };
        assert_eq!(dispatch(&env), FAILED, "no AF_REMOTE_HOME");
    }

    #[test]
    fn a_run_is_ended_by_a_gone_output_a_gone_parent_or_its_deadline() {
        let parent = std::os::unix::process::parent_id();
        let later = Instant::now() + Duration::from_secs(60);
        assert_eq!(ended(&AtomicBool::new(false), parent, later), None);
        assert!(ended(&AtomicBool::new(true), parent, later).is_some());
        assert!(ended(&AtomicBool::new(false), parent.wrapping_add(1), later).is_some());
        assert!(ended(&AtomicBool::new(false), parent, Instant::now()).is_some());
        assert_eq!(session_gone(&AtomicBool::new(false), parent), None);
        assert!(session_gone(&AtomicBool::new(true), parent).is_some());
        let t = Instant::now();
        assert_eq!(rig_deadline(t, 600), t + Duration::from_secs(660), "the wall limit and a minute's grace");
    }

    fn plan_file() -> crate::remote::PlanFile {
        crate::remote::PlanFile { thinking: "off".into(), wall_seconds: 300, server: None, omp: Some(json!({ "tools": ["read"] })) }
    }

    /// A two-unit bundle: [`good`] with the plan object and the plan member.
    fn two() -> Vec<tar::Entry> {
        let s = SeatFile { plan: Some(plan_file()), ..seat_file("high") }.render().unwrap();
        let mut e = good();
        e[0] = entry("seat.json", Some(&s));
        e.extend([entry("plan", None), entry("plan/prompt.md", Some("plan it")), entry("plan/layers", None), entry("plan/layers/AGENTS.md", Some("P"))]);
        e
    }

    #[test]
    fn the_plan_unit_is_the_seat_with_the_plan_objects_settings() {
        let seat = check_bundle(&two()).unwrap();
        let plan = seat.plan.as_deref().expect("a plan unit");
        assert_eq!((plan.file.thinking.as_str(), plan.file.wall_seconds), ("off", 300));
        assert_eq!(plan.omp.tools, Some(vec!["read".to_string()]));
        assert_eq!((plan.file.run.as_str(), plan.file.harness), ("seat-1", Harness::Omp), "the seat's own name and harness");
        assert!(plan.plan.is_none() && plan.file.plan.is_none());
        assert_eq!((seat.file.thinking.as_str(), seat.file.wall_seconds), ("high", 600), "the build unit keeps the seat's");
        assert!(seat.omp.tools.is_none());
        let bad = SeatFile { plan: Some(crate::remote::PlanFile { omp: Some(json!({ "tools": ["web_search"] })), ..plan_file() }), ..seat_file("high") };
        let e = Seat::from_file(bad).unwrap_err();
        assert!(e.starts_with("plan: ") && e.contains("web_search"), "{e}");
    }

    #[test]
    fn a_plan_member_holds_only_its_prompt_and_its_layers() {
        assert!(check_bundle(&two()).is_ok());
        let with = |extra: tar::Entry| {
            let mut e = two();
            e.push(extra);
            check_bundle(&e)
        };
        assert!(with(entry("plan/layers/CLAUDE.md", Some("P"))).is_ok());
        assert!(with(entry("plan/other.md", Some("x"))).is_err(), "another file");
        assert!(with(entry("plan/layers2/x", Some("x"))).is_err());
        assert!(with(entry("plans", None)).is_err(), "another member");
        let replaced = |at: usize, e: tar::Entry| {
            let mut v = two();
            v[at] = e;
            check_bundle(&v)
        };
        assert!(replaced(5, entry("plan", Some("x"))).is_err(), "plan as a file");
        assert!(replaced(6, entry("plan/prompt.md", None)).is_err(), "prompt.md as a directory");
        assert!(replaced(7, entry("plan/layers", Some("x"))).is_err(), "layers as a file");
        let e = replaced(6, entry("plan/layers/x", Some("x"))).unwrap_err();
        assert!(e.contains("prompt.md"), "a plan member without its prompt: {e}");
        assert_eq!(check_plan_entry(&entry("plan/prompt.md", Some("p"))), Ok(true));
        assert_eq!(check_plan_entry(&entry("plan/layers/a", Some("p"))), Ok(false));
        assert_eq!(check_plan_entry(&entry("plan", None)), Ok(false));
        let mut no_object = two();
        no_object[0] = entry("seat.json", Some(&seat("high").file.render().unwrap()));
        assert!(check_bundle(&no_object).unwrap_err().contains("plan"));
        let no_member: Vec<tar::Entry> = two().into_iter().filter(|e| !e.path.starts_with("plan")).collect();
        assert!(check_bundle(&no_member).unwrap_err().contains("plan"));
    }

    #[test]
    fn the_build_units_wall_is_the_seats_less_the_seconds_since_the_plan_unit_started() {
        assert_eq!(build_wall(600, Duration::from_secs(4)), 596);
        assert_eq!(build_wall(600, Duration::from_millis(4001)), 595, "a part second counts");
        assert_eq!(build_wall(600, Duration::ZERO), 600);
        assert_eq!(build_wall(600, Duration::from_secs(600)), 1, "at least a second");
        assert_eq!(build_wall(600, Duration::from_secs(9000)), 1);
    }

    #[test]
    fn a_two_unit_seats_times_span_its_units() {
        let container = json!({ "started_at": 5.0, "ended_at": 6.0 });
        let units = json!([{ "name": "plan", "started_at": 10.0, "ended_at": 20.0 }, { "name": "build", "started_at": 21.0, "ended_at": 30.0 }]);
        let t = with_units(container.clone(), units.clone());
        assert_eq!(t, json!({ "started_at": 10.0, "ended_at": 30.0, "units": units }));
        let only_plan = json!([{ "name": "plan", "started_at": 10.0, "ended_at": 20.0 }]);
        assert_eq!(with_units(container.clone(), only_plan.clone()), json!({ "started_at": 10.0, "ended_at": 20.0, "units": only_plan }));
        let odd = json!([{ "name": "plan" }]);
        assert_eq!(with_units(container, odd.clone()), json!({ "started_at": 5.0, "ended_at": 6.0, "units": odd }), "the container's times stay");
    }

    fn write(root: &Path, rel: &str, text: &str) {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }

    #[test]
    fn restoring_deletes_what_was_added_and_puts_back_what_changed_but_keeps_the_hand_off() {
        use std::os::unix::fs::PermissionsExt;
        let w = tmp("restore");
        write(&w, "src/lib.rs", "lib\n");
        write(&w, "notes.txt", "keep\n");
        write(&w, "run.sh", "#!/bin/sh\n");
        fs::set_permissions(w.join("run.sh"), fs::Permissions::from_mode(0o755)).unwrap();
        write(&w, "gone/inner.txt", "inner\n");
        fs::create_dir_all(w.join("empty")).unwrap();
        write(&w, "was-file", "f\n");
        std::os::unix::fs::symlink("notes.txt", w.join("link")).unwrap();
        write(&w, "PLAN.md", "old plan\n");
        let before = snapshot(&w).unwrap();
        assert_eq!(before.get(Path::new("src/lib.rs")), Some(&Node::File(b"lib\n".to_vec(), before_mode(&w, "src/lib.rs"))));
        assert_eq!(before.get(Path::new("empty")), Some(&Node::Dir));
        assert_eq!(before.get(Path::new("link")), Some(&Node::Link(PathBuf::from("notes.txt"))));

        // The unit: adds files and a tree, changes a file and a mode, deletes a file, a tree and a
        // directory, turns a file into a directory, repoints a link, and writes the hand-off.
        write(&w, "src/lib.rs", "changed\n");
        write(&w, "added.txt", "a\n");
        write(&w, "target/debug/x", "x\n");
        fs::set_permissions(w.join("run.sh"), fs::Permissions::from_mode(0o644)).unwrap();
        fs::remove_file(w.join("notes.txt")).unwrap();
        fs::remove_dir_all(w.join("gone")).unwrap();
        fs::remove_dir(w.join("empty")).unwrap();
        fs::remove_file(w.join("was-file")).unwrap();
        write(&w, "was-file/child", "c\n");
        fs::remove_file(w.join("link")).unwrap();
        std::os::unix::fs::symlink("elsewhere", w.join("link")).unwrap();
        write(&w, "PLAN.md", "new plan\n");
        write(&w, "TESTS.md", "tests\n");

        let n = restore(&w, &before, &HAND_OFF).unwrap();
        // Deleted: added.txt, target/debug/x, was-file/child. Put back: src/lib.rs, run.sh,
        // notes.txt, gone/inner.txt, was-file, link.
        assert_eq!(n, 9);
        let after = snapshot(&w).unwrap();
        let mut want = before.clone();
        want.insert(PathBuf::from("PLAN.md"), Node::File(b"new plan\n".to_vec(), before_mode(&w, "PLAN.md")));
        want.insert(PathBuf::from("TESTS.md"), Node::File(b"tests\n".to_vec(), before_mode(&w, "TESTS.md")));
        assert_eq!(after, want, "the workspace as it was, but the hand-off as the unit left it");
        assert_eq!(restore(&w, &snapshot(&w).unwrap(), &HAND_OFF).unwrap(), 0, "nothing to put back");
    }

    fn before_mode(root: &Path, rel: &str) -> u32 {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(root.join(rel)).unwrap().permissions().mode() & 0o7777
    }

    #[test]
    fn a_skipped_top_level_entry_is_neither_snapshotted_nor_put_back() {
        let w = tmp("restore-skip");
        write(&w, "target/old", "old\n");
        write(&w, "src/main.rs", "main\n");
        let before = snapshot_but(&w, &["target"]).unwrap();
        assert!(before.keys().all(|p| !p.starts_with("target")), "{before:?}");
        write(&w, "target/new", "new\n");
        write(&w, "target/old", "changed\n");
        write(&w, "src/main.rs", "changed\n");
        write(&w, "nested/target/x", "x\n");
        assert_eq!(restore_but(&w, &before, &[] as &[&str], &["target"]).unwrap(), 2, "src/main.rs back, nested/target/x gone");
        assert_eq!(fs::read_to_string(w.join("target/new")).unwrap(), "new\n", "target/ is left as the node left it");
        assert_eq!(fs::read_to_string(w.join("target/old")).unwrap(), "changed\n");
        assert_eq!(fs::read_to_string(w.join("src/main.rs")).unwrap(), "main\n");
        assert!(!w.join("nested").exists(), "only a top-level entry is skipped");
    }

    #[test]
    fn a_kept_directory_keeps_what_it_holds_and_a_kept_path_keeps_its_new_directory() {
        let w = tmp("restore-nested");
        write(&w, "docs/old.md", "old\n");
        let before = snapshot(&w).unwrap();
        write(&w, "docs/old.md", "changed\n");
        write(&w, "docs/added.md", "added\n");
        write(&w, "new/deep/kept.md", "kept\n");
        write(&w, "new/deep/other.md", "other\n");
        write(&w, "new/top.md", "top\n");
        write(&w, "src/a/b.rs", "b\n");
        restore_but(&w, &before, &["new/deep/kept.md", "src"], &[]).unwrap();
        assert_eq!(fs::read_to_string(w.join("new/deep/kept.md")).unwrap(), "kept\n", "its new directories stay");
        assert!(!w.join("new/deep/other.md").exists() && !w.join("new/top.md").exists(), "what else they hold goes");
        assert_eq!(fs::read_to_string(w.join("src/a/b.rs")).unwrap(), "b\n", "a kept directory keeps everything under it");
        assert_eq!(fs::read_to_string(w.join("docs/old.md")).unwrap(), "old\n");
        assert!(!w.join("docs/added.md").exists());
    }

    #[test]
    fn a_file_turned_into_a_directory_holding_a_kept_path_stays_a_directory() {
        let w = tmp("restore-shelter");
        write(&w, "notes", "a file\n");
        let before = snapshot(&w).unwrap();
        fs::remove_file(w.join("notes")).unwrap();
        write(&w, "notes/kept.md", "kept\n");
        write(&w, "notes/other.md", "other\n");
        restore_but(&w, &before, &["notes/kept.md"], &[]).unwrap();
        assert_eq!(fs::read_to_string(w.join("notes/kept.md")).unwrap(), "kept\n");
        assert!(!w.join("notes/other.md").exists());
        // Kept nothing under it: the file comes back.
        restore_but(&w, &before, &[] as &[&str], &[]).unwrap();
        assert_eq!(fs::read_to_string(w.join("notes")).unwrap(), "a file\n");
    }

    #[test]
    fn a_hand_off_the_unit_deletes_stays_deleted() {
        let w = tmp("restore-hand-off");
        write(&w, "PLAN.md", "old\n");
        write(&w, "a.txt", "a\n");
        let before = snapshot(&w).unwrap();
        fs::remove_file(w.join("PLAN.md")).unwrap();
        assert_eq!(restore(&w, &before, &HAND_OFF).unwrap(), 0);
        assert!(!w.join("PLAN.md").exists());
        assert_eq!(restore(&w, &before, &[]).unwrap(), 1, "a path not kept is put back");
        assert!(w.join("PLAN.md").is_file());
    }

    #[test]
    fn each_unit_finds_its_recipe_in_the_workspace() {
        let d = tmp("recipe-into");
        write(&d, "layers/AGENTS.md", "A");
        write(&d, "layers/CLAUDE.md", "C");
        fs::create_dir_all(d.join("work")).unwrap();
        recipe_into(&d.join("layers"), &d.join("work")).unwrap();
        assert_eq!(fs::read_to_string(d.join("work/AGENTS.md")).unwrap(), "A");
        assert_eq!(fs::read_to_string(d.join("work/CLAUDE.md")).unwrap(), "C");
        fs::create_dir_all(d.join("bare")).unwrap();
        fs::create_dir_all(d.join("work2")).unwrap();
        recipe_into(&d.join("bare"), &d.join("work2")).unwrap();
        assert!(fs::read_dir(d.join("work2")).unwrap().next().is_none(), "no recipe, nothing written");
    }

    #[test]
    fn a_unit_mounts_its_own_layers() {
        let argv = unit_argv(Path::new("/r"), Path::new("/r/plan/layers"), &seat("high"), true);
        let mounts = after(&argv, "--mount");
        assert!(mounts.contains(&"type=bind,src=/r/plan/layers,dst=/layers,readonly"), "{mounts:?}");
        assert!(mounts.contains(&"type=bind,src=/r/work,dst=/work"), "{mounts:?}");
        assert_eq!(rig_argv(Path::new("/r"), &seat("high"), true), unit_argv(Path::new("/r"), Path::new("/r/layers"), &seat("high"), true));
    }

    #[test]
    fn a_units_times_are_the_clocks_seconds_since_the_epoch() {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64();
        let t = epoch_now();
        assert!((t - now).abs() < 60.0, "{t} against {now}");
    }
}
