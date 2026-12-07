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
//!   the model file's SHA-256.
//!
//! Each run and the model's life are wrapped in `systemd-inhibit`, so the laptop stays awake.
//! Exit status: [`DONE`], [`FAILED`], [`REFUSED`], [`MODEL_FAILED`], [`GPU_BUSY`] or
//! [`NOT_STARTED`]; a refusal or a failure prints nothing on standard output, and every note
//! goes to standard error.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::prompts::{APPEND_FILE, Sha256};
use crate::remote::{
    LLAMA_IMAGE, MODEL_ALIAS, MODEL_CONTAINER, MODEL_PORT, NETWORK, PROVIDER, RIG_IMAGE, RIG_OMP_HOME, Request, SeatFile,
    THINKING_DEFAULT, Versions,
};
use crate::runner::{OMP_TOOLS, RIG_PUZZLE, RIG_WORKSPACE};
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

/// The model container's argv after `docker`: detached, on the internal network alone, with
/// the GPU and the model file read-only, serving the runbook's settings with one slot.
pub fn model_argv(model_file: &Path) -> Vec<String> {
    let mount = format!("type=bind,src={},dst={MODEL_IN_CONTAINER},readonly", model_file.display());
    let port = MODEL_PORT.to_string();
    [
        "run", "-d", "--name", MODEL_CONTAINER, "--network", NETWORK, "--gpus", "all", "--mount", &mount, LLAMA_IMAGE,
        "--model", MODEL_IN_CONTAINER, "--host", "0.0.0.0", "--port", &port, "--n-cpu-moe", "41", "--flash-attn", "on",
        "--spec-type", "draft-mtp", "--spec-draft-n-max", "3", "--ctx-size", "131072", "--parallel", "1", "--jinja",
        "--alias", MODEL_ALIAS,
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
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
/// and no capability, the workspace and `.omp` writable and the puzzle and the layers read-only,
/// running omp headless with the prompt on standard input.
pub fn rig_argv(dir: &Path, seat: &SeatFile, appended: bool) -> Vec<String> {
    let d = dir.display();
    let mut argv: Vec<String> = [
        "run", "-i", "--name", &seat.run, "--network", NETWORK, "--memory", "8g", "--cpus", "4", "--cap-drop", "ALL",
        "--security-opt", "no-new-privileges", "--workdir", RIG_WORKSPACE,
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    for m in [
        format!("type=bind,src={d}/work,dst={RIG_WORKSPACE}"),
        format!("type=bind,src={d}/puzzle,dst={RIG_PUZZLE},readonly"),
        format!("type=bind,src={d}/layers,dst={},readonly", crate::prompts::RIG_LAYERS),
        format!("type=bind,src={d}/omp,dst={RIG_OMP_HOME}"),
    ] {
        argv.push("--mount".into());
        argv.push(m);
    }
    let model = format!("{PROVIDER}/{}", seat.model);
    let config = format!("{RIG_OMP_HOME}/{OMP_OVERLAY}");
    argv.extend(
        [
            RIG_IMAGE, "omp", "-p", "--mode", "json", "--no-session", "--no-title", "--no-lsp", "--offline",
            "--no-extensions", "--no-skills", "--no-rules", "--tools", OMP_TOOLS, "--model", &model, "--config", &config,
        ]
        .iter()
        .map(|s| s.to_string()),
    );
    if appended {
        argv.push("--append-system-prompt".into());
        argv.push(format!("{}/{APPEND_FILE}", crate::prompts::RIG_LAYERS));
    }
    if seat.thinking != THINKING_DEFAULT {
        argv.push("--thinking".into());
        argv.push(seat.thinking.clone());
    }
    argv.push("--max-time".into());
    argv.push(seat.wall_seconds.to_string());
    argv
}

/// omp's `agent/models.yml`: the provider at the model server's address on `af-g`, serving the
/// seat's model. The local server takes no key, so the key is a placeholder.
pub fn models_yml(model: &str) -> String {
    let q = |s: &str| Value::String(s.to_string()).to_string();
    format!(
        "providers:\n  {}:\n    baseUrl: {}\n    api: openai-completions\n    apiKey: {}\n    models:\n      - id: {}\n",
        q(PROVIDER),
        q(&format!("http://{MODEL_CONTAINER}:{MODEL_PORT}/v1")),
        q("none"),
        q(model),
    )
}

/// The overlay omp reads with `--config`: edits replace text, since Qwen models fail omp's
/// hashline edits, and tool calls need no approval, since the container is the sandbox.
pub const OVERLAY: &str = "edit:\n  mode: replace\ntools:\n  approvalMode: yolo\n";

// ---- run -----------------------------------------------------------------------------------------

/// Checks a bundle's members and reads its `seat.json`: only the five members at the top, with
/// `seat.json` and `prompt.md` as files and the other three as directories.
pub fn check_bundle(entries: &[tar::Entry]) -> Result<SeatFile, String> {
    let mut seat = None;
    let mut seen = [false; 5];
    for e in entries {
        let top = e.path.split('/').next().unwrap_or_default();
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
    SeatFile::parse(&seat.unwrap_or_default())
}

/// Writes the run's directory from the bundle: the members, and `omp/` holding
/// `agent/models.yml` and the overlay.
fn lay_out(dir: &Path, entries: &[tar::Entry], seat: &SeatFile) -> Result<(), String> {
    fs::create_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    tar::extract(entries, dir)?;
    for d in ["work", "puzzle", "layers", "omp/agent"] {
        fs::create_dir_all(dir.join(d)).map_err(|e| format!("{d}: {e}"))?;
    }
    fs::write(dir.join("omp/agent/models.yml"), models_yml(&seat.model)).map_err(|e| e.to_string())?;
    fs::write(dir.join("omp").join(OMP_OVERLAY), OVERLAY).map_err(|e| e.to_string())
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
    let dir = home.join("runs").join(&seat.run);
    if fs::symlink_metadata(&dir).is_ok() {
        note(&format!("refused: run {} exists already", seat.run));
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
    if let Err(code) = model_up(env) {
        return code;
    }
    rig(&dir, &seat, has_adapters(&entries))
}

/// Whether the bundle holds the adapters, `layers/append-system-prompt.md`.
pub fn has_adapters(entries: &[tar::Entry]) -> bool {
    entries.iter().any(|e| e.path == format!("layers/{APPEND_FILE}"))
}

/// Starts the model container unless it is running, held awake for its life, and waits for its
/// health. A model that does not start, stops, or never answers in time is [`MODEL_FAILED`],
/// and a sick one is stopped.
fn model_up(env: &Env) -> Result<(), u8> {
    match model_running() {
        Some(true) => {}
        state => {
            if state.is_some() {
                let _ = docker(&["rm", "-f", MODEL_CONTAINER]);
            }
            let Some(model) = env.model_file.as_deref().filter(|m| m.is_file()) else {
                note("AF_REMOTE_MODEL_FILE is not a file");
                return Err(MODEL_FAILED);
            };
            let argv = model_argv(model);
            let args: Vec<&str> = argv.iter().map(String::as_str).collect();
            if !docker_ok(&args) {
                note("the model container did not start");
                return Err(MODEL_FAILED);
            }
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

/// Runs the rig's container, held awake, copying its events to standard output as they come.
fn rig(dir: &Path, seat: &SeatFile, appended: bool) -> u8 {
    let prompt = match fs::read(dir.join("prompt.md")) {
        Ok(p) => p,
        Err(e) => {
            note(&format!("prompt.md: {e}"));
            return FAILED;
        }
    };
    let mut argv = inhibit("line G's seat");
    argv.push("docker".into());
    argv.extend(rig_argv(dir, seat, appended));
    let parent = std::os::unix::process::parent_id();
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
    let times = container_times(&info);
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

fn versions(env: &Env, home: &Path) -> u8 {
    let Some(model) = env.model_file.as_deref() else {
        note("AF_REMOTE_MODEL_FILE is not set");
        return FAILED;
    };
    let omp = Command::new("docker")
        .args(["run", "--rm", "--network", "none", RIG_IMAGE, "omp", "--version"])
        .stdin(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| crate::usage::version_line(&String::from_utf8_lossy(&o.stdout), &String::from_utf8_lossy(&o.stderr)));
    let Some(omp) = omp else {
        note("omp --version printed no version");
        return FAILED;
    };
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
    let v = Versions { omp, llama_image: LLAMA_IMAGE.to_string(), model_sha256: sha };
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

    fn seat(thinking: &str) -> SeatFile {
        SeatFile { run: "seat-1".into(), model: MODEL_ALIAS.into(), thinking: thinking.into(), wall_seconds: 600 }
    }

    fn entry(path: &str, file: Option<&str>) -> tar::Entry {
        tar::Entry {
            path: path.into(),
            kind: file.map_or(tar::Kind::Dir, |t| tar::Kind::File(t.as_bytes().to_vec(), false)),
        }
    }

    fn good() -> Vec<tar::Entry> {
        let s = seat("high").render().unwrap();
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
        let y = models_yml(MODEL_ALIAS);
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
}
