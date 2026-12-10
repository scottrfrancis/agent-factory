//! A run's record row from its own event stream (docs/plan.md#record).
//!
//! The controller sums the stream's usage into tokens by type, in the format
//! of the run's harness, and prices it with the per-token prices in
//! `config/litellm.yaml` for the run's model. Each harness's own cost figure
//! is ignored, so a run's cost never depends on the harness's price table or
//! on which other runs shared its proxy key. A model listed without prices (a
//! local model) costs nothing; a model not listed is an error, never a guess.

use std::collections::{BTreeMap, HashMap};

use factory_core::{Rig, RunRecord};
use serde_json::Value;

use crate::error::Error;
use crate::stream::Counters;

/// The controller's name in every run record row.
pub const CONTROLLER: &str = "factory-controller";

/// Tokens by type for one run.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Usage {
    pub input: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub output: u64,
    /// Claude Code's `output_tokens_details.reasoning_tokens` on its `result` event; Codex's
    /// `reasoning_output_tokens`. Both are part of the output tokens. pi's stream does not
    /// report them apart, so for pi this is 0.
    pub reasoning: u64,
}

impl Usage {
    fn add(&mut self, other: &Usage) {
        self.input += other.input;
        self.cache_read += other.cache_read;
        self.cache_write += other.cache_write;
        self.output += other.output;
        self.reasoning += other.reasoning;
    }
}

fn field(usage: &Value, key: &str) -> u64 {
    usage.get(key).and_then(Value::as_u64).unwrap_or(0)
}

/// Sums a recorded stream's usage by type. `harness` is `claude-code`, `pi`
/// or `omp`, a fork of pi with pi's events; any other harness is an error.
///
/// Claude Code: the `usage` of the last `result` event that carries one, with
/// thinking tokens from its `output_tokens_details.reasoning_tokens` (B-46).
/// Each `assistant` event repeats the usage from the start of its message, so
/// those undercount output; only a stream with no such `result` event falls
/// back to the last `usage` of each assistant message id. pi and omp: the
/// `usage` of each assistant `message_end`; `turn_end` repeats it and is not
/// counted.
pub fn summarize_stream(harness: &str, text: &str) -> Result<Usage, Error> {
    let events = text
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l.trim()).ok())
        .filter(Value::is_object);
    let mut total = Usage::default();
    match harness {
        "claude-code" => {
            let events: Vec<Value> = events.collect();
            let result = events
                .iter()
                .filter(|e| e.get("type").and_then(Value::as_str) == Some("result"))
                .filter_map(|e| e.get("usage").filter(|u| u.is_object()))
                .last();
            if let Some(u) = result {
                return Ok(Usage {
                    input: field(u, "input_tokens"),
                    cache_read: field(u, "cache_read_input_tokens"),
                    cache_write: field(u, "cache_creation_input_tokens"),
                    output: field(u, "output_tokens"),
                    reasoning: u.get("output_tokens_details").map_or(0, |d| field(d, "reasoning_tokens")),
                });
            }
            let mut by_id: HashMap<String, Usage> = HashMap::new();
            for e in events {
                if e.get("type").and_then(Value::as_str) != Some("assistant") {
                    continue;
                }
                let Some(m) = e.get("message") else { continue };
                let Some(u) = m.get("usage") else { continue };
                let usage = Usage {
                    input: field(u, "input_tokens"),
                    cache_read: field(u, "cache_read_input_tokens"),
                    cache_write: field(u, "cache_creation_input_tokens"),
                    output: field(u, "output_tokens"),
                    reasoning: 0,
                };
                match m.get("id").and_then(Value::as_str) {
                    Some(id) => {
                        by_id.insert(id.to_string(), usage);
                    }
                    None => total.add(&usage),
                }
            }
            for u in by_id.values() {
                total.add(u);
            }
        }
        "pi" | "omp" => {
            for m in assistant_messages(events) {
                let Some(u) = m.get("usage") else { continue };
                total.add(&Usage {
                    input: field(u, "input"),
                    cache_read: field(u, "cacheRead"),
                    cache_write: field(u, "cacheWrite"),
                    output: field(u, "output"),
                    reasoning: 0,
                });
            }
        }
        other => return Err(Error::UnknownHarness(other.to_string())),
    }
    Ok(total)
}

