//! `control-tower`: the writers behind the `AoC Factory` dashboard (docs/plan.md, "Control
//! Tower").
//!
//! The controller on dev and the gate on hasami each hold one [`Tower`]. Every setter that
//! changes state rewrites both files in the status directory, `metrics` in Prometheus's text
//! format and `status.json`, each by writing a temporary file and renaming it over the old one,
//! so a reader never sees half a file.
//!
//! The writer is a data-diode allow list, like the issue-thread parsers: every label value and
//! status field is checked against a `factory-core` type or pattern before it is stored, and a
//! value that fails is dropped, leaving the rest of the state as it was. No setter takes free
//! text, so no file can hold an answer, a bound, puzzle text, a title, a prompt, model output or
//! a log line. Errors name the field that failed, never the value.

use std::collections::{BTreeMap, VecDeque};
use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use factory_core::thread::{VERDICT_RESULTS, is_build_id, is_rig_name};
use serde_json::{Value, json};

/// Every metric the writer defines, and so every metric the dashboard may query.
pub const METRIC_NAMES: &[&str] = &[
    "af_line_stopped",
    "af_last_change_seconds",
    "af_item_state",
    "af_stage_seconds",
    "af_run_active",
    "af_run_turns",
    "af_run_tool_calls",
    "af_run_tokens",
    "af_rig_parts",
    "af_rig_cost_usd",
    "af_rig_wrong_submissions",
    "af_key_spend_usd",
    "af_key_budget_usd",
    "af_month_spend_usd",
    "af_month_cap_usd",
    "af_stars",
    "af_job_last_run",
];

/// The hosts that keep a status directory.
pub const HOSTS: &[&str] = &["dev", "hasami"];
/// The kinds of item on the line.
pub const KINDS: &[&str] = &["build", "part"];
/// The states an item moves through.
pub const STATES: &[&str] =
    &["waiting", "fetched", "suite", "solving", "checking", "gate", "submitted", "accepted", "rejected"];
/// The stages timed per item.
pub const STAGES: &[&str] = &["intake", "suite", "solve", "check", "gate", "submit"];
/// The token types counted from a run's event stream.
pub const TOKEN_TYPES: &[&str] = &["input", "cached", "output", "reasoning"];
/// The results a rig's parts are counted under.
pub const PART_RESULTS: &[&str] = &["accepted", "rejected", "unsolved"];
/// The outcomes of a job on hasami.
pub const JOB_OUTCOMES: &[&str] = &["ok", "failed"];
/// The outcomes of a build attempt, as the event names them.
pub const ATTEMPT_OUTCOMES: &[&str] = &["green", "red"];
/// The number of events `status.json` keeps.
pub const MAX_EVENTS: usize = 50;
/// The last day of the event.
pub const LAST_DAY: u8 = 25;

/// Why a setter wrote nothing. It names the field, never the rejected value.
#[derive(Debug)]
pub enum Error {
    /// A value failed its pattern and was dropped.
    Invalid(&'static str),
    /// The status directory or one of its files could not be written.
    Io(std::io::Error),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Invalid(field) => write!(f, "invalid {field}, dropped"),
            Error::Io(e) => write!(f, "status write failed: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

/// One entry of the queue in `status.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueItem {
    /// A build id (`B-07`) or a part (`day-05-part-1`).
    pub item: String,
    /// One of [`STATES`].
    pub state: String,
    /// The items this one waits on.
    pub depends_on: Vec<String>,
    /// The attempt number, 0 before the first.
    pub attempt: u32,
    /// The last verdict word, one of `factory_core::thread::VERDICT_RESULTS`, or empty.
    pub verdict: String,
}

// ---------- patterns ----------

/// A part item: `day-NN-part-P`, with NN from 01 to 25 and P 1 or 2.
pub fn is_part_item(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 13 || !s.starts_with("day-") || &s[6..12] != "-part-" {
        return false;
    }
    let (d0, d1, p) = (b[4], b[5], b[12]);
    if !d0.is_ascii_digit() || !d1.is_ascii_digit() {
        return false;
    }
    let day = (d0 - b'0') * 10 + (d1 - b'0');
    (1..=LAST_DAY).contains(&day) && matches!(p, b'1' | b'2')
}

/// An item: a build id or a part.
pub fn is_item(s: &str) -> bool {
    is_build_id(s) || is_part_item(s)
}

/// The kind an item belongs to.
fn kind_of(item: &str) -> Option<&'static str> {
    if is_build_id(item) {
        Some("build")
    } else if is_part_item(item) {
        Some("part")
    } else {
        None
    }
}

/// A rig name used as a label (`rig`, `key`, `job`): factory-core's rig-name pattern, and
/// never something shaped like an API key.
pub fn is_rig_label(s: &str) -> bool {
    is_rig_name(s) && !s.starts_with("sk-")
}

/// A harness or model id: `^[A-Za-z0-9][A-Za-z0-9._:/-]{0,63}$`.
pub fn is_tool_id(s: &str) -> bool {
    let b = s.as_bytes();
    (1..=64).contains(&b.len())
        && b[0].is_ascii_alphanumeric()
        && b.iter().all(|&c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b':' | b'/' | b'-'))
}

