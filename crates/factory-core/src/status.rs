//! The Control Tower's writers (docs/plan.md, "Control Tower"): the `metrics` file in
//! Prometheus's text format and `status.json`, which the controller on dev and the gate on
//! hasami keep in `~/af/status/`.
//!
//! The writer is the data-diode allow list applied to one more destination. A metric is one of
//! the plan's list, each label key is one the metric defines, and each label value, queue field
//! and event field must match its pattern from this crate. Anything else is dropped and never
//! written. Events are rendered only from fixed templates, so no free text reaches a file.
//!
//! Every change of state rewrites both files through a temporary file and a rename, so a
//! reader sees the old file or the new one and never half of either.

use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use crate::activity;
use crate::floor::{is_line, is_station, is_station_label};
use crate::thread::{VERDICT_RESULTS, is_build_id, is_rig_name};

pub use crate::floor::{
    BACKENDS, HOST_STATES, STATION_STATES, backend_for_model, backend_waiting, floor_label_backend, floor_label_controller,
    floor_label_controller_at, floor_label_aoc_in, floor_label_aoc_out, floor_label_bladerunner, floor_label_check, floor_label_gate,
    floor_label_intake, floor_label_proxy, floor_label_result, floor_label_rig, floor_label_rig_budget_out, floor_label_submit, floor_label_thread,
    floor_label_validator, floor_label_validator_budget_out, floor_time,
    unlocked_day,
};

/// The metrics file's name in the status directory.
pub const METRICS_FILE: &str = "metrics";
/// The status file's name in the status directory.
pub const STATUS_FILE: &str = "status.json";
/// How many events `status.json` keeps.
pub const MAX_EVENTS: usize = 50;
/// How many finished items `status.json` keeps.
pub const MAX_ITEMS: usize = 30;

/// The hosts that write status files.
pub const HOSTS: &[&str] = &["dev", "hasami"];
/// An item's states, in pipeline order.
pub const STATES: &[&str] =
    &["waiting", "fetched", "suite", "solving", "checking", "gate", "submitted", "accepted", "rejected"];
/// The pipeline's stages.
pub const STAGES: &[&str] = &["intake", "suite", "solve", "check", "gate", "submit"];
/// A rig's results for a part.
pub const RIG_RESULTS: &[&str] = &["accepted", "rejected", "unsolved"];
/// The token types counted from a run's event stream, and `total` where the stream gives only a sum.
pub const TOKEN_TYPES: &[&str] = &["input", "output", "cache_read", "cache_write", "total"];
/// A hasami job's outcomes.
pub const JOB_OUTCOMES: &[&str] = &["ok", "failed", "skipped", "stopped"];
/// The controller's own words for a build attempt, beside the verdict words of
/// [`VERDICT_RESULTS`].
pub const ATTEMPT_WORDS: &[&str] = &["green", "red", "rejected", "stopped"];
/// The alarms of the `alarms` helper on hasami (docs/plan.md#control-tower, B-53).
pub const ALARMS: &[&str] = &[
    "budget-warning",
    "budget-critical",
    "budget-spent",
    "projection",
    "outside-purpose",
    "slow-run",
    "backend-waiting",
    "line-stopped",
    "no-answer",
    "blind",
];
/// An alarm's priorities: `high` asks for action at Scott's next sitting, `low` for review.
pub const PRIORITIES: &[&str] = &["low", "high"];
/// The quantiles of a rig's wall time that the controller exports.
pub const QUANTILES: &[&str] = &["0.5", "0.9"];

