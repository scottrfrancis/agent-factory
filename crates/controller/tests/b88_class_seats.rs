//! Acceptance tests for B-88, seats that run a rig class (docs/plan.md#rigs-in-configuration,
//! ADR-0022): a rig and a graph node naming a class run with that class's harness, model, adapter
//! and image; a name that is no class is refused and seated nowhere; the inline form makes an
//! unnamed class; each row and each graph node records its class; a rig's own key is the one its
//! seat runs on.
//!
//! The real `controller` binary runs reruns of day 5 part 1 from `$AF_HOME` (tests/b88_common),
//! with `config/classes.toml` and `config/rigs.toml` in the world, against the fake `docker`
//! of B-78. A container's harness and model are its `who`; its image is a word of its `argv`;
//! the adapters it was given are in its `channel`.
//!
//! Interfaces fixed here, beyond the configuration's own: a row's `class` is the class's name,
//! `""` for an unnamed class, and a graph node's entry in the row's `nodes` has its own `class`.
//! A graph seat's own `class` is that of the node its row is recorded as (`record_as`), as its
//! harness and model are. A rig or node naming a class that is not in `config/classes.toml` is
//! logged (the log or standard error names the rig and the class), seated nowhere and recorded
//! nowhere, and the pass goes on with the other rigs.

mod b88_common;

use b88_common::*;

/// Line C on a class, line B as a graph of classes.
fn by_class(rigs: &str) -> String {
    rigs_toml(LIMITS, rigs, ROLES)
}