fn one_of(s: &str, words: &[&str]) -> bool {
    words.contains(&s)
}

fn check(ok: bool, field: &'static str) -> Result<(), Error> {
    if ok { Ok(()) } else { Err(Error::Invalid(field)) }
}

fn amount(v: f64, field: &'static str) -> Result<(), Error> {
    check(v.is_finite() && v >= 0.0, field)
}

fn valid_queue_item(q: &QueueItem) -> bool {
    is_item(&q.item)
        && one_of(&q.state, STATES)
        && q.depends_on.iter().all(|d| is_item(d))
        && (q.verdict.is_empty() || one_of(&q.verdict, VERDICT_RESULTS))
}

// ---------- the tower ----------

#[derive(Debug, Clone)]
struct ActiveRun {
    item: String,
    rig: String,
    harness: String,
    model: String,
}

#[derive(Debug, Clone)]
struct Progress {
    turns: u64,
    tool_calls: u64,
    tokens: BTreeMap<String, u64>,
}

/// The state one host shows, and the writer of its two status files.
#[derive(Debug)]
pub struct Tower {
    dir: PathBuf,
    host: String,
    now: u64,
    last_change: u64,
    line_stopped: bool,
    /// item -> (kind, state)
    items: BTreeMap<String, (&'static str, String)>,
    stages: BTreeMap<(String, String), f64>,
    run: Option<ActiveRun>,
    progress: Option<Progress>,
    rig_parts: BTreeMap<(String, String), u64>,
    rig_cost: BTreeMap<(String, String), f64>,
    rig_wrong: BTreeMap<String, u64>,
    key_spend: BTreeMap<String, f64>,
    key_budget: BTreeMap<String, f64>,
    month_spend: Option<f64>,
    month_cap: Option<f64>,
    stars: Option<u64>,
    /// job -> (outcome, unix time of the run)
    jobs: BTreeMap<String, (String, u64)>,
    queue: Vec<QueueItem>,
    events: VecDeque<String>,
}

impl Tower {
    /// Opens the tower for `host` (`dev` or `hasami`), creates `dir` if it is missing and
    /// writes both files.
    pub fn new(dir: &Path, host: &str) -> Result<Tower, Error> {
        check(one_of(host, HOSTS), "host")?;
        fs::create_dir_all(dir)?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let t = Tower {
            dir: dir.to_path_buf(),
            host: host.to_string(),
            now,
            last_change: now,
            line_stopped: false,
            items: BTreeMap::new(),
            stages: BTreeMap::new(),
            run: None,
            progress: None,
            rig_parts: BTreeMap::new(),
            rig_cost: BTreeMap::new(),
            rig_wrong: BTreeMap::new(),
            key_spend: BTreeMap::new(),
            key_budget: BTreeMap::new(),
            month_spend: None,
            month_cap: None,
            stars: None,
            jobs: BTreeMap::new(),
            queue: Vec::new(),
            events: VecDeque::new(),
        };
        t.write()?;
        Ok(t)
    }

    /// The status directory.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Sets the clock that the next change of state is stamped with.
    pub fn set_now(&mut self, unix: u64) {
        self.now = unix;
    }

    /// Records a change of state: stamps it and rewrites both files.
    fn changed(&mut self) -> Result<(), Error> {
        self.last_change = self.now;
        self.write()
    }

    /// `af_line_stopped{host}`: whether a `STOP` file holds the line.
    pub fn set_line_stopped(&mut self, stopped: bool) -> Result<(), Error> {
        self.line_stopped = stopped;
        self.changed()
    }

    /// `af_item_state{kind, item, state}`; a later state for the item replaces the earlier one.
    pub fn set_item_state(&mut self, kind: &str, item: &str, state: &str) -> Result<(), Error> {
        let k = kind_of(item).ok_or(Error::Invalid("item"))?;
        check(one_of(kind, KINDS) && kind == k, "kind")?;
        check(one_of(state, STATES), "state")?;
        self.items.insert(item.to_string(), (k, state.to_string()));
        self.changed()
    }

