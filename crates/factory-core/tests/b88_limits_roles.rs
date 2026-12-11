//! Acceptance tests for B-88, `config/rigs.toml` in its new form (docs/plan.md#rigs-in-configuration,
//! ADR-0022): `[limits]`, `[rigs]` naming a class or a graph, and `[roles]`, as standard TOML
//! tables with comments.
//!
//! API fixed by these tests, in `factory_core::rigs` (`RigConfig` is also `factory_core::RigConfig`):
//!
//! * `Limits { pub wall_seconds: u64, pub tokens: u64, pub runs: u32, pub solution_seconds: u64,
//!   pub solution_memory_mb: u64, pub min_left_usd: f64 }`, `Debug + Clone + Copy + PartialEq`.
//! * `Role { pub class: String, pub provider: String, pub key: String }`, `Debug + Clone +
//!   PartialEq + Eq`: the class's name, the provider and the env-file name of the proxy key.
//! * `RigConfig::limits(&self, name: &str) -> Limits`: the limits of the rig or the role `name`:
//!   `[limits]`, each overridden by the key of the same name on the rig or the role. A name that
//!   is neither gets `[limits]`. Without a `[limits]` table the limits are the ones the
//!   controller had before B-88: 2700 s, 50 000 000 tokens, 3 runs, 60 s, 4096 MB and $0.50.
//! * `RigConfig::role(&self, name: &str) -> Option<&Role>`.
//! * `RigConfig::class(&self, rig: &str) -> Option<&str>`: the class a rig names; `None` for a rig
//!   that names none (inline `harness` and `model`, or a graph).
//! * `RigConfig::key(&self, rig: &str) -> String`: the env-file name of the rig's proxy key: its
//!   `key`, else `LITELLM_KEY_` and its name in capitals with `-` as `_`.
//! * `RigConfig::resolve(&mut self, classes: &Classes) -> BTreeMap<String, String>`: gives each rig
//!   that names a class that `classes` has that class's harness and model in `rigs`, and returns,
//!   for each rig that names a class `classes` lacks, its name and why, the message naming the
//!   class. Such a rig keeps an empty harness and model, as a graph rig does.
//! * `RigConfig::role_rig(&self, role: &str, classes: &Classes) -> Result<Rig, factory_core::Error>`:
//!   the role as a `Rig` named `role`, with its class's harness and model, its provider, and no
//!   effort; an error naming the class when `classes` lacks it, and one naming the role when there
//!   is no such role.
//! * `Rig` keeps its five fields, `effort` included; a file that names `effort` is refused.
//! * `RigConfig::parse` still reads the one-inline-table form and the `[rigs.<name>]` form that
//!   earlier tests use, with no class, no limits and no roles.

use factory_core::RigConfig;
use factory_core::classes::Classes;
use factory_core::rigs::{Limits, Role};

const FILE: &str = r#"# Limits, rigs and roles (B-88).
[limits]
wall_seconds = 2700        # a seat or a role's run
tokens = 50000000          # a run's token budget
runs = 3                   # runs per rig and part
solution_seconds = 60      # a solution's run on one input
solution_memory_mb = 4096
min_left_usd = 0.5         # budget a key needs left before a seat starts

[rigs]
rig-a = { class = "claude-code-opus", provider = "anthropic" }
rig-b = { graph = "b" }
rig-c = { harness = "pi", model = "coder", provider = "litellm" }
rig-d = { class = "pi-coder", provider = "litellm", wall_seconds = 900, tokens = 1000, runs = 2, solution_seconds = 10, solution_memory_mb = 512, min_left_usd = 1.5, key = "LITELLM_KEY_SPECIAL" }
rig-e = { class = "pi-coder", provider = "litellm", runs = 1 }
rig-g = { class = "omp-qwen", provider = "llama", host = "bladerunner" }

[roles]
validator = { class = "claude-code-sonnet", provider = "anthropic", key = "LITELLM_KEY_VALIDATOR", tokens = 20000000 }
explainer = { class = "claude-code-sonnet", provider = "anthropic", key = "LITELLM_KEY_EXPLAINER", wall_seconds = 1800 }
"#;

const CLASSES: &str = r#"[images]
claude-code = "af-puzzle:stage0"
pi = "af-puzzle:stage0"
omp = "af-puzzle:omp"

[classes]
claude-code-opus = { harness = "claude-code", model = "claude-opus-5-5" }
claude-code-sonnet = { harness = "claude-code", model = "claude-sonnet-5-5" }
pi-coder = { harness = "pi", model = "coder" }
omp-qwen = { harness = "omp", model = "qwen3.6-35b-a3b-mtp" }
"#;

fn config() -> RigConfig {
    RigConfig::parse(FILE).expect("the file parses")
}