/// Why the writer dropped a value or could not write.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StatusError {
    #[error("metric {0:?} is not in the plan's list")]
    UnknownMetric(String),
    #[error("metric {0:?} is kept by the writer itself")]
    Reserved(&'static str),
    #[error("metric {metric:?} has no label {key:?}")]
    UnknownLabel { metric: &'static str, key: String },
    #[error("metric {metric:?} needs label {key:?} once")]
    MissingLabel { metric: &'static str, key: &'static str },
    #[error("label {key:?} has a value that fails its pattern")]
    InvalidLabel { key: &'static str },
    #[error("metric {0:?} has a value that is not a finite number")]
    InvalidValue(&'static str),
    #[error("{0} queue item(s) failed their patterns and were dropped")]
    InvalidQueueItems(usize),
    #[error("event field {0:?} fails its pattern")]
    InvalidEvent(&'static str),
    #[error("floor entry {0:?} fails its pattern")]
    InvalidFloor(String),
    #[error("{0} finished item(s) failed their patterns and were dropped")]
    InvalidItems(usize),
    #[error("{0} night(s) failed their patterns and were dropped")]
    InvalidNights(usize),
    #[error("status directory: {0}")]
    Io(String),
}

/// A label value's pattern.
#[derive(Clone, Copy)]
enum Pattern {
    Host,
    Kind,
    Item,
    State,
    Stage,
    Rig,
    Id,
    TokenType,
    RigResult,
    Outcome,
    Component,
    Backend,
    Alarm,
    Priority,
    Quantile,
}

impl Pattern {
    fn holds(self, v: &str) -> bool {
        match self {
            Pattern::Host => HOSTS.contains(&v),
            Pattern::Kind => matches!(v, "build" | "part"),
            Pattern::Item => is_item(v),
            Pattern::State => STATES.contains(&v),
            Pattern::Stage => STAGES.contains(&v),
            Pattern::Rig => is_rig_name(v),
            Pattern::Id => is_id(v),
            Pattern::TokenType => TOKEN_TYPES.contains(&v),
            Pattern::RigResult => RIG_RESULTS.contains(&v),
            Pattern::Outcome => JOB_OUTCOMES.contains(&v),
            Pattern::Component => is_rig_name(v),
            Pattern::Backend => BACKENDS.contains(&v),
            Pattern::Alarm => ALARMS.contains(&v),
            Pattern::Priority => PRIORITIES.contains(&v),
            Pattern::Quantile => QUANTILES.contains(&v),
        }
    }
}

use Pattern as P;

/// The plan's metrics and the labels each defines, in the order they are written.
const METRICS: &[(&str, &[(&str, Pattern)])] = &[
    ("af_line_stopped", &[("host", P::Host)]),
    ("af_last_change_seconds", &[("host", P::Host)]),
    ("af_item_state", &[("kind", P::Kind), ("item", P::Item), ("state", P::State)]),
    ("af_item_code", &[("kind", P::Kind), ("item", P::Item)]),
    ("af_stage_seconds", &[("item", P::Item), ("stage", P::Stage)]),
    ("af_activity", &[("component", P::Component)]),
    ("af_run_active", &[("item", P::Item), ("rig", P::Rig), ("harness", P::Id), ("model", P::Id)]),
    ("af_run_turns", &[]),
    ("af_run_tool_calls", &[]),
    ("af_run_tokens", &[("type", P::TokenType)]),
    ("af_live_turns", &[("rig", P::Rig)]),
    ("af_live_tool_calls", &[("rig", P::Rig)]),
    ("af_live_tokens", &[("rig", P::Rig)]),
    ("af_live_seconds", &[("rig", P::Rig)]),
    ("af_backend_up", &[("backend", P::Backend)]),
    ("af_backend_waiting", &[("backend", P::Backend)]),
    ("af_rig_parts", &[("rig", P::Rig), ("result", P::RigResult)]),
    ("af_rig_cost_usd", &[("rig", P::Rig), ("item", P::Item)]),
    ("af_rig_wrong_submissions", &[("rig", P::Rig)]),
    ("af_key_spend_usd", &[("key", P::Rig)]),
    ("af_key_budget_usd", &[("key", P::Rig)]),
    ("af_month_spend_usd", &[]),
    ("af_month_cap_usd", &[]),
    ("af_stars", &[]),
    ("af_job_last_run", &[("job", P::Rig), ("outcome", P::Outcome)]),
    // B-53: each rig's wall-time quantiles on dev, and each active alarm on hasami. An alarm's
    // subject is a key, a rig, a backend, a host, a part's item or `prometheus`, all of which
    // pass the rig-name pattern.
    ("af_rig_wall_seconds", &[("rig", P::Rig), ("quantile", P::Quantile)]),
    ("af_alarm_active", &[("alarm", P::Alarm), ("subject", P::Rig), ("priority", P::Priority)]),
];

/// The metrics the writer keeps for its own host; [`StatusWriter::set_metric`] refuses them.
const RESERVED: &[&str] = &["af_line_stopped", "af_last_change_seconds"];

/// A part's item id: `day-NN-part-P`, with NN from `01` to `25` and P `1` or `2`.
pub fn is_part_item(s: &str) -> bool {
    let Some((nn, p)) = s.strip_prefix("day-").and_then(|r| r.split_once("-part-")) else { return false };
    nn.len() == 2
        && nn.bytes().all(|b| b.is_ascii_digit())
        && (1..=25).contains(&nn.parse::<u8>().unwrap_or(0))
        && matches!(p, "1" | "2")
}

/// The item id of a day and part, `day-05-part-1`, or `None` outside days 1 to 25 and parts 1 and 2.
pub fn part_item(day: u8, part: u8) -> Option<String> {
    ((1..=25).contains(&day) && matches!(part, 1 | 2)).then(|| format!("day-{day:02}-part-{part}"))
}

/// A dry-run part's item id: `dryrun-YYYY-day-NN-part-P`, with a four-digit year, so it never
/// collides with this year's part.
pub fn is_dryrun_part_item(s: &str) -> bool {
    let Some((year, rest)) = s.strip_prefix("dryrun-").and_then(|r| r.split_once('-')) else { return false };
    year.len() == 4 && year.bytes().all(|b| b.is_ascii_digit()) && !year.starts_with('0') && is_part_item(rest)
}

/// The item id of a dry-run part, `dryrun-2023-day-05-part-1`, or `None` outside four-digit
/// years, days 1 to 25 and parts 1 and 2.
pub fn dryrun_part_item(year: u16, day: u8, part: u8) -> Option<String> {
    let item = part_item(day, part)?;
    (1000..=9999).contains(&year).then(|| format!("dryrun-{year}-{item}"))
}

/// An item: a build id, a part's item id or a dry-run part's item id.
pub fn is_item(s: &str) -> bool {
    is_build_id(s) || is_part_item(s) || is_dryrun_part_item(s)
}

/// A harness or model id: `^[a-z][a-z0-9._-]{0,63}$`.
pub fn is_id(s: &str) -> bool {
    let b = s.as_bytes();
    (1..=64).contains(&b.len())
        && b[0].is_ascii_lowercase()
        && b.iter().all(|&c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'.' | b'_' | b'-'))
}

/// A verdict or attempt word: one of [`VERDICT_RESULTS`] or [`ATTEMPT_WORDS`].
pub fn is_verdict_word(s: &str) -> bool {
    VERDICT_RESULTS.contains(&s) || ATTEMPT_WORDS.contains(&s)
}

/// One entry of the queue in `status.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueItem {
    pub item: String,
    pub state: String,
    pub depends_on: Vec<String>,
    pub attempt: u32,
    pub verdict: Option<String>,
}

impl QueueItem {
    fn valid(&self) -> bool {
        is_item(&self.item)
            && STATES.contains(&self.state.as_str())
            && self.depends_on.iter().all(|d| is_item(d))
            && self.verdict.as_deref().is_none_or(is_verdict_word)
    }

    fn to_json(&self) -> Value {
        json!({
            "item": self.item,
            "state": self.state,
            "depends_on": self.depends_on,
            "attempt": self.attempt,
            "verdict": self.verdict,
        })
    }

    fn from_json(v: &Value) -> Option<Self> {
        let item = QueueItem {
            item: v.get("item")?.as_str()?.to_string(),
            state: v.get("state")?.as_str()?.to_string(),
            depends_on: v
                .get("depends_on")?
                .as_array()?
                .iter()
                .map(|d| d.as_str().map(String::from))
                .collect::<Option<_>>()?,
            attempt: u32::try_from(v.get("attempt")?.as_u64()?).ok()?,
            verdict: match v.get("verdict")? {
                Value::Null => None,
                Value::String(s) => Some(s.clone()),
                _ => return None,
            },
        };
        item.valid().then_some(item)
    }
}

/// An event, rendered only from its template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// `B-07 attempt 1: green`
    BuildAttempt { id: String, attempt: u32, verdict: String },
    /// `day 5 part 1: rig-a passed the suite`
    RigPassedSuite { day: u8, part: u8, rig: String },
    /// `day 5 part 1: rig-b failed the suite`
    RigFailedSuite { day: u8, part: u8, rig: String },
    /// `day 5 part 1: accepted`, the gate's verdict word for a part
    PartVerdict { day: u8, part: u8, verdict: String },
    /// `B-07: not-red`, the gate's verdict for a build
    BuildVerdict { id: String, verdict: String },
    /// `dry run 2023 day 5 part 1: accepted`
    DryRunVerdict { year: u16, day: u8, part: u8, verdict: String },
}

fn check_part(day: u8, part: u8) -> Result<(), StatusError> {
    if !(1..=25).contains(&day) {
        return Err(StatusError::InvalidEvent("day"));
    }
    if !matches!(part, 1 | 2) {
        return Err(StatusError::InvalidEvent("part"));
    }
    Ok(())
}

fn check_verdict(verdict: &str) -> Result<(), StatusError> {
    if is_verdict_word(verdict) { Ok(()) } else { Err(StatusError::InvalidEvent("verdict")) }
}

/// Reads `day D part P: rest` into `(D, P, rest)`.
fn parse_day_part(text: &str) -> Option<(u8, u8, &str)> {
    let rest = text.strip_prefix("day ")?;
    let (day, rest) = rest.split_once(" part ")?;
    let (part, rest) = rest.split_once(": ")?;
    Some((day.parse().ok()?, part.parse().ok()?, rest))
}

impl Event {
    fn validate(&self) -> Result<(), StatusError> {
        match self {
            Event::BuildAttempt { id, attempt, verdict } => {
                if !is_build_id(id) {
                    return Err(StatusError::InvalidEvent("id"));
                }
                if *attempt == 0 {
                    return Err(StatusError::InvalidEvent("attempt"));
                }
                if !is_verdict_word(verdict) {
                    return Err(StatusError::InvalidEvent("verdict"));
                }
            }
            Event::RigPassedSuite { day, part, rig } | Event::RigFailedSuite { day, part, rig } => {
                check_part(*day, *part)?;
                if !is_rig_name(rig) {
                    return Err(StatusError::InvalidEvent("rig"));
                }
            }
            Event::PartVerdict { day, part, verdict } => {
                check_part(*day, *part)?;
                check_verdict(verdict)?;
            }
            Event::BuildVerdict { id, verdict } => {
                if !is_build_id(id) {
                    return Err(StatusError::InvalidEvent("id"));
                }
                check_verdict(verdict)?;
            }
            Event::DryRunVerdict { year, day, part, verdict } => {
                if !(1000..=9999).contains(year) {
                    return Err(StatusError::InvalidEvent("year"));
                }
                check_part(*day, *part)?;
                check_verdict(verdict)?;
            }
        }
        Ok(())
    }

    /// The event's line, from its template. Validate first.
    fn render(&self) -> String {
        match self {
            Event::BuildAttempt { id, attempt, verdict } => format!("{id} attempt {attempt}: {verdict}"),
            Event::RigPassedSuite { day, part, rig } => format!("day {day} part {part}: {rig} passed the suite"),
            Event::RigFailedSuite { day, part, rig } => format!("day {day} part {part}: {rig} failed the suite"),
            Event::PartVerdict { day, part, verdict } => format!("day {day} part {part}: {verdict}"),
            Event::BuildVerdict { id, verdict } => format!("{id}: {verdict}"),
            Event::DryRunVerdict { year, day, part, verdict } => {
                format!("dry run {year} day {day} part {part}: {verdict}")
            }
        }
    }

    /// Reads a line back into its event, if it is exactly a valid template's rendering.
    pub fn parse(text: &str) -> Option<Self> {
        let e = if let Some(rest) = text.strip_prefix("dry run ") {
            let (year, rest) = rest.split_once(' ')?;
            let (day, part, verdict) = parse_day_part(rest)?;
            Event::DryRunVerdict { year: year.parse().ok()?, day, part, verdict: verdict.into() }
        } else if text.starts_with("day ") {
            let (day, part, rest) = parse_day_part(text)?;
            if let Some(rig) = rest.strip_suffix(" passed the suite") {
                Event::RigPassedSuite { day, part, rig: rig.into() }
            } else if let Some(rig) = rest.strip_suffix(" failed the suite") {
                Event::RigFailedSuite { day, part, rig: rig.into() }
            } else {
                Event::PartVerdict { day, part, verdict: rest.into() }
            }
        } else if let Some((id, rest)) = text.split_once(" attempt ") {
            let (attempt, verdict) = rest.split_once(": ")?;
            Event::BuildAttempt { id: id.into(), attempt: attempt.parse().ok()?, verdict: verdict.into() }
        } else {
            let (id, verdict) = text.split_once(": ")?;
            Event::BuildVerdict { id: id.into(), verdict: verdict.into() }
        };
        (e.validate().is_ok() && e.render() == text).then_some(e)
    }
}

/// A date: `YYYY-MM-DD`, with a month from 1 to 12 and a day from 1 to 31.
pub fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
        && s[5..7].parse::<u8>().is_ok_and(|m| (1..=12).contains(&m))
        && s[8..].parse::<u8>().is_ok_and(|d| (1..=31).contains(&d))
}

