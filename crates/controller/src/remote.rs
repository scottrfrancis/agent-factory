//! Line G on BladeRunner14 (docs/plan.md#line-g-on-bladerunner14, ADR-0014): the protocol the
//! controller on dev and `af-remote` on the laptop share, and the controller's remote runner.
//!
//! The remote runner is the second Strategy behind [`Runner`], beside the Docker runner. It
//! reaches the laptop as `ssh -T` with dev's key, whose `authorized_keys` line forces the
//! command `af-remote`. Each request is one word in `SSH_ORIGINAL_COMMAND` ([`Request`]): the
//! runner asks for `versions`, sends the seat's bundle with `run` and reads the harness's events
//! as they come, under the same wall and token limits as a local run, then asks for
//! `collect NAME`, which returns the workspace and the container's own times. A failure on that
//! path is a [`Dropout`] with its reason, which ends G's seat and nothing else.
//!
//! The bundle and `seat.json` are checked the same way on both sides: the controller renders
//! only a [`SeatFile`] whose four fields pass their patterns, and `af-remote` refuses any other.
//! The model's `[server]` table and its `[omp]` settings for the laptop (B-65) travel in
//! `seat.json` as the controller read them from `prompts/model/<model>.toml`; `af-remote` alone
//! checks them, so a bad table ends G's seat as the dropout `remote refused`. A seat whose rig's
//! harness is pi or Claude Code names it in `seat.json` (B-68); an omp seat leaves the field out.
//!
//! A seat of a rig with `units = ["plan", "build"]` (B-71) runs as a plan unit and then a build
//! unit. Its bundle holds a sixth member, `plan/`, with the plan unit's `prompt.md` and `layers/`,
//! and its `seat.json` a `plan` object ([`PlanFile`]) with the plan unit's settings; each unit's
//! layers hold its half of the recipe as `AGENTS.md` and `CLAUDE.md` ([`PlanUnit`]). `collect`
//! returns each unit's start and end in `times.json`'s `units` list ([`unit_times`]).

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::Error;
use crate::prompts::{APPEND_FILE, Units, render_user};
use crate::runner::{
    Limits, PROMPT_FILE, RunResult, RunSpec, RunStatus, Runner, STDERR_FILE, STREAM_FILE, check_limits, stop_set,
};
use crate::stream::StreamReader;
use crate::tar;

/// The host name a rig's `host` key gives for BladeRunner14, and its floor station.
pub const HOST: &str = "bladerunner";
/// The llama.cpp server container on the laptop.
pub const MODEL_CONTAINER: &str = "af-llama";
/// The internal Docker network the rig and the model share, and nothing else.
pub const NETWORK: &str = "af-g";
/// llama.cpp's CUDA server image, build 13024, pinned by digest.
pub const LLAMA_IMAGE: &str =
    "ghcr.io/ggml-org/llama.cpp@sha256:7f8c400f41fee1d7599f54a3a1a81d5b52043de14b4809ae6c10dac1e75ffd41";
/// The rig's image on the laptop: the puzzle image with omp added (`images/puzzle-omp`).
pub const RIG_IMAGE: &str = "af-puzzle:omp";
/// The name the model server answers to.
pub const MODEL_ALIAS: &str = "qwen3.6-35b-a3b-mtp";
/// The model server's port on [`NETWORK`].
pub const MODEL_PORT: u16 = 8080;
/// The provider omp's `models.yml` declares for the model server.
pub const PROVIDER: &str = "llama";
/// Where the run's writable `omp` directory is mounted: omp's home, which holds `agent/models.yml`.
pub const RIG_OMP_HOME: &str = "/home/rig/.omp";
/// The file in a run directory on dev that holds what the remote seat reported for its row.
pub const REMOTE_FILE: &str = "remote.json";
/// The thinking word that passes no `--thinking`, so omp keeps its own default: what a model
/// whose `prompts/model/<model>.toml` sets no `thinking` for omp gets.
pub const THINKING_DEFAULT: &str = "default";
/// The thinking words `seat.json` may hold: omp's levels and [`THINKING_DEFAULT`].
pub const THINKING: &[&str] = &["off", "minimal", "low", "medium", "high", "xhigh", THINKING_DEFAULT];
/// The longest wall limit a seat may ask for, a day.
pub const MAX_WALL_SECONDS: u64 = 86_400;
/// `ssh`'s keepalive: a dropped session is seen within their product, 30 seconds.
pub const ALIVE_INTERVAL: u64 = 10;
pub const ALIVE_COUNT: u64 = 3;
/// How long `versions` may take: its first read of the model file hashes 20-odd GB.
const VERSIONS_TIMEOUT: Duration = Duration::from_secs(600);
/// How long `collect` may take.
const COLLECT_TIMEOUT: Duration = Duration::from_secs(300);
/// How long `stop` may take.
const STOP_TIMEOUT: Duration = Duration::from_secs(120);
/// How long the stream is read after `ssh` has exited, for lines still in the pipe.
const DRAIN: Duration = Duration::from_secs(2);
/// The files each unit's layers hold its half of the recipe as, the context files the harnesses
/// read (B-71).
pub const RECIPE_FILES: [&str; 2] = ["AGENTS.md", "CLAUDE.md"];
/// The bundle's member holding the plan unit's `prompt.md` and `layers/` (B-71).
pub const PLAN_MEMBER: &str = "plan";
/// The units of a two-unit seat, in the order they run.
pub const PLAN_UNIT: &str = "plan";
pub const BUILD_UNIT: &str = "build";

/// Where a rig is seated, from its `host` in the rig config: on dev by the Docker runner, on
/// BladeRunner14 by the remote runner, or nowhere, for a host no runner reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    Dev,
    Remote,
    Unreachable,
}

/// The [`Placement`] of a rig whose config names `host`.
pub fn placement(host: Option<&str>) -> Placement {
    match host {
        None => Placement::Dev,
        Some(HOST) => Placement::Remote,
        Some(_) => Placement::Unreachable,
    }
}

/// A run's name: lowercase letters, digits and dashes, starting with a letter or digit, at most
/// 100 characters, and never the model container's name.
pub fn is_run_name(s: &str) -> bool {
    let b = s.as_bytes();
    (1..=100).contains(&b.len())
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
        && s != MODEL_CONTAINER
}

/// A model's name: lowercase letters, digits, dots and dashes, starting with a letter or digit,
/// at most 64 characters.
pub fn is_model_name(s: &str) -> bool {
    let b = s.as_bytes();
    (1..=64).contains(&b.len())
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'.' || *c == b'-')
}

/// One request to `af-remote`, the whole of `SSH_ORIGINAL_COMMAND`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Run,
    Collect(String),
    Stop,
    Versions,
}

impl Request {
    /// The request `s` names exactly, or `None`: `run`, `stop`, `versions`, or `collect NAME`
    /// with one space and a run name.
    pub fn parse(s: &str) -> Option<Request> {
        match s {
            "run" => Some(Request::Run),
            "stop" => Some(Request::Stop),
            "versions" => Some(Request::Versions),
            _ => s.strip_prefix("collect ").filter(|n| is_run_name(n)).map(|n| Request::Collect(n.to_string())),
        }
    }

    /// The request as `ssh` sends it.
    pub fn render(&self) -> String {
        match self {
            Request::Run => "run".into(),
            Request::Stop => "stop".into(),
            Request::Versions => "versions".into(),
            Request::Collect(n) => format!("collect {n}"),
        }
    }
}

/// The harness a seat on the laptop runs (B-68): omp, pi or Claude Code, each from the rig's
/// image against the laptop's model server.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Harness {
    /// A seat whose `seat.json` names no harness.
    #[default]
    Omp,
    Pi,
    ClaudeCode,
}

impl Harness {
    pub const ALL: [Harness; 3] = [Harness::Omp, Harness::Pi, Harness::ClaudeCode];

    /// The harness's name, as `config/rigs.toml` and `seat.json` give it.
    pub fn word(self) -> &'static str {
        match self {
            Harness::Omp => "omp",
            Harness::Pi => "pi",
            Harness::ClaudeCode => "claude-code",
        }
    }

    /// The harness `s` names exactly, or `None`.
    pub fn parse(s: &str) -> Option<Harness> {
        Harness::ALL.into_iter().find(|h| h.word() == s)
    }
}

/// `seat.json`: the run's name, the model, the thinking setting and the wall limit in seconds,
/// the harness when it is not omp (B-68), and, when the model sets them, its server's settings
/// and its settings for omp on the laptop (B-65), and nothing else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeatFile {
    pub run: String,
    pub model: String,
    pub thinking: String,
    pub wall_seconds: u64,
    /// The harness, from the optional `harness` field: omp when it is absent.
    pub harness: Harness,
    /// The model's `[server]` table, as JSON.
    pub server: Option<Value>,
    /// The model's `[omp]` keys for the laptop (`context_window`, `max_tokens`, `tools`,
    /// `overlay`, `lsp`, `system_prompt`), as JSON.
    pub omp: Option<Value>,
    /// The plan unit of a two-unit seat (B-71).
    pub plan: Option<PlanFile>,
}

/// The fields every `seat.json` holds.
const SEAT_KEYS: [&str; 4] = ["run", "model", "thinking", "wall_seconds"];
/// The fields a `seat.json` may hold besides: the harness, two tables, each an object, and the
/// plan unit's object.
const SEAT_OPTIONAL: [&str; 4] = ["harness", "server", "omp", "plan"];

