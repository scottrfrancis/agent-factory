//! Acceptance tests for B-78's record of a graph seat, its vote and its rework run
//! (docs/plan.md#lines-as-graphs, ADR-0020). The world is tests/b78_common.
//!
//! The spec's words are read as follows, and these tests fix them:
//!
//! * The seat keeps one row in `records/puzzle.jsonl`. Its `graph` is an object
//!   `{"name": <the rig's graph value>, "sha256": <the SHA-256 of the graph file's bytes, lowercase
//!   hex>}`. Its `nodes` is an array with one object for each node the seat ran, in order, with the
//!   keys `id`, `op`, `harness`, `model`, `started_at`, `ended_at`, `wall_seconds`, `tokens_input`,
//!   `tokens_cached`, `tokens_output`, `tokens_reasoning`, `tool_calls`, `cost_usd` and `edge`, the
//!   row's own names for each measure. `edge` is the id of the node the edge taken leads to
//!   (`inspect` for the built-in), or null for a node that took none. A node's tokens and cost are
//!   read from its own stream in its harness's format and priced for its own model, as a
//!   one-session row is.
//! * The row's `harness` and `model` are the `record_as` node's: the node `record_as` names, else
//!   the first node whose op is `build`, else the first node. Its `tokens_*`, `tool_calls` and
//!   `cost_usd` are the sums over its nodes.
//! * On an empty suite on a live part, where two lines that agree must be on two models (B-70), a
//!   graph line counts as its `record_as` node's model.
//! * A rework run with failing cases starts at `rework_from` (by default the first node) on a fresh
//!   workspace holding, of the last run's files, only the `rework_keep` paths (by default none), and
//!   the failing cases reach that first node's `{feedback}`.
#![allow(dead_code)]

mod b78_common;

use b78_common::*;
use serde_json::Value;

/// The rig's row, after a pass in which [`GRAPH_B`] ran B1, B2 and B3 with streams of known size:
/// B1 on pi with 100 tokens in, 10 out and 1 tool call; B2 on Claude Code with 200, 20 and 2; B3
/// on Codex with 300, 30 and 3.
fn measured(name: &str, graph: &str) -> (World, Value) {
    let w = graph_rerun(name, graph);
    stream_of(&w, "rig-b", 1, &pi_stream(100, 10, 1));
    stream_of(&w, "rig-b", 2, &claude_stream(200, 20, 2));
    stream_of(&w, "rig-b", 3, &codex_stream(300, 30, 3));
    w.run_ok(&[]);
    assert_eq!(seen(&w, "rig-b").len(), 3, "the control: three nodes ran: {}", w.controller_log());
    let row = row_of(&w, "rig-b");
    (w, row)
}

fn nodes(row: &Value) -> Vec<Value> {
    row["nodes"].as_array().unwrap_or_else(|| panic!("the row has a nodes list: {row}")).clone()
}

fn strs(nodes: &[Value], key: &str) -> Vec<String> {
    nodes.iter().map(|n| n[key].as_str().unwrap_or("<null>").to_string()).collect()
}