/// A finished item for `items` in `status.json`: its seconds in each stage of [`STAGES`],
/// `waiting` for the rest of its lead time, and its number of wrong answers.
#[derive(Debug, Clone, PartialEq)]
pub struct FinishedItem {
    pub item: String,
    pub stages: Vec<(String, f64)>,
    pub waiting: f64,
    pub wrong_answers: u32,
}

fn is_seconds(v: f64) -> bool {
    v.is_finite() && v >= 0.0
}

impl FinishedItem {
    fn valid(&self) -> bool {
        is_item(&self.item)
            && is_seconds(self.waiting)
            && self.stages.iter().all(|(s, v)| STAGES.contains(&s.as_str()) && is_seconds(*v))
    }

    fn to_json(&self) -> Value {
        let mut m = serde_json::Map::new();
        m.insert("item".into(), Value::from(self.item.as_str()));
        for stage in STAGES {
            let v = self.stages.iter().rev().find(|(s, _)| s == stage).map_or(0.0, |(_, v)| *v);
            m.insert((*stage).into(), json!(v));
        }
        m.insert("waiting".into(), json!(self.waiting));
        m.insert("wrong_answers".into(), Value::from(self.wrong_answers));
        Value::Object(m)
    }

    fn from_json(v: &Value) -> Option<Self> {
        let o = v.as_object()?;
        if o.len() != STAGES.len() + 3 {
            return None;
        }
        let item = FinishedItem {
            item: o.get("item")?.as_str()?.to_string(),
            stages: STAGES
                .iter()
                .map(|s| Some((s.to_string(), o.get(*s)?.as_f64()?)))
                .collect::<Option<_>>()?,
            waiting: o.get("waiting")?.as_f64()?,
            wrong_answers: u32::try_from(o.get("wrong_answers")?.as_u64()?).ok()?,
        };
        item.valid().then_some(item)
    }
}

