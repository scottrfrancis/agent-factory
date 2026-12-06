//! The controller's side of the Control Tower (docs/plan.md#control-tower): what a build pass
//! writes to `~/af/status/` on dev through `factory_core::status`. Every value comes from the
//! build issue's validated id, the fixed stage and state words, the rig's name and model id,
//! and the run's counters, so nothing else can reach the dashboard. Status writes are best
//! effort: a value that fails its pattern is dropped by the writer and never fails a run.
//!
//! While a run is in progress its event stream feeds [`BuildTower::live_event`] line by line:
//! the counters and the rig's activity (`model`, or `tools` from a tool call's start until its
//! result) are kept on every event, and the files are rewritten at most once every
//! [`LIVE_INTERVAL`] seconds.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use factory_core::activity;
use factory_core::status::{
    BACKENDS, Event, FinishedItem, MAX_ITEMS, STAGES, STATES, StatusWriter, backend_for_model, backend_waiting,
    dryrun_part_item, floor_label_backend, floor_label_bladerunner, floor_label_check, floor_label_controller, floor_label_controller_at,
    floor_label_proxy, floor_label_result, floor_label_rig, floor_label_thread, floor_label_validator, part_item,
};
use factory_core::thread::is_build_id;
use serde_json::Value;

use crate::probe::VllmStats;
use crate::stream::{Counters, StreamReader, is_codex_tool};

/// The status directory under the controller's home, `~/af/status/`.
pub const STATUS_DIR: &str = "status";
/// The harness every bootstrap run uses.
pub const HARNESS: &str = "claude-code";
/// The shortest time between two rewrites of the files while runs are in progress, in seconds.
pub const LIVE_INTERVAL: u64 = 5;
/// The live counters a run in progress writes for its rig.
pub const LIVE_METRICS: &[&str] = &["af_live_turns", "af_live_tool_calls", "af_live_tokens", "af_live_seconds"];

/// A floor station's state codes.
const STATION_IDLE: u8 = 0;
const STATION_WORKING: u8 = 1;
const STATION_WAITING: u8 = 2;
const STATION_FAILED: u8 = 3;
const STATION_STOPPED: u8 = 4;

/// Writes an idle pass to `home/status` at the system clock's time, as [`idle_pass_at`].
pub fn idle_pass(home: &Path, rigs: &[&str]) {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    idle_pass_at(home, rigs, now);
}

/// Writes an idle pass made at `now` (Unix seconds) to `home/status`: `af_activity` for
/// `controller`, `validator` and each rig in `rigs`, all `idle`, or all `stopped` when
/// `home/STOP` exists, no live counters, every backend's line at 0 tokens a minute, and the
/// controller's and validator's stations on the floor, the controller's label ending with the
/// time of the write.
pub fn idle_pass_at(home: &Path, rigs: &[&str], now: u64) {
    let stopped = home.join("STOP").exists();
    let mut w = StatusWriter::new(&home.join(STATUS_DIR), "dev");
    w.hold();
    let _ = w.set_line_stopped(stopped);
    let code = if stopped { activity::STOPPED } else { activity::IDLE };
    for c in ["controller", "validator"].iter().chain(rigs) {
        let _ = w.set_metric("af_activity", &[("component", c)], f64::from(code));
    }
    for m in LIVE_METRICS {
        let _ = w.clear_metric(m);
    }
    let _ = w.clear_metric("af_run_active");
    for b in BACKENDS {
        let _ = w.set_metric("af_backend_waiting", &[("backend", b)], 0.0);
        let _ = w.set_line_tokens_per_minute(b, 0.0);
    }
    let station = if stopped { STATION_STOPPED } else { STATION_IDLE };
    let _ = w.set_station("controller", station, &floor_label_controller_at(None, 0, now));
    let word = activity::word(code).unwrap_or("idle");
    let _ = w.set_station("validator", station, &floor_label_validator(word, None));
    let _ = w.release();
}

/// Writes the floor of every pass, an idle one included: each rig in `rigs`, as
/// `(name, harness, model)`, idle (or stopped when `home/STOP` exists), and the thread, suite
/// check and result stations, each keeping its last label, or showing its name alone before
/// it has one.
pub fn floor_pass(home: &Path, rigs: &[(&str, &str, &str)]) {
    let stopped = home.join("STOP").exists();
    let station = if stopped { STATION_STOPPED } else { STATION_IDLE };
    let word = if stopped { "stopped" } else { "idle" };
    let mut w = StatusWriter::new(&home.join(STATUS_DIR), "dev");
    w.hold();
    for (rig, harness, model) in rigs {
        let _ = w.set_station(rig, station, &floor_label_rig(rig, harness, model, word, None));
    }
    for st in ["thread", "check", "result", crate::remote::HOST] {
        let label = w
            .station_label(st)
            .map(String::from)
            .or_else(|| factory_core::floor::station_name(st))
            .unwrap_or_default();
        let state = if stopped { STATION_STOPPED } else { kept_state(st, &label) };
        let _ = w.set_station(st, state, &label);
    }
    // No seat of line G runs between passes.
    let _ = w.set_line_tokens_per_minute(crate::remote::HOST, 0.0);
    let _ = w.release();
}

/// The state of a station that keeps its last label between passes: a suite check that failed,
/// or BladeRunner14 down, shows failed; BladeRunner14 with its GPU busy shows waiting; anything
/// else is idle.
fn kept_state(station: &str, label: &str) -> u8 {
    match station {
        "check" if label.ends_with(" failed") => STATION_FAILED,
        crate::remote::HOST if label.ends_with(" down") => STATION_FAILED,
        crate::remote::HOST if label.ends_with(" gpu busy") => STATION_WAITING,
        _ => STATION_IDLE,
    }
}

/// Shows each seat in `seats`, as `(name, harness, model)`, whose proxy key is spent as stopped,
/// labelled `budget-out` (docs/plan.md#controller, B-41). The name `validator` is the
/// validator's station. Runs after [`floor_pass`], whose idle labels it replaces.
pub fn budget_out_pass(home: &Path, seats: &[(&str, &str, &str)]) {
    if seats.is_empty() {
        return;
    }
    let mut w = StatusWriter::new(&home.join(STATUS_DIR), "dev");
    w.hold();
    for (seat, harness, model) in seats {
        let label = if *seat == "validator" {
            factory_core::status::floor_label_validator_budget_out()
        } else {
            factory_core::status::floor_label_rig_budget_out(seat, harness, model)
        };
        let _ = w.set_station(seat, STATION_STOPPED, &label);
    }
    let _ = w.release();
}

