//! Acceptance tests for B-78, the graph executor (docs/plan.md#lines-as-graphs, ADR-0020): a line
//! whose rig names a `graph` runs its seat as the graph's nodes, each a session in its own fresh
//! container on the seat's workspace, taking edges by their `when` and `max`, keeping what each
//! edge keeps, and ending at `inspect`, which checks the seat as the controller checks one now.
//!
//! The world is tests/b78_common: the real `controller` on a pass, with B-74's fakes and a fake
//! `docker` that counts a key's containers, so a graph seat's nodes are its line's containers in
//! order. Most tests run a rerun of day 5 part 1 limited to line B, whose suite (4 gives 8, 10
//! gives 20) comes from an earlier run, so no validator or explainer runs and a passing answer goes
//! to the gate alone.
//!
//! The spec's words are read as follows, and these tests fix them:
//!
//! * A node's container gets the node's harness and model as a one-session seat with that harness
//!   and model would (the fake reads them from the program after the image and from `--model`),
//!   the harness and model adapters through the harness's own channel (its arguments, or Claude
//!   Code's mounted append file), `prompts/recipe/<op>.md` byte for byte as both `AGENTS.md` and
//!   `CLAUDE.md` in the workspace, `prompts/user/<harness>-<op>.md` filled as its prompt, and the
//!   line's proxy key.
//! * `keep` is applied when a node ends, to what the node changed: a kept path stays as the node
//!   left it, and every other path the node added, changed or deleted is as it was before the node
//!   ran. A `when` is read on the workspace as the node left it.
//! * `max` counts the takes of one edge in one run of the seat.
//! * `no route`, a node with no edge to take, ends the seat with no answer: its row's verdict holds
//!   `no route` and its `answer` is null, and nothing is commented.
//! * A node stopped at the wall limit ends the seat as B-74 ends a one-session seat: checked, its
//!   row's `after_wall` true. A node stopped by the token budget ends it stopped, unchecked, its
//!   verdict `stopped: TokenBudget`. The nodes share one budget: each starts with what is left.
//! * An invalid graph, or one whose file is missing, refuses its line on the pass: no container
//!   starts on its key, the other lines run, and the controller's log or standard error names the
//!   rule the graph broke.
#![allow(dead_code)]

mod b78_common;

use b78_common::*;

// ---- nodes in order -------------------------------------------------------------------------

#[test]
fn a_graph_seat_runs_each_node_in_its_own_container_in_order() {
    let w = graph_rerun("in-order", GRAPH_B);
    w.run_ok(&[]);
    assert_eq!(sequence(&w, "rig-b"), pairs(&[B1, B2, B3]), "B1, then B2, then B3: {}", w.controller_log());
    let ev = events(&w);
    for n in 1..3 {
        assert!(
            at(&ev, &format!("END key-rig-b {n}")) < at(&ev, &format!("START key-rig-b {}", n + 1)),
            "node {n} ends before node {} starts: {ev:?}",
            n + 1
        );
    }
}

#[test]
fn each_node_finds_its_ops_recipe_part_as_agents_md_and_claude_md() {
    let w = graph_rerun("recipe-part", GRAPH_B);
    w.run_ok(&[]);
    let nodes = seen(&w, "rig-b");
    assert_eq!(nodes.len(), 3, "the control: three nodes ran: {}", w.controller_log());
    for (node, op) in nodes.iter().zip(["plan", "build", "review"]) {
        for f in ["AGENTS.md", "CLAUDE.md"] {
            assert_eq!(node.file(f), Some(recipe(op)), "node {} ({op}) finds prompts/recipe/{op}.md as {f}", node.n);
        }
    }
}

#[test]
fn each_node_is_given_its_ops_user_prompt_for_its_harness() {
    let w = graph_rerun("user-prompt", GRAPH_B);
    w.run_ok(&[]);
    let nodes = seen(&w, "rig-b");
    assert_eq!(nodes.len(), 3, "the control: three nodes ran: {}", w.controller_log());
    for (node, (h, op)) in nodes.iter().zip([("pi", "plan"), ("claude-code", "build"), ("codex", "review")]) {
        assert!(
            node.stdin.starts_with(&node_prompt_head(h, op, 1)),
            "node {} is given prompts/user/{h}-{op}.md, filled: {:?}",
            node.n,
            node.stdin
        );
    }
}

