//! Acceptance tests for B-44, record side (docs/plan.md#prompt-layers): every record row holds
//! the SHA-256 of the recipe, the harness adapter, the model adapter with its settings and the
//! user template it ran with, in `recipe_sha256`, `harness_adapter_sha256`,
//! `model_adapter_sha256` and `user_template_sha256` on `RunRecord`.

use factory_core::RunRecord;

const R: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
const H: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
const M: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const U: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";

fn row() -> RunRecord {
    RunRecord {
        rig: "rig-a".into(),
        harness: "claude-code".into(),
        model: "claude-opus-5-5".into(),
        provider: "anthropic".into(),
        issue_kind: "puzzle".into(),
        issue_id: "scottrfrancis/agent-factory-data#12".into(),
        role: "solver".into(),
        mode: "live".into(),
        recipe_sha256: R.into(),
        harness_adapter_sha256: H.into(),
        model_adapter_sha256: M.into(),
        user_template_sha256: U.into(),
        ..Default::default()
    }
}

#[test]
fn the_four_hashes_are_written_and_read_back() {
    let line = row().to_jsonl();
    for (k, v) in [
        ("recipe_sha256", R),
        ("harness_adapter_sha256", H),
        ("model_adapter_sha256", M),
        ("user_template_sha256", U),
    ] {
        assert!(line.contains(&format!("\"{k}\":\"{v}\"")), "{k} in {line}");
    }
    let back = RunRecord::from_jsonl(&line).unwrap();
    assert_eq!(back, row());
    assert_eq!(back.recipe_sha256, R);
    assert_eq!(back.harness_adapter_sha256, H);
    assert_eq!(back.model_adapter_sha256, M);
    assert_eq!(back.user_template_sha256, U);
}