/// Writes the thread station, `Issue thread · {open} open`, and the result station,
/// `Result comment · {pending} pending`, from a puzzle pass's issues.
pub fn thread_pass(home: &Path, open: u64, pending: u64) {
    let stopped = home.join("STOP").exists();
    let mut w = StatusWriter::new(&home.join(STATUS_DIR), "dev");
    w.hold();
    let _ = w.set_station("thread", if stopped { STATION_STOPPED } else { STATION_IDLE }, &floor_label_thread(open));
    let state = if stopped {
        STATION_STOPPED
    } else if pending > 0 {
        STATION_WAITING
    } else {
        STATION_IDLE
    };
    let _ = w.set_station("result", state, &floor_label_result(pending));
    let _ = w.release();
}

/// The run record of the build path, under the controller's home.
pub const BOOTSTRAP_RECORD: &str = "records/bootstrap.jsonl";

/// The finished items for `items` in `status.json`, rebuilt from the build path's run record:
/// each row with an `id`, an `attempt`, `stages` (seconds by stage) and `lead_seconds`, the
/// last row of each build counting. `waiting` is the lead time outside the stages, and the
/// wrong answers are the attempts before the last. Rows that fail a pattern are skipped, and
/// no other field of a row is read.
pub fn items_from_record(text: &str) -> Vec<FinishedItem> {
    let mut items: Vec<FinishedItem> = Vec::new();
    for line in text.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
        let (Some(id), Some(attempt), Some(stages), Some(lead)) = (
            v.get("id").and_then(Value::as_str),
            v.get("attempt").and_then(Value::as_u64),
            v.get("stages").and_then(Value::as_object),
            v.get("lead_seconds").and_then(Value::as_f64),
        ) else {
            continue;
        };
        let stages: Vec<(String, f64)> = stages
            .iter()
            .filter(|(s, _)| STAGES.contains(&s.as_str()))
            .filter_map(|(s, secs)| Some((s.clone(), secs.as_f64().filter(|x| x.is_finite() && *x >= 0.0)?)))
            .collect();
        if !is_build_id(id) || !lead.is_finite() || lead < 0.0 || attempt == 0 {
            continue;
        }
        let busy: f64 = stages.iter().map(|(_, s)| s).sum();
        let item = FinishedItem {
            item: id.to_string(),
            stages,
            waiting: (lead - busy).max(0.0),
            wrong_answers: u32::try_from(attempt - 1).unwrap_or(u32::MAX),
        };
        items.retain(|i| i.item != item.item);
        items.push(item);
    }
    let n = items.len();
    items.split_off(n.saturating_sub(MAX_ITEMS))
}

/// Rewrites `items` in `home/status` from `home/records/bootstrap.jsonl`.
pub fn items_pass(home: &Path) {
    let text = std::fs::read_to_string(home.join(BOOTSTRAP_RECORD)).unwrap_or_default();
    let mut w = StatusWriter::new(&home.join(STATUS_DIR), "dev");
    let _ = w.set_items(items_from_record(&text));
}

/// The puzzle path's run record, under the controller's home.
pub const PUZZLE_RECORD: &str = "records/puzzle.jsonl";
/// The quantiles of a rig's wall time exported as `af_rig_wall_seconds`, each as its label and
/// its fraction.
pub const WALL_QUANTILES: [(&str, u64, u64); 2] = [("0.5", 1, 2), ("0.9", 9, 10)];
/// The fewest solver rows that give a rig its wall-time quantiles, so the slow-run alarm judges
/// a rig only once it has them (B-53).
pub const WALL_MIN_ROWS: usize = 5;
/// The explainer's seat: the `rig` label of its run and the name of its proxy key.
pub const EXPLAINER: &str = "explainer";

/// The seats whose proxy keys the Control Tower reads: the validator, the explainer and each
/// rig in `rigs`. A key's seats are what the alarms helper excuses its spend with (B-53).
pub fn key_seats<'a>(rigs: &[&'a str]) -> Vec<&'a str> {
    ["validator", EXPLAINER].into_iter().chain(rigs.iter().copied()).collect()
}

/// Each rig's wall times from the puzzle record's text: the solver rows that are not dry runs,
/// each read for its `rig`, `role`, `mode` and `wall_seconds` alone, since the controller's rows
/// carry more fields than the run record defines. A row that fails to parse, or whose wall time
/// is not a number of seconds, is skipped.
pub fn solver_wall_times(text: &str) -> BTreeMap<String, Vec<f64>> {
    let mut out: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for line in text.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
        let solver = v.get("role").and_then(Value::as_str) == Some("solver");
        let dry_run = v.get("mode").and_then(Value::as_str) == Some("dry-run");
        let (Some(rig), Some(wall)) = (v.get("rig").and_then(Value::as_str), v.get("wall_seconds").and_then(Value::as_f64))
        else {
            continue;
        };
        if solver && !dry_run && wall.is_finite() && wall >= 0.0 {
            out.entry(rig.to_string()).or_default().push(wall);
        }
    }
    out
}

/// The nearest-rank quantile `num / den` of `sorted`: the value at rank `ceil(n * num / den)`,
/// counted from 1. `None` for no values.
pub fn nearest_rank(sorted: &[f64], num: u64, den: u64) -> Option<f64> {
    let n = sorted.len() as u64;
    let rank = (n * num).div_ceil(den).max(1);
    sorted.get(usize::try_from(rank - 1).ok()?).copied()
}