#[test]
fn each_node_is_given_its_own_harness_and_model_adapters() {
    let w = graph_rerun("adapters", GRAPH_B);
    w.run_ok(&[]);
    let nodes = seen(&w, "rig-b");
    assert_eq!(nodes.len(), 3, "the control: three nodes ran: {}", w.controller_log());
    let all = [B1, B2, B3];
    for (node, (h, m)) in nodes.iter().zip(all) {
        let channel = node.channel();
        assert!(channel.contains(harness_adapter(h).trim()), "node {} is given {h}'s adapter: {channel}", node.n);
        assert!(channel.contains(model_adapter(m).trim()), "node {} is given {m}'s adapter: {channel}", node.n);
        for (oh, om) in all.iter().filter(|(oh, om)| (*oh, *om) != (h, m)) {
            assert!(!channel.contains(harness_adapter(oh).trim()), "node {} is not given {oh}'s adapter: {channel}", node.n);
            assert!(!channel.contains(model_adapter(om).trim()), "node {} is not given {om}'s adapter: {channel}", node.n);
        }
    }
}

#[test]
fn every_node_runs_on_the_lines_proxy_key_and_no_other() {
    let w = graph_rerun("line-key", GRAPH_B);
    w.run_ok(&[]);
    let nodes = seen(&w, "rig-b");
    assert_eq!(nodes.len(), 3, "the control: three nodes ran on key-rig-b: {}", w.controller_log());
    for node in &nodes {
        let keys: Vec<&str> = node.argv.lines().filter(|a| a.contains("_API_KEY=")).collect();
        assert!(!keys.is_empty() && keys.iter().all(|k| k.ends_with("=key-rig-b")), "node {}: {keys:?}", node.n);
    }
}

#[test]
fn a_rig_without_a_graph_runs_as_one_session_with_the_whole_recipe() {
    let mut w = World::new("one-session", RIGS_B_GRAPH);
    w.graph("b", GRAPH_B);
    rerun_issue(&mut w, 12, 1, &["rig-b", "rig-c"]);
    earlier_suite(&w, 1, 9, &GOOD_SUITE);
    w.run_ok(&[]);
    assert_eq!(seen(&w, "rig-b").len(), 3, "the control: line B ran its graph: {}", w.controller_log());
    let c = seen(&w, "rig-c");
    assert_eq!(c.len(), 1, "line C is one session: {}", w.controller_log());
    assert_eq!(c[0].who(), ("pi".to_string(), "coder".to_string()));
    let whole = format!("{}{}", recipe("plan"), recipe("build"));
    assert_eq!(c[0].file("AGENTS.md"), Some(whole.clone()), "the whole recipe, plan then build");
    assert_eq!(c[0].file("CLAUDE.md"), Some(whole));
    assert!(c[0].stdin.starts_with("USER-pi-WHOLE for day 5 part 1."), "prompts/user/pi.md: {:?}", c[0].stdin);
    assert!(commented_rigs(&w, 12).contains(&"rig-c".to_string()), "line C's answer passes the suite: {}", w.controller_log());
}

// ---- keep -----------------------------------------------------------------------------------

/// Three nodes on pi: B1 to B2 keeps everything, B2 to B3 keeps only `PLAN.md` and `TESTS.md`.
const KEEP_GRAPH: &str = r#"
nodes = [
  { id = "B1", op = "plan",   harness = "pi", model = "coder",     provider = "litellm" },
  { id = "B2", op = "build",  harness = "pi", model = "workhorse", provider = "litellm" },
  { id = "B3", op = "review", harness = "pi", model = "glm-5.4",   provider = "litellm" },
]
edges = [
  { from = "B1", to = "B2", keep = "all" },
  { from = "B2", to = "B3", keep = ["PLAN.md", "TESTS.md"] },
  { from = "B3", to = "inspect", keep = "all" },
]
"#;

