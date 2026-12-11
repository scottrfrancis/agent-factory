//! Acceptance tests for B-88, graph nodes that name a rig class (docs/plan.md#rigs-in-configuration):
//! a node names a `class` and a `provider` in place of `harness`, `model` and `provider`, or still
//! names `harness` and `model`, which makes an unnamed class.
//!
//! API fixed by these tests, in `factory_core::graph`:
//!
//! * `Node` gains `pub class: String`, `pub adapter: String` and `pub image: String`. After
//!   `Graph::parse` `class` is the class the node names, or `""` for a node naming `harness` and
//!   `model`. A node naming a class has an empty `harness` and `model` until it is resolved, and
//!   `adapter` and `image` are empty for every node until then.
//! * `Graph::resolve(&mut self, classes: &Classes) -> Result<(), factory_core::Error>`: gives each
//!   node its class's harness, model, adapter and image; an inline node gets its harness's and
//!   model's unnamed class (`Classes::unnamed`). A node naming a class `classes` lacks is an
//!   error naming the node's id and the class.
//! * `Graph::parse` refuses a node that names `class` beside `harness` or `model`, a node that
//!   names a class without a `provider`, and still refuses an unknown key. `class` is a name of
//!   the same pattern as a harness name.

use factory_core::classes::Classes;
use factory_core::graph::Graph;

const CLASSES: &str = r#"[images]
claude-code = "af-puzzle:stage0"
pi = "af-puzzle:stage0"
codex = "af-puzzle:stage0"

[classes]
pi-opus = { harness = "pi", model = "claude-opus-5-5" }
claude-code-haiku = { harness = "claude-code", model = "claude-haiku-5-5", adapter = "haiku-lite", image = "af-puzzle:own" }
codex-kimi = { harness = "codex", model = "kimi-k3" }
"#;

const EDGES: &str = r#"
edges = [
  { from = "B1", to = "B2", keep = ["PLAN.md"] },
  { from = "B2", to = "B3", keep = "all" },
  { from = "B3", to = "inspect", keep = "all" },
]
"#;

fn graph_text(nodes: &str) -> String {
    format!("nodes = [\n{nodes}\n]\n{EDGES}")
}

const BY_CLASS: &str = r#"
  { id = "B1", op = "plan",   class = "pi-opus",           provider = "litellm" },
  { id = "B2", op = "build",  class = "claude-code-haiku", provider = "litellm" },
  { id = "B3", op = "review", harness = "codex", model = "kimi-k3", provider = "litellm" },
"#;

fn classes() -> Classes {
    Classes::parse(CLASSES).unwrap()
}

#[test]
fn a_node_names_a_class_and_a_provider_in_place_of_a_harness_and_a_model() {
    let g = Graph::parse(&graph_text(BY_CLASS)).expect("the graph parses");
    assert_eq!(g.nodes[0].class, "pi-opus");
    assert_eq!(g.nodes[0].provider, "litellm");
    assert_eq!(g.nodes[1].class, "claude-code-haiku");
}

#[test]
fn a_node_naming_harness_and_model_has_no_class_name() {
    let g = Graph::parse(&graph_text(BY_CLASS)).unwrap();
    assert_eq!(g.nodes[2].class, "");
    assert_eq!((g.nodes[2].harness.as_str(), g.nodes[2].model.as_str()), ("codex", "kimi-k3"));
}

#[test]
fn a_node_naming_a_class_beside_a_harness_is_refused() {
    let text = graph_text(
        r#"{ id = "B1", op = "plan", class = "pi-opus", harness = "pi", provider = "litellm" },
  { id = "B2", op = "build", class = "pi-opus", provider = "litellm" },
  { id = "B3", op = "review", class = "pi-opus", provider = "litellm" },"#,
    );
    let e = Graph::parse(&text).unwrap_err().to_string();
    assert!(e.contains("class") && e.contains("harness"), "{e}");
}

#[test]
fn a_node_naming_a_class_beside_a_model_is_refused() {
    let text = graph_text(
        r#"{ id = "B1", op = "plan", class = "pi-opus", model = "coder", provider = "litellm" },
  { id = "B2", op = "build", class = "pi-opus", provider = "litellm" },
  { id = "B3", op = "review", class = "pi-opus", provider = "litellm" },"#,
    );
    assert!(Graph::parse(&text).is_err());
}

#[test]
fn a_node_naming_a_class_without_a_provider_is_refused() {
    let text = graph_text(
        r#"{ id = "B1", op = "plan", class = "pi-opus" },
  { id = "B2", op = "build", class = "pi-opus", provider = "litellm" },
  { id = "B3", op = "review", class = "pi-opus", provider = "litellm" },"#,
    );
    let e = Graph::parse(&text).unwrap_err().to_string();
    assert!(e.contains("provider"), "{e}");
}

#[test]
fn a_class_name_that_is_not_a_part_name_is_refused() {
    let text = graph_text(
        r#"{ id = "B1", op = "plan", class = "../pi-opus", provider = "litellm" },
  { id = "B2", op = "build", class = "pi-opus", provider = "litellm" },
  { id = "B3", op = "review", class = "pi-opus", provider = "litellm" },"#,
    );
    assert!(Graph::parse(&text).is_err());
}

#[test]
fn resolving_gives_a_node_its_classs_harness_model_adapter_and_image() {
    let mut g = Graph::parse(&graph_text(BY_CLASS)).unwrap();
    g.resolve(&classes()).expect("every class exists");
    let b1 = &g.nodes[0];
    assert_eq!((b1.harness.as_str(), b1.model.as_str(), b1.adapter.as_str(), b1.image.as_str()), ("pi", "claude-opus-5-5", "claude-opus-5-5", "af-puzzle:stage0"));
    let b2 = &g.nodes[1];
    assert_eq!((b2.harness.as_str(), b2.model.as_str(), b2.adapter.as_str(), b2.image.as_str()), ("claude-code", "claude-haiku-5-5", "haiku-lite", "af-puzzle:own"));
}

#[test]
fn resolving_gives_an_inline_node_the_default_adapter_and_its_harnesss_image() {
    let mut g = Graph::parse(&graph_text(BY_CLASS)).unwrap();
    g.resolve(&classes()).unwrap();
    let b3 = &g.nodes[2];
    assert_eq!((b3.class.as_str(), b3.adapter.as_str(), b3.image.as_str()), ("", "kimi-k3", "af-puzzle:stage0"));
}

#[test]
fn resolving_a_node_naming_a_class_that_does_not_exist_is_an_error_naming_the_node_and_the_class() {
    let text = graph_text(
        r#"{ id = "B1", op = "plan", class = "pi-ghost", provider = "litellm" },
  { id = "B2", op = "build", class = "pi-opus", provider = "litellm" },
  { id = "B3", op = "review", class = "pi-opus", provider = "litellm" },"#,
    );
    let mut g = Graph::parse(&text).unwrap();
    let e = g.resolve(&classes()).unwrap_err().to_string();
    assert!(e.contains("B1") && e.contains("pi-ghost"), "{e}");
}
