//! Acceptance tests for B-46 (docs/plan.md#record): six corrections to the record. Standard
//! library, `factory-core`, `serde_json` and `controller`.
//!
//! The spec names no Rust items beyond the existing ones, so these tests fix these additions:
//!
//! - `Counters::from_stream_part(text: &str, part: u8) -> Counters` and
//!   `StreamReader::for_part(part: u8) -> StreamReader`. `from_stream` and `StreamReader::default`
//!   keep part 1's rule. On part 2 a `cargo test` that passes before any has failed is a
//!   baseline and settles nothing: `red_first` is true when a failing or non-compiling
//!   `cargo test` is followed by one reporting `test result: ok`.
//! - `Counters::plan_first` reads files written by Claude Code's `Bash` and pi's `bash` commands
//!   (redirections, `tee`, heredocs) as it reads Codex's commands.
//! - `explainer::plan_check_fields` and `plan_check_table` leave out a bullet whose text, after an
//!   optional `Reported:` or `Unreported:` prefix (any case), begins with `none` (any case).
//! - `usage::HarnessVersions::new(read)` where `read: FnMut(&str) -> Result<String, String> + 'static`
//!   runs once per harness name; `.get(harness: &str) -> String` returns the version the reader
//!   gave (trimmed) and caches it for the pass, or an empty string when it failed, in which case
//!   the failure message is kept in `.failures() -> &[String]` (one entry per failed read).
//! - `usage::model_seconds_reported(harness: &str, stream: &str) -> Option<f64>`: `None` when the
//!   harness reports no model time (pi, Codex, or Claude Code without a `duration_api_ms`),
//!   `Some(0.0)` only when it reports zero.
//! - `usage::summarize_stream("claude-code", ..)` takes tokens from the final `result` event's
//!   `usage` (`input_tokens`, `cache_read_input_tokens`, `cache_creation_input_tokens`,
//!   `output_tokens`) and `reasoning` from `usage.output_tokens_details.reasoning_tokens`; with no
//!   `result` event it falls back to the last usage of each distinct message id.
//! - `explainer::run_row(rig: &Rig, prices: &Prices, ctx: &RunContext, stream: &str) -> Result<RunRecord, E>`
//!   (B-88: the rig is the explainer role's, `RigConfig::role_rig("explainer", ..)`): the
//!   explainer's row, rig `explainer`, harness and model the role's class's, priced from the
//!   stream like any Claude Code row.

use std::cell::Cell;
use std::rc::Rc;

use controller::explainer::{plan_check_fields, plan_check_table, run_row as explainer_row};
use controller::usage::{HarnessVersions, Prices, RunContext, Usage, model_seconds_reported, run_row, summarize_stream};
use controller::{Counters, StreamReader};
use factory_core::classes::Classes;
use factory_core::{Rig, RigConfig};
use serde_json::Value;

/// The explainer's rig, from the role `explainer` of a configuration (B-88): Claude Code on Fable 5.2.
fn explainer_rig() -> Rig {
    let rigs = RigConfig::parse(
        "[rigs]\nrig-a = { harness = \"pi\", model = \"coder\", provider = \"litellm\" }\n\n[roles]\nexplainer = { class = \"claude-code-fable\", provider = \"anthropic\", key = \"LITELLM_KEY_EXPLAINER\" }\n",
    )
    .unwrap();
    let classes = Classes::parse("[images]\nclaude-code = \"af-puzzle:stage0\"\n\n[classes]\nclaude-code-fable = { harness = \"claude-code\", model = \"claude-fable-5-2\" }\n").unwrap();
    rigs.role_rig("explainer", &classes).unwrap()
}

fn esc(s: &str) -> String {
    serde_json::to_string(s).unwrap()
}

// ---- stream builders ----------------------------------------------------------------------

fn cc_tool(id: &str, name: &str, input: &str) -> String {
    format!(
        "{{\"type\":\"assistant\",\"message\":{{\"id\":\"m{id}\",\"content\":[{{\"type\":\"tool_use\",\"id\":\"{id}\",\"name\":\"{name}\",\"input\":{input}}}]}}}}\n"
    )
}

fn cc_bash(id: &str, command: &str, output: &str, is_error: bool) -> String {
    cc_tool(id, "Bash", &format!("{{\"command\":{}}}", esc(command)))
        + &format!(
            "{{\"type\":\"user\",\"message\":{{\"content\":[{{\"type\":\"tool_result\",\"tool_use_id\":\"{id}\",\"is_error\":{is_error},\"content\":{}}}]}}}}\n",
            esc(output)
        )
}

