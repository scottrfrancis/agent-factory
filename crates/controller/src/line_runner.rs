//! The line runner (B-82; docs/line-backlogs.md 2.4 to 2.6, 2.10 and 2.12; ADR-0021): one process
//! per line, `af-line <L>`, drains the line's backlog whenever the line runs, independently of
//! the controller's pass.
//!
//! Each backlog item is a GoF Command that carries its bundle (its layout is written down in
//! `tests/b82_common/mod.rs`), so the runner reads no issue, no `config/rigs.toml`, no graph file
//! and no checkout, and never runs `gh`. It runs the bundle's nodes in the order of their names,
//! each with the runner Strategy its `node.json` places it on: the Docker runner on dev, or the
//! remote runner over `ssh` to BladeRunner14. It writes `current.json`, results, `status.json`
//! and the run directory's own files through the line's [`Handle`], and nothing outside the item's
//! run directory, `runs/<id>/`, where the Strategies write each node's stream and the container
//! writes the crate, as they do for the controller.
//!
//! The runner's states are data ([`State`]), as the house stance on GoF State prefers for a small
//! fixed set. The vendored set has no inotify crate, so the runner polls its files: while it
//! waits, for work, controls and the factory's `STOP`; while an item runs, for a reset of that
//! item appended after it started, and for the `SIGTERM` flag. Either sets the stop flag the
//! running Strategy checks, which kills the container on dev or ends the `ssh` session to the
//! laptop.
//!
//! A part 2 item with `start = "after"` starts from the crate its `after` item left,
//! `runs/<after>/crate/`, copied into its own crate before its first node, and the node's starting
//! files over it (B-84). With no `after`, or no `Cargo.toml` at the root of that crate, it ends
//! `no part 1` without running.
//!
//! Keys stay put: from dev's env file the runner reads only the proxy key a dev node names in
//! `key_env`, which must be a proxy key's variable, and for a laptop node `AF_REMOTE_KEY` and
//! `AF_REMOTE_HOST`, each when the node runs.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use factory_core::line::{Current, End, Item, LINES_DIR, LineResult, Op, RUNS_DIR, Runner as Handle};
use factory_core::{Error, Rig};
use serde_json::{Value, json};

use crate::graph_run::copy_tree;
use crate::prompts::{APPEND_FILE, sha256_hex};
use crate::remote::{self, Dropout, PlanUnit, RemoteRunner, RemoteTarget, SeatFile, is_run_name};
use crate::runner::{DockerRunner, Limits, PROMPT_FILE, RunResult, RunSpec, RunStatus, Runner};
use crate::usage::utc_rfc3339;

/// The factory's stop file under `$AF_HOME`: no line starts an item while it exists.
pub const STOP_FILE: &str = "STOP";
/// The prefix of a proxy key's variable in the env file, the only kind a dev node may name.
pub const PROXY_KEY_PREFIX: &str = "LITELLM_KEY_";
/// An item run directory's file of the layers' hashes, by name.
pub const LAYERS_FILE: &str = "layers.json";
/// An item run directory's crate, the nodes' workspace, left for the check consumer.
pub const CRATE_DIR: &str = "crate";
/// An item's `start` when it starts from its `after` item's crate.
pub const START_AFTER: &str = "after";
/// The prefix of a pinned runner's file name, `af-line-<SHA>` (2.10).
pub const PINNED_PREFIX: &str = "af-line-";
/// The bundle's members the runner reads.
const NODES_DIR: &str = "nodes";
const PUZZLE_DIR: &str = "puzzle";
const NODE_FILE: &str = "node.json";
const SEAT_FILE: &str = "seat.json";
const LAYERS_DIR: &str = "layers";
const WORK_DIR: &str = "work";
const PLAN_DIR: &str = "plan";
/// The file a two-unit seat's layers hold each unit's half of the recipe in.
const RECIPE_FILE: &str = "AGENTS.md";
/// How often the runner looks at its files while a node runs, and at the `SIGTERM` flag.
const POLL: Duration = Duration::from_millis(100);
/// How long the runner waits between looks at its backlog when it can start nothing.
const WAIT: Duration = Duration::from_secs(1);