/// Checks a thinking word and a wall limit, as `seat.json` and its `plan` object hold them.
fn check_unit(at: &str, thinking: &str, wall_seconds: u64) -> Result<(), String> {
    if !THINKING.contains(&thinking) {
        return Err(format!("{at}: thinking {thinking:?} is not one of {THINKING:?}"));
    }
    if !(1..=MAX_WALL_SECONDS).contains(&wall_seconds) {
        return Err(format!("{at}: wall_seconds {wall_seconds} is out of range"));
    }
    Ok(())
}

/// The `server` or `omp` table of `m`: absent, or an object, which `af-remote` checks.
fn table_of(m: &serde_json::Map<String, Value>, at: &str, k: &str) -> Result<Option<Value>, String> {
    match m.get(k) {
        None => Ok(None),
        Some(t @ Value::Object(_)) => Ok(Some(t.clone())),
        Some(_) => Err(format!("{at}: {k} is not an object")),
    }
}

/// `seat.json`'s `plan` object (B-71): the plan unit's thinking word and wall limit, and its
/// server's and omp's settings, read from the model's `[plan]` table as the seat's own are read
/// from `[server]` and `[omp]`, and checked as the seat's own are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanFile {
    pub thinking: String,
    pub wall_seconds: u64,
    pub server: Option<Value>,
    pub omp: Option<Value>,
}

/// The fields the `plan` object holds, and those it may hold besides.
const PLAN_KEYS: [&str; 2] = ["thinking", "wall_seconds"];
const PLAN_OPTIONAL: [&str; 2] = ["server", "omp"];

impl PlanFile {
    /// Reads the `plan` object, refusing a missing or extra field, a thinking word or wall limit
    /// that fails its pattern, and a table that is not an object.
    pub fn parse(v: &Value) -> Result<PlanFile, String> {
        let m = v.as_object().ok_or("seat.json: plan is not an object")?;
        let known = |k: &String| PLAN_KEYS.contains(&k.as_str()) || PLAN_OPTIONAL.contains(&k.as_str());
        if !PLAN_KEYS.iter().all(|k| m.contains_key(*k)) || !m.keys().all(known) {
            return Err(format!("seat.json: plan must hold exactly {PLAN_KEYS:?}, and may hold {PLAN_OPTIONAL:?}"));
        }
        let plan = PlanFile {
            thinking: m["thinking"].as_str().ok_or("seat.json: plan thinking is not a string")?.to_string(),
            wall_seconds: m["wall_seconds"].as_u64().ok_or("seat.json: plan wall_seconds is not a whole number")?,
            server: table_of(m, "seat.json: plan", "server")?,
            omp: table_of(m, "seat.json: plan", "omp")?,
        };
        check_unit("seat.json: plan", &plan.thinking, plan.wall_seconds)?;
        Ok(plan)
    }

    /// The object, with the tables only when there are any.
    pub fn to_json(&self) -> Value {
        let mut v = json!({ "thinking": self.thinking, "wall_seconds": self.wall_seconds });
        for (k, t) in [("server", &self.server), ("omp", &self.omp)] {
            if let Some(t) = t {
                v[k] = t.clone();
            }
        }
        v
    }
}

impl SeatFile {
    /// Reads `seat.json`, refusing a missing or extra field, a value that fails its pattern, a
    /// harness that is not one of [`Harness::ALL`] and a table that is not an object. What a
    /// table holds is `af-remote`'s to check.
    pub fn parse(text: &str) -> Result<SeatFile, String> {
        let v: Value = serde_json::from_str(text).map_err(|e| format!("seat.json is not JSON: {e}"))?;
        let m = v.as_object().ok_or("seat.json is not an object")?;
        let known = |k: &String| SEAT_KEYS.contains(&k.as_str()) || SEAT_OPTIONAL.contains(&k.as_str());
        if !SEAT_KEYS.iter().all(|k| m.contains_key(*k)) || !m.keys().all(known) {
            return Err(format!("seat.json must hold exactly {SEAT_KEYS:?}, and may hold {SEAT_OPTIONAL:?}"));
        }
        let harness = match m.get("harness") {
            None => Harness::Omp,
            Some(Value::String(h)) => Harness::parse(h).ok_or_else(|| {
                format!("seat.json: harness {h:?} is not one of {:?}", Harness::ALL.map(Harness::word))
            })?,
            Some(other) => return Err(format!("seat.json: harness {other} is not a string")),
        };
        let text = |k: &str| m[k].as_str().ok_or_else(|| format!("seat.json: {k} is not a string"));
        let seat = SeatFile {
            run: text("run")?.to_string(),
            model: text("model")?.to_string(),
            thinking: text("thinking")?.to_string(),
            wall_seconds: m["wall_seconds"].as_u64().ok_or("seat.json: wall_seconds is not a whole number")?,
            harness,
            server: table_of(m, "seat.json", "server")?,
            omp: table_of(m, "seat.json", "omp")?,
            plan: m.get("plan").map(PlanFile::parse).transpose()?,
        };
        seat.check()?;
        Ok(seat)
    }

    /// Checks every field against its pattern.
    pub fn check(&self) -> Result<(), String> {
        if !is_run_name(&self.run) {
            return Err(format!("seat.json: run {:?} fails its pattern", self.run));
        }
        if !is_model_name(&self.model) {
            return Err(format!("seat.json: model {:?} fails its pattern", self.model));
        }
        check_unit("seat.json", &self.thinking, self.wall_seconds)?;
        match &self.plan {
            Some(p) => check_unit("seat.json: plan", &p.thinking, p.wall_seconds),
            None => Ok(()),
        }
    }

    /// The JSON text, once the four fields have passed their patterns, with the harness unless it
    /// is omp, the tables as they are, and the plan unit's object when there is one.
    pub fn render(&self) -> Result<String, String> {
        self.check()?;
        let mut v = json!({ "run": self.run, "model": self.model, "thinking": self.thinking, "wall_seconds": self.wall_seconds });
        if self.harness != Harness::Omp {
            v["harness"] = json!(self.harness.word());
        }
        for (k, t) in [("server", &self.server), ("omp", &self.omp)] {
            if let Some(t) = t {
                v[k] = t.clone();
            }
        }
        if let Some(p) = &self.plan {
            v["plan"] = p.to_json();
        }
        Ok(v.to_string())
    }
}

/// What `versions` reports: omp's version, the llama.cpp image and the model file's SHA-256;
/// while a model container runs, its kind (B-65); and pi's and Claude Code's versions in the
/// rig's image when they could be read (B-68).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Versions {
    pub omp: String,
    pub llama_image: String,
    pub model_sha256: String,
    /// The running model container's kind, `llama` or `relay`.
    pub server: Option<String>,
    pub pi: Option<String>,
    pub claude_code: Option<String>,
}

/// The optional lines `versions` prints after the three of B-55, in this order, each at most
/// once.
const VERSION_TAIL: [&str; 3] = ["server", "pi", "claude-code"];

/// A server kind's word: lowercase letters, at most 32.
fn is_kind_word(s: &str) -> bool {
    (1..=32).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase())
}

/// A version word: printable ASCII without spaces, at most 200 characters.
pub fn is_version_word(s: &str) -> bool {
    (1..=200).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_graphic())
}

fn is_sha256(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

impl Versions {
    /// Reads the three lines `versions` prints, in order, then the optional `server=<kind>`,
    /// `pi=<version>` and `claude-code=<version>`, in that order; anything else is `None`.
    pub fn parse(text: &str) -> Option<Versions> {
        let lines: Vec<&str> = text.lines().collect();
        let [omp, llama, sha, tail @ ..] = lines.as_slice() else { return None };
        let mut found: [Option<String>; 3] = [None, None, None];
        let mut next = 0;
        for line in tail {
            let (key, value) = line.split_once('=')?;
            let at = next + VERSION_TAIL[next..].iter().position(|k| *k == key)?;
            found[at] = Some(value.to_string());
            next = at + 1;
        }
        let [server, pi, claude_code] = found;
        let v = Versions {
            omp: omp.strip_prefix("omp=")?.to_string(),
            llama_image: llama.strip_prefix("llama.cpp=")?.to_string(),
            model_sha256: sha.strip_prefix("model_sha256=")?.to_string(),
            server,
            pi,
            claude_code,
        };
        let server_ok = v.server.as_deref().is_none_or(is_kind_word);
        let harnesses_ok = [&v.pi, &v.claude_code].iter().all(|h| h.as_deref().is_none_or(is_version_word));
        (is_version_word(&v.omp) && is_version_word(&v.llama_image) && is_sha256(&v.model_sha256) && server_ok && harnesses_ok)
            .then_some(v)
    }

    pub fn render(&self) -> String {
        let mut text = format!("omp={}\nllama.cpp={}\nmodel_sha256={}\n", self.omp, self.llama_image, self.model_sha256);
        for (key, value) in VERSION_TAIL.iter().zip([&self.server, &self.pi, &self.claude_code]) {
            if let Some(value) = value {
                text.push_str(&format!("{key}={value}\n"));
            }
        }
        text
    }

    /// The version of `harness` the laptop's rig image holds, when it was read.
    pub fn harness(&self, harness: Harness) -> Option<&str> {
        match harness {
            Harness::Omp => Some(&self.omp),
            Harness::Pi => self.pi.as_deref(),
            Harness::ClaudeCode => self.claude_code.as_deref(),
        }
    }
}

/// Why a seat of line G ended without a run: the row's `dropout`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dropout {
    /// The laptop did not answer.
    HostUnavailable,
    /// The SSH session ended after the run had started streaming.
    SessionLost,
    /// `af-remote` refused the request or failed.
    RemoteRefused,
    /// The model container did not start, or never became healthy.
    ModelFailed,
    /// The laptop's own `llama-qwen36` service holds the GPU.
    GpuBusy,
    /// The workspace could not be collected.
    CollectFailed,
    /// The rig never ran: `af-remote run` found no container once the command wrapping the rig
    /// had ended, or Docker refused to start it.
    RigNotStarted,
}

