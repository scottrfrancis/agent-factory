//! Acceptance tests for B-26, controller side (docs/plan.md#record): pi's runs counted like
//! Claude Code's, each run priced from `config/litellm.yaml`, wall time from the run's start and
//! end, and a dry-run part's rows marked. Standard library, `factory-core` and `controller`.
//!
//! The spec names no Rust items, so these tests fix them:
//!
//! * `controller::Counters::from_stream` and `StreamReader::observe` also read pi's `--mode json`
//!   stream: `turns` counts `turn_start` events, `tool_calls` counts `tool_execution_start`
//!   events, `tokens` sums `input`, `output`, `cacheRead` and `cacheWrite` of the `usage` in each
//!   assistant `message_end` (a `turn_end` that repeats a message is not counted again).
//! * `controller::usage` (a new public module):
//!   - `Usage { input, cache_read, cache_write, output, reasoning }`, all `u64`, pub fields,
//!     `Debug + Clone + Default + PartialEq`.
//!   - `summarize_stream(harness: &str, text: &str) -> Result<Usage, E>` for harness
//!     `"claude-code"` or `"pi"` (anything else is an `Err`). Claude Code: the last `usage` per
//!     assistant message id, from `input_tokens`, `cache_read_input_tokens`,
//!     `cache_creation_input_tokens`, `output_tokens`. pi: assistant `message_end` usage from
//!     `input`, `cacheRead`, `cacheWrite`, `output`. No reasoning count is in either stream: 0.
//!   - `Prices::from_litellm_yaml(text: &str) -> Result<Prices, E>` reads each `model_list` entry's
//!     `model_name` and its `model_info` per-token prices (`input_cost_per_token`,
//!     `output_cost_per_token`, `cache_read_input_token_cost`, `cache_creation_input_token_cost`;
//!     a missing price is 0). No YAML crate is allowed, so the reader is the implementation's.
//!   - `Prices::cost(&self, model: &str, u: &Usage) -> Result<f64, E>`: the usage times the
//!     model's prices. A model listed without prices (a local model) costs 0.0. A model not
//!     listed is an `Err`, never a guess.
//!   - `RunContext { harness_version, controller_version, language, issue_kind, issue_id, role,
//!     started_at, ended_at, mode }`, all `String`, pub fields, `Debug + Clone + Default`.
//!   - `run_row(rig: &factory_core::Rig, prices: &Prices, ctx: &RunContext, stream: &str)
//!     -> Result<factory_core::RunRecord, E>`: rig, harness, model, provider and effort from the
//!     rig, `tokens_input` = input, `tokens_cached` = cache_read, `tokens_output` = output,
//!     `cost_usd` from `Prices` (the stream's own cost figure is ignored), `tool_calls` from the
//!     counters, `mode` = `ctx.mode`, `wall_seconds` = `ended_at` minus `started_at` (RFC 3339 with
//!     `Z`), and an `Err` when the end is before the start. The row passes `RunRecord::from_jsonl`.
//! * `E` implements `Debug`.

use controller::usage::{Prices, RunContext, Usage, run_row, summarize_stream};
use controller::{Counters, StreamReader};
use factory_core::{RunRecord, Rig};

const PI: &str = r#"{"type":"agent_start"}
{"type":"turn_start"}
{"type":"message_end","message":{"role":"user","content":[{"type":"text","text":"solve it"}]}}
{"type":"message_end","message":{"role":"assistant","content":[],"usage":{"input":1000,"output":500,"cacheRead":2000,"cacheWrite":100,"totalTokens":3600,"cost":{"input":9,"output":9,"cacheRead":9,"cacheWrite":9,"total":99.0}}}}
{"type":"tool_execution_start","toolCallId":"c1","toolName":"bash","args":{"command":"ls"}}
{"type":"tool_execution_end","toolCallId":"c1","toolName":"bash","isError":false}
{"type":"tool_execution_start","toolCallId":"c2","toolName":"read","args":{"path":"a"}}
{"type":"tool_execution_end","toolCallId":"c2","toolName":"read","isError":false}
{"type":"turn_end","message":{"role":"assistant","usage":{"input":1000,"output":500,"cacheRead":2000,"cacheWrite":100,"totalTokens":3600}}}
{"type":"turn_start"}
{"type":"message_end","message":{"role":"assistant","content":[],"usage":{"input":200,"output":100,"cacheRead":3000,"cacheWrite":0,"totalTokens":3300,"cost":{"total":99.0}}}}
{"type":"tool_execution_start","toolCallId":"c3","toolName":"bash","args":{"command":"cargo test"}}
{"type":"tool_execution_end","toolCallId":"c3","toolName":"bash","isError":false}
{"type":"turn_end","message":{"role":"assistant","usage":{"input":200,"output":100,"cacheRead":3000,"cacheWrite":0,"totalTokens":3300}}}
{"type":"agent_end"}
"#;