/// The runner's state, written to `status.json` for the Control Tower (2.4, 2.11).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// `STOP` exists, or the line or one of its rigs is stopped.
    Stopped,
    /// No item is pending.
    Idle,
    /// Every pending item waits on its `after`.
    Waiting,
    Working { item: String, node: String },
}

impl State {
    pub fn word(&self) -> &'static str {
        match self {
            State::Stopped => "stopped",
            State::Idle => "idle",
            State::Waiting => "waiting",
            State::Working { .. } => "working",
        }
    }

    /// `status.json`: the state's word, and while it works the item and node.
    pub fn to_json(&self) -> Value {
        match self {
            State::Working { item, node } => json!({ "state": self.word(), "item": item, "node": node }),
            _ => json!({ "state": self.word() }),
        }
    }
}

/// The value of `name` in the env file at `path`: its last `KEY=value` line, with an optional
/// `export ` and optional quotes, read as the controller reads the file. No other value is kept.
pub fn env_value(path: &Path, name: &str) -> Result<Option<String>, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.strip_prefix("export ").unwrap_or(l).split_once('='))
        .filter(|(k, _)| k.trim() == name)
        .map(|(_, v)| v.trim().trim_matches('"').trim_matches('\'').to_string())
        .last())
}

/// The version of the runner at `exe`, its path resolved through links: the `<SHA>` of a file
/// named `af-line-<SHA>`, 4 to 40 lowercase hex digits, as `controller line <L> pin SHA` installs
/// it. A runner named otherwise has none, and matches no pin.
pub fn version_of(exe: &Path) -> Option<String> {
    let resolved = fs::canonicalize(exe).unwrap_or_else(|_| exe.to_path_buf());
    let sha = resolved.file_name()?.to_str()?.strip_prefix(PINNED_PREFIX)?;
    let hex = (4..=40).contains(&sha.len()) && sha.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    hex.then(|| sha.to_string())
}

/// The hashes of an item's layers, by name (2.2): every regular file under `nodes/<node>/` but
/// the node's `node.json` and `seat.json`, named by its path under `nodes/`, such as
/// `G1/layers/AGENTS.md`, and hashed with [`sha256_hex`].
pub fn layer_hashes(nodes: &Path) -> Result<BTreeMap<String, String>, String> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, String>) -> Result<(), String> {
        let entries = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for entry in entries {
            let entry = entry.map_err(|e| format!("{}: {e}", dir.display()))?;
            let (path, kind) = (entry.path(), entry.file_type().map_err(|e| format!("{}: {e}", entry.path().display()))?);
            if kind.is_dir() {
                walk(root, &path, out)?;
                continue;
            }
            let rel: Vec<String> = path.strip_prefix(root).unwrap_or(&path).iter().map(|c| c.to_string_lossy().into_owned()).collect();
            let spec = rel.len() == 2 && [NODE_FILE, SEAT_FILE].contains(&rel[1].as_str());
            if kind.is_file() && !spec {
                let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                out.insert(rel.join("/"), sha256_hex(&bytes));
            }
        }
        Ok(())
    }
    let mut out = BTreeMap::new();
    walk(nodes, nodes, &mut out)?;
    Ok(out)
}

/// The bundle's nodes, by name, in the order they run.
fn node_ids(bundle: &Path) -> Result<Vec<String>, String> {
    let dir = bundle.join(NODES_DIR);
    let mut ids = Vec::new();
    for entry in fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let entry = entry.map_err(|e| format!("{}: {e}", dir.display()))?;
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            ids.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    ids.sort();
    if ids.is_empty() {
        return Err(format!("{} holds no node", dir.display()));
    }
    Ok(ids)
}

fn read_text(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// A string field of a node's `node.json`.
fn field<'a>(spec: &'a Value, id: &str, key: &str) -> Result<&'a str, String> {
    spec[key].as_str().ok_or_else(|| format!("node {id}: {NODE_FILE} has no {key}"))
}