/// `af-remote run`'s status for a rig that never started.
const NOT_STARTED_EXIT: i32 = crate::af_remote::NOT_STARTED as i32;

impl Dropout {
    /// Every dropout, for reading one back from its reason.
    pub const ALL: [Dropout; 7] = [
        Dropout::HostUnavailable,
        Dropout::SessionLost,
        Dropout::RemoteRefused,
        Dropout::ModelFailed,
        Dropout::GpuBusy,
        Dropout::CollectFailed,
        Dropout::RigNotStarted,
    ];

    pub fn reason(self) -> &'static str {
        match self {
            Dropout::HostUnavailable => "host unavailable",
            Dropout::SessionLost => "session lost",
            Dropout::RemoteRefused => "remote refused",
            Dropout::ModelFailed => "model failed",
            Dropout::GpuBusy => "gpu busy",
            Dropout::CollectFailed => "collect failed",
            Dropout::RigNotStarted => "rig not started",
        }
    }

    /// The dropout whose [`Dropout::reason`] is `reason`.
    pub fn from_reason(reason: &str) -> Option<Dropout> {
        Dropout::ALL.into_iter().find(|d| d.reason() == reason)
    }

    /// The dropout `run`'s exit means: [`Dropout::RigNotStarted`] for `af-remote`'s
    /// `NOT_STARTED`, else what [`Dropout::of_exit`] says of any request.
    pub fn of_run(code: Option<i32>, had_output: bool) -> Option<Dropout> {
        match code {
            Some(NOT_STARTED_EXIT) => Some(Dropout::RigNotStarted),
            _ => Dropout::of_exit(code, had_output),
        }
    }

    /// The dropout an `ssh` request's exit means, `None` for success: 255, or no status at all,
    /// is the host when nothing came back and the session when something did; 3 the model; 4
    /// the GPU; any other status a refusal.
    pub fn of_exit(code: Option<i32>, had_output: bool) -> Option<Dropout> {
        match code {
            Some(0) => None,
            Some(255) | None if had_output => Some(Dropout::SessionLost),
            Some(255) | None => Some(Dropout::HostUnavailable),
            Some(3) => Some(Dropout::ModelFailed),
            Some(4) => Some(Dropout::GpuBusy),
            Some(_) => Some(Dropout::RemoteRefused),
        }
    }

    /// The floor's word for the laptop after this dropout: `down` when it did not answer or the
    /// session dropped, `gpu busy`, else `up`, since it answered.
    pub fn host_state(self) -> &'static str {
        match self {
            Dropout::HostUnavailable | Dropout::SessionLost => "down",
            Dropout::GpuBusy => "gpu busy",
            _ => "up",
        }
    }
}

/// Where the laptop is: the key file and the address, from dev's env file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteTarget {
    pub key: String,
    pub host: String,
    /// The `ssh` program; tests put a script in its place.
    program: String,
}

impl RemoteTarget {
    /// The target from the env file's `AF_REMOTE_KEY` and `AF_REMOTE_HOST`. An address that could
    /// pass for an option, or holds anything but letters, digits, `.`, `-`, `_`, `@` and `:`, is
    /// refused.
    pub fn new(key: &str, host: &str) -> Result<RemoteTarget, String> {
        let host_ok = !host.is_empty()
            && !host.starts_with('-')
            && host.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-@:".contains(&b));
        if !host_ok {
            return Err(format!("AF_REMOTE_HOST {host:?} is not a host name"));
        }
        if key.is_empty() || key.starts_with('-') {
            return Err(format!("AF_REMOTE_KEY {key:?} is not a key file"));
        }
        Ok(RemoteTarget { key: key.into(), host: host.into(), program: "ssh".into() })
    }

    /// The `ssh` argv, program first, for one request: no pty, dev's key alone and no agent's,
    /// no prompt, 10 seconds to connect, and a dropped session seen within 30 seconds.
    pub fn ssh_argv(&self, request: &Request) -> Vec<String> {
        let mut argv: Vec<String> = [self.program.as_str(), "-T", "-i", self.key.as_str()].iter().map(|s| s.to_string()).collect();
        for o in [
            "ConnectTimeout=10".to_string(),
            "BatchMode=yes".to_string(),
            "IdentitiesOnly=yes".to_string(),
            format!("ServerAliveInterval={ALIVE_INTERVAL}"),
            format!("ServerAliveCountMax={ALIVE_COUNT}"),
        ] {
            argv.push("-o".into());
            argv.push(o);
        }
        argv.push(self.host.clone());
        argv.push(request.render());
        argv
    }

    fn command(&self, request: &Request) -> Command {
        let argv = self.ssh_argv(request);
        let mut c = Command::new(&argv[0]);
        c.args(&argv[1..]);
        c
    }

    /// One request that reads nothing, with its standard output and its exit, none when it ran
    /// past `timeout` and was killed. Standard error goes to `stderr`.
    fn call(&self, request: &Request, timeout: Duration, stderr: Stdio) -> Result<Called, Error> {
        let mut child = self
            .command(request)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(stderr)
            .spawn()
            .map_err(|e| Error::Executor(format!("ssh: {e}")))?;
        let mut out = child.stdout.take().expect("stdout is piped");
        let reader = thread::spawn(move || {
            let mut b = Vec::new();
            let _ = out.read_to_end(&mut b);
            b
        });
        let (status, timed_out) = wait_until(&mut child, Instant::now() + timeout)?;
        let stdout = if timed_out { Vec::new() } else { reader.join().unwrap_or_default() };
        Ok(Called { stdout, code: status.and_then(|s| s.code()) })
    }

    /// Asks the laptop to stop the model, which frees its GPU: after the pass's last seat of
    /// line G.
    pub fn stop(&self) -> Result<(), String> {
        let c = self.call(&Request::Stop, STOP_TIMEOUT, Stdio::null()).map_err(|e| e.to_string())?;
        match Dropout::of_exit(c.code, !c.stdout.is_empty()) {
            None => Ok(()),
            Some(d) => Err(d.reason().to_string()),
        }
    }
}

struct Called {
    stdout: Vec<u8>,
    /// The exit status; `None` for a request killed by a signal or past its time.
    code: Option<i32>,
}

/// Waits for `child` until `deadline`, then kills it. Gives its status, and whether it was killed.
fn wait_until(child: &mut Child, deadline: Instant) -> Result<(Option<ExitStatus>, bool), Error> {
    loop {
        if let Some(s) = child.try_wait().map_err(|e| Error::Executor(format!("ssh: {e}")))? {
            return Ok((Some(s), false));
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Ok((None, true));
        }
        thread::sleep(Duration::from_millis(50));
    }
}

/// One unit's start and end, in seconds since the epoch, from `times.json`'s `units` list (B-71).
#[derive(Debug, Clone, PartialEq)]
pub struct UnitTime {
    pub name: String,
    pub started_at: f64,
    pub ended_at: f64,
}

impl UnitTime {
    pub fn wall_seconds(&self) -> f64 {
        self.ended_at - self.started_at
    }

    /// The entry as the record row holds it: the name, both times and the wall seconds.
    pub fn to_json(&self) -> Value {
        json!({ "name": self.name, "started_at": self.started_at, "ended_at": self.ended_at, "wall_seconds": self.wall_seconds() })
    }
}

/// The `units` list of a `times.json` or a [`REMOTE_FILE`] (B-71): each entry named `plan` or
/// `build` with both times, the end not before the start. Any other entry is left out, and a
/// one-unit seat has none.
pub fn unit_times(v: &Value) -> Vec<UnitTime> {
    let Some(list) = v["units"].as_array() else { return Vec::new() };
    list.iter()
        .filter_map(|u| {
            let name = u["name"].as_str().filter(|n| [PLAN_UNIT, BUILD_UNIT].contains(n))?;
            let (s, e) = (u["started_at"].as_f64()?, u["ended_at"].as_f64()?);
            (e >= s).then(|| UnitTime { name: name.to_string(), started_at: s, ended_at: e })
        })
        .collect()
}

/// What a remote seat reported, kept in its run directory as [`REMOTE_FILE`] for its row.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RemoteFacts {
    pub versions: Option<Versions>,
    /// The container's own end less its start.
    pub container_wall_seconds: Option<f64>,
    pub dropout: Option<Dropout>,
    /// Each unit's start and end, for a two-unit seat (B-71).
    pub units: Vec<UnitTime>,
}