/// Rewrites `af_rig_wall_seconds` in `home/status` from `home/records/puzzle.jsonl`: the median
/// and the 90th percentile of each rig's solver wall times, for a rig with at least
/// [`WALL_MIN_ROWS`] rows. A rig with fewer, or a missing record, has no samples.
pub fn rig_wall_pass(home: &Path) {
    let text = std::fs::read_to_string(home.join(PUZZLE_RECORD)).unwrap_or_default();
    let mut w = StatusWriter::new(&home.join(STATUS_DIR), "dev");
    w.hold();
    let _ = w.clear_metric("af_rig_wall_seconds");
    for (rig, mut walls) in solver_wall_times(&text) {
        if walls.len() < WALL_MIN_ROWS {
            continue;
        }
        walls.sort_by(f64::total_cmp);
        for (q, num, den) in WALL_QUANTILES {
            if let Some(v) = nearest_rank(&walls, num, den) {
                let _ = w.set_metric("af_rig_wall_seconds", &[("rig", &rig), ("quantile", q)], v);
            }
        }
    }
    let _ = w.release();
}

/// Writes the explainer's run in `home/status`: `af_run_active` with `rig="explainer"` for
/// `running`, as `(item, harness, model)`, or no explainer sample for `None`. Every other
/// seat's sample stays.
pub fn explainer_pass(home: &Path, running: Option<(&str, &str, &str)>) {
    let mut w = StatusWriter::new(&home.join(STATUS_DIR), "dev");
    w.hold();
    for (labels, _) in w.samples("af_run_active") {
        if labels.iter().any(|(k, v)| *k == "rig" && v == EXPLAINER) {
            let pairs: Vec<(&str, &str)> = labels.iter().map(|(k, v)| (*k, v.as_str())).collect();
            let _ = w.remove_metric("af_run_active", &pairs);
        }
    }
    if let Some((item, harness, model)) = running {
        let labels = [("item", item), ("rig", EXPLAINER), ("harness", harness), ("model", model)];
        let _ = w.set_metric("af_run_active", &labels, 1.0);
    }
    let _ = w.release();
}

/// What one pass learnt from the probes: each local backend's answer, vLLM's gauges, and each
/// key's `(name, spend, budget)` from the proxy.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Probed {
    /// `studio-omlx` answered 200; `None` when it was not probed.
    pub omlx_up: Option<bool>,
    /// `devai-vllm` answered 200; `None` when it was not probed.
    pub vllm_up: Option<bool>,
    /// `devai-ollama` answered `GET /api/version` with 200; `None` when it was not probed.
    pub ollama_up: Option<bool>,
    pub vllm: Option<VllmStats>,
    pub keys: Vec<(String, f64, f64)>,
}

/// Writes a pass's probes to `home/status`: `af_backend_up` for the probed backends, each
/// backend's station on the floor with its waiting count from `af_backend_waiting`, and
/// `af_key_spend_usd` and `af_key_budget_usd` for each key.
pub fn backends_pass(home: &Path, p: &Probed) {
    let stopped = home.join("STOP").exists();
    let mut w = StatusWriter::new(&home.join(STATUS_DIR), "dev");
    w.hold();
    let waiting_of = |w: &StatusWriter, b: &str| -> u64 {
        let prefix = format!("af_backend_waiting{{backend=\"{b}\"}} ");
        w.metrics_text().lines().find_map(|l| l.strip_prefix(prefix.as_str())?.parse::<f64>().ok()).unwrap_or(0.0) as u64
    };
    for (backend, up) in [
        ("anthropic", None),
        ("studio-omlx", p.omlx_up),
        ("devai-vllm", p.vllm_up),
        ("devai-ollama", p.ollama_up),
    ] {
        if let Some(up) = up {
            let _ = w.set_metric("af_backend_up", &[("backend", backend)], if up { 1.0 } else { 0.0 });
        }
        let waiting = waiting_of(&w, backend);
        let vllm = if backend == "devai-vllm" { p.vllm.map(|s| (s.running, s.waiting, s.kv_cache_usage)) } else { None };
        let label = floor_label_backend(backend, up, waiting, vllm);
        let state = match up {
            _ if stopped => STATION_STOPPED,
            Some(false) => STATION_FAILED,
            _ if waiting > 0 => STATION_WORKING,
            _ => STATION_IDLE,
        };
        let _ = w.set_station(backend, state, &label);
    }
    for (key, spend, budget) in &p.keys {
        let _ = w.set_metric("af_key_spend_usd", &[("key", key)], *spend);
        let _ = w.set_metric("af_key_budget_usd", &[("key", key)], *budget);
    }
    // The proxy: the runs in progress and the keys' spend against their budgets.
    let runs = w.samples("af_run_active").len() as u64;
    let label = if p.keys.is_empty() {
        factory_core::floor::station_name("proxy").unwrap_or_default()
    } else {
        let spend: f64 = p.keys.iter().map(|(_, s, _)| s).sum();
        let cap: f64 = p.keys.iter().map(|(_, _, b)| b).sum();
        floor_label_proxy(runs, spend, cap)
    };
    let state = if stopped { STATION_STOPPED } else if runs > 0 { STATION_WORKING } else { STATION_IDLE };
    let _ = w.set_station("proxy", state, &label);
    let _ = w.release();
}

/// A run in progress, as its event stream has shown it so far.
#[derive(Debug, Default)]
struct Live {
    reader: StreamReader,
    /// Tool calls started and not yet answered.
    open_tools: BTreeSet<String>,
    start: u64,
    now: u64,
}

impl Live {
    fn activity(&self) -> u8 {
        if self.open_tools.is_empty() { activity::MODEL } else { activity::TOOLS }
    }