/// The seconds since the epoch.
fn epoch_seconds() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// Sleeps for `total`, or until `term` is set.
fn pause(total: Duration, term: &AtomicBool) {
    let end = Instant::now() + total;
    while !term.load(Ordering::SeqCst) && Instant::now() < end {
        thread::sleep(Duration::from_millis(50));
    }
}

/// A `docker` call with only `PATH` from the runner's environment, as the Docker runner makes
/// its own: its standard output.
fn docker(args: &[&str]) -> Result<String, String> {
    let out = Command::new("docker")
        .args(args)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|e| format!("docker {}: {e}", args.join(" ")))?;
    if !out.status.success() {
        return Err(format!("docker {} exited {}", args.join(" "), out.status));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// How an item's nodes went: its end, the tokens they used, a note for the result, and whether a
/// node ran on the laptop, whose model then holds its GPU.
struct Outcome {
    end: End,
    tokens: u64,
    detail: String,
    laptop: bool,
}

impl Outcome {
    fn ended(end: End, detail: String) -> Outcome {
        Outcome { end, tokens: 0, detail, laptop: false }
    }
}

/// Where an item's crate starts (2.2's `start`): from its nodes' own files, or from the crate its
/// `after` item left, or nowhere, for a part 2 whose part 1 left no crate.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Start {
    Fresh,
    After(PathBuf),
    NoPart1,
}

impl Start {
    /// Lays the crate the item starts from into `crate_dir`, its build output in `target/` aside.
    fn lay(&self, crate_dir: &Path) -> Result<(), String> {
        let Start::After(from) = self else { return Ok(()) };
        let copy = || -> std::io::Result<()> {
            fs::create_dir_all(crate_dir)?;
            for e in fs::read_dir(from)? {
                let e = e?;
                if e.file_name() != "target" {
                    copy_tree(&e.path(), &crate_dir.join(e.file_name()))?;
                }
            }
            Ok(())
        };
        copy().map_err(|e| format!("{}: {e}", from.display()))
    }
}

/// What an item's nodes share while they run: the item, its bundle, its run directory and
/// crate, its start, and the stop flag a reset or `SIGTERM` sets.
struct ItemRun<'a> {
    item: &'a Item,
    bundle: PathBuf,
    run: PathBuf,
    crate_dir: PathBuf,
    started: Instant,
    stop: Arc<AtomicBool>,
}

/// The end of a node whose Strategy gave `result`. A stopped run's end is its cause's, which
/// the caller puts in its place.
fn end_of(result: &Result<RunResult, crate::Error>) -> End {
    match result {
        Ok(r) => match r.status {
            RunStatus::Finished => End::Done,
            RunStatus::WallClock => End::Wall,
            RunStatus::TokenBudget => End::BudgetOut,
            RunStatus::Stopped => End::Interrupted,
        },
        Err(crate::Error::Dropout(d)) => End::Dropout(d.reason().into()),
        // The node could not be set up, or its Strategy could not start it.
        Err(_) => End::Dropout(Dropout::RigNotStarted.reason().into()),
    }
}

/// One line's runner (module docs).
#[derive(Debug, Clone)]
pub struct LineRunner {
    /// The line's letter, such as `G`.
    line: String,
    /// `$AF_HOME`, which holds [`STOP_FILE`] and `lines/<L>/`.
    af_home: PathBuf,
    /// Dev's env file, `~/.config/agent-factory/env`.
    env_file: PathBuf,
    /// The runner's own version, `AF_LINE_VERSION`; a runner with none matches no pin.
    version: Option<String>,
    handle: Handle,
}