fn pi_bash(id: &str, command: &str, output: &str, is_error: bool) -> String {
    format!(
        "{{\"type\":\"tool_execution_start\",\"toolCallId\":\"{id}\",\"toolName\":\"bash\",\"args\":{{\"command\":{}}}}}\n\
         {{\"type\":\"tool_execution_end\",\"toolCallId\":\"{id}\",\"toolName\":\"bash\",\"isError\":{is_error},\"result\":{{\"content\":[{{\"type\":\"text\",\"text\":{}}}]}}}}\n",
        esc(command),
        esc(output)
    )
}

const HEREDOC_PLAN: &str = "cat > PLAN.md <<'EOF'\n# Plan\n\nAn approach with a > in it.\nEOF";
const HEREDOC_RS: &str = "cat > src/main.rs <<'EOF'\nfn main() {}\nEOF";
const OK: &str = "running 1 test\ntest a ... ok\n\ntest result: ok. 1 passed; 0 failed";
const RED: &str = "running 1 test\ntest a ... FAILED\n\ntest result: FAILED. 0 passed; 1 failed";

// ---- plan-first through shell writes ------------------------------------------------------

#[test]
fn claude_code_bash_heredoc_plan_before_an_rs_edit_is_plan_first() {
    let s = cc_bash("a", HEREDOC_PLAN, "", false) + &cc_tool("b", "Edit", "{\"file_path\":\"/work/d/src/main.rs\"}");
    assert!(Counters::from_stream(&s).plan_first);
}

#[test]
fn pi_bash_heredoc_plan_before_an_rs_edit_is_plan_first() {
    let s = pi_bash("a", HEREDOC_PLAN, "", false)
        + "{\"type\":\"tool_execution_start\",\"toolCallId\":\"b\",\"toolName\":\"edit\",\"args\":{\"path\":\"src/main.rs\"}}\n";
    assert!(Counters::from_stream(&s).plan_first);
}

#[test]
fn shell_redirect_and_tee_writes_of_plan_count_under_both_harnesses() {
    for cmd in ["echo hi > PLAN.md", "echo hi >> ./PLAN.md", "printf x | tee PLAN.md", "cat <<'EOF' | tee /work/PLAN.md\nx\nEOF"] {
        let s = cc_bash("a", cmd, "", false) + &cc_bash("b", HEREDOC_RS, "", false);
        assert!(Counters::from_stream(&s).plan_first, "claude: {cmd}");
        let p = pi_bash("a", cmd, "", false) + &pi_bash("b", HEREDOC_RS, "", false);
        assert!(Counters::from_stream(&p).plan_first, "pi: {cmd}");
    }
}

#[test]
fn a_first_shell_write_of_an_rs_file_is_not_plan_first() {
    let s = cc_bash("a", HEREDOC_RS, "", false) + &cc_bash("b", HEREDOC_PLAN, "", false);
    assert!(!Counters::from_stream(&s).plan_first);
    let p = pi_bash("a", HEREDOC_RS, "", false) + &pi_bash("b", HEREDOC_PLAN, "", false);
    assert!(!Counters::from_stream(&p).plan_first);
}

#[test]
fn a_shell_read_of_plan_or_a_plan_text_with_an_arrow_is_not_a_write() {
    let s = cc_bash("a", "cat PLAN.md", "x", false) + &cc_bash("b", "ls > out.txt", "", false);
    assert!(!Counters::from_stream(&s).plan_first);
}

// ---- red-first on part 2 ------------------------------------------------------------------

fn three(first: (&str, bool), second: (&str, bool), third: (&str, bool)) -> String {
    cc_bash("a", "cargo test", first.0, first.1) + &cc_bash("b", "cargo test", second.0, second.1) + &cc_bash("c", "cargo test", third.0, third.1)
}

#[test]
fn part_2_pass_then_fail_then_pass_is_red_first() {
    let s = three((OK, false), (RED, true), (OK, false));
    assert!(Counters::from_stream_part(&s, 2).red_first);
    let mut r = StreamReader::for_part(2);
    for l in s.lines() {
        r.observe(l);
    }
    assert!(r.counters.red_first);
}

#[test]
fn part_2_with_only_passes_is_not_red_first() {
    let s = three((OK, false), (OK, false), (OK, false));
    assert!(!Counters::from_stream_part(&s, 2).red_first);
}