    /// Folds one line into the counters and the open tool calls. Claude Code's stream-json
    /// opens a call with a `tool_use` block of an `assistant` event and closes it with a
    /// `tool_result` block of a `user` event; pi's json mode with `tool_execution_start` and
    /// `tool_execution_end`; Codex's with the `item.started` and `item.completed` of a tool item.
    fn observe(&mut self, line: &str) {
        self.reader.observe(line);
        let Ok(Value::Object(e)) = serde_json::from_str::<Value>(line.trim()) else { return };
        let id = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(String::from);
        let blocks = || {
            e.get("message")
                .and_then(|m| m.get("content"))
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        };
        match e.get("type").and_then(Value::as_str) {
            Some("assistant") => {
                for b in blocks().iter().filter(|b| b.get("type").and_then(Value::as_str) == Some("tool_use")) {
                    self.open_tools.insert(id(b, "id").unwrap_or_default());
                }
            }
            Some("user") => {
                for b in blocks().iter().filter(|b| b.get("type").and_then(Value::as_str) == Some("tool_result")) {
                    let key = id(b, "tool_use_id").unwrap_or_default();
                    if !self.open_tools.remove(&key) {
                        self.open_tools.clear();
                    }
                }
            }
            Some("tool_execution_start") => {
                self.open_tools.insert(id(&Value::Object(e.clone()), "toolCallId").unwrap_or_default());
            }
            Some("tool_execution_end") => {
                let key = id(&Value::Object(e.clone()), "toolCallId").unwrap_or_default();
                if !self.open_tools.remove(&key) {
                    self.open_tools.clear();
                }
            }
            Some("item.started") => {
                if let Some(item) = e.get("item").filter(|i| is_codex_tool(i)) {
                    self.open_tools.insert(id(item, "id").unwrap_or_default());
                }
            }
            Some("item.completed") => {
                if let Some(item) = e.get("item").filter(|i| is_codex_tool(i)) {
                    let key = id(item, "id").unwrap_or_default();
                    if !self.open_tools.remove(&key) {
                        self.open_tools.clear();
                    }
                }
            }
            _ => {}
        }
    }
}

/// What a build attempt and a part share: the writer, the item, the seats and their runs in
/// progress.
struct Core {
    writer: StatusWriter,
    /// `build` or `part`.
    kind: &'static str,
    item: String,
    /// Runs in progress, by rig.
    live: BTreeMap<String, Live>,
    /// Each seat's `(harness, model)`, from `run_started`, for its label and its backend.
    seats: BTreeMap<String, (String, String)>,
    /// The host station of each seat that runs off dev, such as line G's `bladerunner`, whose
    /// line carries that seat's tokens per minute.
    hosts: BTreeMap<String, String>,
    /// When the files were last rewritten for the live runs.
    last_write: Option<u64>,
}

impl Core {
    fn open(home: &Path, kind: &'static str, item: String) -> Self {
        let mut writer = StatusWriter::new(&home.join(STATUS_DIR), "dev");
        let _ = writer.set_line_stopped(home.join("STOP").exists());
        Core { writer, kind, item, live: BTreeMap::new(), seats: BTreeMap::new(), hosts: BTreeMap::new(), last_write: None }
    }

    /// Moves the item to `state`, the only state it shows, and shows it on the controller.
    fn state(&mut self, state: &str) {
        let (kind, item) = (self.kind, self.item.clone());
        self.writer.hold();
        for s in STATES {
            let _ = self.writer.remove_metric("af_item_state", &[("kind", kind), ("item", &item), ("state", s)]);
        }
        let _ = self.writer.set_station("controller", STATION_WORKING, &floor_label_controller(Some(&item), 0));
        let _ = self.writer.set_metric("af_item_state", &[("kind", kind), ("item", &item), ("state", state)], 1.0);
        if let Some(code) = STATES.iter().position(|s| *s == state) {
            let _ = self.writer.set_metric("af_item_code", &[("kind", kind), ("item", &item)], code as f64);
        }
        let _ = self.writer.release();
    }

    fn stage(&mut self, stage: &str, seconds: f64) {
        let item = self.item.clone();
        let _ = self.writer.set_metric("af_stage_seconds", &[("item", &item), ("stage", stage)], seconds);
    }

    fn run_counters(&mut self, counters: &Counters) {
        let _ = self.writer.set_metric("af_run_turns", &[], counters.turns as f64);
        let _ = self.writer.set_metric("af_run_tool_calls", &[], counters.tool_calls as f64);
        let _ = self.writer.set_metric("af_run_tokens", &[("type", "total")], counters.tokens as f64);
    }

    fn live_start(&mut self, rig: &str, now: u64) {
        self.live.insert(rig.to_string(), Live { start: now, now, ..Live::default() });
        self.write_live(now);
    }

    fn live_event(&mut self, rig: &str, line: &str, now: u64) {
        let Some(live) = self.live.get_mut(rig) else { return };
        live.observe(line);
        live.now = live.now.max(now);
        if self.last_write.is_none_or(|t| now >= t + LIVE_INTERVAL) {
            self.write_live(now);
        }
    }

    fn live_end(&mut self, rig: &str) {
        self.live.remove(rig);
        self.writer.hold();
        for m in LIVE_METRICS {
            let _ = self.writer.remove_metric(m, &[("rig", rig)]);
        }
        let _ = self.writer.set_metric("af_activity", &[("component", rig)], f64::from(activity::IDLE));
        let _ = self.writer.set_line_tokens_per_minute(rig, 0.0);
        if let Some((harness, model)) = self.seats.get(rig) {
            let label = if rig == "validator" {
                floor_label_validator("idle", None)
            } else {
                floor_label_rig(rig, harness, model, "idle", None)
            };
            let _ = self.writer.set_station(rig, STATION_IDLE, &label);
        }
        self.set_backends_waiting();
        let _ = self.writer.release();
    }