/// A night for `nights` in `status.json`: parts accepted and wrong answers, counted from the
/// verdicts in the issue thread. `night` is the date, `2026-12-04`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Night {
    pub night: String,
    pub accepted: u32,
    pub wrong_answers: u32,
}

impl Night {
    fn valid(&self) -> bool {
        is_date(&self.night)
    }

    fn to_json(&self) -> Value {
        json!({"night": self.night, "accepted": self.accepted, "wrong_answers": self.wrong_answers})
    }

    fn from_json(v: &Value) -> Option<Self> {
        let o = v.as_object()?;
        if o.len() != 3 {
            return None;
        }
        let n = Night {
            night: o.get("night")?.as_str()?.to_string(),
            accepted: u32::try_from(o.get("accepted")?.as_u64()?).ok()?,
            wrong_answers: u32::try_from(o.get("wrong_answers")?.as_u64()?).ok()?,
        };
        n.valid().then_some(n)
    }
}

/// Does a sample's value fit its metric: an activity code, a state's position, a 0 or 1, or a
/// count that is not negative?
fn value_holds(name: &str, v: f64) -> bool {
    if !v.is_finite() {
        return false;
    }
    let whole = v.fract() == 0.0 && v >= 0.0;
    match name {
        "af_activity" => whole && v <= 255.0 && activity::word(v as u8).is_some(),
        "af_item_code" => whole && (v as usize) < STATES.len(),
        "af_backend_up" => v == 0.0 || v == 1.0,
        "af_live_turns" | "af_live_tool_calls" | "af_live_tokens" | "af_backend_waiting" => whole,
        "af_live_seconds" | "af_rig_wall_seconds" => v >= 0.0,
        "af_alarm_active" => v == 1.0,
        _ => true,
    }
}

/// Does a key and value of the flat `floor` object pass its pattern?
fn floor_entry_holds(key: &str, v: &Value) -> bool {
    if let Some(station) = key.strip_suffix("_state") {
        is_station(station) && v.as_u64().is_some_and(|c| (c as usize) < STATION_STATES.len())
    } else if let Some(station) = key.strip_suffix("_label") {
        is_station(station) && v.as_str().is_some_and(|l| is_station_label(station, l))
    } else if let Some(line) = key.strip_suffix("_tpm") {
        is_line(line) && v.as_f64().is_some_and(is_seconds)
    } else {
        false
    }
}

