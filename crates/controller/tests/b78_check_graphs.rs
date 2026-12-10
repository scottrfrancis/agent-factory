//! Acceptance tests for `controller check-graphs` (docs/plan.md#lines-as-graphs, ADR-0020): the
//! check the controller runs on each graph when it reads the configuration, run on its own so a
//! pull request can run it.
//!
//! Interfaces fixed here: `controller check-graphs` reads `config/rigs.toml`, `config/graphs/` and
//! `prompts/` from the directory it runs in (as the pass looks there first), checks the graph of
//! every rig that names one, for that rig's line, and exits 0 when all pass. On a graph that breaks
//! a rule it exits non-zero, and its output (standard error or standard output) names the rule, by
//! the names `factory_core::graph::Rule::name` gives (`bounded-loops` here), and the graph's file
//! or its rig. It needs no secret: there is no `~/.config/agent-factory/env` here.
#![allow(dead_code)]

mod b78_common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use b78_common::*;

/// Line B and line C each on a graph; line C's is line B's with C's positions.
const RIGS: &str = "{
  rigs = {
    rig-a = { harness = \"pi\", model = \"coder\", provider = \"litellm\" },
    rig-b = { graph = \"b\" },
    rig-c = { graph = \"c\" },
  },
}
";

fn graph_c() -> String {
    GRAPH_B.replace("\"B1\"", "\"C1\"").replace("\"B2\"", "\"C2\"").replace("\"B3\"", "\"C3\"")
}

/// A checkout: `config/rigs.toml`, `config/graphs/b.toml` and `c.toml`, and `prompts/`.
fn checkout(name: &str, graph_b: &str, graph_c: &str) -> PathBuf {
    let dir = temp_dir(name).join("checkout");
    fs::create_dir_all(dir.join("config/graphs")).unwrap();
    fs::write(dir.join("config/rigs.toml"), RIGS).unwrap();
    fs::write(dir.join("config/graphs/b.toml"), graph_b).unwrap();
    fs::write(dir.join("config/graphs/c.toml"), graph_c).unwrap();
    write_prompts(&dir.join("prompts"));
    dir
}

fn check_graphs(dir: &Path) -> (Output, String) {
    let home = dir.parent().unwrap().join("home");
    fs::create_dir_all(&home).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_controller"))
        .arg("check-graphs")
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

#[test]
fn check_graphs_exits_zero_when_every_lines_graph_is_valid() {
    let dir = checkout("valid", GRAPH_B, &graph_c());
    let (out, said) = check_graphs(&dir);
    assert!(out.status.success(), "both graphs are valid: {:?}\n{said}", out.status);
}

#[test]
fn check_graphs_exits_non_zero_on_an_invalid_graph_and_names_the_rule_it_broke() {
    // Line C's review loop has lost its bound; line B's graph is valid.
    let dir = checkout("invalid", GRAPH_B, &graph_c().replace("max = 1,", ""));
    let (out, said) = check_graphs(&dir);
    assert!(!out.status.success(), "line C's graph is invalid: {said}");
    assert!(said.contains("bounded-loops"), "the output names the rule: {said}");
    assert!(said.contains("c.toml") || said.contains("rig-c"), "and the graph that broke it: {said}");
}

#[test]
fn check_graphs_checks_each_graph_for_the_line_that_names_it() {
    // Line C names line B's graph, whose positions are B's.
    let dir = checkout("wrong-line", GRAPH_B, GRAPH_B);
    let (out, said) = check_graphs(&dir);
    assert!(!out.status.success(), "B's positions are not line C's: {said}");
    assert!(said.contains("node-ids"), "the output names the rule: {said}");
}