fn classes() -> Classes {
    Classes::parse(CLASSES).unwrap()
}

const DEFAULTS: Limits =
    Limits { wall_seconds: 2700, tokens: 50_000_000, runs: 3, solution_seconds: 60, solution_memory_mb: 4096, min_left_usd: 0.5 };

// ---- the file's form ---------------------------------------------------------------------

#[test]
fn the_file_in_standard_tables_with_comments_names_every_rig() {
    let names: Vec<String> = config().rigs.iter().map(|r| r.name.clone()).collect();
    assert_eq!(names, ["rig-a", "rig-b", "rig-c", "rig-d", "rig-e", "rig-g"]);
}

#[test]
fn a_rig_naming_a_class_keeps_the_class_name_and_its_provider() {
    let c = config();
    assert_eq!(c.class("rig-a"), Some("claude-code-opus"));
    let a = c.rigs.iter().find(|r| r.name == "rig-a").unwrap();
    assert_eq!(a.provider, "anthropic");
}

#[test]
fn a_rig_naming_a_graph_or_inline_harness_and_model_names_no_class() {
    let c = config();
    assert_eq!(c.class("rig-b"), None, "a graph rig");
    assert_eq!(c.class("rig-c"), None, "an inline rig");
    assert_eq!(c.class("rig-z"), None, "no such rig");
}

#[test]
fn an_inline_rig_keeps_its_harness_and_model_and_a_graph_rig_keeps_its_graph() {
    let c = config();
    let r = c.rigs.iter().find(|r| r.name == "rig-c").unwrap();
    assert_eq!((r.harness.as_str(), r.model.as_str(), r.provider.as_str()), ("pi", "coder", "litellm"));
    assert_eq!(c.graph("rig-b"), Some("b"));
}

#[test]
fn a_rigs_host_is_kept_beside_its_class() {
    assert_eq!(config().host("rig-g"), Some("bladerunner"));
}

#[test]
fn a_rig_naming_a_class_and_a_harness_is_refused() {
    let text = "[rigs]\nrig-a = { class = \"pi-coder\", harness = \"pi\", provider = \"litellm\" }\n";
    let e = RigConfig::parse(text).unwrap_err().to_string();
    assert!(e.contains("class") && e.contains("harness"), "{e}");
}

#[test]
fn a_rig_naming_a_class_and_a_model_is_refused() {
    let text = "[rigs]\nrig-a = { class = \"pi-coder\", model = \"coder\", provider = \"litellm\" }\n";
    assert!(RigConfig::parse(text).is_err());
}

#[test]
fn a_rig_naming_a_class_and_a_graph_is_refused() {
    let text = "[rigs]\nrig-a = { class = \"pi-coder\", graph = \"b\", provider = \"litellm\" }\n";
    assert!(RigConfig::parse(text).is_err());
}

#[test]
fn a_rig_naming_a_class_without_a_provider_is_refused() {
    let e = RigConfig::parse("[rigs]\nrig-a = { class = \"pi-coder\" }\n").unwrap_err().to_string();
    assert!(e.contains("provider"), "{e}");
}

#[test]
fn a_graph_rig_with_a_limit_of_its_own_is_accepted() {
    let c = RigConfig::parse("[rigs]\nrig-b = { graph = \"b\", wall_seconds = 900, key = \"LITELLM_KEY_B2\" }\n").unwrap();
    assert_eq!(c.limits("rig-b").wall_seconds, 900);
    assert_eq!(c.key("rig-b"), "LITELLM_KEY_B2");
}

#[test]
fn the_effort_key_is_refused_and_named() {
    let e = RigConfig::parse("[rigs]\nrig-a = { harness = \"pi\", model = \"coder\", provider = \"litellm\", effort = \"high\" }\n")
        .unwrap_err()
        .to_string();
    assert!(e.contains("effort"), "{e}");
}

#[test]
fn a_rendered_config_parses_back_to_the_same_config() {
    let c = config();
    assert_eq!(RigConfig::parse(&c.render()).unwrap(), c);
}

#[test]
fn the_older_forms_still_parse_with_no_class_no_roles_and_the_old_limits() {
    let inline = RigConfig::parse("{ rigs = { rig-a = { harness = \"pi\", model = \"coder\", provider = \"litellm\" } } }").unwrap();
    let document = RigConfig::parse("[rigs.rig-a]\nharness = \"pi\"\nmodel = \"coder\"\nprovider = \"litellm\"\n").unwrap();
    for c in [inline, document] {
        assert_eq!(c.class("rig-a"), None);
        assert_eq!(c.role("validator"), None);
        assert_eq!(c.limits("rig-a"), DEFAULTS);
        assert_eq!(c.limits("validator"), DEFAULTS);
    }
}