type SampleKey = (&'static str, Vec<(&'static str, String)>);

/// The writer of `~/af/status/` for one host.
///
/// It reads back what the directory already holds, through the same patterns, so a process
/// that runs one pass at a time keeps the state of the passes before it.
pub struct StatusWriter {
    dir: PathBuf,
    host: String,
    clock: Option<u64>,
    line_stopped: bool,
    last_change: u64,
    samples: BTreeMap<SampleKey, f64>,
    queue: Vec<QueueItem>,
    events: VecDeque<(u64, String)>,
    floor: BTreeMap<String, Value>,
    items: Vec<FinishedItem>,
    nights: Vec<Night>,
    /// While held, changes are kept and written by [`StatusWriter::release`].
    held: bool,
    dirty: bool,
}

impl StatusWriter {
    /// A writer for `dir`, created if missing, on `host` (`dev` or `hasami`). A host outside
    /// that list is never written as a label, so its line and last change are left out.
    pub fn new(dir: &Path, host: &str) -> StatusWriter {
        let _ = fs::create_dir_all(dir);
        let mut w = StatusWriter {
            dir: dir.to_path_buf(),
            host: host.to_string(),
            clock: None,
            line_stopped: false,
            last_change: 0,
            samples: BTreeMap::new(),
            queue: Vec::new(),
            events: VecDeque::new(),
            floor: BTreeMap::new(),
            items: Vec::new(),
            nights: Vec::new(),
            held: false,
            dirty: false,
        };
        w.load();
        w
    }

    /// Fixes the time the writer uses, in Unix seconds. Without it, the system clock.
    pub fn set_clock(&mut self, unix_seconds: u64) {
        self.clock = Some(unix_seconds);
    }