    /// Rewrites every live run's counters and activity, every backend's line as the sum over its
    /// live runs (0 with none), the backends' waiting counts, and the controller's label with the
    /// time of the write.
    fn write_live(&mut self, now: u64) {
        self.writer.hold();
        let label = floor_label_controller_at(Some(&self.item), 0, now);
        let _ = self.writer.set_station("controller", STATION_WORKING, &label);
        let mut backend_tpm: BTreeMap<&str, f64> = BACKENDS.iter().map(|b| (*b, 0.0)).collect();
        let mut host_tpm: BTreeMap<String, f64> = self.hosts.values().map(|h| (h.clone(), 0.0)).collect();
        for (rig, live) in &self.live {
            let c = &live.reader.counters;
            let rig = rig.as_str();
            let seconds = now.max(live.now).saturating_sub(live.start);
            let values = [
                ("af_live_turns", c.turns as f64),
                ("af_live_tool_calls", c.tool_calls as f64),
                ("af_live_tokens", c.tokens as f64),
                ("af_live_seconds", seconds as f64),
            ];
            for (m, v) in values {
                let _ = self.writer.set_metric(m, &[("rig", rig)], v);
            }
            let shown = if rig == "validator" { activity::WRITING_SUITE } else { live.activity() };
            let _ = self.writer.set_metric("af_activity", &[("component", rig)], f64::from(shown));
            let tpm = if seconds > 0 { c.tokens as f64 * 60.0 / seconds as f64 } else { 0.0 };
            let _ = self.writer.set_line_tokens_per_minute(rig, tpm);
            if let Some(host) = self.hosts.get(rig) {
                *host_tpm.entry(host.clone()).or_insert(0.0) += tpm;
            }
            if let Some((harness, model)) = self.seats.get(rig) {
                let word = activity::word(shown).unwrap_or("model");
                let label = if rig == "validator" {
                    floor_label_validator(word, None)
                } else {
                    floor_label_rig(rig, harness, model, word, Some((c.turns, c.tokens, seconds / 60)))
                };
                let _ = self.writer.set_station(rig, STATION_WORKING, &label);
                if let Some(b) = backend_for_model(model) {
                    *backend_tpm.entry(b).or_insert(0.0) += tpm;
                }
            }
        }
        for (b, tpm) in backend_tpm {
            let _ = self.writer.set_line_tokens_per_minute(b, tpm);
        }
        for (h, tpm) in host_tpm {
            let _ = self.writer.set_line_tokens_per_minute(&h, tpm);
        }
        self.set_backends_waiting();
        let _ = self.writer.release();
        self.last_write = Some(now);
    }

    /// `af_backend_waiting` for each backend: the live runs in `model` on it. The validator's
    /// activity shows as `writing suite`, but it waits on its model like any run.
    fn set_backends_waiting(&mut self) {
        let runs: Vec<(&str, &str)> = self
            .live
            .iter()
            .filter_map(|(rig, l)| {
                let (_, model) = self.seats.get(rig)?;
                Some((model.as_str(), activity::word(l.activity()).unwrap_or("idle")))
            })
            .collect();
        if runs.is_empty() && self.seats.is_empty() {
            return;
        }
        for b in BACKENDS {
            let _ = self.writer.set_metric("af_backend_waiting", &[("backend", b)], backend_waiting(&runs, b) as f64);
        }
    }
}

/// The Control Tower for one build attempt.
pub struct BuildTower {
    core: Core,
    attempt: u32,
}

impl BuildTower {
    /// Opens `home/status` for build `id`'s attempt, with the line from `home/STOP`.
    pub fn open(home: &Path, id: &str, attempt: u32) -> Self {
        BuildTower { core: Core::open(home, "build", id.to_string()), attempt }
    }

    /// The writer, for a clock fixed in tests.
    pub fn writer(&mut self) -> &mut StatusWriter {
        &mut self.core.writer
    }

    /// Moves the build to `state`, the only state it shows.
    pub fn state(&mut self, state: &str) {
        self.core.state(state);
    }

    /// Marks a rig's run as the one in progress, in `state`.
    pub fn run_started(&mut self, state: &str, rig: &str, model: &str) {
        self.state(state);
        for m in ["af_run_active", "af_run_turns", "af_run_tool_calls", "af_run_tokens"] {
            let _ = self.core.writer.clear_metric(m);
        }
        self.core.seats.insert(rig.to_string(), (HARNESS.to_string(), model.to_string()));
        let labels = [("item", self.core.item.as_str()), ("rig", rig), ("harness", HARNESS), ("model", model)];
        let _ = self.core.writer.set_metric("af_run_active", &labels, 1.0);
    }

    /// Ends the run in progress: its counters, and the time its stage took.
    pub fn run_ended(&mut self, stage: &str, seconds: f64, counters: &Counters) {
        let _ = self.core.writer.clear_metric("af_run_active");
        self.core.run_counters(counters);
        self.stage(stage, seconds);
    }

    /// Records how long a stage took.
    pub fn stage(&mut self, stage: &str, seconds: f64) {
        self.core.stage(stage, seconds);
    }

    /// Ends the attempt with a word, `green` or `red`, as an event.
    pub fn attempt(&mut self, word: &str) {
        let e = Event::BuildAttempt { id: self.core.item.clone(), attempt: self.attempt, verdict: word.to_string() };
        let _ = self.core.writer.push_event(e);
    }

    /// Sets the line from `home/STOP`.
    pub fn line(&mut self, stopped: bool) {
        let _ = self.core.writer.set_line_stopped(stopped);
    }

    /// Starts the live counters of `rig`'s run at `now`, in `model`, and writes at once.
    pub fn live_start(&mut self, rig: &str, now: u64) {
        self.core.live_start(rig, now);
    }

    /// Folds one line of `rig`'s event stream in at `now`. The counters always count; the
    /// files are rewritten only when [`LIVE_INTERVAL`] seconds have passed since the last write.
    pub fn live_event(&mut self, rig: &str, line: &str, now: u64) {
        self.core.live_event(rig, line, now);
    }

    /// Ends `rig`'s run: drops its live samples, sets its activity to idle and writes at once.
    pub fn live_end(&mut self, rig: &str) {
        self.core.live_end(rig);
    }
}

/// The Control Tower for one part of a puzzle pass, the build pass's counterpart: the part's
/// item state, each seat's run, live counters and activity, the stages' times and each seat's
/// outcome as an event. A dry-run part is written under its own item,
/// `dryrun-YYYY-day-NN-part-N`, so it never collides with this year's part.
pub struct PartTower {
    core: Core,
    day: u8,
    part: u8,
}

impl PartTower {
    /// Opens `home/status` for day `day`'s part `part`, or for a dry run of `dry_run_year`'s,
    /// with the line from `home/STOP`.
    pub fn open(home: &Path, day: u8, part: u8, dry_run_year: Option<u16>) -> Self {
        let item = match dry_run_year {
            Some(year) => dryrun_part_item(year, day, part),
            None => part_item(day, part),
        };
        // An item that fails its pattern is never written: every metric that names it is dropped.
        PartTower { core: Core::open(home, "part", item.unwrap_or_default()), day, part }
    }

    /// The part's item id, `day-05-part-1` or `dryrun-2023-day-05-part-1`.
    pub fn item(&self) -> &str {
        &self.core.item
    }

    /// The writer, for a clock fixed in tests.
    pub fn writer(&mut self) -> &mut StatusWriter {
        &mut self.core.writer
    }

