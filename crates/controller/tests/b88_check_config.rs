//! Acceptance tests for `controller check-config` and for `controller check-graphs` on classes
//! (docs/plan.md#rigs-in-configuration, ADR-0022): the check a pull request runs on
//! `config/classes.toml`, `config/rigs.toml` and every graph. It reads them and `prompts/` from
//! the directory it runs in, needs no secret, exits 0 when everything passes and otherwise
//! non-zero with the problem named on standard output or standard error.
//!
//! It refuses: a rig, a graph node or a role that names a class that is not in `classes.toml`; a
//! class whose model adapter file, `prompts/model/<adapter>.md`, is missing; a class on a harness
//! the runner does not start; a role whose class has a harness its runner does not accept (the
//! explainer's must be Claude Code); a rig or node that names `harness` and `model` in place of a
//! class, in the file it checks (an unnamed class); `effort` on a rig; a limit that is not a
//! positive number. The last test runs it on this repository's own files, once B-88 has written
//! them: `config/classes.toml`, the new `config/rigs.toml` and `config/graphs/`.
//!
//! `check-graphs` runs the same check on graphs: a node naming a class that does not exist, or a
//! class with a missing adapter, is refused there too. It still accepts a node that names
//! `harness` and `model`, and a checkout with no `config/classes.toml`, as B-78's tests use them.

#![allow(dead_code)]

mod b88_common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use b88_common::*;

const GRAPH: &str = r#"nodes = [
  { id = "B1", op = "plan",   class = "pi-opus",      provider = "litellm" },
  { id = "B2", op = "build",  class = "pi-coder-own", provider = "litellm" },
  { id = "B3", op = "review", class = "codex-kimi",   provider = "litellm" },
]
edges = [
  { from = "B1", to = "B2", keep = ["PLAN.md", "TESTS.md"] },
  { from = "B2", to = "B3", keep = "all" },
  { from = "B3", to = "B2", keep = ["REVIEW.md"], max = 1,
    when = { file = "REVIEW.md", first_line = "verdict: changes" },
    feedback = "Address each finding in REVIEW.md, then stop." },
  { from = "B3", to = "inspect", keep = ["REVIEW.md"] },
]
rework_from = "B2"
rework_keep = ["PLAN.md", "TESTS.md"]
"#;