/// The assistant messages of a stream in pi's format (pi's and omp's): the `message` of
/// each `message_end` event whose `role` is `assistant`.
fn assistant_messages(events: impl Iterator<Item = Value>) -> impl Iterator<Item = Value> {
    events
        .filter(|e| e.get("type").and_then(Value::as_str) == Some("message_end"))
        .filter_map(|mut e| e.get_mut("message").map(Value::take))
        .filter(|m| m.get("role").and_then(Value::as_str) == Some("assistant"))
}

/// The milliseconds under `key` of each assistant message of an omp stream that reports a
/// figure that is not negative, in order.
fn message_ms<'a>(stream: &'a str, key: &'a str) -> impl Iterator<Item = f64> + 'a {
    let events = stream.lines().filter_map(|l| serde_json::from_str::<Value>(l.trim()).ok());
    assistant_messages(events).filter_map(move |m| m.get(key).and_then(Value::as_f64)).filter(|ms| *ms >= 0.0)
}

/// Sums a recorded Codex stream's usage by type: each `turn.completed`'s `input_tokens`,
/// `cached_input_tokens` (as `cache_read`), `output_tokens` and `reasoning_output_tokens`.
/// As in OpenAI's Responses API, the input holds the cached input and the output holds the
/// reasoning; Codex reports no cache writes.
pub fn summarize_codex_stream(text: &str) -> Result<Usage, Error> {
    let mut total = Usage::default();
    for e in text.lines().filter_map(|l| serde_json::from_str::<Value>(l.trim()).ok()) {
        if e.get("type").and_then(Value::as_str) != Some("turn.completed") {
            continue;
        }
        let Some(u) = e.get("usage") else { continue };
        total.add(&Usage {
            input: field(u, "input_tokens"),
            cache_read: field(u, "cached_input_tokens"),
            cache_write: 0,
            output: field(u, "output_tokens"),
            reasoning: field(u, "reasoning_output_tokens"),
        });
    }
    Ok(total)
}

/// A run's usage by type and the usage it is priced on: for Codex, whose input holds its
/// cached input, the cached tokens are priced once, at the cache-read price.
pub fn usage_of(harness: &str, stream: &str) -> Result<(Usage, Usage), Error> {
    if harness == "codex" {
        let u = summarize_codex_stream(stream)?;
        let priced = Usage { input: u.input.saturating_sub(u.cache_read), reasoning: 0, ..u.clone() };
        Ok((u, priced))
    } else {
        let u = summarize_stream(harness, stream)?;
        Ok((u.clone(), u))
    }
}

/// One model's per-token prices in US dollars. A price the config leaves out is 0.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ModelPrices {
    pub input: f64,
    pub output: f64,
    pub cache_read: f64,
    pub cache_write: f64,
}

/// Every model in the proxy config, with its prices.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Prices {
    pub models: BTreeMap<String, ModelPrices>,
}

/// A line without its comment, or `None` for a blank or comment-only line.
fn strip_comment(line: &str) -> Option<&str> {
    let mut cut = line.len();
    let bytes = line.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'#' && (i == 0 || bytes[i - 1].is_ascii_whitespace()) {
            cut = i;
            break;
        }
    }
    let s = line[..cut].trim_end();
    if s.trim().is_empty() { None } else { Some(s) }
}

fn unquote(v: &str) -> &str {
    let v = v.trim();
    for q in ['"', '\''] {
        if let Some(inner) = v.strip_prefix(q).and_then(|r| r.strip_suffix(q)) {
            return inner;
        }
    }
    v
}

