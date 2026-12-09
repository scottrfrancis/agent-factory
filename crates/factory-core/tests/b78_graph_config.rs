//! Acceptance tests for B-78 (docs/plan.md#lines-as-graphs, ADR-0020): `config/rigs.toml` naming a
//! line's graph. A rig may set `graph`, the name of a file in `config/graphs/`, in place of
//! `harness`, `model` and `provider`. `graph` beside any of those three, or on a rig with a `host`
//! or `units`, makes the configuration invalid; a rig without `graph` reads as before.
//!
//! These tests use only `RigConfig::parse` and the `rigs` list, which exist today, so each fails on
//! its own assertion. Every refusal first checks that the same rig with `graph` alone is accepted,
//! so a refusal is the rule's and not today's refusal of an unknown key.
//!
//! Interfaces fixed here:
//!
//! * A graph rig is one of `RigConfig::rigs`, by its name, so every reader of the rig list (the
//!   controller's seating, `aoc-intake rerun DD P rig-b`'s check of the names it is given) finds
//!   it. What its `Rig` holds for harness, model and provider is left to the build.
//! * A refusal's message names `graph`.

use factory_core::RigConfig;

/// A config with `rig-b` as given and a one-session `rig-c`, in the inline form
/// `config/rigs.toml` takes.
fn with_rig_b(rig_b: &str) -> String {
    format!(
        "{{\n  rigs = {{\n    rig-b = {{ {rig_b} }},\n    rig-c = {{ harness = \"pi\", model = \"coder\", provider = \"litellm\" }},\n  }},\n}}"
    )
}

const GRAPH_ALONE: &str = r#"graph = "b""#;

fn accepted_alone() -> RigConfig {
    RigConfig::parse(&with_rig_b(GRAPH_ALONE))
        .unwrap_or_else(|e| panic!("a rig with graph = \"b\" in place of harness, model and provider is accepted: {e}"))
}

fn refused(rig_b: &str) {
    accepted_alone();
    let e = RigConfig::parse(&with_rig_b(rig_b))
        .err()
        .unwrap_or_else(|| panic!("rig-b = {{ {rig_b} }} makes the configuration invalid"));
    assert!(e.to_string().contains("graph"), "the error names graph: {e}");
}

#[test]
fn a_rig_may_name_a_graph_in_place_of_harness_model_and_provider() {
    accepted_alone();
}

#[test]
fn the_document_form_takes_a_graph_too() {
    let doc = "[rigs.rig-b]\ngraph = \"b\"\n\n[rigs.rig-c]\nharness = \"pi\"\nmodel = \"coder\"\nprovider = \"litellm\"\n";
    RigConfig::parse(doc).unwrap_or_else(|e| panic!("the document form takes graph: {e}"));
}

#[test]
fn a_graph_rig_is_one_of_the_configs_rigs_by_name() {
    let cfg = accepted_alone();
    let names: Vec<&str> = cfg.rigs.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["rig-b", "rig-c"], "both lines are rigs, sorted by name");
}

#[test]
fn a_rig_without_a_graph_reads_as_before_beside_a_graph_rig() {
    let cfg = accepted_alone();
    let c = cfg.rigs.iter().find(|r| r.name == "rig-c").expect("rig-c is read");
    assert_eq!((c.harness.as_str(), c.model.as_str(), c.provider.as_str()), ("pi", "coder", "litellm"));
    assert_eq!(c.effort, None);
    assert_eq!(cfg.host("rig-c"), None);
    assert_eq!(cfg.units("rig-c"), None);
}

#[test]
fn graph_beside_harness_makes_the_config_invalid() {
    refused(r#"graph = "b", harness = "pi""#);
}

#[test]
fn graph_beside_model_makes_the_config_invalid() {
    refused(r#"graph = "b", model = "coder""#);
}

#[test]
fn graph_beside_provider_makes_the_config_invalid() {
    refused(r#"graph = "b", provider = "litellm""#);
}

#[test]
fn graph_beside_harness_model_and_provider_together_makes_the_config_invalid() {
    refused(r#"graph = "b", harness = "pi", model = "coder", provider = "litellm""#);
}

#[test]
fn graph_on_a_rig_with_a_host_makes_the_config_invalid() {
    refused(r#"graph = "b", host = "bladerunner""#);
}

#[test]
fn graph_beside_units_makes_the_config_invalid() {
    refused(r#"graph = "b", host = "bladerunner", units = ["plan", "build"]"#);
    refused(r#"graph = "b", units = ["plan", "build"]"#);
}

#[test]
fn an_empty_graph_name_makes_the_config_invalid() {
    accepted_alone();
    assert!(RigConfig::parse(&with_rig_b(r#"graph = """#)).is_err(), "an empty graph name is an empty value");
    assert!(RigConfig::parse(&with_rig_b(r#"graph = "  ""#)).is_err(), "so is a blank one");
}

#[test]
fn a_rig_with_neither_a_graph_nor_harness_model_and_provider_is_invalid() {
    accepted_alone();
    assert!(RigConfig::parse(&with_rig_b("")).is_err(), "rig-b = {{}} names no session");
    assert!(RigConfig::parse(&with_rig_b(r#"harness = "pi", model = "coder""#)).is_err(), "a rig without graph still needs its provider");
}