impl RemoteFacts {
    pub fn to_json(&self) -> Value {
        let v = self.versions.as_ref();
        json!({
            "host": HOST,
            "omp_version": v.map(|v| v.omp.clone()),
            "pi_version": v.and_then(|v| v.pi.clone()),
            "claude_code_version": v.and_then(|v| v.claude_code.clone()),
            "llama_image": v.map(|v| v.llama_image.clone()),
            "model_sha256": v.map(|v| v.model_sha256.clone()),
            "server": v.and_then(|v| v.server.clone()),
            "container_wall_seconds": self.container_wall_seconds,
            "dropout": self.dropout.map(Dropout::reason),
            "units": self.units.iter().map(UnitTime::to_json).collect::<Vec<_>>(),
        })
    }

    /// Whether a two-unit seat's plan unit ran and its build unit did not, since the plan unit
    /// wrote no `PLAN.md` (B-71).
    pub fn no_plan(&self) -> bool {
        let ran = |unit: &str| self.units.iter().any(|u| u.name == unit);
        ran(PLAN_UNIT) && !ran(BUILD_UNIT)
    }

    /// Reads [`RemoteFacts::to_json`]: `None` when the file is absent or unreadable.
    pub fn read(run_dir: &Path) -> Option<RemoteFacts> {
        let v: Value = serde_json::from_str(&fs::read_to_string(run_dir.join(REMOTE_FILE)).ok()?).ok()?;
        let s = |k: &str| v[k].as_str().map(str::to_string);
        let versions = match (s("omp_version"), s("llama_image"), s("model_sha256")) {
            (Some(omp), Some(llama_image), Some(model_sha256)) => Some(Versions {
                omp,
                llama_image,
                model_sha256,
                server: s("server"),
                pi: s("pi_version"),
                claude_code: s("claude_code_version"),
            }),
            _ => None,
        };
        let dropout = s("dropout").and_then(|r| Dropout::from_reason(&r));
        Some(RemoteFacts { versions, container_wall_seconds: v["container_wall_seconds"].as_f64(), dropout, units: unit_times(&v) })
    }

    fn write(&self, run_dir: &Path) -> Result<(), Error> {
        let path = run_dir.join(REMOTE_FILE);
        fs::write(&path, self.to_json().to_string()).map_err(|e| Error::io(path.display(), e))
    }
}

/// The container's wall time from `times.json`, `{"started_at","ended_at"}` in seconds since
/// the epoch: `None` unless both are numbers and the end is not before the start.
pub fn container_wall(times: &str) -> Option<f64> {
    let v: Value = serde_json::from_str(times).ok()?;
    let (s, e) = (v["started_at"].as_f64()?, v["ended_at"].as_f64()?);
    (s.is_finite() && e.is_finite() && e >= s).then_some(e - s)
}

/// What a two-unit seat sends besides a one-unit seat's bundle (B-71): the plan unit's prompt and
/// settings, and the recipe's halves, the plan unit's and the build unit's.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanUnit {
    pub prompt: String,
    pub plan_recipe: String,
    pub build_recipe: String,
    pub settings: PlanFile,
}

impl PlanUnit {
    /// The plan unit of a two-unit seat on a puzzle's `(year, day, part)`: its user template
    /// filled with `feedback`, and the recipe's halves and the plan settings `units` and
    /// `settings` hold ([`two_units`]).
    pub fn new(units: Units, settings: PlanFile, (year, day, part): (u16, u8, u8), feedback: &str) -> PlanUnit {
        PlanUnit {
            prompt: render_user(&units.plan_template, year, day, part, feedback),
            plan_recipe: units.plan_recipe,
            build_recipe: units.build_recipe,
            settings,
        }
    }
}

/// A two-unit seat's layers (B-71) from `roots` for its harness and model adapter, with the plan
/// unit's settings checked as `seat.json`'s `plan` object: an error names a missing user template
/// or what is wrong with the model's `[plan]` settings.
pub fn two_units(roots: &[PathBuf], harness: &str, adapter: &str) -> Result<(Units, PlanFile), String> {
    let units = Units::load(roots, harness, adapter)?;
    let settings = PlanFile::parse(&units.plan).map_err(|e| format!("the model's [plan] settings: {e}"))?;
    Ok((units, settings))
}

/// One unit's `layers/`, by file name: the adapters when there are any, as
/// [`APPEND_FILE`], and the unit's half of the recipe when it has one, as each of
/// [`RECIPE_FILES`].
pub fn unit_layers(appended: Option<&str>, recipe: Option<&str>) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = appended.map(|text| (APPEND_FILE.to_string(), text.to_string())).into_iter().collect();
    if let Some(recipe) = recipe {
        out.extend(RECIPE_FILES.map(|f| (f.to_string(), recipe.to_string())));
    }
    out
}

/// Starts line G's seats on the laptop over `ssh` (module docs). Like the Docker runner, it
/// reads the prompt from its run directory and writes the stream and the harness's standard
/// error there, and it also writes [`REMOTE_FILE`].
#[derive(Debug, Clone)]
pub struct RemoteRunner {
    run_dir: PathBuf,
    target: RemoteTarget,
    /// The harness and model adapters, sent as `layers/append-system-prompt.md`.
    appended: Option<String>,
    /// The model's `thinking` setting for omp, or [`THINKING_DEFAULT`].
    thinking: String,
    /// The model's `[server]` table and its `[omp]` keys for the laptop, sent in `seat.json`.
    server: Option<Value>,
    omp: Option<Value>,
    /// A two-unit seat's plan unit (B-71).
    plan: Option<PlanUnit>,
    /// Set from outside to end the session, as a line's reset or a `SIGTERM` does (B-82).
    stop: Option<Arc<AtomicBool>>,
}

impl RemoteRunner {
    pub fn for_run(run_dir: impl Into<PathBuf>, target: RemoteTarget) -> Self {
        RemoteRunner {
            run_dir: run_dir.into(),
            target,
            appended: None,
            thinking: THINKING_DEFAULT.into(),
            server: None,
            omp: None,
            plan: None,
            stop: None,
        }
    }

    /// The same runner, ending the session once `stop` is set, as at a limit: `af-remote` kills
    /// the rig's container, the runner collects the workspace, and the run is
    /// [`RunStatus::Stopped`].
    pub fn with_stop(mut self, stop: Arc<AtomicBool>) -> Self {
        self.stop = Some(stop);
        self
    }

    /// The same runner for a two-unit seat, with its plan unit (B-71); `None` keeps one unit.
    pub fn with_plan(mut self, plan: Option<PlanUnit>) -> Self {
        self.plan = plan;
        self
    }

    /// The same runner with the seat's adapters and thinking setting.
    pub fn with_layers(mut self, appended: Option<String>, thinking: Option<String>) -> Self {
        self.appended = appended;
        self.thinking = thinking.unwrap_or_else(|| THINKING_DEFAULT.into());
        self
    }

    /// The same runner with the model's server table and omp settings, as JSON (B-65).
    pub fn with_settings(mut self, server: Option<Value>, omp: Option<Value>) -> Self {
        self.server = server;
        self.omp = omp;
        self
    }

    /// The seat's bundle: `seat.json`, `prompt.md`, `work/` (the workspace), `puzzle/` and
    /// `layers/`, holding the adapters when there are any. A two-unit seat's `layers/` holds the
    /// build unit's half of the recipe too, and its `plan/` the plan unit's prompt and layers.
    pub fn bundle(&self, spec: &RunSpec, limits: &Limits) -> Result<Vec<u8>, Error> {
        let harness = Harness::parse(&spec.rig.harness)
            .ok_or_else(|| Error::Executor(format!("the harness {} does not run on {HOST}", spec.rig.harness)))?;
        let seat = SeatFile {
            run: spec.name.clone(),
            model: spec.rig.model.clone(),
            thinking: self.thinking.clone(),
            wall_seconds: limits.wall.as_secs().max(1),
            harness,
            server: self.server.clone(),
            omp: self.omp.clone(),
            plan: self.plan.as_ref().map(|p| p.settings.clone()),
        };
        let seat = seat.render().map_err(Error::Executor)?;
        let prompt_path = self.run_dir.join(PROMPT_FILE);
        let prompt = fs::read(&prompt_path).map_err(|e| Error::io(prompt_path.display(), e))?;
        let mut w = tar::Writer::new();
        w.file("seat.json", seat.as_bytes(), false).map_err(Error::Executor)?;
        w.file("prompt.md", &prompt, false).map_err(Error::Executor)?;
        w.tree("work", &spec.workspace).map_err(Error::Executor)?;
        match &spec.puzzle_dir {
            Some(p) => w.tree("puzzle", p).map_err(Error::Executor)?,
            None => w.dir("puzzle").map_err(Error::Executor)?,
        }
        self.layers(&mut w, "layers", self.plan.as_ref().map(|p| p.build_recipe.as_str()))?;
        if let Some(plan) = &self.plan {
            w.dir(PLAN_MEMBER).map_err(Error::Executor)?;
            w.file(&format!("{PLAN_MEMBER}/prompt.md"), plan.prompt.as_bytes(), false).map_err(Error::Executor)?;
            self.layers(&mut w, &format!("{PLAN_MEMBER}/layers"), Some(&plan.plan_recipe))?;
        }
        Ok(w.finish())
    }

    /// One unit's layers at `at`: the adapters when there are any, and the unit's half of the
    /// recipe when it has one.
    fn layers(&self, w: &mut tar::Writer, at: &str, recipe: Option<&str>) -> Result<(), Error> {
        w.dir(at).map_err(Error::Executor)?;
        for (f, text) in unit_layers(self.appended.as_deref(), recipe) {
            w.file(&format!("{at}/{f}"), text.as_bytes(), false).map_err(Error::Executor)?;
        }
        Ok(())
    }

