//! Acceptance test for B-88, intake side (docs/plan.md#rigs-in-configuration): `aoc-intake` on
//! hasami reads `config/rigs.toml` to check a rerun's named rigs, so it reads the file in its new
//! form, with `[limits]`, `[rigs]` and `[roles]` as standard tables and comments in it, and a
//! rig that names a class or a graph.
//!
//! No new API. The binary is run as B-56's tests run it, with `AOC_DATA_DIR` naming a directory
//! that is no checkout and `AF_HOME` holding `config/rigs.toml`: a run that reads the file goes on
//! to fail at the data repo, and its standard error does not mention `rigs.toml`; one that cannot
//! read it fails at the file, and says so.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static N: AtomicUsize = AtomicUsize::new(0);

const NEW_FORM: &str = r#"# The factory's rigs (B-88).
[limits]
wall_seconds = 2700        # a seat or a role's run
tokens = 50000000
runs = 3
solution_seconds = 60
solution_memory_mb = 4096
min_left_usd = 0.5

[rigs]
rig-a = { class = "claude-code-opus", provider = "anthropic" }
rig-b = { graph = "b" }
rig-c = { graph = "c" }
rig-d = { class = "claude-code-coder", provider = "litellm", wall_seconds = 900 }
rig-g = { class = "omp-qwen-mtp", provider = "llama", host = "bladerunner" }

[roles]
validator = { class = "claude-code-sonnet", provider = "anthropic", key = "LITELLM_KEY_VALIDATOR", tokens = 20000000 }
explainer = { class = "claude-code-sonnet", provider = "anthropic", key = "LITELLM_KEY_EXPLAINER" }
"#;

fn rerun_with(rigs_toml: &str, rig: &str) -> String {
    let root = std::env::temp_dir().join(format!("b88-intake-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let _ = fs::remove_dir_all(&root);
    let af: PathBuf = root.join("af");
    fs::create_dir_all(af.join("config")).unwrap();
    fs::create_dir_all(root.join("data")).unwrap();
    fs::write(af.join("config/rigs.toml"), rigs_toml).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_aoc-intake"))
        .args(["rerun", "3", "1", rig])
        .current_dir(&root)
        .env_clear()
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HOME", &root)
        .env("AF_HOME", &af)
        .env("AOC_DATA_DIR", root.join("data"))
        .output()
        .expect("the aoc-intake binary starts");
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn the_rig_config_in_standard_tables_with_comments_is_read() {
    let stderr = rerun_with(NEW_FORM, "rig-a");
    assert!(!stderr.contains("rigs.toml"), "the file was read, and the run failed later: {stderr}");
}

#[test]
fn a_rig_that_names_a_graph_is_read_with_the_rest() {
    let stderr = rerun_with(NEW_FORM, "rig-b");
    assert!(!stderr.contains("rigs.toml"), "{stderr}");
}

#[test]
fn a_rig_config_that_does_not_parse_is_still_named_in_the_error() {
    let stderr = rerun_with("[rigs]\nrig-a = { nonsense = 1 }\n", "rig-a");
    assert!(stderr.contains("rigs.toml"), "{stderr}");
}