impl Prices {
    /// Reads the `model_list` of a LiteLLM config: each entry's `model_name`
    /// and the per-token prices under its `model_info`. The reader handles
    /// the block style the config uses (no YAML crate is in the dependency
    /// set). An entry without a `model_name`, a name listed twice or a price
    /// that is not a non-negative number is an error.
    pub fn from_litellm_yaml(text: &str) -> Result<Prices, Error> {
        let bad = |n: usize, why: &str| Error::Usage(format!("litellm config line {n}: {why}"));
        let mut prices = Prices::default();
        let mut in_list = false;
        // The entry being read: its name, prices and the line it started on.
        let mut entry: Option<(Option<String>, ModelPrices, usize)> = None;
        // The indent of the entry's keys, and the open nested key with its indent.
        let mut key_indent = 0usize;
        let mut section: Option<(String, usize)> = None;

        let finish = |entry: Option<(Option<String>, ModelPrices, usize)>, prices: &mut Prices| {
            let Some((name, p, start)) = entry else { return Ok(()) };
            let name = name.ok_or_else(|| bad(start, "a model_list entry has no model_name"))?;
            if prices.models.insert(name.clone(), p).is_some() {
                return Err(bad(start, &format!("model {name:?} is listed twice")));
            }
            Ok(())
        };

        for (i, raw) in text.lines().enumerate() {
            let n = i + 1;
            let Some(line) = strip_comment(raw) else { continue };
            let indent = line.len() - line.trim_start().len();
            let mut body = line.trim_start();
            if indent == 0 {
                finish(entry.take(), &mut prices)?;
                in_list = body.trim_end() == "model_list:";
                continue;
            }
            if !in_list {
                continue;
            }
            if let Some(rest) = body.strip_prefix("- ").or_else(|| (body == "-").then_some("")) {
                finish(entry.take(), &mut prices)?;
                entry = Some((None, ModelPrices::default(), n));
                key_indent = indent + 2 + (rest.len() - rest.trim_start().len());
                section = None;
                body = rest.trim_start();
                if body.is_empty() {
                    continue;
                }
            } else if entry.is_none() {
                return Err(bad(n, "model_list holds something other than a list of entries"));
            }
            let this_indent = if body.len() == line.trim_start().len() { indent } else { key_indent };
            let Some((key, value)) = body.split_once(':') else {
                return Err(bad(n, "a line without a key"));
            };
            let key = key.trim();
            let value = unquote(value);
            if let Some((_, s_indent)) = &section
                && this_indent <= *s_indent
            {
                section = None;
            }
            let Some((name, p, _)) = entry.as_mut() else { unreachable!() };
            if value.is_empty() {
                if this_indent == key_indent {
                    section = Some((key.to_string(), this_indent));
                }
                continue;
            }
            match &section {
                None if this_indent == key_indent && key == "model_name" => *name = Some(value.to_string()),
                Some((s, _)) if s == "model_info" => {
                    let slot = match key {
                        "input_cost_per_token" => &mut p.input,
                        "output_cost_per_token" => &mut p.output,
                        "cache_read_input_token_cost" => &mut p.cache_read,
                        "cache_creation_input_token_cost" => &mut p.cache_write,
                        _ => continue,
                    };
                    let v: f64 = value.parse().map_err(|_| bad(n, &format!("{key} {value:?} is not a number")))?;
                    if !(v.is_finite() && v >= 0.0) {
                        return Err(bad(n, &format!("{key} is negative")));
                    }
                    *slot = v;
                }
                _ => {}
            }
        }
        finish(entry.take(), &mut prices)?;
        Ok(prices)
    }

    /// The usage priced at `model`'s per-token prices. A model listed
    /// without prices costs 0.0; a model not listed is an error.
    pub fn cost(&self, model: &str, u: &Usage) -> Result<f64, Error> {
        let p = self
            .models
            .get(model)
            .ok_or_else(|| Error::Usage(format!("model {model:?} is not in the proxy config")))?;
        Ok(u.input as f64 * p.input
            + u.output as f64 * p.output
            + u.cache_read as f64 * p.cache_read
            + u.cache_write as f64 * p.cache_write)
    }
}

/// What the stream does not say about a run.
#[derive(Debug, Clone, Default)]
pub struct RunContext {
    /// The Claude Code version where the stream's init event names none. pi, omp and Codex
    /// rows ignore it and take theirs from the pass's [`HarnessVersions`].
    pub harness_version: String,
    pub controller_version: String,
    pub language: String,
    /// `puzzle` or `build`.
    pub issue_kind: String,
    pub issue_id: String,
    /// `solver`, `validator` or `explainer`.
    pub role: String,
    /// RFC 3339 in UTC, ending in `Z`.
    pub started_at: String,
    /// RFC 3339 in UTC, ending in `Z`.
    pub ended_at: String,
    /// `live`, `backfill`, `rerun` or `dry-run`; empty reads as `live`.
    pub mode: String,
}