// ---- the limits --------------------------------------------------------------------------

#[test]
fn each_limit_is_taken_from_the_limits_table() {
    assert_eq!(config().limits("rig-a"), DEFAULTS);
}

#[test]
fn the_limits_table_is_not_the_old_defaults_when_it_says_otherwise() {
    let c = RigConfig::parse(
        "[limits]\nwall_seconds = 11\ntokens = 22\nruns = 4\nsolution_seconds = 33\nsolution_memory_mb = 44\nmin_left_usd = 5.5\n\n[rigs]\nrig-a = { harness = \"pi\", model = \"coder\", provider = \"litellm\" }\n",
    )
    .unwrap();
    assert_eq!(
        c.limits("rig-a"),
        Limits { wall_seconds: 11, tokens: 22, runs: 4, solution_seconds: 33, solution_memory_mb: 44, min_left_usd: 5.5 }
    );
}

#[test]
fn a_rig_overrides_every_limit_it_sets() {
    assert_eq!(
        config().limits("rig-d"),
        Limits { wall_seconds: 900, tokens: 1000, runs: 2, solution_seconds: 10, solution_memory_mb: 512, min_left_usd: 1.5 }
    );
}

#[test]
fn a_rig_that_overrides_one_limit_keeps_the_others() {
    let l = config().limits("rig-e");
    assert_eq!(l.runs, 1);
    assert_eq!(Limits { runs: 3, ..l }, DEFAULTS);
}

#[test]
fn another_rigs_override_does_not_reach_a_rig_that_sets_none() {
    assert_eq!(config().limits("rig-c"), DEFAULTS);
}

#[test]
fn a_role_overrides_a_limit_it_sets_and_keeps_the_others() {
    let c = config();
    assert_eq!(c.limits("validator"), Limits { tokens: 20_000_000, ..DEFAULTS });
    assert_eq!(c.limits("explainer"), Limits { wall_seconds: 1800, ..DEFAULTS });
}

#[test]
fn a_name_that_is_neither_a_rig_nor_a_role_gets_the_limits_table() {
    assert_eq!(config().limits("rig-z"), DEFAULTS);
}

#[test]
fn a_limits_table_with_a_key_it_does_not_know_is_refused() {
    let text = "[limits]\nwall_minutes = 5\n\n[rigs]\nrig-a = { harness = \"pi\", model = \"coder\", provider = \"litellm\" }\n";
    assert!(RigConfig::parse(text).is_err());
}

#[test]
fn a_limits_table_naming_some_limits_keeps_the_old_default_for_the_rest() {
    let c = RigConfig::parse("[limits]\nwall_seconds = 4\n\n[rigs]\nrig-a = { harness = \"pi\", model = \"coder\", provider = \"litellm\" }\n").unwrap();
    assert_eq!(c.limits("rig-a"), Limits { wall_seconds: 4, ..DEFAULTS });
}

#[test]
fn the_one_inline_value_form_takes_limits_beside_rigs() {
    let text = "{\n  limits = { tokens = 100 },\n  rigs = {\n    rig-a = { harness = \"pi\", model = \"coder\", provider = \"litellm\" },\n  },\n}";
    let c = RigConfig::parse(text).unwrap();
    assert_eq!(c.limits("rig-a"), Limits { tokens: 100, ..DEFAULTS });
}

#[test]
fn the_one_inline_value_form_takes_roles_beside_rigs() {
    let text = "{ rigs = { rig-a = { harness = \"pi\", model = \"coder\", provider = \"litellm\" } }, roles = { explainer = { class = \"claude-code-sonnet\", provider = \"anthropic\", key = \"LITELLM_KEY_EXPLAINER\" } } }";
    let c = RigConfig::parse(text).unwrap();
    assert_eq!(c.role("explainer").map(|r| r.class.as_str()), Some("claude-code-sonnet"));
}

// ---- the keys ----------------------------------------------------------------------------

#[test]
fn a_rigs_key_is_its_own_or_litellm_key_and_its_name_in_capitals() {
    let c = config();
    assert_eq!(c.key("rig-a"), "LITELLM_KEY_RIG_A");
    assert_eq!(c.key("rig-d"), "LITELLM_KEY_SPECIAL");
}

// ---- the roles ---------------------------------------------------------------------------

#[test]
fn a_role_names_its_class_provider_and_key() {
    let c = config();
    assert_eq!(
        c.role("validator"),
        Some(&Role { class: "claude-code-sonnet".into(), provider: "anthropic".into(), key: "LITELLM_KEY_VALIDATOR".into() })
    );
    assert_eq!(c.role("explainer").map(|r| r.key.as_str()), Some("LITELLM_KEY_EXPLAINER"));
    assert_eq!(c.role("reviewer"), None);
}