const RIGS: &str = "rig-a = { class = \"claude-code-opus\", provider = \"anthropic\" }
rig-b = { graph = \"b\" }
rig-d = { class = \"pi-coder\", provider = \"litellm\" }";

/// A checkout that passes the check: classes, rigs with `[limits]` and `[roles]`, line B's graph
/// of classes, and the prompts they need.
fn checkout(name: &str) -> PathBuf {
    let dir = temp_dir(name).join("checkout");
    fs::create_dir_all(dir.join("config/graphs")).unwrap();
    fs::write(dir.join("config/classes.toml"), classes_toml()).unwrap();
    fs::write(dir.join("config/rigs.toml"), rigs_toml(LIMITS, RIGS, ROLES)).unwrap();
    fs::write(dir.join("config/graphs/b.toml"), GRAPH).unwrap();
    write_prompts(&dir.join("prompts"));
    write_class_prompts(&dir.join("prompts"));
    dir
}

fn edit(dir: &Path, file: &str, from: &str, to: &str) {
    let path = dir.join(file);
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains(from), "{from:?} is not in {file}");
    fs::write(path, text.replace(from, to)).unwrap();
}

fn append(dir: &Path, file: &str, text: &str) {
    let path = dir.join(file);
    let old = fs::read_to_string(&path).unwrap_or_default();
    fs::write(path, format!("{old}{text}")).unwrap();
}

fn run(dir: &Path, subcommand: &str) -> (Output, String) {
    let home = temp_dir("check-home");
    let out = Command::new(env!("CARGO_BIN_EXE_controller"))
        .arg(subcommand)
        .current_dir(dir)
        .env_clear()
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HOME", &home)
        .env("AF_HOME", dir)
        .stdin(Stdio::null())
        .output()
        .expect("the controller binary starts");
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    (out, said)
}

fn refused(dir: &Path, subcommand: &str, needles: &[&str]) {
    let (out, said) = run(dir, subcommand);
    assert!(!out.status.success(), "{subcommand} passed: {said}");
    assert_ne!(out.status.code(), Some(2), "{subcommand} is a command the controller knows: {said}");
    for n in needles {
        assert!(said.contains(n), "the output names {n:?}: {said}");
    }
}

// ---- check-config ------------------------------------------------------------------------

#[test]
fn check_config_exits_zero_for_a_configuration_that_passes() {
    let dir = checkout("valid");
    let (out, said) = run(&dir, "check-config");
    assert!(out.status.success(), "{:?}\n{said}", out.status);
}

#[test]
fn check_config_refuses_a_rig_naming_a_class_that_does_not_exist() {
    let dir = checkout("rig-no-class");
    edit(&dir, "config/rigs.toml", "class = \"pi-coder\"", "class = \"pi-ghost\"");
    refused(&dir, "check-config", &["pi-ghost"]);
}

#[test]
fn check_config_refuses_a_graph_node_naming_a_class_that_does_not_exist() {
    let dir = checkout("node-no-class");
    edit(&dir, "config/graphs/b.toml", "class = \"codex-kimi\"", "class = \"codex-ghost\"");
    refused(&dir, "check-config", &["codex-ghost"]);
}

#[test]
fn check_config_refuses_a_role_naming_a_class_that_does_not_exist() {
    let dir = checkout("role-no-class");
    edit(&dir, "config/rigs.toml", "validator = { class = \"claude-code-sonnet\"", "validator = { class = \"claude-code-ghost\"");
    refused(&dir, "check-config", &["claude-code-ghost"]);
}

#[test]
fn check_config_refuses_a_class_whose_model_adapter_file_is_missing() {
    let dir = checkout("no-adapter");
    append(&dir, "config/classes.toml", "pi-ghost = { harness = \"pi\", model = \"ghost-model\" }\n");
    refused(&dir, "check-config", &["ghost-model"]);
}

#[test]
fn check_config_refuses_a_class_whose_named_adapter_file_is_missing() {
    let dir = checkout("no-named-adapter");
    append(&dir, "config/classes.toml", "pi-lite = { harness = \"pi\", model = \"coder\", adapter = \"no-such-adapter\" }\n");
    refused(&dir, "check-config", &["no-such-adapter"]);
}

#[test]
fn check_config_accepts_a_class_whose_named_adapter_file_exists() {
    let dir = checkout("named-adapter");
    append(&dir, "config/classes.toml", "pi-lite = { harness = \"pi\", model = \"coder\", adapter = \"coder-lite\" }\n");
    let (out, said) = run(&dir, "check-config");
    assert!(out.status.success(), "{said}");
}

#[test]
fn check_config_refuses_a_class_on_a_harness_the_runner_does_not_start() {
    let dir = checkout("unknown-harness");
    edit(&dir, "config/classes.toml", "omp = \"af-puzzle:omp\"\n", "omp = \"af-puzzle:omp\"\nemacs = \"af-puzzle:stage0\"\n");
    append(&dir, "config/classes.toml", "emacs-coder = { harness = \"emacs\", model = \"coder\" }\n");
    refused(&dir, "check-config", &["emacs"]);
}

#[test]
fn check_config_refuses_an_explainer_role_on_a_harness_other_than_claude_code() {
    let dir = checkout("explainer-codex");
    edit(&dir, "config/rigs.toml", "explainer = { class = \"claude-code-sonnet\"", "explainer = { class = \"codex-kimi\"");
    refused(&dir, "check-config", &["explainer"]);
}

#[test]
fn check_config_accepts_a_validator_role_on_any_harness_the_docker_runner_starts() {
    let dir = checkout("validator-pi");
    edit(&dir, "config/rigs.toml", "validator = { class = \"claude-code-sonnet\"", "validator = { class = \"pi-workhorse\"");
    let (out, said) = run(&dir, "check-config");
    assert!(out.status.success(), "{said}");
}

#[test]
fn check_config_refuses_a_rig_that_names_a_harness_and_a_model_in_place_of_a_class() {
    let dir = checkout("unnamed-rig");
    edit(&dir, "config/rigs.toml", "rig-d = { class = \"pi-coder\"", "rig-d = { harness = \"pi\", model = \"coder\"");
    refused(&dir, "check-config", &["rig-d"]);
}

#[test]
fn check_config_refuses_a_graph_node_that_names_a_harness_and_a_model_in_place_of_a_class() {
    let dir = checkout("unnamed-node");
    edit(&dir, "config/graphs/b.toml", "class = \"codex-kimi\",   provider", "harness = \"codex\", model = \"kimi-k3\", provider");
    refused(&dir, "check-config", &["rig-b"]);
}

#[test]
fn check_config_refuses_a_rig_that_names_effort() {
    let dir = checkout("effort");
    edit(&dir, "config/rigs.toml", "rig-d = { class = \"pi-coder\"", "rig-d = { effort = \"high\", class = \"pi-coder\"");
    refused(&dir, "check-config", &["effort"]);
}

#[test]
fn check_config_refuses_a_limit_that_is_not_a_positive_number() {
    for key in ["wall_seconds", "tokens", "runs", "solution_seconds", "solution_memory_mb", "min_left_usd"] {
        let dir = checkout(&format!("limit-{key}"));
        let was = LIMITS.lines().find(|l| l.starts_with(key)).unwrap();
        edit(&dir, "config/rigs.toml", was, &format!("{key} = 0"));
        refused(&dir, "check-config", &[key]);
    }
}

#[test]
fn check_config_refuses_a_rigs_limit_that_is_not_a_positive_number() {
    let dir = checkout("rig-limit");
    edit(&dir, "config/rigs.toml", "rig-d = { class = \"pi-coder\", provider = \"litellm\"", "rig-d = { class = \"pi-coder\", provider = \"litellm\", runs = 0");
    refused(&dir, "check-config", &["rig-d", "runs"]);
}

#[test]
fn check_config_refuses_a_graph_that_breaks_a_graph_rule_and_names_the_rule() {
    let dir = checkout("bad-graph");
    edit(&dir, "config/graphs/b.toml", "max = 1,", "");
    refused(&dir, "check-config", &["bounded-loops"]);
}

#[test]
fn check_config_refuses_a_checkout_with_no_classes_file() {
    let dir = checkout("no-classes-file");
    fs::remove_file(dir.join("config/classes.toml")).unwrap();
    refused(&dir, "check-config", &["classes.toml"]);
}

// ---- check-graphs on classes -------------------------------------------------------------

#[test]
fn check_graphs_exits_zero_for_graphs_of_classes_that_pass() {
    let dir = checkout("graphs-valid");
    let (out, said) = run(&dir, "check-graphs");
    assert!(out.status.success(), "{said}");
}

#[test]
fn check_graphs_refuses_a_node_naming_a_class_that_does_not_exist() {
    let dir = checkout("graphs-no-class");
    edit(&dir, "config/graphs/b.toml", "class = \"codex-kimi\"", "class = \"codex-ghost\"");
    refused(&dir, "check-graphs", &["codex-ghost"]);
}

#[test]
fn check_graphs_refuses_a_node_whose_classs_adapter_is_missing() {
    let dir = checkout("graphs-no-adapter");
    append(&dir, "config/classes.toml", "pi-lite = { harness = \"pi\", model = \"coder\", adapter = \"no-such-adapter\" }\n");
    edit(&dir, "config/graphs/b.toml", "class = \"pi-opus\"", "class = \"pi-lite\"");
    refused(&dir, "check-graphs", &["no-such-adapter"]);
}

// ---- this repository's own files ---------------------------------------------------------

#[test]
fn check_config_exits_zero_for_this_repositorys_own_files() {
    let (out, said) = run(&repo_root(), "check-config");
    assert!(out.status.success(), "{:?}\n{said}", out.status);
}