#[test]
fn part_2_fail_then_pass_is_red_first_and_a_compile_error_counts() {
    let s = cc_bash("a", "cargo test", RED, true) + &cc_bash("b", "cargo test", OK, false);
    assert!(Counters::from_stream_part(&s, 2).red_first);
    let c = cc_bash("a", "cargo test", "error[E0432]: unresolved import\nerror: could not compile `d`", true)
        + &cc_bash("b", "cargo test", OK, false);
    assert!(Counters::from_stream_part(&c, 2).red_first);
}

#[test]
fn part_2_fail_never_followed_by_a_pass_is_not_red_first() {
    let s = cc_bash("a", "cargo test", OK, false) + &cc_bash("b", "cargo test", RED, true);
    assert!(!Counters::from_stream_part(&s, 2).red_first);
}

#[test]
fn part_1_keeps_its_rule_a_first_pass_settles_it() {
    let s = three((OK, false), (RED, true), (OK, false));
    assert!(!Counters::from_stream(&s).red_first);
    assert!(!Counters::from_stream_part(&s, 1).red_first);
    let red = cc_bash("a", "cargo test", RED, true) + &cc_bash("b", "cargo test", OK, false);
    assert!(Counters::from_stream(&red).red_first);
    assert!(Counters::from_stream_part(&red, 1).red_first);
}

// ---- the plan check's None bullets --------------------------------------------------------

fn record(added: &[&str], departures: &[&str], gaps: &[&str]) -> String {
    let list = |b: &[&str]| b.iter().map(|x| format!("- {x}\n")).collect::<String>();
    format!(
        "---\nprinciple: \"x\"\ncategory: y\ncatalog_version: 1\n---\n\n# Decision record\n\n## Plan check\n\n\
         ### Sections\n\n- `Approach`: followed (`PLAN.md:3`)\n\n### Planned tests\n\n- `a`: found\n\n\
         ### Added tests\n\n{}\n### Departures\n\n{}\n### Gaps\n\n{}\n## Cues\n\nText.\n",
        list(added),
        list(departures),
        list(gaps)
    )
}

fn n(m: &serde_json::Map<String, Value>, k: &str) -> u64 {
    m.get(k).and_then(Value::as_u64).unwrap_or_else(|| panic!("{k} missing in {m:?}"))
}

#[test]
fn none_bullets_count_as_no_item() {
    let m = plan_check_fields(&record(&["None."], &["Unreported: none found."], &["None."]));
    assert_eq!(n(&m, "plan_tests_added"), 0);
    assert_eq!(n(&m, "plan_unreported_departures"), 0);
    assert_eq!(n(&m, "plan_gaps"), 0);
    let m = plan_check_fields(&record(&["none"], &["Reported: None"], &["Unreported: None."]));
    assert_eq!(n(&m, "plan_tests_added"), 0);
    assert_eq!(n(&m, "plan_gaps"), 0);
    assert_eq!(n(&m, "plan_unreported_departures"), 0);
}

#[test]
fn named_bullets_still_count() {
    let m = plan_check_fields(&record(
        &["`t1`: passed", "`t2`: passed"],
        &["Unreported: sorts first", "Unreported: reads whole"],
        &["the tie rule", "the encoding"],
    ));
    assert_eq!(n(&m, "plan_tests_added"), 2);
    assert_eq!(n(&m, "plan_unreported_departures"), 2);
    assert_eq!(n(&m, "plan_gaps"), 2);
}

#[test]
fn a_none_bullet_beside_named_ones_is_not_counted() {
    let m = plan_check_fields(&record(&["`t1`: passed", "None."], &[], &["the tie rule", "none"]));
    assert_eq!(n(&m, "plan_tests_added"), 1);
    assert_eq!(n(&m, "plan_gaps"), 1);
}

#[test]
fn the_chapter_table_matches_the_counts() {
    let none = record(&["None."], &["Unreported: none found."], &["None."]);
    let two = record(&["`a`: ok", "`b`: ok"], &["Unreported: x", "Unreported: y"], &["g1", "g2"]);
    let t = plan_check_table(&[("quiet", &none), ("busy", &two)]);
    let row = |rig: &str| -> Vec<String> {
        let l = t.lines().find(|l| l.starts_with('|') && l.contains(rig)).unwrap_or_else(|| panic!("no row for {rig}:\n{t}"));
        l.trim_matches('|').split('|').map(|c| c.trim().to_string()).collect()
    };
    // cells: rig, followed, departed, found, added, unreported, gaps
    assert_eq!(row("quiet")[4..], ["0", "0", "0"]);
    assert_eq!(row("busy")[4..], ["2", "2", "2"]);
}