/// B1 writes the crate and four files; B2 changes two of them, deletes one, and adds three paths,
/// one in the crate; B3 changes nothing.
fn keep_world(name: &str) -> World {
    let w = graph_rerun(name, KEEP_GRAPH);
    let b1 = [
        crate_with(&w, DOUBLE),
        put(&w, "PLAN.md", "plan from B1\n"),
        put(&w, "NOTES.md", "notes from B1\n"),
        put(&w, "OLD.md", "old from B1\n"),
        put(&w, "docs/B1.md", "a doc from B1\n"),
    ]
    .concat();
    on_container(&w, "rig-b", 1, &b1);
    let b2 = [
        put(&w, "PLAN.md", "plan from B2\n"),
        put(&w, "TESTS.md", "tests from B2\n"),
        put(&w, "NOTES.md", "notes from B2\n"),
        put(&w, "SCRATCH.md", "scratch from B2\n"),
        put(&w, "day05/src/extra.rs", "// added by B2\n"),
        remove("OLD.md"),
    ]
    .concat();
    on_container(&w, "rig-b", 2, &b2);
    on_container(&w, "rig-b", 3, ":\n");
    w.run_ok(&[]);
    assert_eq!(seen(&w, "rig-b").len(), 3, "the control: three nodes ran: {}", w.controller_log());
    w
}

fn b3_finds(w: &World, rel: &str) -> Option<String> {
    seen(w, "rig-b")[2].file(rel)
}

#[test]
fn a_kept_path_crosses_the_edge_as_the_node_left_it() {
    let w = keep_world("kept");
    assert_eq!(b3_finds(&w, "PLAN.md").as_deref(), Some("plan from B2\n"), "a kept path B2 changed");
    assert_eq!(b3_finds(&w, "TESTS.md").as_deref(), Some("tests from B2\n"), "a kept path B2 added");
}

#[test]
fn a_path_the_node_added_and_the_edge_does_not_keep_is_deleted() {
    let w = keep_world("added");
    assert_eq!(b3_finds(&w, "SCRATCH.md"), None, "B2's scratch file is gone");
    assert_eq!(b3_finds(&w, "day05/src/extra.rs"), None, "so is the file B2 added to the crate");
    let files = &seen(&w, "rig-b")[2].files;
    assert!(!files.iter().any(|f| f == "SCRATCH.md" || f == "day05/src/extra.rs"), "{files:?}");
}

#[test]
fn a_path_the_node_changed_and_the_edge_does_not_keep_is_put_back() {
    let w = keep_world("changed");
    assert_eq!(b3_finds(&w, "NOTES.md").as_deref(), Some("notes from B1\n"), "NOTES.md as it was before B2 ran");
}

#[test]
fn a_path_the_node_deleted_and_the_edge_does_not_keep_comes_back() {
    let w = keep_world("deleted");
    assert_eq!(b3_finds(&w, "OLD.md").as_deref(), Some("old from B1\n"), "OLD.md as it was before B2 ran");
}

#[test]
fn keep_all_keeps_every_path_the_node_left() {
    let w = keep_world("all");
    let b2 = &seen(&w, "rig-b")[1];
    assert_eq!(b2.file("PLAN.md").as_deref(), Some("plan from B1\n"));
    assert_eq!(b2.file("NOTES.md").as_deref(), Some("notes from B1\n"));
    assert_eq!(b2.file("OLD.md").as_deref(), Some("old from B1\n"));
    assert_eq!(b2.file("docs/B1.md").as_deref(), Some("a doc from B1\n"));
    assert_eq!(b2.file("solution.sh").map(|s| s.contains("n * 2")), Some(true), "and B1's crate");
    assert_eq!(b2.file("day05/src/main.rs").as_deref(), Some("fn main() {}\n"));
}

// ---- when -----------------------------------------------------------------------------------

/// [`GRAPH_B`] with B3, the first review, writing `review` as `REVIEW.md`.
fn reviewed(name: &str, review: &str) -> World {
    let w = graph_rerun(name, GRAPH_B);
    on_container(&w, "rig-b", 3, &put(&w, "REVIEW.md", review));
    w.run_ok(&[]);
    w
}

