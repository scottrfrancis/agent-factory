//! Acceptance tests for B-55: rig G's line in `config/rigs.toml` (docs/plan.md#line-g-on-bladerunner14).
//! The `host` key is parsed by B-54, so this file does not compile until B-54 has landed.

use std::fs;
use std::path::Path;

use factory_core::RigConfig;

fn rigs_text() -> String {
    fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config/rigs.toml")).expect("config/rigs.toml")
}

#[test]
fn rig_g_is_in_the_rig_config_with_its_host() {
    let text = rigs_text();
    assert!(
        text.contains(r#"rig-g = { harness = "omp", model = "qwen3.6-35b-a3b-mtp", provider = "llama", host = "bladerunner" }"#),
        "{text}"
    );
    let value: toml::Value = text.trim().parse().expect("the file reads as one toml value");
    let g = &value["rigs"]["rig-g"];
    assert_eq!(g["harness"].as_str(), Some("omp"));
    assert_eq!(g["model"].as_str(), Some("qwen3.6-35b-a3b-mtp"));
    assert_eq!(g["provider"].as_str(), Some("llama"));
    assert_eq!(g["host"].as_str(), Some("bladerunner"));
}

#[test]
fn the_rig_config_parses_with_rig_g_and_the_six_rigs_before_it() {
    let cfg = RigConfig::parse(&rigs_text()).expect("the config parses with a host key");
    let names: Vec<&str> = cfg.rigs.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["rig-a", "rig-b", "rig-c", "rig-d", "rig-e", "rig-f", "rig-g"]);
    let g = cfg.rigs.iter().find(|r| r.name == "rig-g").unwrap();
    assert_eq!((g.harness.as_str(), g.model.as_str(), g.provider.as_str()), ("omp", "qwen3.6-35b-a3b-mtp", "llama"));
    let f = cfg.rigs.iter().find(|r| r.name == "rig-f").unwrap();
    assert_eq!((f.harness.as_str(), f.model.as_str(), f.provider.as_str()), ("codex", "glm-5.4", "litellm"));
}