const CLAUDE: &str = r#"{"type":"system","subtype":"init"}
{"type":"assistant","message":{"id":"m1","content":[{"type":"text","text":"ok"}],"usage":{"input_tokens":1000,"cache_creation_input_tokens":100,"cache_read_input_tokens":2000,"output_tokens":500}}}
{"type":"assistant","message":{"id":"m1","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls"}},{"type":"tool_use","id":"t2","name":"Read","input":{"file_path":"a"}}],"usage":{"input_tokens":1000,"cache_creation_input_tokens":100,"cache_read_input_tokens":2000,"output_tokens":500}}}
{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"x"}]}}
{"type":"assistant","message":{"id":"m2","content":[{"type":"tool_use","id":"t3","name":"Bash","input":{"command":"cargo test"}}],"usage":{"input_tokens":200,"cache_creation_input_tokens":0,"cache_read_input_tokens":3000,"output_tokens":100}}}
{"type":"result","subtype":"success","total_cost_usd":99.0}
"#;

const YAML: &str = "model_list:
  - model_name: claude-opus-5-5
    litellm_params:
      model: anthropic/claude-opus-5-5
    model_info:
      input_cost_per_token: 0.000004
      output_cost_per_token: 0.00002
      cache_read_input_token_cost: 0.0000002
      cache_creation_input_token_cost: 0.000005

  - model_name: claude-haiku-5-5
    litellm_params:
      model: anthropic/claude-haiku-5-5
    model_info:
      input_cost_per_token: 0.0000001
      output_cost_per_token: 0.0000005

  # Local models carry no prices.
  - model_name: coder
    litellm_params:
      model: openai/coder

litellm_settings:
  drop_params: true
";

fn usage() -> Usage {
    Usage { input: 1200, cache_read: 5000, cache_write: 100, output: 600, reasoning: 0 }
}

fn rig(name: &str, harness: &str, model: &str, provider: &str) -> Rig {
    Rig {
        name: name.into(),
        harness: harness.into(),
        model: model.into(),
        provider: provider.into(),
        effort: Some("high".into()),
    }
}