#[test]
fn an_edge_whose_first_line_holds_is_taken_before_the_edges_after_it() {
    let w = reviewed("first-line-holds", "  verdict: changes  \n- the parser drops the last line\n");
    assert_eq!(sequence(&w, "rig-b"), pairs(&[B1, B2, B3, B2, B3]), "the review sends the build back once: {}", w.controller_log());
}

#[test]
fn an_edge_whose_first_line_does_not_hold_is_passed_over_for_the_next() {
    let w = reviewed("first-line-fails", "verdict: ok\n");
    assert_eq!(sequence(&w, "rig-b"), pairs(&[B1, B2, B3]), "the review passes the build to inspect: {}", w.controller_log());
}

#[test]
fn first_line_reads_only_the_files_first_line() {
    let w = reviewed("first-line-only", "notes first\nverdict: changes\n");
    assert_eq!(sequence(&w, "rig-b"), pairs(&[B1, B2, B3]), "`verdict: changes` on a later line does not hold: {}", w.controller_log());
}

/// B1 repeats, once, while it has written no `PLAN.md`.
const EXISTS_GRAPH: &str = r#"
nodes = [
  { id = "B1", op = "plan",  harness = "pi", model = "coder",     provider = "litellm" },
  { id = "B2", op = "build", harness = "pi", model = "workhorse", provider = "litellm" },
]
edges = [
  { from = "B1", to = "B1", keep = "all", max = 1, when = { file = "PLAN.md", exists = false }, feedback = "Write PLAN.md first." },
  { from = "B1", to = "B2", keep = "all" },
  { from = "B2", to = "inspect", keep = "all" },
]
"#;

const PLAN_B1: (&str, &str) = ("pi", "coder");
const BUILD_B2: (&str, &str) = ("pi", "workhorse");

#[test]
fn an_edge_with_exists_false_is_taken_while_the_file_is_absent() {
    let w = graph_rerun("exists-false-holds", EXISTS_GRAPH);
    on_container(&w, "rig-b", 1, ":\n");
    on_container(&w, "rig-b", 2, &put(&w, "PLAN.md", "the plan\n"));
    w.run_ok(&[]);
    assert_eq!(sequence(&w, "rig-b"), pairs(&[PLAN_B1, PLAN_B1, BUILD_B2]), "{}", w.controller_log());
}

#[test]
fn an_edge_with_exists_false_is_passed_over_once_the_file_is_there() {
    let w = graph_rerun("exists-false-fails", EXISTS_GRAPH);
    on_container(&w, "rig-b", 1, &put(&w, "PLAN.md", "the plan\n"));
    w.run_ok(&[]);
    assert_eq!(sequence(&w, "rig-b"), pairs(&[PLAN_B1, BUILD_B2]), "{}", w.controller_log());
}

/// B1 repeats, once, after a session that made no tool call.
const TOOLS_GRAPH: &str = r#"
nodes = [
  { id = "B1", op = "plan",  harness = "pi", model = "coder",     provider = "litellm" },
  { id = "B2", op = "build", harness = "pi", model = "workhorse", provider = "litellm" },
]
edges = [
  { from = "B1", to = "B1", keep = "all", max = 1, when = { tool_calls = 0 }, feedback = "You made no tool call. Do the task." },
  { from = "B1", to = "B2", keep = "all" },
  { from = "B2", to = "inspect", keep = "all" },
]
"#;

#[test]
fn an_edge_with_tool_calls_0_is_taken_after_a_session_that_made_no_tool_call() {
    let w = graph_rerun("no-tools-holds", TOOLS_GRAPH);
    stream_of(&w, "rig-b", 1, &pi_stream(40, 4, 0));
    w.run_ok(&[]);
    assert_eq!(sequence(&w, "rig-b"), pairs(&[PLAN_B1, PLAN_B1, BUILD_B2]), "{}", w.controller_log());
}

