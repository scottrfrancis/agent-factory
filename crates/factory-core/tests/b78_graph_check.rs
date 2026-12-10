//! Acceptance tests for B-78's graph file and graph check (docs/plan.md#lines-as-graphs, ADR-0020).
//!
//! A graph file in `config/graphs/` lists nodes and edges, with an optional `rework_from`,
//! `rework_keep` and `record_as`. The check refuses a graph that breaks a rule and names the rule.
//! These tests fix the new items of `factory_core`, which the controller and `controller
//! check-graphs` call:
//!
//! * `factory_core::graph::Graph::parse(text: &str) -> Result<Graph, factory_core::Error>` reads a
//!   graph file's TOML (TOML 1.1, so an inline table may span lines as the plan's example does).
//! * `Graph::check(&self, rig: &str, prompts: &[std::path::PathBuf]) -> Result<(), GraphError>`
//!   checks the graph for the line `rig` names (`rig-b` is line B, so its ids are `B` and a
//!   number), with the prompt files looked for in `prompts`, the roots in order, as the controller
//!   reads `prompts/`. A node's prompts are `harness/<harness>.md` and `model/<model>.md` (its
//!   adapters), `recipe/<op>.md` (its recipe part) and `user/<harness>-<op>.md` (its user prompt).
//! * `factory_core::graph::GraphError { pub rule: Rule, .. }`, whose `Display` holds
//!   `rule.name()`.
//! * `factory_core::graph::Rule`, `Copy + Eq + Debug`, one variant per rule of the plan, and
//!   `Rule::name(self) -> &'static str`:
//!   - `NodeIds`, `node-ids`: two nodes share an id, or an id is not the line's letter and a number;
//!   - `Prompts`, `prompts`: a node's adapters, recipe part or user prompt is missing;
//!   - `Reach`, `reach`: a node can't be reached from the first node, or can't reach `inspect`;
//!   - `BoundedLoops`, `bounded-loops`: a cycle has no edge with a `max`;
//!   - `SureEdge`, `sure-edge`: every edge out of a node has a `when`;
//!   - `KeepPaths`, `keep-paths`: a `keep` path (an edge's, or `rework_keep`'s) is absolute or
//!     leaves the workspace;
//!   - `KnownNodes`, `known-nodes`: an edge, `rework_from` or `record_as` names a node that
//!     doesn't exist.
//! * `RigConfig::graph(&self, rig: &str) -> Option<&str>`: the graph a rig names, `None` for a
//!   one-session rig.
//!
//! Each refused graph below breaks exactly one rule when ids are read as names: the plan's graph
//! with one change.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use factory_core::RigConfig;
use factory_core::graph::{Graph, GraphError, Rule};

static N: AtomicUsize = AtomicUsize::new(0);

/// The graph of docs/plan.md#lines-as-graphs, as the plan writes it.
const PLAN_GRAPH: &str = r#"# config/graphs/b.toml: plan, build, review
nodes = [
  { id = "B1", op = "plan",   harness = "omp",   model = "claude-opus-5-5",  provider = "litellm" },
  { id = "B2", op = "build",  harness = "omp",   model = "claude-haiku-5-5", provider = "litellm" },
  { id = "B3", op = "review", harness = "codex", model = "kimi-k3",          provider = "litellm" },
]
edges = [
  { from = "B1", to = "B2", keep = ["PLAN.md", "TESTS.md"] },
  { from = "B2", to = "B3", keep = "all" },
  { from = "B3", to = "B2", keep = ["REVIEW.md"], max = 1,
    when = { file = "REVIEW.md", first_line = "verdict: changes" },
    feedback = "A reviewer read your build against PLAN.md and wrote REVIEW.md in /work. Address each finding there, then stop." },
  { from = "B3", to = "inspect", keep = ["REVIEW.md"] },
]
rework_from = "B2"
rework_keep = ["PLAN.md", "TESTS.md"]
"#;

const HARNESSES: [&str; 4] = ["omp", "codex", "pi", "claude-code"];
const MODELS: [&str; 3] = ["claude-opus-5-5", "claude-haiku-5-5", "kimi-k3"];
const OPS: [&str; 3] = ["plan", "build", "review"];