/// Days since 1970-01-01 of a proleptic Gregorian date (Howard Hinnant's
/// `days_from_civil`).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn days_in_month(y: i64, m: i64) -> i64 {
    match m {
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Seconds since the Unix epoch of `YYYY-MM-DDTHH:MM:SS[.fff]Z`.
pub fn parse_utc(s: &str) -> Result<f64, Error> {
    let bad = || Error::Usage(format!("{s:?} is not an RFC 3339 time in UTC ending in Z"));
    let b = s.as_bytes();
    if b.len() < 20 || b[4] != b'-' || b[7] != b'-' || !matches!(b[10], b'T' | b't') || b[13] != b':' || b[16] != b':' {
        return Err(bad());
    }
    let num = |r: std::ops::Range<usize>| -> Result<i64, Error> {
        let t = &s[r];
        if t.bytes().all(|c| c.is_ascii_digit()) { t.parse().map_err(|_| bad()) } else { Err(bad()) }
    };
    let (y, mo, d, h, mi, sec) = (num(0..4)?, num(5..7)?, num(8..10)?, num(11..13)?, num(14..16)?, num(17..19)?);
    let rest = &s[19..];
    let frac = match rest.strip_suffix(['Z', 'z']) {
        Some("") => 0.0,
        Some(f) => {
            let digits = f.strip_prefix('.').ok_or_else(bad)?;
            if digits.is_empty() || !digits.bytes().all(|c| c.is_ascii_digit()) {
                return Err(bad());
            }
            format!("0.{digits}").parse::<f64>().map_err(|_| bad())?
        }
        None => return Err(bad()),
    };
    if !(1..=12).contains(&mo) || d < 1 || d > days_in_month(y, mo) || h > 23 || mi > 59 || sec > 60 {
        return Err(bad());
    }
    let days = days_from_civil(y, mo, d);
    Ok((days * 86_400 + h * 3_600 + mi * 60 + sec) as f64 + frac)
}

/// The run's record row, filled from its own event stream in its harness's
/// format and priced from the proxy config. Fields the stream does not hold
/// (model time, the answer, the verdict, build time and the rest) start at
/// zero or absent, for the controller and the gate to fill in.
pub fn run_row(rig: &Rig, prices: &Prices, ctx: &RunContext, stream: &str) -> Result<RunRecord, Error> {
    let (mut row, _, priced) = unpriced_row(rig, ctx, stream)?;
    row.cost_usd = prices.cost(&rig.model, &priced)?;
    RunRecord::from_jsonl(&row.to_jsonl()).map_err(|e| Error::Usage(format!("the row would not read back: {e}")))?;
    Ok(row)
}

/// The run's record row as [`run_row`] fills it, with a cost of 0.0 for the
/// caller to price, the usage by type, and the usage it is priced on. A
/// caller that cannot price the run (no proxy config, or a model it does not
/// list) still has every other field.
pub fn unpriced_row(rig: &Rig, ctx: &RunContext, stream: &str) -> Result<(RunRecord, Usage, Usage), Error> {
    let (usage, priced) = usage_of(&rig.harness, stream)?;
    let cost_usd = 0.0;
    let counters = Counters::from_stream(stream);
    let start = parse_utc(&ctx.started_at)?;
    let end = parse_utc(&ctx.ended_at)?;
    if end < start {
        return Err(Error::Usage(format!("the run ends at {} before it starts at {}", ctx.ended_at, ctx.started_at)));
    }
    let row = RunRecord {
        rig: rig.name.clone(),
        harness: rig.harness.clone(),
        harness_version: row_harness_version(&rig.harness, ctx),
        model: rig.model.clone(),
        provider: rig.provider.clone(),
        effort: rig.effort.clone().unwrap_or_default(),
        controller: CONTROLLER.to_string(),
        controller_version: ctx.controller_version.clone(),
        language: ctx.language.clone(),
        issue_kind: ctx.issue_kind.clone(),
        issue_id: ctx.issue_id.clone(),
        role: ctx.role.clone(),
        started_at: ctx.started_at.clone(),
        ended_at: ctx.ended_at.clone(),
        wall_seconds: end - start,
        model_seconds: model_seconds_reported(&rig.harness, stream),
        queue_wait_seconds: None,
        tokens_input: usage.input,
        tokens_cached: usage.cache_read,
        tokens_output: usage.output,
        tokens_reasoning: usage.reasoning,
        cost_usd,
        tool_calls: counters.tool_calls,
        test_runs: counters.test_runs,
        failed_builds: counters.failed_builds,
        failed_attempts: 0,
        answer: None,
        verdict: None,
        build_seconds: 0.0,
        run_seconds: 0.0,
        lines_of_code: 0,
        mode: if ctx.mode.is_empty() { "live".to_string() } else { ctx.mode.clone() },
        ..RunRecord::default()
    };
    RunRecord::from_jsonl(&row.to_jsonl()).map_err(|e| Error::Usage(format!("the row would not read back: {e}")))?;
    Ok((row, usage, priced))
}

/// The version a row starts with: the context's for Claude Code, whose stream or
/// image names it. pi's, omp's and Codex's streams carry none, so their rows start empty and
/// the pass fills them from its [`HarnessVersions`], read with `<harness> --version`
/// in the rig's image (B-46). A row whose read failed stays empty and is still written.
fn row_harness_version(harness: &str, ctx: &RunContext) -> String {
    match harness {
        "pi" | "omp" | "codex" => String::new(),
        _ => ctx.harness_version.clone(),
    }
}

/// The run's model time in seconds, from the harness's own figure where it
/// reports one: Claude Code's `duration_api_ms` on its last `result` event,
/// or the sum of omp's `duration` (milliseconds) over its assistant messages.
/// `None` when the harness reports none (pi, Codex, or a stream without the
/// figure), and `Some(0.0)` only when it reports zero.
pub fn model_seconds_reported(harness: &str, stream: &str) -> Option<f64> {
    if harness == "omp" {
        return message_ms(stream, "duration").reduce(|a, b| a + b).map(|ms| ms / 1000.0);
    }
    if harness != "claude-code" {
        return None;
    }
    stream
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l.trim()).ok())
        .filter(|e| e.get("type").and_then(Value::as_str) == Some("result"))
        .filter_map(|e| e.get("duration_api_ms").and_then(Value::as_f64))
        .filter(|ms| ms.is_finite() && *ms >= 0.0)
        .last()
        .map(|ms| ms / 1000.0)
}