#[test]
fn a_role_without_a_key_is_refused() {
    let text = "[rigs]\nrig-a = { harness = \"pi\", model = \"coder\", provider = \"litellm\" }\n\n[roles]\nvalidator = { class = \"pi-coder\", provider = \"litellm\" }\n";
    let e = RigConfig::parse(text).unwrap_err().to_string();
    assert!(e.contains("key"), "{e}");
}

#[test]
fn a_role_without_a_class_is_refused() {
    let text = "[rigs]\nrig-a = { harness = \"pi\", model = \"coder\", provider = \"litellm\" }\n\n[roles]\nvalidator = { provider = \"litellm\", key = \"LITELLM_KEY_VALIDATOR\" }\n";
    let e = RigConfig::parse(text).unwrap_err().to_string();
    assert!(e.contains("class"), "{e}");
}

#[test]
fn a_role_with_a_key_it_does_not_know_is_refused() {
    let text = "[rigs]\nrig-a = { harness = \"pi\", model = \"coder\", provider = \"litellm\" }\n\n[roles]\nvalidator = { class = \"pi-coder\", provider = \"litellm\", key = \"K\", harness = \"pi\" }\n";
    assert!(RigConfig::parse(text).is_err());
}

// ---- resolving against the classes -------------------------------------------------------

#[test]
fn resolving_gives_each_rig_naming_a_class_the_classs_harness_and_model() {
    let mut c = config();
    let refused = c.resolve(&classes());
    assert!(refused.is_empty(), "{refused:?}");
    let get = |n: &str| {
        let r = c.rigs.iter().find(|r| r.name == n).unwrap();
        (r.harness.clone(), r.model.clone(), r.provider.clone())
    };
    assert_eq!(get("rig-a"), ("claude-code".into(), "claude-opus-5-5".into(), "anthropic".into()));
    assert_eq!(get("rig-d"), ("pi".into(), "coder".into(), "litellm".into()));
    assert_eq!(get("rig-g"), ("omp".into(), "qwen3.6-35b-a3b-mtp".into(), "llama".into()));
}

#[test]
fn resolving_leaves_an_inline_rig_and_a_graph_rig_as_they_were() {
    let mut c = config();
    c.resolve(&classes());
    let c_rig = c.rigs.iter().find(|r| r.name == "rig-c").unwrap();
    assert_eq!((c_rig.harness.as_str(), c_rig.model.as_str()), ("pi", "coder"));
    let b = c.rigs.iter().find(|r| r.name == "rig-b").unwrap();
    assert_eq!((b.harness.as_str(), b.model.as_str()), ("", ""));
}

#[test]
fn resolving_refuses_a_rig_naming_a_class_that_does_not_exist_and_names_the_class() {
    let text = "[rigs]\nrig-a = { class = \"pi-coder\", provider = \"litellm\" }\nrig-x = { class = \"pi-ghost\", provider = \"litellm\" }\n";
    let mut c = RigConfig::parse(text).unwrap();
    let refused = c.resolve(&classes());
    assert_eq!(refused.keys().collect::<Vec<_>>(), ["rig-x"]);
    assert!(refused["rig-x"].contains("pi-ghost"), "{refused:?}");
    let a = c.rigs.iter().find(|r| r.name == "rig-a").unwrap();
    assert_eq!(a.harness, "pi", "the other rig is resolved all the same");
    let x = c.rigs.iter().find(|r| r.name == "rig-x").unwrap();
    assert_eq!((x.harness.as_str(), x.model.as_str()), ("", ""));
}

#[test]
fn a_role_is_a_rig_of_its_classs_harness_and_model_and_its_own_provider() {
    let rig = config().role_rig("validator", &classes()).unwrap();
    assert_eq!(rig.name, "validator");
    assert_eq!((rig.harness.as_str(), rig.model.as_str(), rig.provider.as_str()), ("claude-code", "claude-sonnet-5-5", "anthropic"));
    assert_eq!(rig.effort, None);
}

#[test]
fn a_role_naming_a_class_that_does_not_exist_is_an_error_naming_the_class() {
    let text = "[rigs]\nrig-a = { harness = \"pi\", model = \"coder\", provider = \"litellm\" }\n\n[roles]\nexplainer = { class = \"claude-code-ghost\", provider = \"anthropic\", key = \"LITELLM_KEY_EXPLAINER\" }\n";
    let e = RigConfig::parse(text).unwrap().role_rig("explainer", &classes()).unwrap_err().to_string();
    assert!(e.contains("claude-code-ghost"), "{e}");
}

#[test]
fn a_role_the_file_does_not_name_is_an_error_naming_the_role() {
    let e = config().role_rig("reviewer", &classes()).unwrap_err().to_string();
    assert!(e.contains("reviewer"), "{e}");
}