    /// `af_stage_seconds{item, stage}`.
    pub fn set_stage_seconds(&mut self, item: &str, stage: &str, seconds: f64) -> Result<(), Error> {
        check(is_item(item), "item")?;
        check(one_of(stage, STAGES), "stage")?;
        amount(seconds, "seconds")?;
        self.stages.insert((item.to_string(), stage.to_string()), seconds);
        self.changed()
    }

    /// `af_run_active{item, rig, harness, model}`: the run in progress.
    pub fn set_run_active(&mut self, item: &str, rig: &str, harness: &str, model: &str) -> Result<(), Error> {
        check(is_item(item), "item")?;
        check(is_rig_label(rig), "rig")?;
        check(is_tool_id(harness), "harness")?;
        check(is_tool_id(model), "model")?;
        self.run = Some(ActiveRun {
            item: item.to_string(),
            rig: rig.to_string(),
            harness: harness.to_string(),
            model: model.to_string(),
        });
        self.progress = None;
        self.changed()
    }

    /// `af_run_turns`, `af_run_tool_calls` and `af_run_tokens{type}` for the run in progress.
    pub fn set_run_progress(&mut self, turns: u64, tool_calls: u64, tokens: &[(&str, u64)]) -> Result<(), Error> {
        check(tokens.iter().all(|(t, _)| one_of(t, TOKEN_TYPES)), "token type")?;
        let tokens = tokens.iter().map(|(t, n)| (t.to_string(), *n)).collect();
        self.progress = Some(Progress { turns, tool_calls, tokens });
        self.changed()
    }

    /// Removes the run in progress and its counters.
    pub fn clear_run(&mut self) -> Result<(), Error> {
        self.run = None;
        self.progress = None;
        self.changed()
    }

    /// `af_rig_parts{rig, result}`.
    pub fn set_rig_parts(&mut self, rig: &str, result: &str, count: u64) -> Result<(), Error> {
        check(is_rig_label(rig), "rig")?;
        check(one_of(result, PART_RESULTS), "result")?;
        self.rig_parts.insert((rig.to_string(), result.to_string()), count);
        self.changed()
    }

    /// `af_rig_cost_usd{rig, item}`.
    pub fn set_rig_cost(&mut self, rig: &str, item: &str, usd: f64) -> Result<(), Error> {
        check(is_rig_label(rig), "rig")?;
        check(is_item(item), "item")?;
        amount(usd, "usd")?;
        self.rig_cost.insert((rig.to_string(), item.to_string()), usd);
        self.changed()
    }

    /// `af_rig_wrong_submissions{rig}`.
    pub fn set_rig_wrong_submissions(&mut self, rig: &str, count: u64) -> Result<(), Error> {
        check(is_rig_label(rig), "rig")?;
        self.rig_wrong.insert(rig.to_string(), count);
        self.changed()
    }

    /// `af_key_spend_usd{key}`, where the key is named by its rig.
    pub fn set_key_spend(&mut self, key: &str, usd: f64) -> Result<(), Error> {
        check(is_rig_label(key), "key")?;
        amount(usd, "usd")?;
        self.key_spend.insert(key.to_string(), usd);
        self.changed()
    }

    /// `af_key_budget_usd{key}`, where the key is named by its rig.
    pub fn set_key_budget(&mut self, key: &str, usd: f64) -> Result<(), Error> {
        check(is_rig_label(key), "key")?;
        amount(usd, "usd")?;
        self.key_budget.insert(key.to_string(), usd);
        self.changed()
    }

    /// `af_month_spend_usd`.
    pub fn set_month_spend(&mut self, usd: f64) -> Result<(), Error> {
        amount(usd, "usd")?;
        self.month_spend = Some(usd);
        self.changed()
    }

    /// `af_month_cap_usd`.
    pub fn set_month_cap(&mut self, usd: f64) -> Result<(), Error> {
        amount(usd, "usd")?;
        self.month_cap = Some(usd);
        self.changed()
    }

    /// `af_stars`.
    pub fn set_stars(&mut self, stars: u64) -> Result<(), Error> {
        self.stars = Some(stars);
        self.changed()
    }

    /// `af_job_last_run{job, outcome}`, valued at the clock: when the job last ran, and how
    /// it ended. A later run replaces the earlier one.
    pub fn set_job_last_run(&mut self, job: &str, outcome: &str) -> Result<(), Error> {
        check(is_rig_label(job), "job")?;
        check(one_of(outcome, JOB_OUTCOMES), "outcome")?;
        self.jobs.insert(job.to_string(), (outcome.to_string(), self.now));
        self.changed()
    }