    /// Moves the part to `state`, the only state it shows.
    pub fn state(&mut self, state: &str) {
        self.core.state(state);
    }

    /// Records a seat, the validator or a rig, and marks its run active.
    pub fn run_started(&mut self, rig: &str, harness: &str, model: &str) {
        self.core.seats.insert(rig.to_string(), (harness.to_string(), model.to_string()));
        let labels = [("item", self.core.item.as_str()), ("rig", rig), ("harness", harness), ("model", model)];
        let _ = self.core.writer.set_metric("af_run_active", &labels, 1.0);
    }

    /// Ends a seat's run: clears its `af_run_active`, writes its counters as the run that last
    /// ended, and the time its stage took.
    pub fn run_ended(&mut self, rig: &str, stage: &str, seconds: f64, counters: &Counters) {
        self.core.writer.hold();
        if let Some((harness, model)) = self.core.seats.get(rig).cloned() {
            let labels =
                [("item", self.core.item.as_str()), ("rig", rig), ("harness", harness.as_str()), ("model", model.as_str())];
            let _ = self.core.writer.remove_metric("af_run_active", &labels);
        }
        self.core.run_counters(counters);
        self.core.stage(stage, seconds);
        let _ = self.core.writer.release();
    }

    /// Records how long a stage took.
    pub fn stage(&mut self, stage: &str, seconds: f64) {
        self.core.stage(stage, seconds);
    }

    /// A seat's outcome against the suite, as the event `day 5 part 1: rig-a passed the suite`
    /// or `... failed the suite`. A name that fails its pattern writes nothing.
    pub fn seat_outcome(&mut self, rig: &str, passed: bool) {
        let (day, part, rig) = (self.day, self.part, rig.to_string());
        let e = if passed { Event::RigPassedSuite { day, part, rig } } else { Event::RigFailedSuite { day, part, rig } };
        let _ = self.core.writer.push_event(e);
    }

    /// The suite check station: the last rig checked, with the cases it passed of the suite's,
    /// or failed.
    pub fn suite_check(&mut self, rig: &str, passed: Option<(u64, u64)>) {
        let state = if passed.is_some() { STATION_IDLE } else { STATION_FAILED };
        let _ = self.core.writer.set_station("check", state, &floor_label_check(Some((rig, passed))));
    }

    /// Starts the live counters of `rig`'s run at `now`, in `model`, and writes at once.
    pub fn live_start(&mut self, rig: &str, now: u64) {
        self.core.live_start(rig, now);
    }

    /// Folds one line of `rig`'s event stream in at `now`, rewriting the files at most once
    /// every [`LIVE_INTERVAL`] seconds.
    pub fn live_event(&mut self, rig: &str, line: &str, now: u64) {
        self.core.live_event(rig, line, now);
    }

    /// Ends `rig`'s run: drops its live samples, sets its activity to idle and writes at once.
    pub fn live_end(&mut self, rig: &str) {
        self.core.live_end(rig);
    }

    /// The seats whose runs are in progress.
    pub fn live_seats(&self) -> usize {
        self.core.live.len()
    }

    /// Records that `rig` runs on the host station `host`, whose line then carries the rig's
    /// tokens per minute.
    pub fn seat_host(&mut self, rig: &str, host: &str) {
        self.core.hosts.insert(rig.to_string(), host.to_string());
    }