const GRAPH_OF_CLASSES: &str = r#"# plan, build, review, each node a rig class
nodes = [
  { id = "B1", op = "plan",   class = "pi-opus",      provider = "litellm" },
  { id = "B2", op = "build",  class = "pi-coder-own", provider = "litellm" },
  { id = "B3", op = "review", class = "codex-kimi",   provider = "litellm" },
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

fn one_rig(name: &str, rig_c: &str) -> World {
    rerun_world(name, &by_class(&format!("rig-c = {rig_c}")), &classes_toml(), &["rig-c"])
}

// ---- a rig naming a class ----------------------------------------------------------------

#[test]
fn a_rig_naming_a_class_runs_with_the_classs_harness_and_model() {
    let w = one_rig("rig-class", "{ class = \"pi-workhorse\", provider = \"litellm\" }");
    w.run_ok(&[]);
    assert_eq!(sequence(&w, "rig-c"), pairs(&[("pi", "workhorse")]), "{}", w.controller_log());
}

#[test]
fn a_rig_naming_a_class_runs_in_the_classs_own_image() {
    let w = one_rig("rig-image-own", "{ class = \"pi-coder-own\", provider = \"litellm\" }");
    w.run_ok(&[]);
    let seen = seen(&w, "rig-c");
    assert_eq!(seen.len(), 1, "{}", w.controller_log());
    assert!(seen[0].argv.contains("af-puzzle:own"), "the class's image: {}", seen[0].argv);
    assert!(!seen[0].argv.contains("af-puzzle:stage0"), "not the harness's: {}", seen[0].argv);
}

#[test]
fn a_rig_naming_a_class_with_no_image_runs_in_its_harnesss_image() {
    let w = rerun_world(
        "rig-image-default",
        &by_class("rig-c = { class = \"pi-coder\", provider = \"litellm\" }"),
        &classes_toml_with_pi_image("af-puzzle:pi-test"),
        &["rig-c"],
    );
    w.run_ok(&[]);
    let seen = seen(&w, "rig-c");
    assert_eq!(seen.len(), 1, "{}", w.controller_log());
    assert!(seen[0].argv.contains("af-puzzle:pi-test"), "the harness's image from [images]: {}", seen[0].argv);
    assert!(!seen[0].argv.contains("af-puzzle:stage0"), "{}", seen[0].argv);
}

#[test]
fn a_rig_naming_a_class_is_given_the_classs_model_adapter() {
    let w = one_rig("rig-adapter-named", "{ class = \"pi-coder-lite\", provider = \"litellm\" }");
    w.run_ok(&[]);
    let seen = seen(&w, "rig-c");
    assert_eq!(seen.len(), 1, "{}", w.controller_log());
    assert!(seen[0].channel().contains(model_adapter("coder-lite").trim()), "the class's adapter: {}", seen[0].channel());
    assert!(!seen[0].channel().contains(model_adapter("coder").trim()), "not the model's: {}", seen[0].channel());
    assert_eq!(seen[0].who(), ("pi".to_string(), "coder".to_string()), "the model is still the class's model");
}

#[test]
fn a_class_with_no_adapter_of_its_own_is_given_its_models_adapter() {
    let w = one_rig("rig-adapter-default", "{ class = \"pi-coder\", provider = \"litellm\" }");
    w.run_ok(&[]);
    let seen = seen(&w, "rig-c");
    assert_eq!(seen.len(), 1, "{}", w.controller_log());
    assert!(seen[0].channel().contains(model_adapter("coder").trim()), "{}", seen[0].channel());
    assert!(seen[0].channel().contains(harness_adapter("pi").trim()), "and the harness's: {}", seen[0].channel());
}

#[test]
fn a_rigs_row_records_its_class() {
    let w = one_rig("rig-row-class", "{ class = \"pi-workhorse\", provider = \"litellm\" }");
    w.run_ok(&[]);
    let row = row_of(&w, "rig-c");
    assert_eq!(row["class"], "pi-workhorse", "{row}");
    assert_eq!((row["harness"].as_str(), row["model"].as_str()), (Some("pi"), Some("workhorse")), "{row}");
}

// ---- the inline form ---------------------------------------------------------------------

fn inline() -> World {
    rerun_world(
        "rig-inline",
        &by_class("rig-c = { harness = \"pi\", model = \"coder\", provider = \"litellm\" }"),
        &classes_toml_with_pi_image("af-puzzle:pi-test"),
        &["rig-c"],
    )
}

#[test]
fn the_inline_form_runs_with_that_harness_and_model_in_the_harnesss_image() {
    let w = inline();
    w.run_ok(&[]);
    let seen = seen(&w, "rig-c");
    assert_eq!(seen.len(), 1, "{}", w.controller_log());
    assert_eq!(seen[0].who(), ("pi".to_string(), "coder".to_string()));
    assert!(seen[0].argv.contains("af-puzzle:pi-test"), "the harness's image from [images]: {}", seen[0].argv);
}

#[test]
fn the_inline_form_is_given_the_models_adapter() {
    let w = inline();
    w.run_ok(&[]);
    let seen = seen(&w, "rig-c");
    assert!(seen[0].channel().contains(model_adapter("coder").trim()), "{}", seen[0].channel());
}

#[test]
fn the_inline_forms_row_records_the_empty_class() {
    let w = inline();
    w.run_ok(&[]);
    let row = row_of(&w, "rig-c");
    assert_eq!(row["class"], "", "an unnamed class is recorded as the empty string: {row}");
}

// ---- a class that does not exist ---------------------------------------------------------

#[test]
fn a_rig_naming_a_class_that_does_not_exist_is_seated_nowhere_and_the_other_rigs_run() {
    let rigs = by_class("rig-b = { class = \"pi-ghost\", provider = \"litellm\" }\nrig-c = { class = \"pi-workhorse\", provider = \"litellm\" }");
    let w = rerun_world("rig-missing-class", &rigs, &classes_toml(), &["rig-b", "rig-c"]);
    let out = w.run(&[]);
    assert_eq!(sequence(&w, "rig-c"), pairs(&[("pi", "workhorse")]), "the control: rig-c ran: {}", said(&w, &out));
    assert!(seen(&w, "rig-b").is_empty(), "rig-b ran: {}", w.log("docker.log"));
    assert!(puzzle_rows(&w).iter().all(|r| r["rig"] != "rig-b"), "no row for rig-b: {:?}", puzzle_rows(&w));
}

#[test]
fn a_rig_naming_a_class_that_does_not_exist_is_refused_in_words_naming_the_rig_and_the_class() {
    let rigs = by_class("rig-b = { class = \"pi-ghost\", provider = \"litellm\" }\nrig-c = { class = \"pi-workhorse\", provider = \"litellm\" }");
    let w = rerun_world("rig-missing-class-says", &rigs, &classes_toml(), &["rig-b", "rig-c"]);
    let out = w.run(&[]);
    let said = said(&w, &out);
    assert!(said.contains("rig-b") && said.contains("pi-ghost"), "{said}");
}

// ---- a graph node naming a class ---------------------------------------------------------

fn graph_world(name: &str, graph: &str) -> World {
    let rigs = by_class("rig-b = { graph = \"b\" }\nrig-c = { class = \"pi-coder\", provider = \"litellm\" }");
    let w = rerun_world(name, &rigs, &classes_toml(), &["rig-b"]);
    w.graph("b", graph);
    w
}

#[test]
fn a_graph_node_naming_a_class_runs_with_the_classs_harness_and_model() {
    let w = graph_world("node-class", GRAPH_OF_CLASSES);
    w.run_ok(&[]);
    assert_eq!(
        sequence(&w, "rig-b"),
        pairs(&[("pi", "claude-opus-5-5"), ("pi", "coder"), ("codex", "kimi-k3")]),
        "{}",
        w.controller_log()
    );
}

#[test]
fn each_graph_node_runs_in_its_own_classs_image() {
    let w = graph_world("node-image", GRAPH_OF_CLASSES);
    w.run_ok(&[]);
    let seen = seen(&w, "rig-b");
    assert_eq!(seen.len(), 3, "{}", w.controller_log());
    assert!(!seen[0].argv.contains("af-puzzle:own"), "B1's class has no image of its own: {}", seen[0].argv);
    assert!(seen[1].argv.contains("af-puzzle:own"), "B2's class names an image: {}", seen[1].argv);
    assert!(!seen[2].argv.contains("af-puzzle:own"), "B3's class has none: {}", seen[2].argv);
}

#[test]
fn each_graph_node_is_given_its_own_classs_adapter() {
    let graph = GRAPH_OF_CLASSES.replace("class = \"pi-coder-own\"", "class = \"pi-coder-lite\"");
    let w = graph_world("node-adapter", &graph);
    w.run_ok(&[]);
    let seen = seen(&w, "rig-b");
    assert_eq!(seen.len(), 3, "{}", w.controller_log());
    assert!(seen[1].channel().contains(model_adapter("coder-lite").trim()), "B2: {}", seen[1].channel());
    assert!(!seen[1].channel().contains(model_adapter("coder").trim()), "B2 is not given the model's: {}", seen[1].channel());
    assert!(seen[0].channel().contains(model_adapter("claude-opus-5-5").trim()), "B1: {}", seen[0].channel());
    assert!(seen[2].channel().contains(model_adapter("kimi-k3").trim()), "B3: {}", seen[2].channel());
}

#[test]
fn a_graph_node_naming_a_class_that_does_not_exist_refuses_the_line_and_the_other_rigs_run() {
    let graph = GRAPH_OF_CLASSES.replace("class = \"pi-opus\"", "class = \"pi-ghost\"");
    let rigs = by_class("rig-b = { graph = \"b\" }\nrig-c = { class = \"pi-workhorse\", provider = \"litellm\" }");
    let mut w = world("node-missing-class", &rigs, &classes_toml());
    w.graph("b", &graph);
    rerun_issue(&mut w, 12, 1, &["rig-b", "rig-c"]);
    earlier_suite(&w, 1, 9, &GOOD_SUITE);
    let out = w.run(&[]);
    assert_eq!(sequence(&w, "rig-c"), pairs(&[("pi", "workhorse")]), "the control: rig-c ran: {}", said(&w, &out));
    assert!(seen(&w, "rig-b").is_empty(), "no node of rig-b ran: {}", w.log("docker.log"));
    let said = said(&w, &out);
    assert!(said.contains("rig-b") && said.contains("pi-ghost"), "{said}");
}

#[test]
fn a_graph_seats_row_records_each_nodes_class_and_its_own_as_the_recorded_nodes() {
    let w = graph_world("node-row-class", GRAPH_OF_CLASSES);
    w.run_ok(&[]);
    let row = row_of(&w, "rig-b");
    let classes: Vec<&str> = row["nodes"].as_array().expect("nodes").iter().map(|n| n["class"].as_str().unwrap_or("?")).collect();
    assert_eq!(classes, ["pi-opus", "pi-coder-own", "codex-kimi"], "{row}");
    assert_eq!(row["class"], "pi-coder-own", "the seat is recorded as its build node: {row}");
}

#[test]
fn a_graph_nodes_inline_harness_and_model_record_the_empty_class() {
    let graph = GRAPH_OF_CLASSES.replace(
        "class = \"codex-kimi\",   provider = \"litellm\"",
        "harness = \"codex\", model = \"kimi-k3\", provider = \"litellm\"",
    );
    let w = graph_world("node-inline", &graph);
    w.run_ok(&[]);
    let row = row_of(&w, "rig-b");
    let classes: Vec<&str> = row["nodes"].as_array().expect("nodes").iter().map(|n| n["class"].as_str().unwrap_or("?")).collect();
    assert_eq!(classes, ["pi-opus", "pi-coder-own", ""], "{row}");
}

// ---- a rig's own key ---------------------------------------------------------------------

#[test]
fn a_rig_naming_a_key_runs_its_seat_on_that_key() {
    let w = one_rig("rig-key", "{ class = \"pi-workhorse\", provider = \"litellm\", key = \"LITELLM_KEY_SPECIAL\" }");
    add_env(&w, "LITELLM_KEY_SPECIAL=key-special");
    w.run_ok(&[]);
    assert_eq!(seen(&w, "special").len(), 1, "the named key's container: {}", w.controller_log());
    assert!(seen(&w, "rig-c").is_empty(), "not the default key's: {}", w.log("docker.log"));
}