/// A fresh, empty directory under the system's temp directory.
fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("b78-check-{}-{}-{name}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

/// A prompts root holding every file the plan's graph needs, and more: each harness's and each
/// model's adapter, each op's recipe part and a user prompt for every harness and op.
fn full_root(name: &str) -> PathBuf {
    let root = temp(name).join("prompts");
    for h in HARNESSES {
        write(&root, &format!("harness/{h}.md"), &format!("How to work in {h}.\n"));
        for op in OPS {
            write(&root, &format!("user/{h}-{op}.md"), &format!("{op} for day {{day}} part {{part}}. {{feedback}}\n"));
        }
    }
    for m in MODELS {
        write(&root, &format!("model/{m}.md"), &format!("How {m} works best.\n"));
    }
    for op in OPS {
        write(&root, &format!("recipe/{op}.md"), &format!("The {op} part of the recipe.\n"));
    }
    root
}

/// The full root without `rel`.
fn root_without(name: &str, rel: &str) -> PathBuf {
    let root = full_root(name);
    fs::remove_file(root.join(rel)).unwrap_or_else(|e| panic!("the fixture holds {rel}: {e}"));
    root
}

fn parse(text: &str) -> Graph {
    Graph::parse(text).unwrap_or_else(|e| panic!("the graph parses: {e}\n{text}"))
}

fn check_with(text: &str, rig: &str, roots: &[PathBuf]) -> Result<(), GraphError> {
    parse(text).check(rig, roots)
}

/// The plan's graph is accepted against the full root, so a refusal below is the change's.
fn control() {
    let root = full_root("control");
    if let Err(e) = check_with(PLAN_GRAPH, "rig-b", &[root]) {
        panic!("the control: the plan's graph is accepted for rig-b: {e}");
    }
}

/// `text` is refused for `rig` against `roots`, by `rule`, and the error names it.
fn refused_by(text: &str, rig: &str, roots: &[PathBuf], rule: Rule) {
    control();
    let e = check_with(text, rig, roots).err().unwrap_or_else(|| panic!("the graph is refused by {rule:?}:\n{text}"));
    assert_eq!(e.rule, rule, "the rule broken: {e}\n{text}");
    assert!(e.to_string().contains(rule.name()), "the error names the rule {:?}: {e}", rule.name());
}

fn refused(text: &str, rule: Rule) {
    let root = full_root("refused");
    refused_by(text, "rig-b", &[root], rule);
}

/// The plan's graph with `from` replaced by `to`, which must occur in it exactly once.
fn changed(from: &str, to: &str) -> String {
    assert_eq!(PLAN_GRAPH.matches(from).count(), 1, "the plan's graph holds {from:?} once");
    PLAN_GRAPH.replace(from, to)
}

/// The plan's graph with `node` added to its nodes and `edges` added to its edges.
fn added(node: Option<&str>, edges: &[&str]) -> String {
    let mut text = PLAN_GRAPH.to_string();
    if let Some(n) = node {
        text = text.replacen("]\nedges = [", &format!("  {n},\n]\nedges = ["), 1);
    }
    for e in edges {
        text = text.replacen("]\nrework_from", &format!("  {e},\n]\nrework_from"), 1);
    }
    parse(&text);
    text
}

// ---- accepted ---------------------------------------------------------------------------------

#[test]
fn the_graph_in_the_plan_is_accepted() {
    let root = full_root("plan");
    check_with(PLAN_GRAPH, "rig-b", &[root]).unwrap_or_else(|e| panic!("the plan's graph is accepted: {e}"));
}

#[test]
fn a_graph_using_each_kind_of_when_is_accepted() {
    let text = r#"
nodes = [
  { id = "B1", op = "plan",  harness = "pi", model = "kimi-k3", provider = "litellm" },
  { id = "B2", op = "build", harness = "pi", model = "kimi-k3", provider = "litellm" },
]
edges = [
  { from = "B1", to = "B1", keep = "all", max = 1, when = { tool_calls = 0 }, feedback = "Do the task." },
  { from = "B1", to = "B1", keep = "all", max = 1, when = { file = "PLAN.md", exists = false } },
  { from = "B1", to = "B2", keep = "all", when = { file = "PLAN.md", exists = true } },
  { from = "B1", to = "B2", keep = ["PLAN.md"] },
  { from = "B2", to = "B1", keep = "all", max = 2, when = { file = "PLAN.md", first_line = "redo" } },
  { from = "B2", to = "inspect", keep = "all" },
]
"#;
    let root = full_root("whens");
    check_with(text, "rig-b", &[root]).unwrap_or_else(|e| panic!("each kind of when is accepted: {e}"));
}

#[test]
fn a_prompt_found_in_a_later_root_is_not_missing() {
    control();
    // The working directory's prompts/ lacks the review recipe; $AF_HOME/prompts holds it.
    let first = root_without("first", "recipe/review.md");
    let second = temp("second").join("prompts");
    write(&second, "recipe/review.md", "The review part of the recipe.\n");
    check_with(PLAN_GRAPH, "rig-b", &[first.clone(), second]).unwrap_or_else(|e| panic!("the second root holds it: {e}"));
    assert_eq!(check_with(PLAN_GRAPH, "rig-b", &[first]).err().map(|e| e.rule), Some(Rule::Prompts), "the control: the first root alone lacks it");
}

#[test]
fn the_config_names_each_rigs_graph_and_a_one_session_rig_has_none() {
    let cfg = RigConfig::parse(
        "{ rigs = { rig-b = { graph = \"b\" }, rig-c = { graph = \"c-review\" }, rig-d = { harness = \"pi\", model = \"coder\", provider = \"litellm\" } } }",
    )
    .unwrap_or_else(|e| panic!("graph rigs are accepted: {e}"));
    assert_eq!(cfg.graph("rig-b"), Some("b"));
    assert_eq!(cfg.graph("rig-c"), Some("c-review"));
    assert_eq!(cfg.graph("rig-d"), None, "a one-session rig");
    assert_eq!(cfg.graph("rig-x"), None, "a rig the config does not hold");
}

#[test]
fn each_rule_has_its_own_name() {
    let names: Vec<&str> =
        [Rule::NodeIds, Rule::Prompts, Rule::Reach, Rule::BoundedLoops, Rule::SureEdge, Rule::KeepPaths, Rule::KnownNodes]
            .iter()
            .map(|r| r.name())
            .collect();
    assert_eq!(names, ["node-ids", "prompts", "reach", "bounded-loops", "sure-edge", "keep-paths", "known-nodes"]);
}

// ---- node ids ---------------------------------------------------------------------------------

#[test]
fn two_nodes_sharing_an_id_break_the_node_ids_rule() {
    let text = added(Some(r#"{ id = "B2", op = "build", harness = "codex", model = "kimi-k3", provider = "litellm" }"#), &[]);
    refused(&text, Rule::NodeIds);
}

#[test]
fn an_id_with_another_lines_letter_breaks_the_node_ids_rule() {
    refused(&PLAN_GRAPH.replace("\"B3\"", "\"C3\""), Rule::NodeIds);
}

#[test]
fn an_id_without_a_number_breaks_the_node_ids_rule() {
    refused(&PLAN_GRAPH.replace("\"B3\"", "\"B\""), Rule::NodeIds);
}

#[test]
fn a_graph_is_checked_against_the_line_that_names_it() {
    // The plan's graph holds line B's positions, so line C may not run it.
    let root = full_root("line-c");
    refused_by(PLAN_GRAPH, "rig-c", &[root], Rule::NodeIds);
}

// ---- prompts ----------------------------------------------------------------------------------

#[test]
fn a_missing_harness_adapter_breaks_the_prompts_rule() {
    let root = root_without("harness", "harness/codex.md");
    refused_by(PLAN_GRAPH, "rig-b", &[root], Rule::Prompts);
}

#[test]
fn a_missing_model_adapter_breaks_the_prompts_rule() {
    let root = root_without("model", "model/kimi-k3.md");
    refused_by(PLAN_GRAPH, "rig-b", &[root], Rule::Prompts);
}

#[test]
fn a_missing_recipe_part_breaks_the_prompts_rule() {
    let root = root_without("recipe", "recipe/review.md");
    refused_by(PLAN_GRAPH, "rig-b", &[root], Rule::Prompts);
}

#[test]
fn a_missing_user_prompt_breaks_the_prompts_rule() {
    let root = root_without("user", "user/codex-review.md");
    refused_by(PLAN_GRAPH, "rig-b", &[root], Rule::Prompts);
}

// ---- reach ------------------------------------------------------------------------------------

#[test]
fn a_node_the_first_node_cannot_reach_breaks_the_reach_rule() {
    let text = added(
        Some(r#"{ id = "B4", op = "build", harness = "omp", model = "claude-haiku-5-5", provider = "litellm" }"#),
        &[r#"{ from = "B4", to = "inspect", keep = "all" }"#],
    );
    refused(&text, Rule::Reach);
}

#[test]
fn a_node_that_cannot_reach_inspect_breaks_the_reach_rule() {
    // The review loops back to the build, once, and never on to inspect: its one edge has no
    // `when`, and the loop has its `max`, so only reach is broken.
    let text = changed("  { from = \"B3\", to = \"inspect\", keep = [\"REVIEW.md\"] },\n", "");
    let when = "\n    when = { file = \"REVIEW.md\", first_line = \"verdict: changes\" },";
    assert_eq!(text.matches(when).count(), 1);
    let text = text.replace(when, "");
    assert!(!text.contains("inspect") && !text.contains("when"), "{text}");
    refused(&text, Rule::Reach);
}

// ---- bounded loops ----------------------------------------------------------------------------

#[test]
fn a_cycle_with_no_max_breaks_the_bounded_loops_rule() {
    refused(&changed(r#"keep = ["REVIEW.md"], max = 1,"#, r#"keep = ["REVIEW.md"],"#), Rule::BoundedLoops);
}

#[test]
fn a_node_that_repeats_itself_with_no_max_breaks_the_bounded_loops_rule() {
    let text = changed(
        r#"  { from = "B1", to = "B2", keep = ["PLAN.md", "TESTS.md"] },"#,
        r#"  { from = "B1", to = "B1", keep = "all", when = { tool_calls = 0 } },
  { from = "B1", to = "B2", keep = ["PLAN.md", "TESTS.md"] },"#,
    );
    refused(&text, Rule::BoundedLoops);
}

// ---- a sure edge ------------------------------------------------------------------------------

#[test]
fn a_node_whose_every_edge_has_a_when_breaks_the_sure_edge_rule() {
    let text = changed(
        r#"{ from = "B3", to = "inspect", keep = ["REVIEW.md"] }"#,
        r#"{ from = "B3", to = "inspect", keep = ["REVIEW.md"], when = { file = "REVIEW.md", exists = true } }"#,
    );
    refused(&text, Rule::SureEdge);
}

// ---- keep paths -------------------------------------------------------------------------------

#[test]
fn an_absolute_keep_path_breaks_the_keep_paths_rule() {
    refused(&changed(r#"keep = ["PLAN.md", "TESTS.md"] },"#, r#"keep = ["/work/PLAN.md", "TESTS.md"] },"#), Rule::KeepPaths);
}

#[test]
fn a_keep_path_that_leaves_the_workspace_breaks_the_keep_paths_rule() {
    refused(&changed(r#"keep = ["PLAN.md", "TESTS.md"] },"#, r#"keep = ["../PLAN.md", "TESTS.md"] },"#), Rule::KeepPaths);
    refused(&changed(r#"keep = ["PLAN.md", "TESTS.md"] },"#, r#"keep = ["PLAN.md", "src/../../TESTS.md"] },"#), Rule::KeepPaths);
}

#[test]
fn a_rework_keep_path_that_leaves_the_workspace_breaks_the_keep_paths_rule() {
    refused(&changed(r#"rework_keep = ["PLAN.md", "TESTS.md"]"#, r#"rework_keep = ["PLAN.md", "../TESTS.md"]"#), Rule::KeepPaths);
}

// ---- known nodes ------------------------------------------------------------------------------

#[test]
fn an_edge_to_a_node_that_does_not_exist_breaks_the_known_nodes_rule() {
    let text = added(None, &[r#"{ from = "B3", to = "B9", keep = "all", max = 1, when = { file = "B9.md", exists = true } }"#]);
    refused(&text, Rule::KnownNodes);
}

#[test]
fn an_edge_from_a_node_that_does_not_exist_breaks_the_known_nodes_rule() {
    let text = added(None, &[r#"{ from = "B9", to = "B2", keep = "all", max = 1, when = { file = "B9.md", exists = true } }"#]);
    refused(&text, Rule::KnownNodes);
}

#[test]
fn a_rework_from_naming_no_node_breaks_the_known_nodes_rule() {
    refused(&changed(r#"rework_from = "B2""#, r#"rework_from = "B9""#), Rule::KnownNodes);
}

#[test]
fn a_record_as_naming_no_node_breaks_the_known_nodes_rule() {
    refused(&format!("{PLAN_GRAPH}record_as = \"B9\"\n"), Rule::KnownNodes);
}

// ---- parts that need a build ------------------------------------------------------------------

#[test]
fn a_when_of_a_kind_the_controller_does_not_know_is_refused() {
    control();
    // A new kind of condition is a new part, which needs a build (ADR-0020): it is never read as
    // an edge that always holds.
    let text = changed(
        r#"when = { file = "REVIEW.md", first_line = "verdict: changes" }"#,
        r#"when = { file = "REVIEW.md", contains = "changes" }"#,
    );
    let root = full_root("unknown-when");
    let refused = match Graph::parse(&text) {
        Err(_) => true,
        Ok(g) => g.check("rig-b", &[root]).is_err(),
    };
    assert!(refused, "a when of an unknown kind is refused:\n{text}");
}