    /// Shows BladeRunner14 as `up`, `down` or `gpu busy` (see
    /// [`factory_core::floor::HOST_STATES`]): working while `running` and up, failed when down,
    /// waiting while the GPU is busy, else idle.
    pub fn host_state(&mut self, state: &str, running: bool) {
        let code = match state {
            "down" => STATION_FAILED,
            "gpu busy" => STATION_WAITING,
            _ if running => STATION_WORKING,
            _ => STATION_IDLE,
        };
        let _ = self.core.writer.set_station(crate::remote::HOST, code, &floor_label_bladerunner(state));
        if !running {
            let _ = self.core.writer.set_line_tokens_per_minute(crate::remote::HOST, 0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn an_attempt_shows_its_state_run_stage_and_event() {
        let home = std::env::temp_dir().join(format!("controller-tower-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let mut t = BuildTower::open(&home, "B-14", 2);
        t.writer().set_clock(1_800_000_000);
        t.run_started("solving", "rig-a", "claude-opus-5-5");
        let m = fs::read_to_string(home.join("status/metrics")).unwrap();
        assert!(m.contains("af_item_state{kind=\"build\",item=\"B-14\",state=\"solving\"} 1"), "{m}");
        assert!(m.contains("af_run_active{item=\"B-14\",rig=\"rig-a\",harness=\"claude-code\",model=\"claude-opus-5-5\"} 1"), "{m}");
        let c = Counters { turns: 7, tool_calls: 30, tokens: 9000, ..Counters::default() };
        t.run_ended("solve", 12.5, &c);
        t.state("gate");
        t.attempt("green");
        t.writer().set_metric("af_item_state", &[("kind", "build"), ("item", "B-07"), ("state", "accepted")], 1.0).unwrap();
        t.state("gate");
        assert!(fs::read_to_string(home.join("status/metrics")).unwrap().contains("item=\"B-07\",state=\"accepted\""), "other builds keep their state");
        let m = fs::read_to_string(home.join("status/metrics")).unwrap();
        assert!(!m.contains("af_run_active{"), "{m}");
        assert!(!m.contains("solving"), "one state per build: {m}");
        assert!(m.contains("af_run_turns 7") && m.contains("af_run_tokens{type=\"total\"} 9000"), "{m}");
        assert!(m.contains("af_stage_seconds{item=\"B-14\",stage=\"solve\"} 12.5"), "{m}");
        let s = fs::read_to_string(home.join("status/status.json")).unwrap();
        assert!(s.contains("B-14 attempt 2: green"), "{s}");
        let _ = fs::remove_dir_all(&home);
    }
}

#[cfg(test)]
mod live_tests {
    use super::*;
    use std::fs;

    #[test]
    fn pi_tool_execution_events_switch_the_activity() {
        let mut l = Live::default();
        assert_eq!(l.activity(), activity::MODEL);
        l.observe(r#"{"type":"tool_execution_start","toolCallId":"c1","toolName":"bash"}"#);
        assert_eq!(l.activity(), activity::TOOLS);
        l.observe(r#"{"type":"tool_execution_end","toolCallId":"c1"}"#);
        assert_eq!(l.activity(), activity::MODEL);
    }

    #[test]
    fn a_live_run_shows_on_the_floor_and_its_backend() {
        let home = std::env::temp_dir().join(format!("controller-live-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let mut t = BuildTower::open(&home, "B-20", 1);
        t.run_started("solving", "rig-a", "claude-opus-5-5");
        t.live_start("rig-a", 100);
        t.live_event("rig-a", r#"{"type":"assistant","message":{"id":"m","content":[],"usage":{"output_tokens":600}}}"#, 160);
        let m = fs::read_to_string(home.join("status/metrics")).unwrap();
        assert!(m.contains("af_backend_waiting{backend=\"anthropic\"} 1"), "{m}");
        let s = fs::read_to_string(home.join("status/status.json")).unwrap();
        assert!(s.contains("rig-a · claude-code · claude-opus-5-5 · model · 1 turns · 0k tok · 1 min"), "{s}");
        assert!(s.contains("\"rig-a_tpm\": 600.0") && s.contains("\"anthropic_tpm\": 600.0"), "{s}");
        assert!(s.contains("Controller · dev · B-20"), "{s}");
        t.live_end("rig-a");
        let m = fs::read_to_string(home.join("status/metrics")).unwrap();
        assert!(m.contains("af_backend_waiting{backend=\"anthropic\"} 0"), "{m}");
        let _ = fs::remove_dir_all(&home);
    }
}

#[cfg(test)]
mod backend_tests {
    use super::*;
    use serde_json::json;
    use std::fs;

    #[test]
    fn probes_write_backends_and_keys() {
        let home = std::env::temp_dir().join(format!("controller-backends-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let p = Probed {
            omlx_up: Some(false),
            vllm_up: Some(true),
            ollama_up: None,
            vllm: Some(VllmStats { running: 2, waiting: 1, kv_cache_usage: 0.125 }),
            keys: vec![("rig-a".into(), 1.5, 90.0)],
        };
        backends_pass(&home, &p);
        let m = fs::read_to_string(home.join("status/metrics")).unwrap();
        assert!(m.contains("af_backend_up{backend=\"studio-omlx\"} 0"), "{m}");
        assert!(m.contains("af_backend_up{backend=\"devai-vllm\"} 1"), "{m}");
        assert!(!m.contains("af_backend_up{backend=\"anthropic\"}"), "{m}");
        assert!(m.contains("af_key_spend_usd{key=\"rig-a\"} 1.5") && m.contains("af_key_budget_usd{key=\"rig-a\"} 90"), "{m}");
        let s = fs::read_to_string(home.join("status/status.json")).unwrap();
        assert!(s.contains("studio-omlx · down · 0 waiting") && s.contains("\"studio-omlx_state\": 3"), "{s}");
        assert!(s.contains("devai-vllm · up · 0 waiting · 2 running · 1 queued · cache 13%"), "{s}");
        assert!(s.contains("anthropic · 0 waiting"), "{s}");
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn bladerunner_carries_rig_gs_line_and_its_state() {
        let home = std::env::temp_dir().join(format!("controller-bladerunner-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let mut t = PartTower::open(&home, 8, 1, None);
        t.run_started("rig-g", "omp", "qwen3.6-35b-a3b-mtp");
        t.run_started("rig-a", "pi", "coder");
        t.seat_host("rig-g", "bladerunner");
        t.live_start("rig-g", 100);
        t.live_start("rig-a", 100);
        t.host_state("up", true);
        let usage = |n: u64| format!(r#"{{"type":"message_end","message":{{"role":"assistant","usage":{{"input":{n},"output":0,"cacheRead":0,"cacheWrite":0,"totalTokens":{n}}}}}}}"#);
        t.live_event("rig-a", &usage(60), 101);
        t.live_event("rig-g", &usage(300), 160);
        let floor = |home: &Path| -> Value {
            let s: Value = serde_json::from_str(&fs::read_to_string(home.join("status/status.json")).unwrap()).unwrap();
            s["floor"].clone()
        };
        let f = floor(&home);
        assert_eq!(f["bladerunner_label"], "BladeRunner14 · up", "{f}");
        assert_eq!(f["bladerunner_state"], 1, "{f}");
        assert_eq!(f["rig-g_tpm"], 300.0, "{f}");
        assert_eq!(f["bladerunner_tpm"], 300.0, "rig G's line alone: {f}");
        t.live_end("rig-g");
        t.host_state("gpu busy", false);
        let f = floor(&home);
        assert_eq!((f["bladerunner_state"].clone(), f["bladerunner_tpm"].clone()), (json!(2), json!(0.0)), "{f}");
        t.host_state("down", false);
        assert_eq!(floor(&home)["bladerunner_state"], 3);
        // A pass keeps the last word, idle unless it is down or busy.
        floor_pass(&home, &[]);
        let f = floor(&home);
        assert_eq!((f["bladerunner_label"].clone(), f["bladerunner_state"].clone()), (json!("BladeRunner14 · down"), json!(3)), "{f}");
        t.host_state("up", false);
        assert_eq!(floor(&home)["bladerunner_state"], 0, "up and no seat running: idle");
        floor_pass(&home, &[]);
        assert_eq!(floor(&home)["bladerunner_state"], 0);
        t.host_state("gpu busy", false);
        floor_pass(&home, &[]);
        assert_eq!(floor(&home)["bladerunner_state"], 2);
        let fresh = std::env::temp_dir().join(format!("controller-bladerunner-fresh-{}", std::process::id()));
        let _ = fs::remove_dir_all(&fresh);
        floor_pass(&fresh, &[]);
        let f = floor(&fresh);
        assert_eq!((f["bladerunner_label"].clone(), f["bladerunner_state"].clone()), (json!("BladeRunner14"), json!(0)), "{f}");
        let _ = fs::remove_dir_all(&home);
        let _ = fs::remove_dir_all(&fresh);
    }

    #[test]
    fn a_kept_label_says_failed_waiting_or_idle_by_its_station() {
        assert_eq!(kept_state("check", "Suite check · last: rig-a failed"), STATION_FAILED);
        assert_eq!(kept_state("check", "Suite check · last: rig-a passed 2 of 2"), STATION_IDLE);
        assert_eq!(kept_state("bladerunner", "BladeRunner14 · down"), STATION_FAILED);
        assert_eq!(kept_state("bladerunner", "BladeRunner14 · gpu busy"), STATION_WAITING);
        assert_eq!(kept_state("bladerunner", "BladeRunner14 · up"), STATION_IDLE);
        assert_eq!(kept_state("thread", "Issue thread · 2 open"), STATION_IDLE);
        assert_eq!(kept_state("result", "x failed"), STATION_IDLE, "only the check fails by its label");
        assert_eq!(kept_state("check", "x down"), STATION_IDLE, "only the laptop is down");
    }

    #[test]
    fn a_budget_out_seat_shows_stopped_and_labelled() {
        let home = std::env::temp_dir().join(format!("controller-budget-out-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        floor_pass(&home, &[("rig-a", "pi", "coder"), ("rig-b", "pi", "claude-opus-5-5")]);
        budget_out_pass(&home, &[("rig-b", "pi", "claude-opus-5-5"), ("validator", "claude-code", "claude-sonnet-5-5")]);
        let s: Value = serde_json::from_str(&fs::read_to_string(home.join("status/status.json")).unwrap()).unwrap();
        assert_eq!(s["floor"]["rig-b_state"], 4, "{s}");
        assert_eq!(s["floor"]["rig-b_label"], "rig-b · pi · claude-opus-5-5 · budget-out", "{s}");
        assert_eq!(s["floor"]["validator_label"], "Validator · budget-out", "{s}");
        assert_eq!(s["floor"]["rig-a_state"], 0, "{s}");
        let _ = fs::remove_dir_all(&home);
    }
}

#[cfg(test)]
mod items_tests {
    use super::*;

    #[test]
    fn items_come_from_the_last_row_of_each_build() {
        let text = [
            r#"{"id":"B-07","attempt":1,"stages":{"suite":10,"solve":100},"lead_seconds":200,"answer":"x"}"#,
            r#"{"id":"B-08","attempt":1}"#,
            "not json",
            r#"{"id":"B-07","attempt":2,"stages":{"suite":10,"solve":50,"check":5,"lunch":9},"lead_seconds":100}"#,
            r#"{"id":"the answer","attempt":1,"stages":{},"lead_seconds":1}"#,
        ]
        .join("\n");
        let items = items_from_record(&text);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].item, "B-07");
        assert_eq!(items[0].wrong_answers, 1);
        assert_eq!(items[0].waiting, 35.0);
        assert_eq!(items[0].stages.len(), 3);
    }

    #[test]
    fn items_keep_the_last_30() {
        let text: Vec<String> = (1..=40)
            .map(|n| format!(r#"{{"id":"B-{n:02}","attempt":1,"stages":{{}},"lead_seconds":1}}"#))
            .collect();
        let items = items_from_record(&text.join("\n"));
        assert_eq!(items.len(), 30);
        assert_eq!(items[0].item, "B-11");
    }
}

#[cfg(test)]
mod alarm_feed_tests {
    use super::*;
    use std::fs;

    #[test]
    fn the_nearest_rank_quantile_takes_the_value_at_the_rank_rounded_up() {
        let five = [100.0, 200.0, 300.0, 400.0, 500.0];
        assert_eq!(nearest_rank(&five, 1, 2), Some(300.0));
        assert_eq!(nearest_rank(&five, 9, 10), Some(500.0));
        let ten = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0];
        assert_eq!(nearest_rank(&ten, 1, 2), Some(5.0));
        assert_eq!(nearest_rank(&ten, 9, 10), Some(9.0));
        assert_eq!(nearest_rank(&[4.0], 1, 2), Some(4.0));
        assert_eq!(nearest_rank(&[], 1, 2), None);
    }

    #[test]
    fn a_rigs_wall_times_come_from_its_solver_rows_as_the_controller_writes_them() {
        // The controller's rows carry fields the run record does not define and may hold a null cost.
        let text = [
            r#"{"rig":"rig-a","role":"solver","mode":"live","wall_seconds":120.5,"cost_usd":null,"tokens_cache_write":7}"#,
            r#"{"rig":"rig-a","role":"solver","mode":"backfill","wall_seconds":60}"#,
            r#"{"rig":"rig-a","role":"solver","wall_seconds":30}"#,
            r#"{"rig":"rig-a","role":"solver","mode":"rerun","wall_seconds":0}"#,
            r#"{"rig":"rig-a","role":"solver","mode":"dry-run","wall_seconds":999}"#,
            r#"{"rig":"rig-a","role":"validator","mode":"live","wall_seconds":999}"#,
            r#"{"rig":"rig-b","role":"solver","mode":"live","wall_seconds":-1}"#,
            r#"{"rig":"rig-b","role":"solver","mode":"live"}"#,
            "not json",
        ]
        .join("\n");
        let walls = solver_wall_times(&text);
        assert_eq!(walls.get("rig-a"), Some(&vec![120.5, 60.0, 30.0, 0.0]));
        assert_eq!(walls.get("rig-b"), None, "{walls:?}");
    }

    #[test]
    fn the_explainers_key_is_read_beside_the_validators_and_each_rigs() {
        assert_eq!(key_seats(&["rig-a", "rig-b"]), ["validator", "explainer", "rig-a", "rig-b"]);
    }

    #[test]
    fn an_explainer_seen_on_another_part_replaces_the_one_before() {
        let home = std::env::temp_dir().join(format!("controller-explainer-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        explainer_pass(&home, Some(("day-05-part-1", "claude-code", "claude-fable-5-2")));
        explainer_pass(&home, Some(("day-05-part-2", "claude-code", "claude-fable-5-2")));
        let m = fs::read_to_string(home.join("status/metrics")).unwrap();
        assert_eq!(m.matches("rig=\"explainer\"").count(), 1, "{m}");
        assert!(m.contains("af_run_active{item=\"day-05-part-2\",rig=\"explainer\""), "{m}");
        let _ = fs::remove_dir_all(&home);
    }
}