    fn now(&self) -> u64 {
        self.clock
            .unwrap_or_else(|| SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0))
    }

    /// Sets one sample, replacing any with the same name and labels.
    pub fn set_metric(&mut self, name: &str, labels: &[(&str, &str)], value: f64) -> Result<(), StatusError> {
        if let Some(r) = RESERVED.iter().find(|r| **r == name) {
            return Err(StatusError::Reserved(r));
        }
        let key = sample_key(name, labels)?;
        if !value_holds(key.0, value) {
            return Err(StatusError::InvalidValue(key.0));
        }
        self.samples.insert(key, value);
        self.changed()
    }

    /// Removes one sample, such as the run that has ended. Removing a sample that is not
    /// there changes nothing and writes nothing.
    pub fn remove_metric(&mut self, name: &str, labels: &[(&str, &str)]) -> Result<(), StatusError> {
        let key = sample_key(name, labels)?;
        if self.samples.remove(&key).is_some() { self.changed() } else { Ok(()) }
    }

    /// Removes every sample of a metric, such as the counters of a run that has ended.
    pub fn clear_metric(&mut self, name: &str) -> Result<(), StatusError> {
        if RESERVED.contains(&name) {
            return Err(StatusError::Reserved("af_line_stopped"));
        }
        let before = self.samples.len();
        self.samples.retain(|(n, _), _| *n != name);
        if self.samples.len() != before { self.changed() } else { Ok(()) }
    }

    /// Sets `af_line_stopped` for this host, from the `STOP` file.
    pub fn set_line_stopped(&mut self, stopped: bool) -> Result<(), StatusError> {
        if self.line_stopped == stopped {
            return Ok(());
        }
        self.line_stopped = stopped;
        self.changed()
    }

    /// Replaces the queue. Items that fail a pattern are dropped and the call is `Err`; the
    /// valid items are written.
    pub fn set_queue(&mut self, items: Vec<QueueItem>) -> Result<(), StatusError> {
        let total = items.len();
        self.queue = items.into_iter().filter(QueueItem::valid).collect();
        let dropped = total - self.queue.len();
        self.changed()?;
        if dropped > 0 { Err(StatusError::InvalidQueueItems(dropped)) } else { Ok(()) }
    }

    /// Adds an event at the writer's time, keeping the last [`MAX_EVENTS`].
    pub fn push_event(&mut self, e: Event) -> Result<(), StatusError> {
        e.validate()?;
        self.events.push_back((self.now(), e.render()));
        while self.events.len() > MAX_EVENTS {
            self.events.pop_front();
        }
        self.changed()
    }

    /// The metrics file, as written.
    pub fn metrics_text(&self) -> String {
        let mut out = String::new();
        for (name, _) in METRICS {
            let mut lines = Vec::new();
            match *name {
                "af_line_stopped" | "af_last_change_seconds" => {
                    if HOSTS.contains(&self.host.as_str()) {
                        let v = if *name == "af_line_stopped" { u64::from(self.line_stopped) } else { self.last_change };
                        lines.push(format!("{name}{{host=\"{}\"}} {v}", self.host));
                    }
                }
                _ => {
                    for ((n, labels), v) in &self.samples {
                        if n == name {
                            lines.push(format!("{name}{} {v}", render_labels(labels)));
                        }
                    }
                }
            }
            if !lines.is_empty() {
                out.push_str(&format!("# TYPE {name} gauge\n"));
                for l in lines {
                    out.push_str(&l);
                    out.push('\n');
                }
            }
        }
        out
    }

    /// The status file, as written.
    pub fn status_json(&self) -> String {
        let v = json!({
            "host": if HOSTS.contains(&self.host.as_str()) { Value::from(self.host.as_str()) } else { Value::Null },
            "queue": self.queue.iter().map(QueueItem::to_json).collect::<Vec<_>>(),
            "events": self.events.iter().map(|(t, text)| json!({"time": t, "text": text})).collect::<Vec<_>>(),
            "floor": Value::Object(self.floor.clone().into_iter().collect()),
            "items": self.items.iter().map(FinishedItem::to_json).collect::<Vec<_>>(),
            "nights": self.nights.iter().map(Night::to_json).collect::<Vec<_>>(),
        });
        let mut s = serde_json::to_string_pretty(&v).unwrap_or_else(|_| "{}".into());
        s.push('\n');
        s
    }

    /// Sets a station of the floor: its state code (0 idle, 1 working, 2 waiting, 3 failed,
    /// 4 stopped) and its label, which must be one of the station's templates or its name alone.
    /// Anything else is dropped and the call is `Err`; the station's earlier entry stays.
    pub fn set_station(&mut self, station: &str, code: u8, label: &str) -> Result<(), StatusError> {
        let state_key = format!("{station}_state");
        let label_key = format!("{station}_label");
        let state = Value::from(code);
        let label_v = Value::from(label);
        if !floor_entry_holds(&state_key, &state) || !floor_entry_holds(&label_key, &label_v) {
            return Err(StatusError::InvalidFloor(if is_station(station) { state_key } else { "station".into() }));
        }
        if self.floor.get(&state_key) == Some(&state) && self.floor.get(&label_key) == Some(&label_v) {
            return Ok(());
        }
        self.floor.insert(state_key, state);
        self.floor.insert(label_key, label_v);
        self.changed()
    }

    /// A station's label on the floor, as last set or read back from the directory.
    pub fn station_label(&self, station: &str) -> Option<&str> {
        self.floor.get(&format!("{station}_label")).and_then(Value::as_str)
    }

    /// Every sample of a metric, each as its labels in the metric's order and its value.
    pub fn samples(&self, name: &str) -> Vec<(Vec<(&'static str, String)>, f64)> {
        self.samples.iter().filter(|((n, _), _)| *n == name).map(|((_, l), v)| (l.clone(), *v)).collect()
    }

    /// Sets the tokens per minute on a rig's or a backend's line of the floor.
    pub fn set_line_tokens_per_minute(&mut self, line: &str, tpm: f64) -> Result<(), StatusError> {
        let key = format!("{line}_tpm");
        let Some(v) = serde_json::Number::from_f64(tpm).map(Value::Number) else {
            return Err(StatusError::InvalidFloor("tpm".into()));
        };
        if !floor_entry_holds(&key, &v) {
            return Err(StatusError::InvalidFloor(if is_line(line) { key } else { "line".into() }));
        }
        if self.floor.get(&key) == Some(&v) {
            return Ok(());
        }
        self.floor.insert(key, v);
        self.changed()
    }

    /// Replaces `items` with the last [`MAX_ITEMS`] finished items. Items that fail a pattern
    /// are dropped and the call is `Err`; the valid items are written.
    pub fn set_items(&mut self, items: Vec<FinishedItem>) -> Result<(), StatusError> {
        let total = items.len();
        let mut valid: Vec<FinishedItem> = items.into_iter().filter(FinishedItem::valid).collect();
        let dropped = total - valid.len();
        if valid.len() > MAX_ITEMS {
            valid.drain(..valid.len() - MAX_ITEMS);
        }
        if valid != self.items {
            self.items = valid;
            self.changed()?;
        }
        if dropped > 0 { Err(StatusError::InvalidItems(dropped)) } else { Ok(()) }
    }

    /// Replaces `nights`. Nights that fail a pattern are dropped and the call is `Err`; the
    /// valid nights are written.
    pub fn set_nights(&mut self, nights: Vec<Night>) -> Result<(), StatusError> {
        let total = nights.len();
        let valid: Vec<Night> = nights.into_iter().filter(Night::valid).collect();
        let dropped = total - valid.len();
        if valid != self.nights {
            self.nights = valid;
            self.changed()?;
        }
        if dropped > 0 { Err(StatusError::InvalidNights(dropped)) } else { Ok(()) }
    }

    /// Holds the files: changes are kept but not written until [`StatusWriter::release`], so a
    /// burst of changes is one rewrite.
    pub fn hold(&mut self) {
        self.held = true;
    }

    /// Ends a hold, writing both files if anything changed while held.
    pub fn release(&mut self) -> Result<(), StatusError> {
        self.held = false;
        if std::mem::take(&mut self.dirty) { self.write() } else { Ok(()) }
    }

    fn changed(&mut self) -> Result<(), StatusError> {
        self.last_change = self.now();
        if self.held {
            self.dirty = true;
            return Ok(());
        }
        self.write()
    }

    fn write(&self) -> Result<(), StatusError> {
        fs::create_dir_all(&self.dir).map_err(|e| StatusError::Io(e.to_string()))?;
        replace(&self.dir, METRICS_FILE, &self.metrics_text())?;
        replace(&self.dir, STATUS_FILE, &self.status_json())
    }

    /// Reads back what the directory holds, keeping only what passes the patterns.
    fn load(&mut self) {
        if let Ok(text) = fs::read_to_string(self.dir.join(METRICS_FILE)) {
            for line in text.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
                let Some((name, labels, value)) = parse_line(line) else { continue };
                let pairs: Vec<(&str, &str)> = labels.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
                match name.as_str() {
                    "af_line_stopped" if pairs == [("host", self.host.as_str())] => self.line_stopped = value != 0.0,
                    "af_last_change_seconds" if pairs == [("host", self.host.as_str())] => {
                        self.last_change = value as u64
                    }
                    _ => {
                        if let Ok(key) = sample_key(&name, &pairs).and_then(|k| if value_holds(k.0, value) { Ok(k) } else { Err(StatusError::InvalidValue(k.0)) }) {
                            if !RESERVED.contains(&key.0) {
                                self.samples.insert(key, value);
                            }
                        }
                    }
                }
            }
        }
        let Some(v) = fs::read_to_string(self.dir.join(STATUS_FILE))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        else {
            return;
        };
        if let Some(q) = v.get("queue").and_then(Value::as_array) {
            self.queue = q.iter().filter_map(QueueItem::from_json).collect();
        }
        if let Some(f) = v.get("floor").and_then(Value::as_object) {
            self.floor = f.iter().filter(|(k, v)| floor_entry_holds(k, v)).map(|(k, v)| (k.clone(), v.clone())).collect();
        }
        if let Some(items) = v.get("items").and_then(Value::as_array) {
            self.items = items.iter().filter_map(FinishedItem::from_json).collect();
            if self.items.len() > MAX_ITEMS {
                self.items.drain(..self.items.len() - MAX_ITEMS);
            }
        }
        if let Some(nights) = v.get("nights").and_then(Value::as_array) {
            self.nights = nights.iter().filter_map(Night::from_json).collect();
        }
        if let Some(es) = v.get("events").and_then(Value::as_array) {
            for e in es {
                let (Some(t), Some(text)) = (e.get("time").and_then(Value::as_u64), e.get("text").and_then(Value::as_str))
                else {
                    continue;
                };
                if Event::parse(text).is_some() {
                    self.events.push_back((t, text.to_string()));
                }
            }
            while self.events.len() > MAX_EVENTS {
                self.events.pop_front();
            }
        }
    }
}