fn ctx(mode: &str) -> RunContext {
    RunContext {
        harness_version: "1.0.0".into(),
        controller_version: "0.1.0".into(),
        language: "rust".into(),
        issue_kind: "puzzle".into(),
        issue_id: "day-05".into(),
        role: "solver".into(),
        started_at: "2026-12-05T05:00:00Z".into(),
        ended_at: "2026-12-05T05:12:34Z".into(),
        mode: mode.into(),
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

// 1200*4e-6 + 600*2e-5 + 5000*2e-7 + 100*5e-6
const OPUS_COST: f64 = 0.0048 + 0.012 + 0.001 + 0.0005;

#[test]
fn a_pi_stream_is_counted_for_turns_tool_calls_and_tokens() {
    let c = Counters::from_stream(PI);
    assert_eq!(c.turns, 2);
    assert_eq!(c.tool_calls, 3);
    assert_eq!(c.tokens, 3600 + 3300);
}

#[test]
fn a_pi_stream_read_line_by_line_matches_the_whole_stream() {
    let mut r = StreamReader::default();
    for line in PI.lines() {
        r.observe(line);
    }
    assert_eq!(r.counters, Counters::from_stream(PI));
    assert_eq!(r.counters.last_event, "agent_end");
}

#[test]
fn a_claude_code_stream_counts_the_same_run_the_same_way() {
    let c = Counters::from_stream(CLAUDE);
    assert_eq!(c.tool_calls, 3);
    assert_eq!(c.tokens, 3600 + 3300);
    assert_eq!(c.test_runs, 1);
}

#[test]
fn pi_usage_is_summed_by_type_from_message_end_only() {
    assert_eq!(summarize_stream("pi", PI).unwrap(), usage());
}

#[test]
fn claude_code_usage_is_summed_by_type_once_per_message() {
    assert_eq!(summarize_stream("claude-code", CLAUDE).unwrap(), usage());
}

#[test]
fn an_unknown_harness_is_an_error() {
    assert!(summarize_stream("codex", PI).is_err());
}

#[test]
fn a_run_is_priced_from_the_configs_prices_for_its_model() {
    let p = Prices::from_litellm_yaml(YAML).unwrap();
    let cost = p.cost("claude-opus-5-5", &usage()).unwrap();
    assert!(close(cost, OPUS_COST), "{cost}");
    // A model with no cache prices prices its cache tokens at zero.
    let haiku = p.cost("claude-haiku-5-5", &usage()).unwrap();
    assert!(close(haiku, 1200.0 * 1e-7 + 600.0 * 5e-7), "{haiku}");
}

#[test]
fn the_repository_config_prices_opus_the_same_way() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../config/litellm.yaml");
    let text = std::fs::read_to_string(path).unwrap();
    let p = Prices::from_litellm_yaml(&text).unwrap();
    assert!(close(p.cost("claude-opus-5-5", &usage()).unwrap(), OPUS_COST));
    assert_eq!(p.cost("coder", &usage()).unwrap(), 0.0);
    assert_eq!(p.cost("workhorse", &usage()).unwrap(), 0.0);
}

#[test]
fn a_local_models_run_costs_zero() {
    let p = Prices::from_litellm_yaml(YAML).unwrap();
    assert_eq!(p.cost("coder", &usage()).unwrap(), 0.0);
}

#[test]
fn a_model_missing_from_the_config_is_an_error() {
    let p = Prices::from_litellm_yaml(YAML).unwrap();
    assert!(p.cost("claude-opus-9", &usage()).is_err());
}

#[test]
fn a_pi_rows_cost_ignores_pis_own_figure() {
    let p = Prices::from_litellm_yaml(YAML).unwrap();
    let row = run_row(&rig("rig-b", "pi", "claude-opus-5-5", "anthropic"), &p, &ctx("live"), PI).unwrap();
    assert!(close(row.cost_usd, OPUS_COST), "{}", row.cost_usd);
    assert_eq!((row.tokens_input, row.tokens_cached, row.tokens_output), (1200, 5000, 600));
    assert_eq!(row.tool_calls, 3);
    assert_eq!((row.rig.as_str(), row.harness.as_str(), row.model.as_str()), ("rig-b", "pi", "claude-opus-5-5"));
}

#[test]
fn a_claude_code_rows_cost_ignores_the_result_events_figure() {
    let p = Prices::from_litellm_yaml(YAML).unwrap();
    let row = run_row(&rig("rig-a", "claude-code", "claude-opus-5-5", "anthropic"), &p, &ctx("live"), CLAUDE).unwrap();
    assert!(close(row.cost_usd, OPUS_COST), "{}", row.cost_usd);
    assert_eq!(row.tool_calls, 3);
}

#[test]
fn a_cost_never_depends_on_other_runs() {
    let p = Prices::from_litellm_yaml(YAML).unwrap();
    let r = rig("rig-b", "pi", "claude-opus-5-5", "anthropic");
    let first = run_row(&r, &p, &ctx("live"), PI).unwrap().cost_usd;
    let _other = run_row(&r, &p, &ctx("live"), &PI.replace("1000", "9000")).unwrap();
    assert_eq!(run_row(&r, &p, &ctx("live"), PI).unwrap().cost_usd, first);
}

#[test]
fn a_local_pi_run_is_recorded_at_zero_cost() {
    let p = Prices::from_litellm_yaml(YAML).unwrap();
    let row = run_row(&rig("rig-c", "pi", "coder", "litellm"), &p, &ctx("live"), PI).unwrap();
    assert_eq!(row.cost_usd, 0.0);
    assert_eq!(row.tokens_input, 1200);
}

#[test]
fn wall_time_is_the_runs_end_minus_its_start() {
    let p = Prices::from_litellm_yaml(YAML).unwrap();
    let r = rig("rig-b", "pi", "coder", "litellm");
    let row = run_row(&r, &p, &ctx("live"), PI).unwrap();
    assert_eq!(row.wall_seconds, 754.0);
    assert_eq!(row.started_at, "2026-12-05T05:00:00Z");
    assert_eq!(row.ended_at, "2026-12-05T05:12:34Z");

    let overnight = RunContext {
        started_at: "2026-12-05T23:59:50Z".into(),
        ended_at: "2026-12-06T00:00:10Z".into(),
        ..ctx("live")
    };
    assert_eq!(run_row(&r, &p, &overnight, PI).unwrap().wall_seconds, 20.0);
}

#[test]
fn a_run_that_ends_before_it_starts_is_an_error() {
    let p = Prices::from_litellm_yaml(YAML).unwrap();
    let bad = RunContext { ended_at: "2026-12-05T04:00:00Z".into(), ..ctx("live") };
    assert!(run_row(&rig("rig-c", "pi", "coder", "litellm"), &p, &bad, PI).is_err());
}

#[test]
fn a_dry_run_parts_row_is_marked_and_reads_back() {
    let p = Prices::from_litellm_yaml(YAML).unwrap();
    let r = rig("rig-c", "pi", "coder", "litellm");
    let dry = run_row(&r, &p, &ctx("dry-run"), PI).unwrap();
    assert_eq!(dry.mode, "dry-run");
    assert_eq!(RunRecord::from_jsonl(&dry.to_jsonl()).unwrap(), dry);
    let live = run_row(&r, &p, &ctx("live"), PI).unwrap();
    assert_eq!(live.mode, "live");
}
