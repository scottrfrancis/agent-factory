//! Acceptance tests for B-65, the live configuration check (docs/plan.md#line-g-on-bladerunner14).
//! The tests read fixture copies of `config/rigs.toml` (`crates/<crate>/tests/fixtures/`), so a
//! change to the live file breaks no test but these. Since B-88 the live rigs and graph nodes
//! name classes in `config/classes.toml`, so both tests resolve them before checking.
//!
//! * `the_live_rigs_file_parses_names_each_rig_once_and_each_model_has_an_adapter` is the check
//!   the spec names. It may pass on the base commit: the live file is sound today. It is kept
//!   as it is, and the second test carries what is new.
//! * `every_server_table_in_the_live_model_files_is_valid_and_the_line_g_models_hold_one` reads
//!   `prompts/model/<model>.toml` for every live rig and checks the `[server]` and `[omp]`
//!   tables by the rules `af-remote` enforces (b65_server_config.rs), and that the models of
//!   the rigs on `host = "bladerunner"` and the Qwen model named in the plan each hold a
//!   `[server]` table. Those two tables are Scott's hand edit of the same PR ("`workhorse.toml`
//!   and `qwen3.6-35b-a3b-mtp.toml` gain their `[server]` tables by hand"); a solver cannot
//!   make this test pass, and it is red until that edit is in.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use factory_core::RigConfig;
use factory_core::classes::Classes;
use factory_core::graph::Graph;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