/// Checks a sample's name and labels against the plan's list and returns its key, with the
/// labels in the metric's order.
fn sample_key(name: &str, labels: &[(&str, &str)]) -> Result<SampleKey, StatusError> {
    let (name, keys) =
        METRICS.iter().find(|(n, _)| *n == name).ok_or_else(|| StatusError::UnknownMetric(name.to_string()))?;
    for (k, _) in labels {
        if !keys.iter().any(|(d, _)| d == k) {
            return Err(StatusError::UnknownLabel { metric: name, key: k.to_string() });
        }
    }
    let mut out = Vec::with_capacity(keys.len());
    for (key, pattern) in keys.iter() {
        let mut values = labels.iter().filter(|(k, _)| k == key);
        let (Some((_, v)), None) = (values.next(), values.next()) else {
            return Err(StatusError::MissingLabel { metric: name, key });
        };
        if !pattern.holds(v) {
            return Err(StatusError::InvalidLabel { key });
        }
        out.push((*key, v.to_string()));
    }
    if *name == "af_item_state" || *name == "af_item_code" {
        let kind = &out[0].1;
        let item = &out[1].1;
        let agrees = if kind == "build" { is_build_id(item) } else { is_part_item(item) || is_dryrun_part_item(item) };
        if !agrees {
            return Err(StatusError::InvalidLabel { key: "item" });
        }
    }
    Ok((name, out))
}