fn nums(nodes: &[Value], key: &str) -> Vec<u64> {
    nodes.iter().map(|n| n[key].as_u64().unwrap_or_else(|| panic!("{key} is a whole number: {n}"))).collect()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

// ---- the row --------------------------------------------------------------------------------

#[test]
fn the_row_names_the_graph_file_and_its_sha256() {
    let (w, row) = measured("graph-field", GRAPH_B);
    let bytes = std::fs::read(w.graph_path("b")).unwrap();
    assert_eq!(row["graph"]["name"], "b", "{row}");
    assert_eq!(row["graph"]["sha256"], controller::prompts::sha256_hex(&bytes).as_str(), "{row}");
}

#[test]
fn a_changed_graph_file_gives_another_hash() {
    let (_, first) = measured("graph-hash-a", GRAPH_B);
    let (_, second) = measured("graph-hash-b", &format!("{GRAPH_B}# a comment changes the file\n"));
    assert_eq!(first["graph"]["name"], second["graph"]["name"], "the same name: {first} {second}");
    assert!(first["graph"]["sha256"].is_string(), "{first}");
    assert_ne!(first["graph"]["sha256"], second["graph"]["sha256"], "rows group by the graph as it was run");
}

#[test]
fn the_rows_nodes_list_each_node_the_seat_ran_in_order_with_the_edge_it_took() {
    let w = graph_rerun("nodes-list", GRAPH_B);
    on_container(&w, "rig-b", 3, &put(&w, "REVIEW.md", "verdict: changes\n"));
    w.run_ok(&[]);
    assert_eq!(seen(&w, "rig-b").len(), 5, "the control: the review sent the build back once: {}", w.controller_log());
    let n = nodes(&row_of(&w, "rig-b"));
    assert_eq!(strs(&n, "id"), ["B1", "B2", "B3", "B2", "B3"]);
    assert_eq!(strs(&n, "op"), ["plan", "build", "review", "build", "review"]);
    assert_eq!(strs(&n, "edge"), ["B2", "B3", "B2", "B3", "inspect"]);
    assert_eq!(strs(&n, "harness"), ["pi", "claude-code", "codex", "claude-code", "codex"]);
    assert_eq!(strs(&n, "model"), ["claude-opus-5-5", "claude-haiku-5-5", "kimi-k3", "claude-haiku-5-5", "kimi-k3"]);
}

#[test]
fn each_node_entry_holds_its_times_tokens_tool_calls_and_cost() {
    let (_, row) = measured("node-measures", GRAPH_B);
    let n = nodes(&row);
    assert_eq!(strs(&n, "id"), ["B1", "B2", "B3"], "{row}");
    assert_eq!(nums(&n, "tokens_input"), [100, 200, 300]);
    assert_eq!(nums(&n, "tokens_output"), [10, 20, 30]);
    assert_eq!(nums(&n, "tokens_cached"), [0, 0, 0]);
    assert_eq!(nums(&n, "tokens_reasoning"), [0, 0, 0]);
    assert_eq!(nums(&n, "tool_calls"), [1, 2, 3]);
    // Priced from config/litellm.yaml for each node's own model.
    let cost: Vec<f64> = n.iter().map(|x| x["cost_usd"].as_f64().unwrap_or(f64::NAN)).collect();
    for (got, want) in cost.iter().zip([100.0 * 4e-6 + 10.0 * 2e-5, 200.0 * 1e-7 + 20.0 * 5e-7, 300.0 * 3e-6 + 30.0 * 1.5e-5]) {
        assert!(close(*got, want), "each node's cost at its model's prices: {cost:?}");
    }
    for x in &n {
        assert!(x["wall_seconds"].as_f64().is_some_and(|s| s >= 0.0), "{x}");
        assert!(!x["started_at"].is_null() && !x["ended_at"].is_null(), "{x}");
    }
}

#[test]
fn the_rows_tokens_tool_calls_and_cost_are_sums_over_its_nodes() {
    let (_, row) = measured("sums", GRAPH_B);
    assert_eq!(row["tokens_input"], 600, "{row}");
    assert_eq!(row["tokens_output"], 60, "{row}");
    assert_eq!(row["tool_calls"], 6, "{row}");
    let want = 100.0 * 4e-6 + 10.0 * 2e-5 + 200.0 * 1e-7 + 20.0 * 5e-7 + 300.0 * 3e-6 + 30.0 * 1.5e-5;
    let got = row["cost_usd"].as_f64().unwrap_or(f64::NAN);
    assert!(close(got, want), "the seat's cost is its nodes' costs together: {got} against {want}");
    let by_nodes: f64 = nodes(&row).iter().map(|x| x["cost_usd"].as_f64().unwrap_or(f64::NAN)).sum();
    assert!(close(got, by_nodes), "{got} against {by_nodes}");
}

#[test]
fn the_rows_harness_and_model_are_the_record_as_nodes() {
    let (_, row) = measured("record-as", &format!("{GRAPH_B}record_as = \"B3\"\n"));
    assert_eq!((row["harness"].as_str(), row["model"].as_str()), (Some("codex"), Some("kimi-k3")), "{row}");
}

#[test]
fn without_record_as_the_row_is_the_first_build_nodes() {
    let (_, row) = measured("record-as-build", GRAPH_B);
    assert_eq!((row["harness"].as_str(), row["model"].as_str()), (Some("claude-code"), Some("claude-haiku-5-5")), "{row}");
}

#[test]
fn without_record_as_or_a_build_node_the_row_is_the_first_nodes() {
    let graph = GRAPH_B.replace(r#"op = "build""#, r#"op = "review""#);
    let (_, row) = measured("record-as-first", &graph);
    assert_eq!((row["harness"].as_str(), row["model"].as_str()), (Some("pi"), Some("claude-opus-5-5")), "{row}");
}

// ---- the vote -------------------------------------------------------------------------------

/// Line B plans on Opus 5.5 and builds on `coder`, so it is recorded as `coder`.
const VOTE_GRAPH: &str = r#"
nodes = [
  { id = "B1", op = "plan",  harness = "pi", model = "claude-opus-5-5", provider = "litellm" },
  { id = "B2", op = "build", harness = "pi", model = "coder",           provider = "litellm" },
]
edges = [
  { from = "B1", to = "B2", keep = "all" },
  { from = "B2", to = "inspect", keep = "all" },
]
"#;

/// A live day 5 part 1 whose validator leaves the suite empty, with line B on [`VOTE_GRAPH`] and
/// line C one session on `c_model`; both print 42.
fn empty_suite_vote(name: &str, c_model: &str) -> World {
    let rigs = format!(
        "{{\n  rigs = {{\n    rig-b = {{ graph = \"b\" }},\n    rig-c = {{ harness = \"pi\", model = \"{c_model}\", provider = \"litellm\" }},\n  }},\n}}\n"
    );
    let mut w = World::new(name, &rigs);
    w.graph("b", VOTE_GRAPH);
    live_issue(&mut w, 12, 1);
    validator_writes(&w, &[]);
    w.run_ok(&[]);
    assert_eq!(seen(&w, "rig-b").len(), 2, "the control: line B ran its graph: {}", w.controller_log());
    for rig in ["rig-b", "rig-c"] {
        assert_eq!(row_of(&w, rig)["answer"], "42", "the control: {rig} printed 42");
    }
    w
}

#[test]
fn on_an_empty_suite_a_graph_line_and_a_line_on_its_record_as_model_are_one_model() {
    let w = empty_suite_vote("vote-one-model", "coder");
    assert!(
        commented_rigs(&w, 12).is_empty(),
        "line B counts as coder, line C's model, so their agreement is not a vote: {:?}\n{}",
        w.new_results_on(12),
        w.controller_log()
    );
}

#[test]
fn on_an_empty_suite_a_graph_line_and_a_line_on_its_first_nodes_model_are_two_models() {
    let w = empty_suite_vote("vote-two-models", "claude-opus-5-5");
    assert_eq!(
        commented_rigs(&w, 12),
        ["rig-b", "rig-c"],
        "line B counts as coder, not as its plan's Opus 5.5, so the lines are on two models: {}",
        w.controller_log()
    );
}

// ---- rework ---------------------------------------------------------------------------------

/// Plan, then build; a rework starts at the build with the plan's two files.
const REWORK_GRAPH: &str = r#"
nodes = [
  { id = "B1", op = "plan",  harness = "pi", model = "coder",     provider = "litellm" },
  { id = "B2", op = "build", harness = "pi", model = "workhorse", provider = "litellm" },
]
edges = [
  { from = "B1", to = "B2", keep = ["PLAN.md", "TESTS.md"] },
  { from = "B2", to = "inspect", keep = "all" },
]
rework_from = "B2"
rework_keep = ["PLAN.md", "TESTS.md"]
"#;

/// Two passes: in the first, B1 plans and B2 builds a crate that fails the suite; in the second,
/// the seat reworks. Returns the world after the second pass.
fn reworked(name: &str, graph: &str) -> World {
    let w = graph_rerun(name, graph);
    on_container(&w, "rig-b", 1, &[put(&w, "PLAN.md", "plan of run 1\n"), put(&w, "TESTS.md", "tests of run 1\n")].concat());
    on_container(&w, "rig-b", 2, &[crate_with(&w, WRONG), put(&w, "NOTES.md", "notes of run 1\n")].concat());
    on_container(&w, "rig-b", 3, &crate_with(&w, DOUBLE));
    w.run_ok(&[]);
    assert_eq!(seen(&w, "rig-b").len(), 2, "the control: the first run's two nodes: {}", w.controller_log());
    assert!(verdict(&row_of(&w, "rig-b")).contains("failed the suite"), "the control: {}", row_of(&w, "rig-b"));
    next_second();
    w.run_ok(&[]);
    assert!(seen(&w, "rig-b").len() >= 3, "the rework started: {}", w.controller_log());
    w
}

#[test]
fn a_rework_run_starts_at_rework_from() {
    let w = reworked("rework-from", REWORK_GRAPH);
    let first = &seen(&w, "rig-b")[2];
    assert_eq!(first.who(), ("pi".to_string(), "workhorse".to_string()), "the rework's first node is B2");
    assert_eq!(first.file("AGENTS.md"), Some(recipe("build")), "with the build's recipe part");
}

#[test]
fn a_rework_run_starts_on_only_the_rework_keep_paths_of_the_last_run() {
    let w = reworked("rework-keep", REWORK_GRAPH);
    let first = &seen(&w, "rig-b")[2];
    assert_eq!(first.file("PLAN.md").as_deref(), Some("plan of run 1\n"));
    assert_eq!(first.file("TESTS.md").as_deref(), Some("tests of run 1\n"));
    for gone in ["NOTES.md", "solution.sh", "Cargo.toml", "day05/Cargo.toml", "day05/src/main.rs"] {
        assert_eq!(first.file(gone), None, "{gone} is not in rework_keep: {:?}", first.files);
    }
}

#[test]
fn a_rework_runs_first_node_carries_the_failing_cases_in_its_feedback() {
    let w = reworked("rework-feedback", REWORK_GRAPH);
    let first = &seen(&w, "rig-b")[2];
    assert!(first.stdin.starts_with(&node_prompt_head("pi", "build", 1)), "{:?}", first.stdin);
    assert!(
        first.stdin.contains("failed these cases") && first.stdin.contains("case 01"),
        "the failing cases fill its {{feedback}}: {:?}",
        first.stdin
    );
}

#[test]
fn without_rework_from_or_rework_keep_a_rework_starts_at_the_first_node_with_none_of_the_last_runs_files() {
    let graph = REWORK_GRAPH.replace("rework_from = \"B2\"\n", "").replace("rework_keep = [\"PLAN.md\", \"TESTS.md\"]\n", "");
    assert!(!graph.contains("rework"), "{graph}");
    let w = reworked("rework-defaults", &graph);
    let first = &seen(&w, "rig-b")[2];
    assert_eq!(first.who(), ("pi".to_string(), "coder".to_string()), "the rework's first node is B1");
    for gone in ["PLAN.md", "TESTS.md", "NOTES.md", "solution.sh", "day05/src/main.rs"] {
        assert_eq!(first.file(gone), None, "{gone}: {:?}", first.files);
    }
}