/// The run's time to first token in seconds: omp's `ttft` (milliseconds) on the
/// first assistant message that carries one. `None` for any other harness, whose
/// stream reports none, and for an omp stream without one.
pub fn first_token_seconds_reported(harness: &str, stream: &str) -> Option<f64> {
    if harness != "omp" {
        return None;
    }
    message_ms(stream, "ttft").next().map(|ms| ms / 1000.0)
}

/// The harness versions for one pass (B-46): pi's, omp's and Codex's streams carry no
/// version, so the controller reads `<harness> --version` in the rig's image
/// once per harness for the pass and puts the answer in each such row. A read
/// that fails leaves the version empty and is kept in [`Self::failures`] for
/// the log; it never fails the run. The reader is a type parameter, so a
/// reader that is `Send` gives a `HarnessVersions` the seats' threads can share.
pub struct HarnessVersions<F> {
    read: F,
    /// Each harness's read: its version, or the failure message.
    cache: HashMap<String, Result<String, String>>,
    failures: Vec<String>,
}

impl<F> std::fmt::Debug for HarnessVersions<F> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HarnessVersions").field("cache", &self.cache).field("failures", &self.failures).finish()
    }
}

impl<F: FnMut(&str) -> Result<String, String>> HarnessVersions<F> {
    /// A cache over `read`, which is given a harness name and returns what its
    /// `--version` printed, or a failure message.
    pub fn new(read: F) -> HarnessVersions<F> {
        HarnessVersions { read, cache: HashMap::new(), failures: Vec::new() }
    }

    /// The harness's version, trimmed and without a leading `<harness>/` (omp
    /// prints `omp/19.1.1`), read on the first call for that harness and cached
    /// for the pass. Empty when the read failed.
    pub fn get(&mut self, harness: &str) -> String {
        if !self.cache.contains_key(harness) {
            let prefix = format!("{harness}/");
            let read = (self.read)(harness)
                .map(|v| v.trim().strip_prefix(prefix.as_str()).unwrap_or(v.trim()).to_string())
                .map_err(|e| format!("reading the {harness} version: {e}"));
            if let Err(e) = &read {
                self.failures.push(e.clone());
            }
            self.cache.insert(harness.to_string(), read);
        }
        self.cache[harness].clone().unwrap_or_default()
    }

    /// The failed reads, one message each.
    pub fn failures(&self) -> &[String] {
        &self.failures
    }

    /// The failure message of the harness's read, once it has failed, so
    /// every row the failure leaves empty can say so (B-48).
    pub fn failure(&self, harness: &str) -> Option<&str> {
        self.cache.get(harness)?.as_ref().err().map(String::as_str)
    }
}

/// The version that `<harness> --version` printed (B-48): the first non-blank
/// line of its standard output, trimmed, or of its standard error when its
/// standard output has none, since pi prints its version there. `None` when
/// neither stream has one.
pub fn version_line(stdout: &str, stderr: &str) -> Option<String> {
    let first = |s: &str| s.lines().map(str::trim).find(|l| !l.is_empty()).map(str::to_string);
    first(stdout).or_else(|| first(stderr))
}

