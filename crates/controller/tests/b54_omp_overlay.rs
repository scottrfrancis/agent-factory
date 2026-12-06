//! Acceptance tests for B-54, the `--config` overlay (docs/plan.md#line-g-on-bladerunner14).
//!
//! API fixed by these tests: `controller::runner::omp_config(spec: &RunSpec) -> String` is the
//! overlay that `--config` names, as block-style YAML: `edit.mode: replace`,
//! `tools.approvalMode: yolo` (omp's auto-approval), and a provider named as the rig's
//! `provider`, with `baseUrl` the spec's `proxy_base_url` (the model server's address on the
//! rig's network), `api: openai-completions` and the rig's model. It holds no secret.
//! This file cannot compile on the base commit, which has no `omp_config`.

use std::collections::BTreeMap;

use controller::RunSpec;
use controller::runner::omp_config;
use factory_core::Rig;

fn spec() -> RunSpec {
    RunSpec {
        name: "af-rig-g".into(),
        image: "af-puzzle:omp".into(),
        rig: Rig {
            name: "rig-g".into(),
            harness: "omp".into(),
            model: "qwen3.6-35b-a3b-mtp".into(),
            provider: "llama".into(),
            effort: None,
        },
        workspace: "/tmp/ws".into(),
        puzzle_dir: Some("/tmp/puzzle".into()),
        network: "af-g".into(),
        proxy_key: "sk-rig-g-secret".into(),
        proxy_base_url: "http://llama:8080/v1".into(),
    }
}

/// The block-style YAML of the overlay as dotted paths: `edit.mode` is `replace`, and a key with
/// nothing after its colon has the empty string.
fn yaml_paths(text: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut stack: Vec<(usize, String)> = Vec::new();
    for raw in text.lines() {
        if raw.trim().is_empty() || raw.trim_start().starts_with('#') || raw.trim_start().starts_with('-') {
            continue;
        }
        let indent = raw.len() - raw.trim_start().len();
        let line = raw.trim();
        let Some((key, value)) = line.split_once(':') else { continue };
        while stack.last().is_some_and(|(i, _)| *i >= indent) {
            stack.pop();
        }
        let mut path: Vec<&str> = stack.iter().map(|(_, k)| k.as_str()).collect();
        path.push(key.trim().trim_matches('"'));
        let value = value.trim().trim_matches('"').trim_matches('\'').to_string();
        out.insert(path.join("."), value);
        stack.push((indent, key.trim().trim_matches('"').to_string()));
    }
    out
}

#[test]
fn the_overlay_sets_replace_edits_and_auto_approves_tool_calls() {
    let y = yaml_paths(&omp_config(&spec()));
    assert_eq!(y.get("edit.mode").map(String::as_str), Some("replace"), "{y:?}");
    assert_eq!(y.get("tools.approvalMode").map(String::as_str), Some("yolo"), "{y:?}");
}

#[test]
fn the_overlay_declares_the_rigs_provider_at_the_model_servers_address() {
    let text = omp_config(&spec());
    let y = yaml_paths(&text);
    assert_eq!(y.get("providers.llama.baseUrl").map(String::as_str), Some("http://llama:8080/v1"), "{y:?}");
    assert_eq!(y.get("providers.llama.api").map(String::as_str), Some("openai-completions"), "{y:?}");
    assert!(text.contains("qwen3.6-35b-a3b-mtp"), "the model is declared:\n{text}");
}

#[test]
fn the_overlay_follows_the_rig_and_the_address_it_is_given() {
    let mut s = spec();
    s.rig.provider = "other".into();
    s.rig.model = "m-2".into();
    s.proxy_base_url = "http://model:9000/v1".into();
    let text = omp_config(&s);
    let y = yaml_paths(&text);
    assert_eq!(y.get("providers.other.baseUrl").map(String::as_str), Some("http://model:9000/v1"), "{y:?}");
    assert!(!y.keys().any(|k| k.starts_with("providers.llama")), "no stale provider: {y:?}");
    assert!(text.contains("m-2") && !text.contains("qwen3.6"), "{text}");
}

#[test]
fn the_overlay_holds_no_secret_and_no_web_tool() {
    let text = omp_config(&spec());
    assert!(!text.contains("sk-rig-g-secret"), "the key belongs in a variable, not a file");
    assert!(!text.contains("web_search"));
}