    fn stderr(&self) -> Result<fs::File, Error> {
        let path = self.run_dir.join(STDERR_FILE);
        fs::OpenOptions::new().create(true).append(true).open(&path).map_err(|e| Error::io(path.display(), e))
    }

    /// Ends the seat as a dropout: recorded in [`REMOTE_FILE`] and returned as the error.
    fn drop_out(&self, facts: &mut RemoteFacts, d: Dropout) -> Error {
        facts.dropout = Some(d);
        match facts.write(&self.run_dir) {
            Ok(()) => Error::Dropout(d),
            Err(e) => e,
        }
    }

    /// [`Runner::run`], passing each line of the stream to `on_line` as it arrives.
    pub fn run_observed(&self, spec: &RunSpec, limits: &Limits, on_line: &mut dyn FnMut(&str)) -> Result<RunResult, Error> {
        let mut facts = RemoteFacts::default();
        facts.write(&self.run_dir)?;
        let bundle = self.bundle(spec, limits)?;

        let v = self.target.call(&Request::Versions, VERSIONS_TIMEOUT, Stdio::from(self.stderr()?))?;
        if let Some(d) = Dropout::of_exit(v.code, !v.stdout.is_empty()) {
            return Err(self.drop_out(&mut facts, d));
        }
        // A request past its time has no status, so it is a dropout above.
        let Some(versions) = Versions::parse(&String::from_utf8_lossy(&v.stdout)) else {
            return Err(self.drop_out(&mut facts, Dropout::RemoteRefused));
        };
        facts.versions = Some(versions);
        facts.write(&self.run_dir)?;

        let (status, counters, ended) = self.stream(&bundle, limits, on_line)?;
        if let Some(d) = ended {
            return Err(self.drop_out(&mut facts, d));
        }
        match self.collect(spec) {
            Ok((wall, units)) => (facts.container_wall_seconds, facts.units) = (wall, units),
            Err(_) => return Err(self.drop_out(&mut facts, Dropout::CollectFailed)),
        }
        facts.write(&self.run_dir)?;
        Ok(RunResult { status, counters })
    }