/// The harness's version: the one its stream reports (Claude Code's init
/// event carries `claude_code_version`), or else the version the puzzle
/// image pins in its `Dockerfile` (`CLAUDE_CODE_VERSION`, `PI_VERSION`,
/// `CODEX_VERSION`), or else empty.
pub fn harness_version(harness: &str, stream: &str, dockerfile: Option<&str>) -> String {
    if harness == "claude-code"
        && let Some(v) = stream
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l.trim()).ok())
            .find_map(|e| e.get("claude_code_version").and_then(Value::as_str).map(str::to_string))
    {
        return v;
    }
    let arg = match harness {
        "claude-code" => "CLAUDE_CODE_VERSION",
        "pi" => "PI_VERSION",
        "codex" => "CODEX_VERSION",
        _ => return String::new(),
    };
    dockerfile
        .into_iter()
        .flat_map(str::lines)
        .filter_map(|l| l.trim().strip_prefix("ARG ")?.trim().strip_prefix(arg)?.strip_prefix('='))
        .map(|v| unquote(v).to_string())
        .next()
        .unwrap_or_default()
}

/// The non-blank lines of every `.rs` file under `dir`, leaving out `target`,
/// `vendor` and hidden directories. A directory that cannot be read counts 0.
pub fn lines_of_rust(dir: &std::path::Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
    let mut n = 0;
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Ok(t) = e.file_type() else { continue };
        if t.is_dir() {
            if name != "target" && name != "vendor" && !name.starts_with('.') {
                n += lines_of_rust(&e.path());
            }
        } else if t.is_file() && name.ends_with(".rs") {
            let text = std::fs::read_to_string(e.path()).unwrap_or_default();
            n += text.lines().filter(|l| !l.trim().is_empty()).count() as u64;
        }
    }
    n
}