    /// Replaces the queue in `status.json`. Items that fail a pattern are dropped and the rest
    /// are written; the result is `Err` if any was dropped.
    pub fn set_queue(&mut self, queue: &[QueueItem]) -> Result<(), Error> {
        let valid: Vec<QueueItem> = queue.iter().filter(|q| valid_queue_item(q)).cloned().collect();
        let dropped = valid.len() != queue.len();
        self.queue = valid;
        self.changed()?;
        check(!dropped, "queue item")
    }

    fn push_event(&mut self, event: String) -> Result<(), Error> {
        self.events.push_back(event);
        while self.events.len() > MAX_EVENTS {
            self.events.pop_front();
        }
        self.changed()
    }

    /// The event `B-07 attempt 1: green`.
    pub fn event_attempt(&mut self, item: &str, attempt: u32, outcome: &str) -> Result<(), Error> {
        check(is_build_id(item), "item")?;
        check(one_of(outcome, ATTEMPT_OUTCOMES), "outcome")?;
        self.push_event(format!("{item} attempt {attempt}: {outcome}"))
    }

    /// The event `day 5 part 1: rig-a passed the suite`.
    pub fn event_passed_suite(&mut self, day: u8, part: u8, rig: &str) -> Result<(), Error> {
        check((1..=LAST_DAY).contains(&day), "day")?;
        check(matches!(part, 1 | 2), "part")?;
        check(is_rig_label(rig), "rig")?;
        self.push_event(format!("day {day} part {part}: {rig} passed the suite"))
    }

    // ---------- rendering ----------

    /// The `metrics` file, in Prometheus's text format.
    pub fn render_metrics(&self) -> String {
        let mut m = Metrics::default();
        let host = [("host", self.host.as_str())];
        m.family("af_line_stopped", "1 while a STOP file holds the line.");
        m.sample("af_line_stopped", &host, if self.line_stopped { 1.0 } else { 0.0 });
        m.family("af_last_change_seconds", "Unix time of the last change of state.");
        m.sample("af_last_change_seconds", &host, self.last_change as f64);

        m.family("af_item_state", "1 for the state each item is in.");
        for (item, (kind, state)) in &self.items {
            m.sample("af_item_state", &[("kind", kind), ("item", item), ("state", state)], 1.0);
        }
        m.family("af_stage_seconds", "Seconds an item spent in a stage.");
        for ((item, stage), s) in &self.stages {
            m.sample("af_stage_seconds", &[("item", item), ("stage", stage)], *s);
        }

        m.family("af_run_active", "1 for the run in progress.");
        if let Some(r) = &self.run {
            let labels = [("item", r.item.as_str()), ("rig", &r.rig), ("harness", &r.harness), ("model", &r.model)];
            m.sample("af_run_active", &labels, 1.0);
        }
        m.family("af_run_turns", "Turns of the run in progress.");
        m.family("af_run_tool_calls", "Tool calls of the run in progress.");
        m.family("af_run_tokens", "Tokens of the run in progress, by type.");
        if let Some(p) = &self.progress {
            m.sample("af_run_turns", &[], p.turns as f64);
            m.sample("af_run_tool_calls", &[], p.tool_calls as f64);
            for (t, n) in &p.tokens {
                m.sample("af_run_tokens", &[("type", t)], *n as f64);
            }
        }

        m.family("af_rig_parts", "Parts per rig, by result.");
        for ((rig, result), n) in &self.rig_parts {
            m.sample("af_rig_parts", &[("rig", rig), ("result", result)], *n as f64);
        }
        m.family("af_rig_cost_usd", "Cost per rig and item, at list price.");
        for ((rig, item), usd) in &self.rig_cost {
            m.sample("af_rig_cost_usd", &[("rig", rig), ("item", item)], *usd);
        }
        m.family("af_rig_wrong_submissions", "Wrong submissions per rig.");
        for (rig, n) in &self.rig_wrong {
            m.sample("af_rig_wrong_submissions", &[("rig", rig)], *n as f64);
        }

        m.family("af_key_spend_usd", "Spend per proxy key.");
        for (key, usd) in &self.key_spend {
            m.sample("af_key_spend_usd", &[("key", key)], *usd);
        }
        m.family("af_key_budget_usd", "Budget per proxy key.");
        for (key, usd) in &self.key_budget {
            m.sample("af_key_budget_usd", &[("key", key)], *usd);
        }
        m.family("af_month_spend_usd", "Spend this calendar month.");
        if let Some(v) = self.month_spend {
            m.sample("af_month_spend_usd", &[], v);
        }
        m.family("af_month_cap_usd", "The month's spend cap.");
        if let Some(v) = self.month_cap {
            m.sample("af_month_cap_usd", &[], v);
        }
        m.family("af_stars", "Stars earned.");
        if let Some(v) = self.stars {
            m.sample("af_stars", &[], v as f64);
        }
        m.family("af_job_last_run", "Unix time of each job's last run, by outcome.");
        for (job, (outcome, at)) in &self.jobs {
            m.sample("af_job_last_run", &[("job", job), ("outcome", outcome)], *at as f64);
        }
        m.0
    }