    /// Sends `run` with the bundle and reads the stream into the run directory until the session
    /// ends or a limit is reached, when `ssh` is killed, which ends the session and with it the
    /// rig's container. Gives the run's status and counters, and the dropout its exit means.
    #[allow(clippy::type_complexity)]
    fn stream(
        &self,
        bundle: &[u8],
        limits: &Limits,
        on_line: &mut dyn FnMut(&str),
    ) -> Result<(RunStatus, crate::stream::Counters, Option<Dropout>), Error> {
        let stream_path = self.run_dir.join(STREAM_FILE);
        let mut stream = fs::File::create(&stream_path).map_err(|e| Error::io(stream_path.display(), e))?;
        let started = Instant::now();
        let mut child = self
            .target
            .command(&Request::Run)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::from(self.stderr()?))
            .spawn()
            .map_err(|e| Error::Executor(format!("ssh: {e}")))?;
        let mut stdin = child.stdin.take().expect("stdin is piped");
        let data = bundle.to_vec();
        thread::spawn(move || {
            let _ = stdin.write_all(&data);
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
        let mut lines = 0u64;
        let mut record = |reader: &mut StreamReader, line: String| -> Result<(), Error> {
            lines += 1;
            writeln!(stream, "{line}").map_err(|e| Error::io(stream_path.display(), e))?;
            reader.observe(&line);
            on_line(&line);
            Ok(())
        };
        let mut exited: Option<(ExitStatus, Instant)> = None;
        let mut status = RunStatus::Finished;
        loop {
            match rx.recv_timeout(Duration::from_millis(250)) {
                Ok(line) => record(&mut reader, line)?,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
            if exited.is_none()
                && let Some(s) = child.try_wait().map_err(|e| Error::Executor(format!("ssh: {e}")))?
            {
                exited = Some((s, Instant::now()));
            }
            if exited.is_some_and(|(_, at)| at.elapsed() >= DRAIN) {
                break;
            }
            let stopped = || stop_set(&self.stop).then_some(RunStatus::Stopped);
            if exited.is_none()
                && let Some(stop) = check_limits(limits, started.elapsed(), reader.counters.tokens).or_else(stopped)
            {
                status = stop;
                let _ = child.kill();
                let _ = child.wait();
                break;
            }
        }
        while let Ok(line) = rx.try_recv() {
            record(&mut reader, line)?;
        }
        if status != RunStatus::Finished {
            return Ok((status, reader.counters, None));
        }
        let code = match exited {
            Some((s, _)) => s.code(),
            None => child.wait().map_err(|e| Error::Executor(format!("ssh: {e}")))?.code(),
        };
        Ok((status, reader.counters, Dropout::of_run(code, lines > 0)))
    }

    /// Asks for the run's workspace and puts it in place of the seat's, and gives the
    /// container's own wall time and, for a two-unit seat, each unit's times.
    fn collect(&self, spec: &RunSpec) -> Result<(Option<f64>, Vec<UnitTime>), String> {
        let c = self
            .target
            .call(&Request::Collect(spec.name.clone()), COLLECT_TIMEOUT, Stdio::from(self.stderr().map_err(|e| e.to_string())?))
            .map_err(|e| e.to_string())?;
        if c.code != Some(0) {
            return Err(format!("collect exited {:?}", c.code));
        }
        let (work, times) = unpack_collected(&c.stdout)?;
        let ws = &spec.workspace;
        if ws.exists() {
            fs::remove_dir_all(ws).map_err(|e| format!("{}: {e}", ws.display()))?;
        }
        fs::create_dir_all(ws).map_err(|e| format!("{}: {e}", ws.display()))?;
        tar::extract(&work, ws)?;
        let units = serde_json::from_str(&times).map(|v| unit_times(&v)).unwrap_or_default();
        Ok((container_wall(&times), units))
    }
}

/// What `collect` returned: the workspace's members, relative to the workspace, and the text
/// of `times.json`. A tar with any other member, or without `work/` or `times.json`, is refused.
pub fn unpack_collected(bytes: &[u8]) -> Result<(Vec<tar::Entry>, String), String> {
    let mut work = Vec::new();
    let mut saw_work = false;
    let mut times = None;
    for e in tar::read(bytes)? {
        match (e.path.as_str(), &e.kind) {
            ("times.json", tar::Kind::File(data, _)) => times = Some(String::from_utf8_lossy(data).into_owned()),
            ("work", tar::Kind::Dir) => saw_work = true,
            (p, _) if p.starts_with("work/") => {
                saw_work = true;
                work.push(tar::Entry { path: p["work/".len()..].to_string(), kind: e.kind.clone() });
            }
            (p, _) => return Err(format!("collect returned {p:?}")),
        }
    }
    if !saw_work {
        return Err("collect returned no work/".into());
    }
    Ok((work, times.ok_or("collect returned no times.json")?))
}

impl Runner for RemoteRunner {
    fn run(&self, spec: &RunSpec, limits: &Limits) -> Result<RunResult, Error> {
        self.run_observed(spec, limits, &mut |_| {})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_names_are_lowercase_dashed_and_never_the_models() {
        for ok in ["af-day-05-part-1-i12-rig-g-r1-1796", "seat-x", "0a", "a"] {
            assert!(is_run_name(ok), "{ok}");
        }
        for bad in ["", "-x", "Run", "a b", "a/b", "a;id", "../x", "a_b", MODEL_CONTAINER, &"a".repeat(101)] {
            assert!(!is_run_name(bad), "{bad}");
        }
        assert!(is_run_name(&"a".repeat(100)));
    }

    #[test]
    fn model_names_take_dots_but_not_a_leading_one() {
        assert!(is_model_name(MODEL_ALIAS) && is_model_name("m"));
        for bad in ["", "../m", ".m", "-m", "Qwen", "a b", "q;id", &"m".repeat(65)] {
            assert!(!is_model_name(bad), "{bad}");
        }
        assert!(is_model_name(&"m".repeat(64)));
    }

    #[test]
    fn a_request_is_one_word_or_collect_and_a_name() {
        assert_eq!(Request::parse("run"), Some(Request::Run));
        assert_eq!(Request::parse("stop"), Some(Request::Stop));
        assert_eq!(Request::parse("versions"), Some(Request::Versions));
        assert_eq!(Request::parse("collect seat-1"), Some(Request::Collect("seat-1".into())));
        for bad in ["", "run ", " run", "collect", "collect ", "collect a b", "collect  a", "collect -rf", "stop now"] {
            assert_eq!(Request::parse(bad), None, "{bad:?}");
        }
        for r in [Request::Run, Request::Stop, Request::Versions, Request::Collect("x-1".into())] {
            assert_eq!(Request::parse(&r.render()), Some(r));
        }
    }

    fn seat_file() -> SeatFile {
        SeatFile {
            run: "seat-1".into(),
            model: MODEL_ALIAS.into(),
            thinking: "high".into(),
            wall_seconds: 600,
            harness: Harness::Omp,
            server: None,
            omp: None,
            plan: None,
        }
    }

    #[test]
    fn a_harness_is_one_of_three_words() {
        assert_eq!(Harness::ALL.map(Harness::word), ["omp", "pi", "claude-code"]);
        for h in Harness::ALL {
            assert_eq!(Harness::parse(h.word()), Some(h));
        }
        for bad in ["codex", "Pi", "", "omp pi", "claude", "claude_code"] {
            assert_eq!(Harness::parse(bad), None, "{bad:?}");
        }
        assert_eq!(Harness::default(), Harness::Omp, "a seat that names none runs omp");
    }

    #[test]
    fn a_seat_file_names_its_harness_unless_it_is_omp() {
        for (h, word) in [(Harness::Pi, "pi"), (Harness::ClaudeCode, "claude-code")] {
            let s = SeatFile { harness: h, ..seat_file() };
            let text = s.render().unwrap();
            let v: Value = serde_json::from_str(&text).unwrap();
            assert_eq!(v["harness"], word, "{text}");
            assert_eq!(SeatFile::parse(&text), Ok(s));
        }
        // omp leaves the key out, so a seat.json of B-65 is unchanged; naming it is the same seat.
        let omp: Value = serde_json::from_str(&seat_file().render().unwrap()).unwrap();
        assert!(omp.get("harness").is_none(), "{omp}");
        let named = seat_file().render().unwrap().replacen('{', r#"{"harness":"omp","#, 1);
        assert_eq!(SeatFile::parse(&named), Ok(seat_file()));
    }

    #[test]
    fn the_bundles_seat_names_the_rigs_harness_and_a_harness_the_laptop_lacks_is_not_sent() {
        let d = std::env::temp_dir().join(format!("remote-bundle-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("ws")).unwrap();
        fs::write(d.join(PROMPT_FILE), "p").unwrap();
        let spec = |harness: &str| RunSpec {
            name: "seat-1".into(),
            image: RIG_IMAGE.into(),
            rig: factory_core::Rig { name: "rig-g".into(), harness: harness.into(), model: MODEL_ALIAS.into(), provider: PROVIDER.into(), effort: None },
            workspace: d.join("ws"),
            puzzle_dir: None,
            network: NETWORK.into(),
            proxy_key: String::new(),
            proxy_base_url: String::new(),
        };
        let limits = Limits { wall: Duration::from_secs(60), token_budget: u64::MAX };
        let runner = RemoteRunner::for_run(&d, RemoteTarget::new("/k", "h").unwrap());
        let seat_of = |harness: &str| {
            let entries = tar::read(&runner.bundle(&spec(harness), &limits).unwrap()).unwrap();
            let text = entries.iter().find_map(|e| match (&e.path[..], &e.kind) {
                ("seat.json", tar::Kind::File(data, _)) => Some(String::from_utf8(data.clone()).unwrap()),
                _ => None,
            });
            SeatFile::parse(&text.expect("seat.json")).unwrap()
        };
        assert_eq!(seat_of("pi").harness, Harness::Pi);
        assert_eq!(seat_of("claude-code").harness, Harness::ClaudeCode);
        assert_eq!(seat_of("omp").harness, Harness::Omp);
        let e = runner.bundle(&spec("codex"), &limits).expect_err("codex does not run on the laptop");
        assert!(e.to_string().contains("codex"), "{e}");
    }

    #[test]
    fn a_seat_file_naming_another_harness_or_a_non_string_is_refused_and_named() {
        let with = |h: &str| seat_file().render().unwrap().replacen('{', &format!(r#"{{"harness":{h},"#), 1);
        assert!(SeatFile::parse(&with(r#""pi""#)).is_ok(), "the control");
        for word in ["codex", "zed-agent", "Pi", "omp pi", ""] {
            let e = SeatFile::parse(&with(&format!("{word:?}"))).expect_err(word);
            assert!(e.contains(&format!("{word:?}")) && e.contains("harness"), "{e}");
        }
        for v in ["7", "null", r#"["pi"]"#, "{}", "true"] {
            let e = SeatFile::parse(&with(v)).expect_err(v);
            assert!(e.contains("harness"), "{v}: {e}");
        }
    }

    #[test]
    fn a_seat_file_carries_the_server_and_omp_tables_unchanged_and_nothing_else() {
        let server = json!({ "kind": "llama", "args": ["--jinja"], "env": { "LLAMA_ARG_X": "1" } });
        let omp = json!({ "tools": ["read"], "overlay": { "compaction": { "threshold": 0.5 } } });
        let s = SeatFile { server: Some(server.clone()), omp: Some(omp.clone()), ..seat_file() };
        let text = s.render().unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!((&v["server"], &v["omp"]), (&server, &omp), "{text}");
        assert_eq!(SeatFile::parse(&text), Ok(s));
        // Without the tables, seat.json holds the four fields alone.
        let plain: Value = serde_json::from_str(&seat_file().render().unwrap()).unwrap();
        assert_eq!(plain.as_object().unwrap().len(), 4, "{plain}");
        // The controller renders a table it has not checked: af-remote checks it.
        let odd = SeatFile { server: Some(json!({ "kind": "vllm" })), ..seat_file() };
        assert!(odd.render().is_ok());
        // Any other field is refused, and so is a table that is not an object.
        assert!(SeatFile::parse(&text.replacen('{', r#"{"cmd":"id","#, 1)).is_err());
        assert!(SeatFile::parse(&seat_file().render().unwrap().replacen('{', r#"{"server":"llama","#, 1)).is_err());
        assert!(SeatFile::parse(&seat_file().render().unwrap().replacen('{', r#"{"omp":[],"#, 1)).is_err());
    }

    #[test]
    fn a_seat_file_round_trips_and_checks_each_field() {
        let s = seat_file();
        assert_eq!(SeatFile::parse(&s.render().unwrap()), Ok(s.clone()));
        let with = |f: &dyn Fn(&mut SeatFile)| {
            let mut t = s.clone();
            f(&mut t);
            t
        };
        assert!(with(&|t| t.run = "Run".into()).render().is_err());
        assert!(with(&|t| t.model = "../m".into()).render().is_err());
        assert!(with(&|t| t.thinking = "HIGH".into()).render().is_err());
        assert!(with(&|t| t.wall_seconds = 0).render().is_err());
        assert!(with(&|t| t.wall_seconds = MAX_WALL_SECONDS + 1).render().is_err());
        assert!(with(&|t| t.wall_seconds = MAX_WALL_SECONDS).render().is_ok());
        assert!(with(&|t| t.thinking = THINKING_DEFAULT.into()).render().is_ok());
        assert!(SeatFile::parse("[]").is_err());
        assert!(SeatFile::parse(r#"{"run":"a","model":"m","thinking":"high","wall":1}"#).is_err());
    }

    fn versions() -> Versions {
        Versions { omp: "omp/19.1.1".into(), llama_image: LLAMA_IMAGE.into(), model_sha256: "a".repeat(64), server: None, pi: None, claude_code: None }
    }

    #[test]
    fn versions_may_list_pi_and_claude_code_after_the_servers_kind() {
        let all = Versions { server: Some("llama".into()), pi: Some("0.73.1".into()), claude_code: Some("2.1.336".into()), ..versions() };
        let text = all.render();
        assert!(text.ends_with("\nserver=llama\npi=0.73.1\nclaude-code=2.1.336\n"), "{text}");
        assert_eq!(Versions::parse(&text), Some(all.clone()));
        // Each of the three is optional.
        for v in [
            Versions { pi: Some("1".into()), ..versions() },
            Versions { claude_code: Some("1".into()), ..versions() },
            Versions { server: Some("relay".into()), claude_code: Some("1".into()), ..versions() },
        ] {
            assert_eq!(Versions::parse(&v.render()), Some(v.clone()), "{}", v.render());
        }
        let base = versions().render();
        for bad in [
            "pi=\n", "pi=0 1\n", "claude-code=\n", "claude_code=1\n", "codex=1\n", "pi=1\npi=1\n", "claude-code=1\npi=1\n",
            "pi=1\nserver=llama\n", "server=llama\nclaude-code=1\npi=1\n",
        ] {
            assert_eq!(Versions::parse(&format!("{base}{bad}")), None, "{bad:?}");
        }
    }

    #[test]
    fn the_seats_harness_picks_its_version() {
        let v = Versions { pi: Some("0.73.1".into()), claude_code: Some("2.1.336".into()), ..versions() };
        assert_eq!(v.harness(Harness::Omp), Some("omp/19.1.1"));
        assert_eq!(v.harness(Harness::Pi), Some("0.73.1"));
        assert_eq!(v.harness(Harness::ClaudeCode), Some("2.1.336"));
        assert_eq!(versions().harness(Harness::Pi), None, "not read on the laptop");
        assert_eq!(versions().harness(Harness::ClaudeCode), None);
    }

    #[test]
    fn versions_may_end_with_the_servers_kind() {
        let v = versions();
        for kind in ["llama", "relay"] {
            let with = Versions { server: Some(kind.into()), ..v.clone() };
            assert!(with.render().ends_with(&format!("\nserver={kind}\n")), "{}", with.render());
            assert_eq!(Versions::parse(&with.render()), Some(with));
        }
        for bad in ["server=", "server=Relay", "server=a b", "server=x;id", "kind=llama"] {
            assert_eq!(Versions::parse(&format!("{}{bad}\n", v.render())), None, "{bad}");
        }
        assert_eq!(Versions::parse(&format!("{}server=llama\nserver=llama\n", v.render())), None, "five lines");
    }

    #[test]
    fn versions_are_three_checked_lines() {
        let v = versions();
        assert_eq!(Versions::parse(&v.render()), Some(v.clone()));
        assert_eq!(Versions::parse(&v.render().replace("omp=", "pmo=")), None);
        assert_eq!(Versions::parse(&format!("{}extra\n", v.render())), None);
        assert_eq!(Versions::parse(&v.render().replace(&"a".repeat(64), &"A".repeat(64))), None);
        assert_eq!(Versions::parse(&v.render().replace(&"a".repeat(64), &"a".repeat(63))), None);
        assert_eq!(Versions::parse(&v.render().replace("omp/19.1.1", "omp 19")), None);
        assert_eq!(Versions::parse(&v.render().replace("omp/19.1.1", "")), None);
    }

    #[test]
    fn each_exit_has_its_dropout() {
        assert_eq!(Dropout::of_exit(Some(0), false), None);
        assert_eq!(Dropout::of_exit(Some(0), true), None);
        assert_eq!(Dropout::of_exit(Some(255), false), Some(Dropout::HostUnavailable));
        assert_eq!(Dropout::of_exit(Some(255), true), Some(Dropout::SessionLost));
        assert_eq!(Dropout::of_exit(None, false), Some(Dropout::HostUnavailable));
        assert_eq!(Dropout::of_exit(None, true), Some(Dropout::SessionLost));
        assert_eq!(Dropout::of_exit(Some(3), true), Some(Dropout::ModelFailed));
        assert_eq!(Dropout::of_exit(Some(4), false), Some(Dropout::GpuBusy));
        for c in [1, 2, 5, 125] {
            assert_eq!(Dropout::of_exit(Some(c), false), Some(Dropout::RemoteRefused), "{c}");
        }
        assert_eq!(Dropout::HostUnavailable.host_state(), "down");
        assert_eq!(Dropout::SessionLost.host_state(), "down");
        assert_eq!(Dropout::GpuBusy.host_state(), "gpu busy");
        assert_eq!(Dropout::ModelFailed.host_state(), "up");
        assert_eq!(Dropout::CollectFailed.reason(), "collect failed");
    }

    #[test]
    fn a_run_that_exits_not_started_is_the_dropout_rig_not_started() {
        let five = Some(i32::from(crate::af_remote::NOT_STARTED));
        assert_eq!(five, Some(5));
        assert_eq!(Dropout::of_run(five, false), Some(Dropout::RigNotStarted));
        assert_eq!(Dropout::of_run(five, true), Some(Dropout::RigNotStarted), "whatever the harness printed first");
        // Every other status means for `run` what it means for any request.
        for c in [Some(0), Some(1), Some(2), Some(3), Some(4), Some(6), Some(125), Some(255), None] {
            for out in [false, true] {
                assert_eq!(Dropout::of_run(c, out), Dropout::of_exit(c, out), "{c:?} {out}");
            }
        }
        assert_eq!(Dropout::RigNotStarted.reason(), "rig not started");
        assert_eq!(Dropout::RigNotStarted.host_state(), "up", "the laptop answered");
    }

    #[test]
    fn every_dropout_reads_back_from_its_reason() {
        // A dropout missing from ALL would read back as none, and its seat would reach the checks.
        for d in Dropout::ALL {
            assert_eq!(Dropout::from_reason(d.reason()), Some(d), "{d:?}");
        }
        let reasons: std::collections::BTreeSet<&str> = Dropout::ALL.iter().map(|d| d.reason()).collect();
        assert_eq!(reasons.len(), Dropout::ALL.len(), "each reason names one dropout");
        assert_eq!(Dropout::from_reason("rig not started"), Some(Dropout::RigNotStarted));
        assert_eq!(Dropout::from_reason("build-failed"), None);
        assert_eq!(Dropout::from_reason(""), None);
        let d = std::env::temp_dir().join(format!("remote-not-started-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let f = RemoteFacts { dropout: Some(Dropout::RigNotStarted), ..RemoteFacts::default() };
        f.write(&d).unwrap();
        assert_eq!(RemoteFacts::read(&d), Some(f), "the seat's run directory keeps the dropout");
    }

    #[test]
    fn the_target_refuses_an_address_that_passes_for_an_option() {
        assert!(RemoteTarget::new("/k", "bladerunner14.local").is_ok());
        assert!(RemoteTarget::new("/k", "scott@192.168.4.20").is_ok());
        for bad in ["", "-oProxyCommand=x", "a b", "a;b", "a/b"] {
            assert!(RemoteTarget::new("/k", bad).is_err(), "{bad}");
        }
        assert!(RemoteTarget::new("", "h").is_err() && RemoteTarget::new("-x", "h").is_err());
        let argv = RemoteTarget::new("/k", "h").unwrap().ssh_argv(&Request::Collect("n".into()));
        assert_eq!(argv.first().map(String::as_str), Some("ssh"));
        assert_eq!(argv[argv.len() - 2..], ["h", "collect n"]);
        assert!(argv.windows(2).any(|w| w == ["-o", "IdentitiesOnly=yes"]), "{argv:?}");
        assert!(ALIVE_INTERVAL * ALIVE_COUNT <= 30);
    }

    /// A target whose `ssh` is a script running `body`.
    fn scripted(name: &str, body: &str) -> RemoteTarget {
        use std::os::unix::fs::PermissionsExt;
        let d = std::env::temp_dir().join(format!("remote-ssh-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let p = d.join("ssh");
        fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        RemoteTarget { program: p.display().to_string(), ..RemoteTarget::new("/k", "h").unwrap() }
    }

    #[test]
    fn a_request_past_its_time_is_killed_and_says_so() {
        let t = scripted("slow", "sleep 5");
        let started = Instant::now();
        let c = t.call(&Request::Versions, Duration::from_millis(300), Stdio::null()).unwrap();
        assert!(c.code.is_none() && c.stdout.is_empty());
        assert_eq!(Dropout::of_exit(c.code, false), Some(Dropout::HostUnavailable), "a request past its time");
        assert!(started.elapsed() < Duration::from_secs(4), "{:?}", started.elapsed());
        let quick = scripted("quick", "echo \"$@\"; exit 7");
        let c = quick.call(&Request::Versions, Duration::from_secs(30), Stdio::null()).unwrap();
        assert_eq!(c.code, Some(7));
        assert!(String::from_utf8_lossy(&c.stdout).ends_with(" h versions\n"), "the request goes last");
    }

    #[test]
    fn lines_still_coming_just_after_ssh_exits_are_kept() {
        // A process the session left behind still holds the stream for a moment.
        let t = scripted("late", "(sleep 1; echo late) &\necho early\nexit 0");
        let d = std::env::temp_dir().join(format!("remote-late-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let runner = RemoteRunner::for_run(&d, t);
        let limits = Limits { wall: Duration::from_secs(60), token_budget: u64::MAX };
        let (status, _, dropout) = runner.stream(b"", &limits, &mut |_| {}).unwrap();
        assert_eq!((status, dropout), (RunStatus::Finished, None));
        assert_eq!(fs::read_to_string(d.join(STREAM_FILE)).unwrap(), "early\nlate\n");
    }

    #[test]
    fn a_run_session_that_ends_255_is_the_host_before_any_line_and_the_session_after() {
        let d = std::env::temp_dir().join(format!("remote-255-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let limits = Limits { wall: Duration::from_secs(60), token_budget: u64::MAX };
        let run = |name: &str, body: &str| RemoteRunner::for_run(&d, scripted(name, body)).stream(b"", &limits, &mut |_| {}).unwrap().2;
        assert_eq!(run("255-quiet", "exit 255"), Some(Dropout::HostUnavailable));
        assert_eq!(run("255-said", "echo '{}'\nexit 255"), Some(Dropout::SessionLost));
        assert_eq!(run("ok", "echo '{}'\nexit 0"), None);
    }

    #[test]
    fn a_collected_tar_holds_the_workspace_and_its_times_and_nothing_else() {
        let tar_of = |members: &[(&str, Option<&str>)]| {
            let mut w = tar::Writer::new();
            for (p, data) in members {
                match data {
                    Some(d) => w.file(p, d.as_bytes(), false).unwrap(),
                    None => w.dir(p).unwrap(),
                }
            }
            w.finish()
        };
        let (work, times) =
            unpack_collected(&tar_of(&[("work", None), ("work/src/main.rs", Some("fn main() {}")), ("times.json", Some("{}"))]))
                .unwrap();
        assert_eq!(work.iter().map(|e| e.path.as_str()).collect::<Vec<_>>(), ["src/main.rs"]);
        assert_eq!(times, "{}");
        assert!(unpack_collected(&tar_of(&[("work/a", Some("x")), ("times.json", Some("{}"))])).is_ok(), "work/ implied");
        assert!(unpack_collected(&tar_of(&[("times.json", Some("{}"))])).is_err(), "no work/");
        assert!(unpack_collected(&tar_of(&[("work", None)])).is_err(), "no times.json");
        let extra = tar_of(&[("work", None), ("times.json", Some("{}")), ("other/file", Some("x"))]);
        assert!(unpack_collected(&extra).is_err(), "another member");
        assert!(unpack_collected(&tar_of(&[("work", None), ("times.json", None)])).is_err(), "times.json as a directory");
    }

    #[test]
    fn stop_says_why_it_failed() {
        assert_eq!(scripted("stop-ok", "exit 0").stop(), Ok(()));
        assert_eq!(scripted("stop-away", "exit 255").stop(), Err("host unavailable".into()));
        assert_eq!(scripted("stop-no", "exit 1").stop(), Err("remote refused".into()));
    }

    #[test]
    fn facts_round_trip_through_the_run_directory() {
        let d = std::env::temp_dir().join(format!("remote-facts-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        assert_eq!(RemoteFacts::read(&d), None);
        let f = RemoteFacts {
            versions: Some(Versions {
                omp: "omp/1".into(),
                llama_image: "i".into(),
                model_sha256: "a".repeat(64),
                server: Some("relay".into()),
                pi: Some("0.73.1".into()),
                claude_code: Some("2.1.336".into()),
            }),
            container_wall_seconds: Some(42.5),
            dropout: Some(Dropout::GpuBusy),
            units: Vec::new(),
        };
        f.write(&d).unwrap();
        assert_eq!(RemoteFacts::read(&d), Some(f));
        let empty = RemoteFacts::default();
        empty.write(&d).unwrap();
        assert_eq!(RemoteFacts::read(&d), Some(empty));
        assert_eq!(RemoteFacts::default().to_json()["host"], HOST);
    }

    #[test]
    fn the_container_wall_needs_both_times_in_order() {
        assert_eq!(container_wall(r#"{"started_at":10.25,"ended_at":52.75}"#), Some(42.5));
        assert_eq!(container_wall(r#"{"started_at":10,"ended_at":10}"#), Some(0.0));
        assert_eq!(container_wall(r#"{"started_at":10,"ended_at":9}"#), None);
        assert_eq!(container_wall(r#"{"started_at":10,"ended_at":null}"#), None);
        assert_eq!(container_wall("{"), None);
    }

    fn plan_file() -> PlanFile {
        PlanFile { thinking: "high".into(), wall_seconds: 300, server: None, omp: None }
    }

    #[test]
    fn a_plan_object_holds_a_thinking_word_and_a_wall_and_may_hold_the_two_tables() {
        let full = json!({ "thinking": "high", "wall_seconds": 300, "server": { "kind": "llama" }, "omp": { "tools": ["read"] } });
        let p = PlanFile::parse(&full).unwrap();
        assert_eq!(p, PlanFile { server: Some(json!({ "kind": "llama" })), omp: Some(json!({ "tools": ["read"] })), ..plan_file() });
        assert_eq!(p.to_json(), full);
        assert_eq!(plan_file().to_json(), json!({ "thinking": "high", "wall_seconds": 300 }), "no tables, no keys");
        for (bad, why) in [
            (json!({ "wall_seconds": 300 }), "no thinking"),
            (json!({ "thinking": "high" }), "no wall"),
            (json!({ "thinking": "high", "wall_seconds": 300, "cmd": "id" }), "another field"),
            (json!({ "thinking": "HIGH", "wall_seconds": 300 }), "a thinking word out of its pattern"),
            (json!({ "thinking": 1, "wall_seconds": 300 }), "thinking not a string"),
            (json!({ "thinking": "high", "wall_seconds": 0 }), "a wall of 0"),
            (json!({ "thinking": "high", "wall_seconds": MAX_WALL_SECONDS + 1 }), "a wall over a day"),
            (json!({ "thinking": "high", "wall_seconds": "300" }), "a wall not a number"),
            (json!({ "thinking": "high", "wall_seconds": 300, "server": "llama" }), "a server not a table"),
            (json!({ "thinking": "high", "wall_seconds": 300, "omp": [] }), "omp not a table"),
            (json!("plan"), "not an object"),
        ] {
            let e = PlanFile::parse(&bad).expect_err(why);
            assert!(e.contains("plan"), "{why}: {e}");
        }
        assert!(PlanFile::parse(&json!({ "thinking": "high", "wall_seconds": MAX_WALL_SECONDS })).is_ok());
    }

    #[test]
    fn a_seat_file_carries_its_plan_object_and_checks_it_as_its_own() {
        let s = SeatFile { plan: Some(plan_file()), ..seat_file() };
        let text = s.render().unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["plan"], json!({ "thinking": "high", "wall_seconds": 300 }), "{text}");
        assert_eq!(SeatFile::parse(&text), Ok(s.clone()));
        let bad = SeatFile { plan: Some(PlanFile { thinking: "loud".into(), ..plan_file() }), ..seat_file() };
        assert!(bad.render().unwrap_err().contains("plan"), "the plan's thinking is checked");
        let bad = SeatFile { plan: Some(PlanFile { wall_seconds: 0, ..plan_file() }), ..seat_file() };
        assert!(bad.render().is_err(), "and its wall");
        assert!(SeatFile::parse(&text.replace(r#""wall_seconds":300"#, r#""wall_seconds":0"#)).is_err());
    }

    #[test]
    fn the_units_list_keeps_plan_and_build_entries_with_both_times_in_order() {
        let v = json!({ "units": [
            { "name": "plan", "started_at": 10.0, "ended_at": 12.5 },
            { "name": "review", "started_at": 1, "ended_at": 2 },
            { "name": "build", "started_at": 13, "ended_at": 13 },
            { "name": "build", "started_at": 14, "ended_at": 13 },
            { "name": "build", "started_at": 14 },
            { "started_at": 1, "ended_at": 2 },
        ] });
        let u = unit_times(&v);
        assert_eq!(u, [
            UnitTime { name: "plan".into(), started_at: 10.0, ended_at: 12.5 },
            UnitTime { name: "build".into(), started_at: 13.0, ended_at: 13.0 },
        ]);
        assert_eq!(u[0].wall_seconds(), 2.5);
        assert_eq!(u[0].to_json(), json!({ "name": "plan", "started_at": 10.0, "ended_at": 12.5, "wall_seconds": 2.5 }));
        assert!(unit_times(&json!({})).is_empty() && unit_times(&json!({ "units": "plan" })).is_empty());
    }

    #[test]
    fn a_seat_with_a_plan_unit_and_no_build_unit_had_no_plan() {
        let unit = |name: &str| UnitTime { name: name.into(), started_at: 1.0, ended_at: 2.0 };
        let facts = |units: Vec<UnitTime>| RemoteFacts { units, ..RemoteFacts::default() };
        assert!(facts(vec![unit("plan")]).no_plan());
        assert!(!facts(vec![unit("plan"), unit("build")]).no_plan());
        assert!(!facts(vec![]).no_plan(), "a one-unit seat");
        assert!(!facts(vec![unit("build")]).no_plan());
        let d = std::env::temp_dir().join(format!("remote-units-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let f = facts(vec![unit("plan")]);
        f.write(&d).unwrap();
        assert_eq!(RemoteFacts::read(&d), Some(f), "the units round-trip through the run directory");
    }

    #[test]
    fn a_two_unit_bundle_holds_each_units_recipe_and_the_plan_member() {
        let d = std::env::temp_dir().join(format!("remote-two-bundle-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("ws")).unwrap();
        fs::write(d.join(PROMPT_FILE), "build it").unwrap();
        let spec = RunSpec {
            name: "seat-1".into(),
            image: RIG_IMAGE.into(),
            rig: factory_core::Rig { name: "rig-g".into(), harness: "omp".into(), model: MODEL_ALIAS.into(), provider: PROVIDER.into(), effort: None },
            workspace: d.join("ws"),
            puzzle_dir: None,
            network: NETWORK.into(),
            proxy_key: String::new(),
            proxy_base_url: String::new(),
        };
        let limits = Limits { wall: Duration::from_secs(60), token_budget: u64::MAX };
        let plan = PlanUnit { prompt: "plan it".into(), plan_recipe: "P".into(), build_recipe: "B".into(), settings: plan_file() };
        let runner = RemoteRunner::for_run(&d, RemoteTarget::new("/k", "h").unwrap()).with_layers(None, None);
        let files = |r: &RemoteRunner| -> Vec<(String, Option<String>)> {
            tar::read(&r.bundle(&spec, &limits).unwrap())
                .unwrap()
                .into_iter()
                .map(|e| match e.kind {
                    tar::Kind::File(data, _) => (e.path, Some(String::from_utf8(data).unwrap())),
                    tar::Kind::Dir => (e.path, None),
                })
                .collect()
        };
        let one = files(&runner);
        assert!(one.iter().all(|(p, _)| !p.starts_with("plan") && !p.ends_with("AGENTS.md")), "one unit: {one:?}");
        let two = files(&runner.clone().with_plan(Some(plan)));
        let get = |p: &str| two.iter().find(|(q, _)| q == p).map(|(_, t)| t.clone());
        assert_eq!(get("layers/AGENTS.md"), Some(Some("B".into())));
        assert_eq!(get("layers/CLAUDE.md"), Some(Some("B".into())));
        assert_eq!(get("plan"), Some(None));
        assert_eq!(get("plan/prompt.md"), Some(Some("plan it".into())));
        assert_eq!(get("plan/layers"), Some(None));
        assert_eq!(get("plan/layers/AGENTS.md"), Some(Some("P".into())));
        assert_eq!(get("plan/layers/CLAUDE.md"), Some(Some("P".into())));
        assert_eq!(get("prompt.md"), Some(Some("build it".into())));
        let seat = SeatFile::parse(&get("seat.json").flatten().unwrap()).unwrap();
        assert_eq!(seat.plan, Some(plan_file()));
    }
}