fn render_labels(labels: &[(&'static str, String)]) -> String {
    if labels.is_empty() {
        return String::new();
    }
    let inner: Vec<String> = labels.iter().map(|(k, v)| format!("{k}=\"{v}\"")).collect();
    format!("{{{}}}", inner.join(","))
}

/// Reads one sample line of the writer's own output: `name{k="v",..} value`. Values never
/// hold `"`, `,` or `\`, since every pattern excludes them.
fn parse_line(line: &str) -> Option<(String, Vec<(String, String)>, f64)> {
    let (head, value) = line.rsplit_once(' ')?;
    let value: f64 = value.parse().ok()?;
    let (name, labels) = match head.split_once('{') {
        None => (head.to_string(), Vec::new()),
        Some((n, rest)) => {
            let inner = rest.strip_suffix('}')?;
            let mut ls = Vec::new();
            if !inner.is_empty() {
                for pair in inner.split(',') {
                    let (k, v) = pair.split_once('=')?;
                    ls.push((k.to_string(), v.strip_prefix('"')?.strip_suffix('"')?.to_string()));
                }
            }
            (n.to_string(), ls)
        }
    };
    Some((name, labels, value))
}

/// Writes `name` in `dir` through a temporary file in the same directory and a rename.
fn replace(dir: &Path, name: &str, text: &str) -> Result<(), StatusError> {
    let tmp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
    let io = |e: std::io::Error| StatusError::Io(format!("{name}: {e}"));
    let result = (|| {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        fs::rename(&tmp, dir.join(name))
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result.map_err(io)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("status-unit-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn part_items() {
        assert!(is_part_item("day-05-part-1"));
        assert!(is_part_item("day-25-part-2"));
        for bad in ["day-5-part-1", "day-00-part-1", "day-26-part-1", "day-05-part-3", "day-05-part-1x"] {
            assert!(!is_part_item(bad), "{bad}");
        }
        assert_eq!(part_item(5, 1).as_deref(), Some("day-05-part-1"));
        assert_eq!(part_item(26, 1), None);
    }

    #[test]
    fn ids() {
        assert!(is_id("opus-5.5") && is_id("claude-code") && is_id("pi"));
        assert!(!is_id("48151623420") && !is_id("Opus") && !is_id("a b") && !is_id(""));
    }

    #[test]
    fn events_round_trip_through_their_templates() {
        for e in [
            Event::BuildAttempt { id: "B-07".into(), attempt: 3, verdict: "not-red".into() },
            Event::RigPassedSuite { day: 25, part: 2, rig: "rig-b".into() },
        ] {
            assert_eq!(Event::parse(&e.render()), Some(e));
        }
        assert_eq!(Event::parse("B-07 attempt 1: green and more"), None);
        assert_eq!(Event::parse("B-07 attempt 01: green"), None);
    }

    #[test]
    fn a_new_writer_keeps_the_state_already_on_disk() {
        let d = dir("reload");
        let mut w = StatusWriter::new(&d, "hasami");
        w.set_clock(1_800_000_000);
        w.set_line_stopped(true).unwrap();
        w.set_metric("af_job_last_run", &[("job", "af-gate-build"), ("outcome", "ok")], 1_800_000_000.0).unwrap();
        w.set_queue(vec![QueueItem {
            item: "B-07".into(),
            state: "gate".into(),
            depends_on: vec!["B-03".into()],
            attempt: 1,
            verdict: None,
        }])
        .unwrap();
        w.push_event(Event::BuildAttempt { id: "B-07".into(), attempt: 1, verdict: "green".into() }).unwrap();
        let (metrics, status) = (w.metrics_text(), w.status_json());
        drop(w);
        let w = StatusWriter::new(&d, "hasami");
        assert_eq!(w.metrics_text(), metrics);
        assert_eq!(w.status_json(), status);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn an_alarm_sample_takes_only_a_listed_alarm_a_name_and_a_priority() {
        let d = dir("alarm");
        let mut w = StatusWriter::new(&d, "hasami");
        let ok = [("alarm", "budget-critical"), ("subject", "rig-a"), ("priority", "high")];
        w.set_metric("af_alarm_active", &ok, 1.0).unwrap();
        w.set_metric("af_alarm_active", &[("alarm", "no-answer"), ("subject", "day-05-part-1"), ("priority", "low")], 1.0).unwrap();
        assert!(w.metrics_text().contains("af_alarm_active{alarm=\"budget-critical\",subject=\"rig-a\",priority=\"high\"} 1"));
        for bad in [
            [("alarm", "made-up"), ("subject", "rig-a"), ("priority", "high")],
            [("alarm", "blind"), ("subject", "Rig A"), ("priority", "high")],
            [("alarm", "blind"), ("subject", "prometheus"), ("priority", "urgent")],
        ] {
            assert!(w.set_metric("af_alarm_active", &bad, 1.0).is_err(), "{bad:?}");
        }
        assert!(w.set_metric("af_alarm_active", &ok, 2.0).is_err(), "an active alarm is 1");
        assert!(w.set_metric("af_alarm_active", &ok, 0.0).is_err(), "a cleared alarm is removed, never 0");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_live_count_or_a_waiting_count_is_a_whole_number() {
        let d = dir("counts");
        let mut w = StatusWriter::new(&d, "dev");
        for (name, label) in
            [("af_live_turns", ("rig", "rig-a")), ("af_live_tokens", ("rig", "rig-a")), ("af_backend_waiting", ("backend", "anthropic"))]
        {
            w.set_metric(name, &[label], 2.0).unwrap();
            assert!(w.set_metric(name, &[label], 2.5).is_err(), "{name}");
        }
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_wall_time_sample_takes_only_the_median_or_the_ninetieth_percentile() {
        let d = dir("wall");
        let mut w = StatusWriter::new(&d, "dev");
        w.set_metric("af_rig_wall_seconds", &[("rig", "rig-a"), ("quantile", "0.5")], 300.0).unwrap();
        w.set_metric("af_rig_wall_seconds", &[("rig", "rig-a"), ("quantile", "0.9")], 0.0).unwrap();
        assert!(w.metrics_text().contains("af_rig_wall_seconds{rig=\"rig-a\",quantile=\"0.5\"} 300"));
        assert!(w.set_metric("af_rig_wall_seconds", &[("rig", "rig-a"), ("quantile", "0.99")], 1.0).is_err());
        assert!(w.set_metric("af_rig_wall_seconds", &[("rig", "rig-a"), ("quantile", "0.9")], -1.0).is_err());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn the_writers_own_metrics_are_refused_and_removal_works() {
        let d = dir("reserved");
        let mut w = StatusWriter::new(&d, "dev");
        assert!(w.set_metric("af_line_stopped", &[("host", "dev")], 1.0).is_err());
        assert!(w.set_metric("af_stars", &[], f64::NAN).is_err());
        let run = [("item", "B-07"), ("rig", "rig-a"), ("harness", "claude-code"), ("model", "opus-5.5")];
        w.set_metric("af_run_active", &run, 1.0).unwrap();
        w.set_metric("af_run_tokens", &[("type", "input")], 10.0).unwrap();
        assert!(w.metrics_text().contains("af_run_active{"));
        w.remove_metric("af_run_active", &run).unwrap();
        w.clear_metric("af_run_tokens").unwrap();
        assert!(!w.metrics_text().contains("af_run_active{") && !w.metrics_text().contains("af_run_tokens"));
        let _ = fs::remove_dir_all(&d);
    }
}