    /// The `status.json` file: the host, the queue and the last events, oldest first.
    pub fn render_status(&self) -> String {
        let queue: Vec<Value> = self
            .queue
            .iter()
            .map(|q| {
                json!({
                    "item": q.item,
                    "state": q.state,
                    "depends_on": q.depends_on,
                    "attempt": q.attempt,
                    "verdict": q.verdict,
                })
            })
            .collect();
        let events: Vec<&String> = self.events.iter().collect();
        let mut text = serde_json::to_string_pretty(&json!({
            "host": self.host,
            "queue": queue,
            "events": events,
        }))
        .unwrap_or_else(|_| "{}".to_string());
        text.push('\n');
        text
    }

    /// Rewrites both files, each through a temporary file and a rename.
    fn write(&self) -> Result<(), Error> {
        write_atomic(&self.dir, "metrics", self.render_metrics().as_bytes())?;
        write_atomic(&self.dir, "status.json", self.render_status().as_bytes())?;
        Ok(())
    }
}

/// Writes `name` in `dir` by writing a temporary file beside it and renaming it into place,
/// which is atomic on one file system.
fn write_atomic(dir: &Path, name: &str, bytes: &[u8]) -> Result<(), Error> {
    let tmp = dir.join(format!(".{name}.tmp-{}", std::process::id()));
    let result = (|| {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        fs::rename(&tmp, dir.join(name))
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result.map_err(Error::from)
}

/// A Prometheus text-format builder.
#[derive(Default)]
struct Metrics(String);

impl Metrics {
    fn family(&mut self, name: &str, help: &str) {
        let _ = writeln!(self.0, "# HELP {name} {help}");
        let _ = writeln!(self.0, "# TYPE {name} gauge");
    }

    fn sample(&mut self, name: &str, labels: &[(&str, &str)], value: f64) {
        self.0.push_str(name);
        if !labels.is_empty() {
            self.0.push('{');
            for (i, (k, v)) in labels.iter().enumerate() {
                if i > 0 {
                    self.0.push(',');
                }
                let _ = write!(self.0, "{k}=\"{}\"", escape(v));
            }
            self.0.push('}');
        }
        let _ = writeln!(self.0, " {value}");
    }
}

/// Escapes a label value. Validated values never need it; it is the second line of defence.
fn escape(v: &str) -> String {
    v.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn part_items_follow_their_pattern() {
        for ok in ["day-01-part-1", "day-25-part-2", "day-05-part-1"] {
            assert!(is_part_item(ok), "{ok}");
        }
        for bad in ["day-00-part-1", "day-26-part-1", "day-5-part-1", "day-05-part-3", "day-05-part-10", "B-07"] {
            assert!(!is_part_item(bad), "{bad}");
        }
    }

    #[test]
    fn rig_labels_refuse_key_shaped_values() {
        assert!(is_rig_label("rig-a"));
        assert!(is_rig_label("intake"));
        assert!(!is_rig_label("sk-live-abc"));
        assert!(!is_rig_label("Rig A"));
    }

    #[test]
    fn tool_ids_allow_model_punctuation_only() {
        assert!(is_tool_id("claude-opus-5-5"));
        assert!(is_tool_id("qwen3.8-flash-next"));
        assert!(is_tool_id("ollama/qwen3:30b"));
        assert!(!is_tool_id("claude code"));
        assert!(!is_tool_id("-x"));
        assert!(!is_tool_id("a\nb"));
    }

    #[test]
    fn escape_covers_the_three_specials() {
        assert_eq!(escape("a\"b\\c\nd"), "a\\\"b\\\\c\\nd");
    }

    #[test]
    fn errors_never_carry_the_value() {
        let d = std::env::temp_dir().join(format!("ct-unit-{}", std::process::id()));
        let mut t = Tower::new(&d, "dev").unwrap();
        let e = t.set_rig_parts("secret value", "accepted", 1).unwrap_err();
        assert!(!format!("{e} {e:?}").contains("secret"));
        let _ = fs::remove_dir_all(&d);
    }
}
