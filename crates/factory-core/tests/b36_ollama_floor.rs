//! Acceptance tests for B-36, `factory-core` side (docs/plan.md#codex-harness): dev-ai's Ollama
//! joins the floor as a fourth backend, `devai-ollama`; `kimi-k3` and `glm-5.4` map to it; rig F
//! and the Ollama box join the dashboard as the mock-up draws them. Standard library, `serde_json`
//! and `factory-core`.
//!
//! API fixed by these tests: `floor::BACKENDS` ends with `"devai-ollama"`; `floor_label_backend`
//! gives `devai-ollama · up · N waiting` and, when down, `devai-ollama · down` with no count.
//! The dashboard's boxes are named as the mock-up names them (`Rig F`, `Ollama`), read
//! `rig-f_*` and `devai-ollama_*` fields, and sit where the mock-up puts them.

use std::fs;
use std::path::{Path, PathBuf};

use factory_core::RigConfig;
use factory_core::floor::{
    BACKENDS, backend_for_model, backend_waiting, floor_label_backend, floor_label_rig, is_line, is_station,
    is_station_label,
};
use serde_json::Value;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn load(rel: &str) -> Value {
    let text = fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{rel} is JSON: {e}"))
}

#[test]
fn devai_ollama_is_the_fourth_backend_at_the_foot_of_the_list() {
    assert_eq!(BACKENDS, &["anthropic", "studio-omlx", "devai-vllm", "devai-ollama"]);
    assert!(is_station("devai-ollama") && is_line("devai-ollama"));
}

#[test]
fn kimi_k3_and_glm_5_4_run_on_devai_ollama() {
    assert_eq!(backend_for_model("kimi-k3"), Some("devai-ollama"));
    assert_eq!(backend_for_model("glm-5.4"), Some("devai-ollama"));
    assert_eq!(backend_for_model("coder"), Some("studio-omlx"));
    assert_eq!(backend_for_model("workhorse"), Some("devai-vllm"));
    assert_eq!(backend_for_model("claude-opus-5-5"), Some("anthropic"));
    assert_eq!(backend_for_model("glm-5"), None);
}

#[test]
fn the_waiting_count_comes_from_the_runs_on_those_models() {
    let runs = [("kimi-k3", "model"), ("glm-5.4", "model"), ("glm-5.4", "tools"), ("coder", "model")];
    assert_eq!(backend_waiting(&runs, "devai-ollama"), 2);
    assert_eq!(backend_waiting(&runs, "studio-omlx"), 1);
}

#[test]
fn the_label_reads_up_with_its_waiting_count_or_down_alone() {
    assert_eq!(floor_label_backend("devai-ollama", Some(true), 3, None), "devai-ollama · up · 3 waiting");
    assert_eq!(floor_label_backend("devai-ollama", Some(true), 0, None), "devai-ollama · up · 0 waiting");
    assert_eq!(floor_label_backend("devai-ollama", Some(false), 3, None), "devai-ollama · down");
    assert!(is_station_label("devai-ollama", "devai-ollama · up · 1 waiting"));
    assert!(is_station_label("devai-ollama", "devai-ollama · down"));
    assert!(!is_station_label("devai-ollama", "devai-ollama · up · lots waiting"));
    // The other backends keep their labels.
    assert_eq!(floor_label_backend("studio-omlx", Some(false), 2, None), "studio-omlx · down · 2 waiting");
}

#[test]
fn rig_f_has_a_floor_label_like_the_other_rigs() {
    assert_eq!(floor_label_rig("rig-f", "codex", "glm-5.4", "idle", None), "rig-f · codex · glm-5.4 · idle");
    assert_eq!(
        floor_label_rig("rig-f", "codex", "glm-5.4", "model", Some((8, 41_000, 4))),
        "rig-f · codex · glm-5.4 · model · 8 turns · 41k tok · 4 min"
    );
}