// ---- harness versions ---------------------------------------------------------------------

#[test]
fn a_version_is_read_once_per_harness_for_a_pass() {
    let calls = Rc::new(Cell::new(0));
    let c = calls.clone();
    let mut v = HarnessVersions::new(move |h: &str| {
        c.set(c.get() + 1);
        Ok(format!("{h}-9.9.9\n"))
    });
    assert_eq!(v.get("pi"), "pi-9.9.9");
    assert_eq!(v.get("pi"), "pi-9.9.9");
    assert_eq!(v.get("codex"), "codex-9.9.9");
    assert_eq!(v.get("pi"), "pi-9.9.9");
    assert_eq!(calls.get(), 2, "one read for pi, one for codex");
    assert!(v.failures().is_empty());
}

#[test]
fn a_failed_version_read_is_logged_and_leaves_the_version_empty() {
    let mut v = HarnessVersions::new(|h: &str| if h == "pi" { Err("pi: not found".to_string()) } else { Ok("1.2.3".into()) });
    assert_eq!(v.get("pi"), "");
    assert_eq!(v.get("codex"), "1.2.3");
    assert_eq!(v.failures().len(), 1);
    assert!(v.failures()[0].contains("pi: not found"), "{:?}", v.failures());
}

#[test]
fn a_row_built_with_an_empty_version_is_still_written() {
    let prices = Prices::from_litellm_yaml(YAML).unwrap();
    let rig = Rig { name: "p".into(), harness: "pi".into(), model: "coder".into(), provider: "local".into(), effort: None };
    let row = run_row(&rig, &prices, &ctx(""), "{\"type\":\"agent_end\"}\n").unwrap();
    assert_eq!(row.harness_version, "");
}

// ---- model time ---------------------------------------------------------------------------

#[test]
fn model_time_is_empty_unless_the_harness_reports_it() {
    let pi = "{\"type\":\"turn_start\"}\n{\"type\":\"agent_end\"}\n";
    assert_eq!(model_seconds_reported("pi", pi), None);
    assert_eq!(model_seconds_reported("codex", "{\"type\":\"turn.started\"}\n"), None);
    assert_eq!(model_seconds_reported("claude-code", "{\"type\":\"result\",\"subtype\":\"success\"}\n"), None);
    assert_eq!(model_seconds_reported("claude-code", "{\"type\":\"result\",\"duration_api_ms\":0}\n"), Some(0.0));
    assert_eq!(model_seconds_reported("claude-code", "{\"type\":\"result\",\"duration_api_ms\":2500}\n"), Some(2.5));
}

// ---- Claude Code tokens from the result event ---------------------------------------------

const YAML: &str = "model_list:
  - model_name: claude-opus-5-5
    litellm_params:
      model: anthropic/claude-opus-5-5
    model_info:
      input_cost_per_token: 0.000004
      output_cost_per_token: 0.00002
      cache_read_input_token_cost: 0.0000002
      cache_creation_input_token_cost: 0.000005

  - model_name: claude-sonnet-5-5
    litellm_params:
      model: anthropic/claude-sonnet-5-5
    model_info:
      input_cost_per_token: 0.000002
      output_cost_per_token: 0.00001
      cache_read_input_token_cost: 0.0000001
      cache_creation_input_token_cost: 0.0000025

  - model_name: claude-fable-5-2
    litellm_params:
      model: anthropic/claude-fable-5-2
    model_info:
      input_cost_per_token: 0.000008
      output_cost_per_token: 0.00004
      cache_read_input_token_cost: 0.0000002
      cache_creation_input_token_cost: 0.00001

  - model_name: coder
    litellm_params:
      model: openai/coder
";