#[test]
fn an_edge_with_tool_calls_0_is_passed_over_after_a_session_that_made_one() {
    let w = graph_rerun("no-tools-fails", TOOLS_GRAPH);
    stream_of(&w, "rig-b", 1, &pi_stream(40, 4, 1));
    w.run_ok(&[]);
    assert_eq!(sequence(&w, "rig-b"), pairs(&[PLAN_B1, BUILD_B2]), "{}", w.controller_log());
}

/// B1 has two conditional edges, to B3 and to B2, then a sure one to B2; `first` and `second`
/// are the conditional edges in the order the file lists them.
fn order_graph(first: &str, second: &str) -> String {
    format!(
        r#"
nodes = [
  {{ id = "B1", op = "plan",   harness = "pi", model = "coder",     provider = "litellm" }},
  {{ id = "B2", op = "build",  harness = "pi", model = "workhorse", provider = "litellm" }},
  {{ id = "B3", op = "review", harness = "pi", model = "glm-5.4",   provider = "litellm" }},
]
edges = [
  {first},
  {second},
  {{ from = "B1", to = "B2", keep = "all" }},
  {{ from = "B2", to = "inspect", keep = "all" }},
  {{ from = "B3", to = "inspect", keep = "all" }},
]
"#
    )
}

const TO_B3_ON_FIRST_LINE: &str = r#"{ from = "B1", to = "B3", keep = "all", when = { file = "ROUTE.md", first_line = "review" } }"#;
const TO_B2_ON_EXISTS: &str = r#"{ from = "B1", to = "B2", keep = "all", when = { file = "ROUTE.md", exists = true } }"#;
const REVIEW_B3: (&str, &str) = ("pi", "glm-5.4");

#[test]
fn of_two_edges_whose_whens_hold_the_one_first_in_the_file_is_taken() {
    let w = graph_rerun("order-first", &order_graph(TO_B3_ON_FIRST_LINE, TO_B2_ON_EXISTS));
    on_container(&w, "rig-b", 1, &put(&w, "ROUTE.md", "review\n"));
    w.run_ok(&[]);
    assert_eq!(sequence(&w, "rig-b"), pairs(&[PLAN_B1, REVIEW_B3]), "both hold, and the edge to B3 is first: {}", w.controller_log());
}

#[test]
fn the_same_two_edges_listed_the_other_way_round_take_the_other() {
    let w = graph_rerun("order-second", &order_graph(TO_B2_ON_EXISTS, TO_B3_ON_FIRST_LINE));
    on_container(&w, "rig-b", 1, &put(&w, "ROUTE.md", "review\n"));
    w.run_ok(&[]);
    assert_eq!(sequence(&w, "rig-b"), pairs(&[PLAN_B1, BUILD_B2]), "both hold, and the edge to B2 is first: {}", w.controller_log());
}

// ---- max and feedback -----------------------------------------------------------------------

#[test]
fn an_edges_max_is_spent_after_that_many_takes() {
    let w = graph_rerun("max-two", &GRAPH_B.replace("max = 1,", "max = 2,"));
    // Every review asks for changes, so only the bound ends the loop.
    for n in [3, 5, 7] {
        on_container(&w, "rig-b", n, &put(&w, "REVIEW.md", "verdict: changes\n"));
    }
    w.run_ok(&[]);
    assert_eq!(
        sequence(&w, "rig-b"),
        pairs(&[B1, B2, B3, B2, B3, B2, B3]),
        "the loop is taken twice, then the review goes on to inspect: {}",
        w.controller_log()
    );
}

#[test]
fn an_edges_feedback_fills_the_next_nodes_prompt() {
    let w = reviewed("feedback", "verdict: changes\n- the parser drops the last line\n");
    let nodes = seen(&w, "rig-b");
    assert_eq!(nodes.len(), 5, "the control: the review sent the build back: {}", w.controller_log());
    assert!(!nodes[1].stdin.contains(REVIEW_FEEDBACK), "the first build has no review to address: {:?}", nodes[1].stdin);
    assert!(nodes[3].stdin.starts_with(&node_prompt_head("claude-code", "build", 1)), "{:?}", nodes[3].stdin);
    let slot = nodes[3].stdin.split_once("FEEDBACK<").map(|(_, rest)| rest).unwrap_or_default();
    assert!(slot.contains(REVIEW_FEEDBACK), "the second build's {{feedback}} holds the edge's feedback: {:?}", nodes[3].stdin);
}