impl LineRunner {
    /// The runner of line `line` under `af_home`, reading keys from `env_file`. A line is named
    /// by letters and digits.
    pub fn open(line: &str, af_home: &Path, env_file: &Path, version: Option<String>) -> Result<LineRunner, Error> {
        if line.is_empty() || !line.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Err(Error::Line(format!("{line:?} does not name a line")));
        }
        let handle = Handle::open(&af_home.join(LINES_DIR).join(line))?;
        Ok(LineRunner { line: line.into(), af_home: af_home.into(), env_file: env_file.into(), version, handle })
    }

    /// The loop of 2.4. It first ends an item a previous runner left, then takes items until
    /// `control.json` pins another version, when it returns between items, or `term` is set,
    /// when it ends the running item as `interrupted` and returns. With `once` it also returns
    /// as soon as it can start nothing, after writing its status.
    pub fn run(&self, once: bool, term: &AtomicBool) -> Result<(), Error> {
        self.recover()?;
        let mut shown = None;
        // A laptop seat has run since the model was last stopped.
        let mut model_up = false;
        loop {
            if term.load(Ordering::SeqCst) {
                return self.show(&State::Stopped, &mut shown);
            }
            let control = self.handle.control()?;
            if let Some(pin) = control.pin.as_ref().filter(|pin| self.version.as_ref() != Some(*pin)) {
                self.note(&format!("pinned to {pin}: this runner gives way"));
                return Ok(());
            }
            let state = if self.af_home.join(STOP_FILE).exists() || control.stopped() {
                State::Stopped
            } else if let Some(item) = self.handle.next()? {
                model_up |= self.run_item(&item, term, &mut shown)?;
                continue;
            } else if self.handle.pending()?.is_empty() {
                State::Idle
            } else {
                State::Waiting
            };
            if std::mem::take(&mut model_up) {
                self.stop_model();
            }
            self.show(&state, &mut shown)?;
            if once {
                return Ok(());
            }
            pause(WAIT, term);
        }
    }

    /// Where `item`'s crate starts: from its nodes' own files, or for an item with `start =
    /// "after"` from the crate its `after` item left, `runs/<after>/crate/`, which must hold a
    /// `Cargo.toml` at its root.
    fn start(&self, item: &Item) -> Start {
        if item.start != START_AFTER {
            return Start::Fresh;
        }
        let from = self.handle.dir().join(RUNS_DIR).join(&item.after).join(CRATE_DIR);
        let manifest = fs::symlink_metadata(from.join("Cargo.toml")).is_ok_and(|m| m.is_file());
        if item.after.is_empty() || item.after.starts_with('.') || item.after.contains('/') || !manifest { Start::NoPart1 } else { Start::After(from) }
    }

    /// Ends the item `current.json` names when it has no result: a runner killed mid-item left
    /// it. Its line's labelled containers are killed, and its result is `interrupted`.
    fn recover(&self) -> Result<(), Error> {
        let Some(current) = self.handle.current()? else { return Ok(()) };
        if self.handle.result(&current.item)?.is_none() {
            self.kill_containers();
            let detail = format!("the runner ended during {}", current.node);
            self.handle.write_result(&LineResult { item: current.item.clone(), end: End::Interrupted, tokens: 0, seconds: 0, detail })?;
            self.note(&format!("{} was interrupted", current.item));
        }
        self.handle.clear_current()
    }

    /// Kills the running containers labelled with this line.
    fn kill_containers(&self) {
        let filter = format!("label=af.line={}", self.line);
        match docker(&["ps", "--filter", &filter, "--format", "{{.Names}}"]) {
            Ok(names) => {
                for name in names.lines().map(str::trim).filter(|n| is_run_name(n)) {
                    if let Err(e) = docker(&["kill", name]) {
                        self.note(&e);
                    }
                }
            }
            Err(e) => self.note(&e),
        }
    }

    /// Runs `item` and writes its result: gives whether a node of it ran on the laptop.
    fn run_item(&self, item: &Item, term: &AtomicBool, shown: &mut Option<State>) -> Result<bool, Error> {
        let started = Instant::now();
        let bundle = self.handle.dir().join(&item.bundle);
        let nodes = node_ids(&bundle);
        let first = nodes.as_ref().ok().and_then(|n| n.first().cloned()).unwrap_or_default();
        // A reset appended before this point never aborts the item (2.6).
        let mark = self.handle.ops()?.len();
        self.set_current(item, &first, shown)?;
        let start = self.start(item);
        let outcome = match nodes.and_then(|n| layer_hashes(&bundle.join(NODES_DIR)).map(|l| (n, l))) {
            // A part 2 with no part 1 crate to start from never runs, and leaves no run directory.
            _ if start == Start::NoPart1 => Outcome::ended(End::NoPart1, format!("{:?} left no crate", item.after)),
            Err(e) => Outcome::ended(End::Dropout(Dropout::RigNotStarted.reason().into()), e),
            Ok((nodes, layers)) => {
                // The handle checks the item's id as it writes, before the run directory is used.
                let text = serde_json::to_vec_pretty(&layers).map_err(|e| Error::Line(e.to_string()))?;
                self.handle.write_run_file(&item.id, LAYERS_FILE, &text)?;
                let run = self.handle.dir().join(RUNS_DIR).join(&item.id);
                let differ: BTreeSet<&String> = layers
                    .keys()
                    .chain(item.pin.layers.keys())
                    .filter(|k| layers.get(*k) != item.pin.layers.get(*k))
                    .collect();
                let crate_dir = run.join(CRATE_DIR);
                if !differ.is_empty() {
                    Outcome::ended(End::PinMismatch, format!("layers differ from the pin: {differ:?}"))
                } else if let Err(e) = start.lay(&crate_dir) {
                    Outcome::ended(End::Dropout(Dropout::RigNotStarted.reason().into()), e)
                } else {
                    let at = ItemRun { item, bundle, run, crate_dir, started, stop: Arc::new(AtomicBool::new(false)) };
                    self.run_nodes(&at, &nodes, mark, term, shown)?
                }
            }
        };
        let seconds = started.elapsed().as_secs();
        let result = LineResult { item: item.id.clone(), end: outcome.end, tokens: outcome.tokens, seconds, detail: outcome.detail };
        self.handle.write_result(&result)?;
        self.handle.clear_current()?;
        self.note(&format!("{} ended {}", item.id, result.end.as_str()));
        Ok(outcome.laptop)
    }

    /// Runs the item's nodes in order in its crate, while a watcher looks for a reset of the item
    /// and for `term`, until a node ends other than done.
    fn run_nodes(&self, at: &ItemRun, nodes: &[String], mark: usize, term: &AtomicBool, shown: &mut Option<State>) -> Result<Outcome, Error> {
        let (item, stop) = (at.item, &at.stop);
        let cause = Mutex::new(None);
        let finished = AtomicBool::new(false);
        fs::create_dir_all(&at.crate_dir).map_err(|e| Error::Line(format!("{}: {e}", at.crate_dir.display())))?;
        let mut outcome = Outcome::ended(End::Done, String::new());
        let mut last = String::new();
        thread::scope(|s| {
            s.spawn(|| self.watch(&item.id, mark, term, stop, &cause, &finished));
            let ran = 'nodes: {
                for id in nodes {
                    if stop.load(Ordering::SeqCst) {
                        break;
                    }
                    if *id != nodes[0]
                        && let Err(e) = self.set_current(item, id, shown)
                    {
                        break 'nodes Err(e);
                    }
                    last.clone_from(id);
                    let limits = Limits {
                        wall: Duration::from_secs(item.limits.wall_seconds).saturating_sub(at.started.elapsed()),
                        token_budget: item.limits.tokens.saturating_sub(outcome.tokens),
                    };
                    let r = self.node(at, id, &limits, &mut outcome.laptop);
                    outcome.end = end_of(&r);
                    match r {
                        Ok(r) => outcome.tokens += r.counters.tokens,
                        Err(e) => outcome.detail = format!("{id}: {e}"),
                    }
                    if outcome.end != End::Done {
                        break;
                    }
                }
                Ok(())
            };
            finished.store(true, Ordering::SeqCst);
            ran
        })?;
        if let Some(end) = cause.into_inner().unwrap_or_else(|e| e.into_inner()) {
            outcome.end = end;
            outcome.detail = format!("stopped in {last}");
        }
        Ok(outcome)
    }

    /// While the item's nodes run, sets `stop` and records why once `term` is set or a reset of
    /// `item` is appended after the first `mark` operations.
    fn watch(&self, item: &str, mark: usize, term: &AtomicBool, stop: &AtomicBool, cause: &Mutex<Option<End>>, finished: &AtomicBool) {
        while !finished.load(Ordering::SeqCst) {
            let end = if term.load(Ordering::SeqCst) {
                Some(End::Interrupted)
            } else if self.reset_since(item, mark) {
                Some(End::Reset)
            } else {
                None
            };
            if let Some(end) = end {
                *cause.lock().unwrap_or_else(|e| e.into_inner()) = Some(end);
                stop.store(true, Ordering::SeqCst);
                return;
            }
            thread::sleep(POLL);
        }
    }

    /// Whether the backlog holds a reset of `item` after its first `mark` operations.
    fn reset_since(&self, item: &str, mark: usize) -> bool {
        let ops = self.handle.ops().unwrap_or_default();
        ops.iter().skip(mark).any(|op| matches!(op, Op::Reset { item: i } if i == item))
    }

    /// Runs node `id` of the item with the Strategy its `node.json` places it on, in the item's
    /// crate after copying the node's starting files there. Sets `laptop` before a laptop node
    /// starts.
    fn node(&self, at: &ItemRun, id: &str, limits: &Limits, laptop: &mut bool) -> Result<RunResult, crate::Error> {
        let (item, bundle, crate_dir, stop) = (at.item, &at.bundle, &at.crate_dir, &at.stop);
        let fail = crate::Error::Executor;
        let dir = bundle.join(NODES_DIR).join(id);
        let spec: Value = serde_json::from_str(&read_text(&dir.join(NODE_FILE)).map_err(fail)?)
            .map_err(|e| fail(format!("node {id}: {NODE_FILE}: {e}")))?;
        let name = format!("af-{}-{}-{id}", self.line, item.id).to_lowercase();
        if !is_run_name(&name) {
            return Err(fail(format!("{name:?} cannot name a container")));
        }
        copy_tree(&dir.join(WORK_DIR), crate_dir).map_err(|e| fail(format!("node {id}: {WORK_DIR}: {e}")))?;
        let prompt = fs::read(dir.join(PROMPT_FILE)).map_err(|e| fail(format!("node {id}: {PROMPT_FILE}: {e}")))?;
        self.handle.write_run_file(&item.id, &format!("{id}/{PROMPT_FILE}"), &prompt).map_err(|e| fail(e.to_string()))?;
        let node_run = at.run.join(id);
        let rig = Rig {
            name: id.to_string(),
            harness: field(&spec, id, "harness").map_err(fail)?.into(),
            model: field(&spec, id, "model").map_err(fail)?.into(),
            provider: field(&spec, id, "provider").map_err(fail)?.into(),
            effort: None,
        };
        let mut run_spec = RunSpec {
            name,
            image: String::new(),
            rig,
            workspace: crate_dir.clone(),
            puzzle_dir: Some(bundle.join(PUZZLE_DIR)),
            network: String::new(),
            proxy_key: String::new(),
            proxy_base_url: String::new(),
        };
        // The Strategy is chosen by the node's placement.
        let runner: Box<dyn Runner> = match field(&spec, id, "placement").map_err(fail)? {
            "dev" => {
                let key_env = field(&spec, id, "key_env").map_err(fail)?;
                if !key_env.starts_with(PROXY_KEY_PREFIX) {
                    return Err(fail(format!("node {id}: key_env {key_env:?} is not a proxy key's variable")));
                }
                run_spec.proxy_key = self.env(key_env).map_err(fail)?;
                run_spec.image = field(&spec, id, "image").map_err(fail)?.into();
                run_spec.network = field(&spec, id, "network").map_err(fail)?.into();
                run_spec.proxy_base_url = field(&spec, id, "proxy_base_url").map_err(fail)?.into();
                let flags = match &spec["flags"] {
                    Value::Null => Vec::new(),
                    Value::Array(a) => a.iter().map(|f| f.as_str().map(String::from)).collect::<Option<Vec<_>>>().ok_or_else(|| {
                        fail(format!("node {id}: flags are not all strings"))
                    })?,
                    _ => return Err(fail(format!("node {id}: flags is not an array"))),
                };
                let layers = Some(dir.join(LAYERS_DIR)).filter(|d| d.is_dir());
                let labels = vec![format!("af.line={}", self.line), format!("af.item={}", item.id)];
                Box::new(DockerRunner::for_run(&node_run).with_layers(flags, layers).with_labels(labels).with_stop(Arc::clone(stop)))
            }
            "laptop" => {
                // seat.json's settings, with the run named as the container.
                let mut seat: Value = serde_json::from_str(&read_text(&dir.join(SEAT_FILE)).map_err(fail)?)
                    .map_err(|e| fail(format!("node {id}: {SEAT_FILE}: {e}")))?;
                seat["run"] = json!(run_spec.name);
                let seat = SeatFile::parse(&seat.to_string()).map_err(fail)?;
                let target = self.remote_target().map_err(fail)?;
                let appended = fs::read_to_string(dir.join(LAYERS_DIR).join(APPEND_FILE)).ok();
                let plan = match &seat.plan {
                    None => None,
                    Some(settings) => Some(PlanUnit {
                        prompt: read_text(&dir.join(PLAN_DIR).join(PROMPT_FILE)).map_err(fail)?,
                        plan_recipe: read_text(&dir.join(PLAN_DIR).join(LAYERS_DIR).join(RECIPE_FILE)).map_err(fail)?,
                        build_recipe: read_text(&dir.join(LAYERS_DIR).join(RECIPE_FILE)).map_err(fail)?,
                        settings: settings.clone(),
                    }),
                };
                run_spec.rig.harness = seat.harness.word().into();
                run_spec.rig.model.clone_from(&seat.model);
                run_spec.image = remote::RIG_IMAGE.into();
                run_spec.network = remote::NETWORK.into();
                *laptop = true;
                Box::new(
                    RemoteRunner::for_run(&node_run, target)
                        .with_layers(appended, Some(seat.thinking.clone()))
                        .with_settings(seat.server.clone(), seat.omp.clone())
                        .with_plan(plan)
                        .with_stop(Arc::clone(stop)),
                )
            }
            other => return Err(fail(format!("node {id}: placement {other:?} is neither dev nor laptop"))),
        };
        runner.run(&run_spec, limits)
    }

    /// Records `node` of `item` as the item in progress, and the state as working.
    fn set_current(&self, item: &Item, node: &str, shown: &mut Option<State>) -> Result<(), Error> {
        let started_at = utc_rfc3339(epoch_seconds());
        self.handle.set_current(&Current { item: item.id.clone(), node: node.into(), started_at })?;
        self.show(&State::Working { item: item.id.clone(), node: node.into() }, shown)
    }

    /// Writes `state` to `status.json` when it is not the state last written.
    fn show(&self, state: &State, shown: &mut Option<State>) -> Result<(), Error> {
        if shown.as_ref() != Some(state) {
            self.handle.write_status(&state.to_json())?;
            *shown = Some(state.clone());
        }
        Ok(())
    }

    /// A value of dev's env file, read when a node needs it; an empty value counts as missing.
    fn env(&self, name: &str) -> Result<String, String> {
        env_value(&self.env_file, name)?.filter(|v| !v.is_empty()).ok_or(format!("{name} is not set"))
    }

    /// BladeRunner14, from `AF_REMOTE_KEY` and `AF_REMOTE_HOST` (ADR-0014).
    fn remote_target(&self) -> Result<RemoteTarget, String> {
        RemoteTarget::new(&self.env("AF_REMOTE_KEY")?, &self.env("AF_REMOTE_HOST")?)
    }

    /// Asks the laptop to stop its model, which frees its GPU, once the line can start nothing.
    fn stop_model(&self) {
        match self.remote_target().and_then(|t| t.stop()) {
            Ok(()) => self.note(&format!("{}: model stopped", remote::HOST)),
            Err(e) => self.note(&format!("{}: model not stopped: {e}", remote::HOST)),
        }
    }

    /// A note on standard error, which reaches the journal under systemd.
    fn note(&self, msg: &str) {
        let _ = writeln!(std::io::stderr(), "af-line {}: {msg}", self.line);
    }
}