/// Seconds since the Unix epoch as RFC 3339 in UTC with milliseconds,
/// ending in `Z`.
pub fn utc_rfc3339(secs: f64) -> String {
    let ms = (secs * 1000.0).round() as i64;
    let (s, ms) = (ms.div_euclid(1000), ms.rem_euclid(1000));
    let (days, rem) = (s.div_euclid(86_400), s.rem_euclid(86_400));
    // Howard Hinnant's `civil_from_days`.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{ms:03}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn harness_versions_with_a_send_reader_are_shared_across_threads() {
        let v = std::sync::Mutex::new(HarnessVersions::new(|h: &str| Ok::<_, String>(format!(" {h} 1.0 "))));
        std::thread::scope(|s| {
            for _ in 0..3 {
                s.spawn(|| assert_eq!(v.lock().unwrap().get("pi"), "pi 1.0"));
            }
        });
        assert!(v.lock().unwrap().failures().is_empty());
    }

    #[test]
    fn a_pi_or_codex_row_leaves_the_version_for_the_pass_and_claude_keeps_the_contexts() {
        let ctx = RunContext { harness_version: "9".into(), ..RunContext::default() };
        assert_eq!(row_harness_version("pi", &ctx), "");
        assert_eq!(row_harness_version("codex", &ctx), "");
        assert_eq!(row_harness_version("claude-code", &ctx), "9");
    }

    #[test]
    fn a_negative_figure_in_an_omp_stream_is_left_out() {
        let s = "{\"type\":\"message_end\",\"message\":{\"role\":\"assistant\",\"duration\":-500,\"ttft\":-1}}\n\
                 {\"type\":\"message_end\",\"message\":{\"role\":\"assistant\",\"duration\":1500,\"ttft\":250}}\n";
        assert_eq!(model_seconds_reported("omp", s), Some(1.5));
        assert_eq!(first_token_seconds_reported("omp", s), Some(0.25));
        let only = "{\"type\":\"message_end\",\"message\":{\"role\":\"assistant\",\"duration\":-500}}\n";
        assert_eq!(model_seconds_reported("omp", only), None);
    }

    #[test]
    fn an_omp_row_leaves_the_version_for_the_pass() {
        let ctx = RunContext { harness_version: "9".into(), ..RunContext::default() };
        assert_eq!(row_harness_version("omp", &ctx), "");
    }

    #[test]
    fn a_version_printed_after_the_harness_name_and_a_slash_is_the_version_alone() {
        let mut v = HarnessVersions::new(|h: &str| Ok::<_, String>(format!(" {h}/19.1.1\n")));
        assert_eq!(v.get("omp"), "19.1.1");
        let mut v = HarnessVersions::new(|_: &str| Ok::<_, String>("codex-cli 0.174.0".into()));
        assert_eq!(v.get("codex"), "codex-cli 0.174.0", "only the harness's own name and a slash go");
        let mut v = HarnessVersions::new(|_: &str| Ok::<_, String>("pi/2".into()));
        assert_eq!(v.get("omp"), "pi/2");
    }

    #[test]
    fn codex_cached_input_is_priced_once_at_the_cache_read_price() {
        let p = Prices::from_litellm_yaml(
            "model_list:\n  - model_name: glm-5.4\n    model_info:\n      input_cost_per_token: 2\n      output_cost_per_token: 10\n      cache_read_input_token_cost: 1\n",
        )
        .unwrap();
        let s = r#"{"type":"turn.completed","usage":{"input_tokens":100,"cached_input_tokens":40,"output_tokens":10,"reasoning_output_tokens":4}}"#;
        let (u, priced) = usage_of("codex", s).unwrap();
        assert_eq!((u.input, u.cache_read, u.output, u.reasoning), (100, 40, 10, 4));
        assert_eq!(p.cost("glm-5.4", &priced).unwrap(), 60.0 * 2.0 + 40.0 + 10.0 * 10.0);
    }

    #[test]
    fn times_parse_across_a_leap_day_and_with_fractions() {
        let a = parse_utc("2028-02-28T23:59:59Z").unwrap();
        let b = parse_utc("2028-02-29T00:00:00.5Z").unwrap();
        assert_eq!(b - a, 1.5);
        assert_eq!(parse_utc("1970-01-01T00:00:00Z").unwrap(), 0.0);
    }

    #[test]
    fn malformed_times_are_errors() {
        for bad in ["2026-12-05 05:00:00Z", "2026-12-05T05:00:00", "2026-12-05T05:00:00+01:00", "2026-02-30T00:00:00Z", "2026-12-05T05:00:00.Z", "2026-13-01T00:00:00Z"] {
            assert!(parse_utc(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn prices_outside_model_info_are_ignored_and_comments_stripped() {
        let yaml = "model_list:\n  - model_name: m # a comment\n    litellm_params:\n      input_cost_per_token: 9\n    model_info:\n      input_cost_per_token: \"0.5\"\nother:\n  - model_name: x\n";
        let p = Prices::from_litellm_yaml(yaml).unwrap();
        assert_eq!(p.models.len(), 1);
        assert_eq!(p.models["m"].input, 0.5);
    }

    #[test]
    fn model_time_is_claude_codes_api_time_and_none_where_the_harness_reports_none() {
        let s = "{\"type\":\"system\",\"subtype\":\"init\"}\n{\"type\":\"result\",\"duration_ms\":9000,\"duration_api_ms\":4200}\n";
        let row = |harness: &str, stream: &str| {
            let rig = Rig { name: "r".into(), harness: harness.into(), model: "m".into(), provider: "p".into(), effort: None };
            let ctx = RunContext {
                issue_kind: "puzzle".into(),
                role: "solver".into(),
                started_at: "2026-12-05T05:00:00Z".into(),
                ended_at: "2026-12-05T05:10:00Z".into(),
                ..RunContext::default()
            };
            unpriced_row(&rig, &ctx, stream).unwrap().0.model_seconds
        };
        assert_eq!(row("claude-code", s), Some(4.2));
        assert_eq!(row("claude-code", "{\"type\":\"result\",\"duration_api_ms\":0}\n"), Some(0.0));
        assert_eq!(row("claude-code", "{\"type\":\"result\"}\n"), None);
        assert_eq!(row("pi", "{\"type\":\"agent_end\"}\n"), None);
        assert_eq!(row("codex", "{\"type\":\"turn.completed\"}\n"), None);
    }

    #[test]
    fn the_version_is_the_first_non_blank_line_of_standard_output_or_else_of_standard_error() {
        assert_eq!(version_line(" \n codex-cli 0.174.0 \nmore\n", "noise\n").as_deref(), Some("codex-cli 0.174.0"));
        assert_eq!(version_line("\n\t\n", "\n 0.73.1\r\nsecond\n").as_deref(), Some("0.73.1"));
        assert_eq!(version_line("", "0.73.1").as_deref(), Some("0.73.1"));
        assert_eq!(version_line(" \n", "\n \n"), None);
    }

    #[test]
    fn a_failed_read_is_named_for_its_harness_on_every_call() {
        let mut v = HarnessVersions::new(|h: &str| if h == "pi" { Err("printed nothing".to_string()) } else { Ok("1.0".into()) });
        assert_eq!(v.failure("pi"), None, "nothing is read before the first call");
        for _ in 0..2 {
            assert_eq!(v.get("pi"), "");
            assert!(v.failure("pi").is_some_and(|f| f.contains("pi") && f.contains("printed nothing")), "{:?}", v.failure("pi"));
        }
        assert_eq!(v.get("codex"), "1.0");
        assert_eq!(v.failure("codex"), None);
        assert_eq!(v.failures().len(), 1, "one entry per failed read");
    }

    #[test]
    fn the_harness_version_comes_from_the_stream_or_else_the_image_pin() {
        let dockerfile = "ARG CLAUDE_CODE_VERSION=2.1.336\nARG PI_VERSION=0.73.1\nARG CODEX_VERSION=0.174.0\n";
        let init = "{\"type\":\"system\",\"subtype\":\"init\",\"claude_code_version\":\"2.1.400\"}\n";
        assert_eq!(harness_version("claude-code", init, Some(dockerfile)), "2.1.400");
        assert_eq!(harness_version("claude-code", "", Some(dockerfile)), "2.1.336");
        assert_eq!(harness_version("pi", "", Some(dockerfile)), "0.73.1");
        assert_eq!(harness_version("codex", "", Some(dockerfile)), "0.174.0");
        assert_eq!(harness_version("pi", "", None), "");
        assert_eq!(harness_version("other", "", Some(dockerfile)), "");
    }

    #[test]
    fn lines_of_code_count_non_blank_rust_lines_outside_target() {
        let dir = std::env::temp_dir().join(format!("usage-loc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("day05/src")).unwrap();
        std::fs::create_dir_all(dir.join("target/debug")).unwrap();
        std::fs::write(dir.join("day05/src/main.rs"), "fn main() {\n\n   \n\t\n    go();\n}\n").unwrap();
        std::fs::write(dir.join("day05/src/lib.rs"), "pub fn go() {}\n").unwrap();
        std::fs::write(dir.join("README.md"), "one\ntwo\n").unwrap();
        std::fs::write(dir.join("target/debug/build.rs"), "fn x() {}\n").unwrap();
        assert_eq!(lines_of_rust(&dir), 4);
        assert_eq!(lines_of_rust(&dir.join("missing")), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn times_render_as_rfc3339_in_utc_and_read_back() {
        assert_eq!(utc_rfc3339(0.0), "1970-01-01T00:00:00.000Z");
        let t = parse_utc("2028-02-29T23:59:58.250Z").unwrap();
        assert_eq!(utc_rfc3339(t), "2028-02-29T23:59:58.250Z");
        assert_eq!(parse_utc(&utc_rfc3339(1_796_446_950.5)).unwrap(), 1_796_446_950.5);
    }

    #[test]
    fn an_unpriced_row_is_the_full_row_without_its_cost() {
        let rig = Rig { name: "r".into(), harness: "pi".into(), model: "unlisted".into(), provider: "litellm".into(), effort: None };
        let ctx = RunContext {
            controller_version: "0.1.0".into(),
            language: "rust".into(),
            issue_kind: "puzzle".into(),
            issue_id: "x#1".into(),
            role: "solver".into(),
            started_at: "2026-12-05T05:00:00Z".into(),
            ended_at: "2026-12-05T05:00:03Z".into(),
            mode: "live".into(),
            ..RunContext::default()
        };
        let s = r#"{"type":"message_end","message":{"role":"assistant","usage":{"input":3,"output":4,"cacheRead":5,"cacheWrite":6}}}"#;
        let (row, usage, priced) = unpriced_row(&rig, &ctx, s).unwrap();
        assert_eq!((row.tokens_input, row.tokens_cached, row.tokens_output, row.wall_seconds), (3, 5, 4, 3.0));
        assert_eq!((usage.cache_write, priced.cache_write), (6, 6));
        assert!(run_row(&rig, &Prices::default(), &ctx, s).is_err());
    }

    #[test]
    fn a_duplicate_or_nameless_entry_is_an_error() {
        assert!(Prices::from_litellm_yaml("model_list:\n  - model_name: a\n  - model_name: a\n").is_err());
        assert!(Prices::from_litellm_yaml("model_list:\n  - litellm_params:\n      model: x\n").is_err());
        assert!(Prices::from_litellm_yaml("model_list:\n  - model_name: a\n    model_info:\n      input_cost_per_token: -1\n").is_err());
    }
}