// ---- no route -------------------------------------------------------------------------------

/// B2 goes back to B1 once; after that it reaches inspect only when it has written `DONE`.
const NO_ROUTE_GRAPH: &str = r#"
nodes = [
  { id = "B1", op = "plan",  harness = "pi", model = "coder",     provider = "litellm" },
  { id = "B2", op = "build", harness = "pi", model = "workhorse", provider = "litellm" },
]
edges = [
  { from = "B1", to = "B2", keep = "all" },
  { from = "B2", to = "B1", keep = "all", max = 1 },
  { from = "B2", to = "inspect", keep = "all", when = { file = "DONE", exists = true } },
]
"#;

#[test]
fn a_node_with_no_edge_left_to_take_ends_the_seat_with_no_answer_and_says_no_route() {
    let w = graph_rerun("no-route", NO_ROUTE_GRAPH);
    w.run_ok(&[]);
    assert_eq!(sequence(&w, "rig-b"), pairs(&[PLAN_B1, BUILD_B2, PLAN_B1, BUILD_B2]), "{}", w.controller_log());
    let row = row_of(&w, "rig-b");
    assert!(verdict(&row).contains("no route"), "the record says no route: {row}");
    assert!(row["answer"].is_null(), "no answer: {row}");
    assert!(commented_rigs(&w, 12).is_empty(), "nothing goes to the gate: {}", w.controller_log());
}

// ---- the seat's limits ----------------------------------------------------------------------

/// The world's `config/rigs.toml` with `[limits]` set to `limits`, as `limits = { ... }`.
fn limits(w: &World, limits: &str) {
    let rigs = RIGS_B_GRAPH.replacen("rigs = {", &format!("limits = {{ {limits} }},\n  rigs = {{"), 1);
    std::fs::write(w.af.join("config/rigs.toml"), rigs).unwrap();
}

#[test]
fn a_node_at_the_wall_limit_takes_no_edge_and_the_seat_ends_as_a_one_session_seat_does() {
    let w = graph_rerun("wall", GRAPH_B);
    hang(&w, "rig-b", 2);
    limits(&w, "wall_seconds = 4");
    w.run_ok(&[]);
    assert_eq!(sequence(&w, "rig-b"), pairs(&[B1, B2]), "no review after the build hit the wall: {}", w.controller_log());
    let row = row_of(&w, "rig-b");
    assert_eq!(row["after_wall"], true, "checked after the wall limit, as B-74 checks one session: {row}");
    assert!(verdict(&row).contains("after the wall limit"), "{row}");
}

#[test]
fn a_node_over_the_token_budget_takes_no_edge_and_the_seat_ends_stopped() {
    let w = graph_rerun("budget", GRAPH_B);
    bigtokens(&w, "rig-b", 2);
    hang(&w, "rig-b", 2);
    limits(&w, "tokens = 100");
    w.run_ok(&[]);
    assert_eq!(sequence(&w, "rig-b"), pairs(&[B1, B2]), "no review after the build spent the budget: {}", w.controller_log());
    let row = row_of(&w, "rig-b");
    assert!(verdict(&row).starts_with("stopped") && verdict(&row).contains("TokenBudget"), "stopped, unchecked: {row}");
    assert!(row["answer"].is_null(), "{row}");
}

/// Two nodes on pi, so each stream is counted in pi's format.
const PI_PAIR: &str = r#"
nodes = [
  { id = "B1", op = "plan",  harness = "pi", model = "coder",     provider = "litellm" },
  { id = "B2", op = "build", harness = "pi", model = "workhorse", provider = "litellm" },
]
edges = [
  { from = "B1", to = "B2", keep = "all" },
  { from = "B2", to = "inspect", keep = "all" },
]
"#;

