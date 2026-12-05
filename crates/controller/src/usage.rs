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
    /// Claude Code's and pi's streams do not report reasoning tokens apart, so for them this is
    /// 0; Codex's `reasoning_output_tokens`, part of its output tokens.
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

/// Sums a recorded stream's usage by type. `harness` is `claude-code` or
/// `pi`; any other harness is an error.
///
/// Claude Code: the last `usage` of each assistant message id, since the
/// stream repeats a message's usage on each of its content blocks. pi: the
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
        "pi" => {
            for e in events {
                if e.get("type").and_then(Value::as_str) != Some("message_end") {
                    continue;
                }
                let Some(m) = e.get("message") else { continue };
                if m.get("role").and_then(Value::as_str) != Some("assistant") {
                    continue;
                }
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
fn usage_of(harness: &str, stream: &str) -> Result<(Usage, Usage), Error> {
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
    pub harness_version: String,
    pub controller_version: String,
    pub language: String,
    /// `puzzle` or `build`.
    pub issue_kind: String,
    pub issue_id: String,
    /// `solver` or `validator`.
    pub role: String,
    /// RFC 3339 in UTC, ending in `Z`.
    pub started_at: String,
    /// RFC 3339 in UTC, ending in `Z`.
    pub ended_at: String,
    /// `live`, `backfill` or `dry-run`.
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
    let (usage, priced) = usage_of(&rig.harness, stream)?;
    let cost_usd = prices.cost(&rig.model, &priced)?;
    let counters = Counters::from_stream(stream);
    let start = parse_utc(&ctx.started_at)?;
    let end = parse_utc(&ctx.ended_at)?;
    if end < start {
        return Err(Error::Usage(format!("the run ends at {} before it starts at {}", ctx.ended_at, ctx.started_at)));
    }
    let row = RunRecord {
        rig: rig.name.clone(),
        harness: rig.harness.clone(),
        harness_version: ctx.harness_version.clone(),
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
        model_seconds: 0.0,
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
        mode: ctx.mode.clone(),
    };
    RunRecord::from_jsonl(&row.to_jsonl()).map_err(|e| Error::Usage(format!("the row would not read back: {e}")))?;
    Ok(row)
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn a_duplicate_or_nameless_entry_is_an_error() {
        assert!(Prices::from_litellm_yaml("model_list:\n  - model_name: a\n  - model_name: a\n").is_err());
        assert!(Prices::from_litellm_yaml("model_list:\n  - litellm_params:\n      model: x\n").is_err());
        assert!(Prices::from_litellm_yaml("model_list:\n  - model_name: a\n    model_info:\n      input_cost_per_token: -1\n").is_err());
    }
}