/// The live graph of a rig whose entry names one (B-78), `config/graphs/<name>.toml`.
fn live_graph(cfg: &RigConfig, rig: &str) -> Option<Graph> {
    let name = cfg.graph(rig)?;
    let path = root().join("config/graphs").join(format!("{name}.toml"));
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut g = Graph::parse(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    g.resolve(&classes()).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    Some(g)
}

/// The live classes, `config/classes.toml` (B-88).
fn classes() -> Classes {
    let text = fs::read_to_string(root().join("config/classes.toml")).expect("config/classes.toml");
    Classes::parse(&text).unwrap_or_else(|e| panic!("config/classes.toml does not parse: {e}"))
}

/// The live rigs, each class rig resolved against the live classes (B-88).
fn live_config(text: &str) -> RigConfig {
    let mut cfg = RigConfig::parse(text).unwrap_or_else(|e| panic!("config/rigs.toml does not parse: {e}"));
    let refused = cfg.resolve(&classes());
    assert!(refused.is_empty(), "rigs refused: {refused:?}");
    cfg
}

/// The models a live rig runs: its own, or each of its graph's nodes'.
fn live_models(cfg: &RigConfig) -> BTreeSet<String> {
    cfg.rigs
        .iter()
        .flat_map(|r| match live_graph(cfg, &r.name) {
            Some(g) => g.nodes.iter().map(|n| n.model.clone()).collect(),
            None => vec![r.model.clone()],
        })
        .collect()
}

fn live() -> String {
    fs::read_to_string(root().join("config/rigs.toml")).expect("config/rigs.toml")
}

#[test]
fn the_live_rigs_file_parses_names_each_rig_once_and_each_model_has_an_adapter() {
    let text = live();
    let cfg = live_config(&text);
    assert!(!cfg.rigs.is_empty());
    let mut seen = BTreeSet::new();
    for r in &cfg.rigs {
        assert!(seen.insert(r.name.clone()), "rig {} is named twice", r.name);
        // Each rig's own entry appears once in the text, as `<name> = {`.
        let entries = text.lines().filter(|l| l.trim_start().starts_with(&format!("{} =", r.name))).count();
        assert_eq!(entries, 1, "{} has {entries} entries in config/rigs.toml", r.name);
        // A graph line's models are its nodes', and the graph check holds every rule, the
        // prompts of each node's harness, model and op among them (B-78).
        if let Some(g) = live_graph(&cfg, &r.name) {
            g.check(&r.name, &[root().join("prompts")]).unwrap_or_else(|e| panic!("rig {}: its live graph breaks {e}", r.name));
            continue;
        }
        let adapter = root().join("prompts/model").join(format!("{}.md", r.model));
        assert!(adapter.is_file(), "rig {} runs model {}, which has no {}", r.name, r.model, adapter.display());
    }
    let value: toml::Table = text.parse().expect("the live file is TOML");
    assert_eq!(value["rigs"].as_table().map(|t| t.len()), Some(cfg.rigs.len()), "every rig of the file is a rig");
}

const OWNED: [&str; 4] = ["--model", "--host", "--port", "--api-key"];
const TOOLS: [&str; 14] = [
    "read", "edit", "write", "bash", "grep", "glob", "todo", "eval", "find", "task", "wait", "lsp", "ast_edit", "debug",
];

fn check_tables(model: &str, t: &toml::Table) {
    if let Some(s) = t.get("server") {
        let s = s.as_table().unwrap_or_else(|| panic!("{model}: [server] is a table"));
        let kind = s.get("kind").and_then(toml::Value::as_str).unwrap_or_else(|| panic!("{model}: [server] kind"));
        match kind {
            "llama" => {
                for a in s.get("args").and_then(toml::Value::as_array).into_iter().flatten() {
                    let a = a.as_str().unwrap_or_else(|| panic!("{model}: args are strings"));
                    assert!(!OWNED.contains(&a), "{model}: args name {a}, which af-remote owns");
                }
                for k in s.get("env").and_then(toml::Value::as_table).into_iter().flat_map(|e| e.keys()) {
                    assert!(k.starts_with("LLAMA_ARG_"), "{model}: env {k} does not start with LLAMA_ARG_");
                }
            }
            "relay" => {
                let up = s.get("upstream").and_then(toml::Value::as_str).unwrap_or_else(|| panic!("{model}: relay upstream"));
                assert!(up.starts_with("http://"), "{model}: upstream {up} is not an http URL");
            }
            other => panic!("{model}: server kind {other:?} is neither llama nor relay"),
        }
    }
    if let Some(o) = t.get("omp").and_then(toml::Value::as_table) {
        for k in ["context_window", "max_tokens"] {
            if let Some(v) = o.get(k) {
                assert!(v.as_integer().is_some_and(|n| n > 0), "{model}: omp {k} is a whole number");
            }
        }
        for tool in o.get("tools").and_then(toml::Value::as_array).into_iter().flatten() {
            let tool = tool.as_str().unwrap_or_else(|| panic!("{model}: tools are strings"));
            assert!(TOOLS.contains(&tool), "{model}: tool {tool} is not one af-remote accepts");
        }
        for k in o.get("overlay").and_then(toml::Value::as_table).into_iter().flat_map(|e| e.keys()) {
            assert!(k == "edit" || k == "compaction", "{model}: overlay section {k} is not accepted");
        }
    }
}

#[test]
fn every_server_table_in_the_live_model_files_is_valid_and_the_line_g_models_hold_one() {
    let text = live();
    let cfg = live_config(&text);
    let models = live_models(&cfg);
    assert!(!models.contains(""), "every live rig, and every node of a live graph, names a model");
    for m in &models {
        let path = root().join("prompts/model").join(format!("{m}.toml"));
        let t: toml::Table = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())).parse().unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        check_tables(m, &t);
    }
    let mut must: BTreeSet<String> = cfg.rigs.iter().filter(|r| cfg.hosts.contains_key(&r.name)).map(|r| r.model.clone()).collect();
    // Line G's two models: the laptop's own, which rig G names (ADR-0017), and the workhorse relay
    // (ADR-0015), kept for evals that step up (hand edit: rig G left workhorse in d9e5124).
    must.insert("qwen3.6-35b-a3b-mtp".to_string());
    must.insert("workhorse".to_string());
    assert!(must.contains("qwen3.6-35b-a3b-mtp"), "line G's model is the laptop's: {must:?}");
    for m in &must {
        let path = root().join("prompts/model").join(format!("{m}.toml"));
        let t: toml::Table = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())).parse().unwrap();
        assert!(t.get("server").is_some_and(toml::Value::is_table), "{} has no [server] table (the plan's hand edit)", path.display());
        check_tables(m, &t);
    }
}