#[test]
fn rig_f_is_in_the_rig_config() {
    let text = fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/rigs.toml")).unwrap();
    assert!(
        text.contains(r#"rig-f = { harness = "codex", model = "glm-5.4", provider = "litellm" }"#),
        "rig F's line, as the plan gives it:\n{text}"
    );
    let cfg = RigConfig::parse(&text).unwrap();
    let f = cfg.rigs.iter().find(|r| r.name == "rig-f").expect("rig-f");
    assert_eq!((f.harness.as_str(), f.model.as_str(), f.provider.as_str()), ("codex", "glm-5.4", "litellm"));
    assert_eq!(f.effort, None);
    for n in ["rig-a", "rig-b", "rig-c", "rig-d", "rig-e"] {
        assert!(cfg.rigs.iter().any(|r| r.name == n), "{n} stays");
    }
    assert_eq!(cfg.rigs.len(), 7, "rig G joined with B-55");
}

fn floor_elements(dash: &Value) -> Vec<Value> {
    fn walk(v: &Value, out: &mut Vec<Value>) {
        for p in v["panels"].as_array().into_iter().flatten() {
            if p["type"] == "canvas" && p["title"].as_str().is_some_and(|t| t.to_lowercase().contains("floor")) {
                out.extend(p["options"]["root"]["elements"].as_array().cloned().unwrap_or_default());
            }
            walk(p, out);
        }
    }
    let mut out = vec![];
    walk(dash, &mut out);
    out
}

fn floor_panel(dash: &Value) -> Value {
    fn walk(v: &Value) -> Option<Value> {
        for p in v["panels"].as_array().into_iter().flatten() {
            if p["type"] == "canvas" && p["title"].as_str().is_some_and(|t| t.to_lowercase().contains("floor")) {
                return Some(p.clone());
            }
            if let Some(f) = walk(p) {
                return Some(f);
            }
        }
        None
    }
    walk(dash).expect("a floor panel")
}

fn element(els: &[Value], name: &str) -> Value {
    els.iter().find(|e| e["name"] == name).cloned().unwrap_or_else(|| panic!("no box named {name}"))
}

fn targets(e: &Value) -> Vec<String> {
    e["connections"].as_array().into_iter().flatten().map(|c| c["targetName"].as_str().unwrap().to_string()).collect()
}

#[test]
fn the_floor_has_rig_f_and_the_ollama_box_where_the_mockup_puts_them() {
    let (real, mock) = (floor_elements(&load("grafana/aoc-factory.json")), floor_elements(&load("docs/control-tower-mockup.json")));
    for (name, label, state) in [("Rig F", "rig-f_label", "rig-f_state"), ("Ollama", "devai-ollama_label", "devai-ollama_state")] {
        let (e, m) = (element(&real, name), element(&mock, name));
        assert_eq!(e["type"], "rectangle");
        assert_eq!(e["config"]["text"]["field"], label, "{name}: label field");
        assert_eq!(e["background"]["color"]["field"], state, "{name}: state field");
        assert_eq!(e["placement"], m["placement"], "{name}: position");
        assert_eq!(targets(&e), targets(&m), "{name}: lines");
    }
    // The six rig boxes are restacked and the four backend boxes too: every box sits as drawn.
    for m in mock.iter().filter(|m| m["type"] == "rectangle") {
        let e = element(&real, m["name"].as_str().unwrap());
        assert_eq!(e["placement"], m["placement"], "{}: position", m["name"]);
        assert_eq!(targets(&e), targets(m), "{}: lines", m["name"]);
    }
    assert_eq!(real.iter().filter(|e| e["type"] == "rectangle").count(), mock.iter().filter(|e| e["type"] == "rectangle").count());
}

#[test]
fn the_lines_are_as_wide_as_their_tokens_per_minute() {
    let real = floor_elements(&load("grafana/aoc-factory.json"));
    let f = element(&real, "Rig F");
    let proxy_line = f["connections"].as_array().unwrap().iter().find(|c| c["targetName"] == "Proxy").expect("Rig F to Proxy");
    assert_eq!(proxy_line["size"]["field"], "rig-f_tpm");
    assert_eq!(proxy_line["color"]["fixed"], "#38bdf8");
    let proxy = element(&real, "Proxy");
    let o = proxy["connections"].as_array().unwrap().iter().find(|c| c["targetName"] == "Ollama").expect("Proxy to Ollama");
    assert_eq!(o["size"]["field"], "devai-ollama_tpm");
}

#[test]
fn dev_floor_query_carries_rig_f_and_ollama_columns() {
    let panel = floor_panel(&load("grafana/aoc-factory.json"));
    let dev = panel["targets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["url"] == "http://192.168.7.237:9466/status.json" && t["root_selector"] == "floor")
        .expect("dev's floor query");
    let selectors: Vec<&str> = dev["columns"].as_array().unwrap().iter().map(|c| c["selector"].as_str().unwrap()).collect();
    for s in ["rig-f_state", "rig-f_label", "rig-f_tpm", "devai-ollama_state", "devai-ollama_label", "devai-ollama_tpm"] {
        assert!(selectors.contains(&s), "{s} missing from {selectors:?}");
    }
}