#[test]
fn the_nodes_share_the_seats_token_budget() {
    let w = graph_rerun("shared-budget", PI_PAIR);
    // Each node alone is under the seat's 1000 tokens; together they pass it.
    stream_of(&w, "rig-b", 1, &pi_stream(590, 10, 1));
    stream_of(&w, "rig-b", 2, &pi_stream(590, 10, 1));
    hang(&w, "rig-b", 2);
    limits(&w, "tokens = 1000, wall_seconds = 20");
    w.run_ok(&[]);
    assert_eq!(sequence(&w, "rig-b"), pairs(&[PLAN_B1, BUILD_B2]), "{}", w.controller_log());
    let row = row_of(&w, "rig-b");
    assert!(verdict(&row).contains("TokenBudget"), "B2 starts with the 400 tokens B1 left, and passes them: {row}");
}

// ---- inspect --------------------------------------------------------------------------------

#[test]
fn inspect_builds_the_crate_and_checks_it_against_the_suite_and_the_input() {
    let w = graph_rerun("inspect-pass", PI_PAIR);
    on_container(&w, "rig-b", 2, &crate_with(&w, DOUBLE));
    w.run_ok(&[]);
    assert_eq!(seen(&w, "rig-b").len(), 2, "the control: both nodes ran: {}", w.controller_log());
    let results = w.new_results_on(12);
    assert_eq!(results.len(), 1, "a rerun's passing answer goes to the gate alone: {}", w.controller_log());
    assert_eq!((results[0].rig.as_str(), results[0].answer.as_deref()), ("rig-b", Some("42")));
    let row = row_of(&w, "rig-b");
    assert_eq!(row["gate_path"], "suite", "{row}");
    assert_eq!(row["answer"], "42", "{row}");
}

#[test]
fn inspect_finds_a_crate_that_fails_the_suite_as_it_would_for_one_session() {
    let w = graph_rerun("inspect-fail", PI_PAIR);
    on_container(&w, "rig-b", 2, &crate_with(&w, WRONG));
    w.run_ok(&[]);
    assert_eq!(seen(&w, "rig-b").len(), 2, "the control: both nodes ran: {}", w.controller_log());
    let row = row_of(&w, "rig-b");
    assert!(verdict(&row).contains("failed the suite"), "{row}");
    assert!(commented_rigs(&w, 12).is_empty(), "{}", w.controller_log());
}

// ---- a graph the check refuses --------------------------------------------------------------

/// A world whose line B names `graph`, on a rerun limited to lines B and C.
fn refused_world(name: &str) -> World {
    let mut w = World::new(name, RIGS_B_GRAPH);
    rerun_issue(&mut w, 12, 1, &["rig-b", "rig-c"]);
    earlier_suite(&w, 1, 9, &GOOD_SUITE);
    w
}

#[test]
fn an_invalid_graph_refuses_its_line_and_the_other_lines_run() {
    let w = refused_world("invalid-graph");
    // The review loop has lost its bound.
    w.graph("b", &GRAPH_B.replace("max = 1,", ""));
    let out = w.run(&[]);
    assert!(seen(&w, "rig-b").is_empty(), "no container starts on line B's key: {}", w.controller_log());
    assert_eq!(seen(&w, "rig-c").len(), 1, "line C runs: {}", w.controller_log());
    assert_eq!(commented_rigs(&w, 12), ["rig-c"], "{}", w.controller_log());
    let said = format!("{}{}", w.controller_log(), String::from_utf8_lossy(&out.stderr));
    assert!(said.contains("bounded-loops"), "the controller names the rule line B's graph broke: {said}");
}

#[test]
fn a_missing_graph_file_refuses_its_line_and_the_other_lines_run() {
    let w = refused_world("missing-graph");
    w.run(&[]);
    assert!(seen(&w, "rig-b").is_empty(), "no container starts on line B's key: {}", w.controller_log());
    assert_eq!(seen(&w, "rig-c").len(), 1, "line C runs: {}", w.controller_log());
    assert_eq!(commented_rigs(&w, 12), ["rig-c"], "{}", w.controller_log());
}