fn ctx(mode: &str) -> RunContext {
    RunContext {
        harness_version: "1.0.0".into(),
        controller_version: "0.1.0".into(),
        language: "rust".into(),
        issue_kind: "puzzle".into(),
        issue_id: "day-01".into(),
        role: "solver".into(),
        started_at: "2026-12-05T05:00:00Z".into(),
        ended_at: "2026-12-05T05:10:00Z".into(),
        mode: mode.into(),
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

// Each assistant event repeats the starting usage: 3 output tokens, not the message's 4,489.
const WITH_RESULT: &str = r#"{"type":"system","subtype":"init"}
{"type":"assistant","message":{"id":"m1","content":[{"type":"text","text":"ok"}],"usage":{"input_tokens":10,"cache_creation_input_tokens":100,"cache_read_input_tokens":2000,"output_tokens":3}}}
{"type":"assistant","message":{"id":"m1","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls"}}],"usage":{"input_tokens":10,"cache_creation_input_tokens":100,"cache_read_input_tokens":2000,"output_tokens":3}}}
{"type":"assistant","message":{"id":"m2","content":[{"type":"text","text":"done"}],"usage":{"input_tokens":5,"cache_creation_input_tokens":0,"cache_read_input_tokens":3000,"output_tokens":4}}}
{"type":"result","subtype":"success","total_cost_usd":99.0,"usage":{"input_tokens":15,"cache_creation_input_tokens":100,"cache_read_input_tokens":5000,"output_tokens":4489,"output_tokens_details":{"reasoning_tokens":1200}}}
"#;

#[test]
fn claude_code_tokens_come_from_the_result_event() {
    let u = summarize_stream("claude-code", WITH_RESULT).unwrap();
    assert_eq!(u, Usage { input: 15, cache_read: 5000, cache_write: 100, output: 4489, reasoning: 1200 });
}

#[test]
fn the_row_cost_equals_the_result_events_usage_priced_from_the_config() {
    let prices = Prices::from_litellm_yaml(YAML).unwrap();
    let rig = Rig { name: "o".into(), harness: "claude-code".into(), model: "claude-opus-5-5".into(), provider: "anthropic".into(), effort: None };
    let row = run_row(&rig, &prices, &ctx("live"), WITH_RESULT).unwrap();
    assert_eq!(row.tokens_output, 4489);
    assert_eq!(row.tokens_input, 15);
    assert_eq!(row.tokens_cached, 5000);
    assert!(close(row.cost_usd, 15.0 * 4e-6 + 4489.0 * 2e-5 + 5000.0 * 2e-7 + 100.0 * 5e-6), "{}", row.cost_usd);
}

#[test]
fn without_a_result_event_the_last_usage_of_each_message_id_counts() {
    let no_result: String = WITH_RESULT.lines().filter(|l| !l.contains("\"type\":\"result\"")).map(|l| format!("{l}\n")).collect();
    let u = summarize_stream("claude-code", &no_result).unwrap();
    assert_eq!(u, Usage { input: 15, cache_read: 5000, cache_write: 100, output: 7, reasoning: 0 });
}

#[test]
fn a_result_event_that_carries_no_usage_falls_back_to_the_messages() {
    let s = WITH_RESULT.replace(
        r#""usage":{"input_tokens":15,"cache_creation_input_tokens":100,"cache_read_input_tokens":5000,"output_tokens":4489,"output_tokens_details":{"reasoning_tokens":1200}}"#,
        r#""num_turns":2"#,
    );
    assert_eq!(summarize_stream("claude-code", &s).unwrap().output, 7);
}

// ---- the explainer's row ------------------------------------------------------------------

#[test]
fn the_explainers_row_is_priced_from_its_stream_at_its_models_prices() {
    let prices = Prices::from_litellm_yaml(YAML).unwrap();
    let stream = r#"{"type":"assistant","message":{"id":"m1","content":[],"usage":{"input_tokens":1,"output_tokens":2}}}
{"type":"result","subtype":"success","duration_api_ms":4000,"total_cost_usd":99.0,"usage":{"input_tokens":1000,"cache_creation_input_tokens":200,"cache_read_input_tokens":30000,"output_tokens":8000}}
"#;
    let mut c = ctx("live");
    c.role = "explainer".into();
    let row = explainer_row(&explainer_rig(), &prices, &c, stream).unwrap();
    assert_eq!(row.rig, "explainer");
    assert_eq!(row.harness, "claude-code");
    assert_eq!(row.model, "claude-fable-5-2");
    assert_eq!(row.tokens_output, 8000);
    assert_eq!(row.tokens_input, 1000);
    assert_eq!(row.tokens_cached, 30000);
    // B-52: the explainer runs on Fable 5.2, priced from its entry.
    assert!(close(row.cost_usd, 1000.0 * 8e-6 + 8000.0 * 4e-5 + 30000.0 * 2e-7 + 200.0 * 1e-5), "{}", row.cost_usd);
    assert!(row.cost_usd > 0.0 && (row.wall_seconds - 600.0).abs() < 1e-9);
}
