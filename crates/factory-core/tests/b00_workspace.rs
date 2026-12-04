//! Acceptance tests for B-00: the cargo workspace and the `factory-core` crate.
//! Standard library only.

use std::fs;
use std::path::{Path, PathBuf};

const ALLOWED: &[&str] = &[
    "serde",
    "serde_json",
    "toml",
    "jiff",
    "regex",
    "sha2",
    "anyhow",
    "thiserror",
    "tempfile",
];

// The crate must be a library named factory_core that links into this test.
extern crate factory_core;

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn root() -> PathBuf {
    crate_dir().parent().unwrap().parent().unwrap().to_path_buf()
}

fn read(p: &Path) -> String {
    fs::read_to_string(p).unwrap_or_else(|e| panic!("cannot read {}: {e}", p.display()))
}

fn strip(s: &str) -> String {
    s.lines()
        .map(|l| l.split('#').next().unwrap().trim())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn crate_lives_at_crates_factory_core() {
    assert!(crate_dir().ends_with("crates/factory-core"));
    assert!(crate_dir().join("Cargo.toml").is_file());
    assert!(crate_dir().join("src").join("lib.rs").is_file());
}

#[test]
fn root_manifest_is_a_workspace_with_factory_core() {
    let m = strip(&read(&root().join("Cargo.toml")));
    assert!(m.contains("[workspace]"), "root Cargo.toml needs [workspace]");
    assert!(
        m.contains("crates/factory-core") || m.contains("crates/*"),
        "workspace must include crates/factory-core"
    );
}

#[test]
fn root_manifest_is_not_itself_a_package_with_deps_outside_the_set() {
    let m = strip(&read(&root().join("Cargo.toml")));
    // A virtual workspace is expected; a root [package] is not required.
    assert!(!m.contains("[package]") || m.contains("[workspace]"));
}

#[test]
fn package_is_named_factory_core() {
    let m = strip(&read(&crate_dir().join("Cargo.toml")));
    assert!(
        m.lines().any(|l| {
            let l: String = l.split_whitespace().collect();
            l == "name=\"factory-core\""
        }),
        "package name must be factory-core"
    );
}

#[test]
fn cargo_lock_is_committed_and_not_ignored() {
    let lock = root().join("Cargo.lock");
    assert!(lock.is_file(), "Cargo.lock must exist at the workspace root");
    assert!(read(&lock).contains("name = \"factory-core\""));
    let ignore = read(&root().join(".gitignore"));
    assert!(
        !ignore.lines().any(|l| l.trim() == "Cargo.lock" || l.trim() == "/Cargo.lock"),
        ".gitignore must not ignore Cargo.lock"
    );
}

#[test]
fn target_dir_is_ignored() {
    let ignore = read(&root().join(".gitignore"));
    assert!(ignore.lines().any(|l| matches!(l.trim(), "target" | "/target" | "target/" | "/target/")));
}

#[test]
fn dependencies_are_within_the_approved_set() {
    let m = strip(&read(&crate_dir().join("Cargo.toml")));
    let mut in_deps = false;
    for line in m.lines() {
        if line.starts_with('[') {
            in_deps = line.contains("dependencies");
            continue;
        }
        if !in_deps || line.is_empty() {
            continue;
        }
        if let Some((name, _)) = line.split_once('=') {
            let name = name.trim().split('.').next().unwrap().trim();
            assert!(ALLOWED.contains(&name), "dependency {name} is outside the approved set");
        }
    }
}

#[test]
fn no_c_building_or_path_escape_in_manifest() {
    let m = strip(&read(&crate_dir().join("Cargo.toml")));
    assert!(!m.contains("build ="), "no build scripts expected");
    assert!(!m.contains("git ="), "no git dependencies");
}

#[test]
fn lockfile_resolves_only_registry_or_local_packages() {
    let lock = read(&root().join("Cargo.lock"));
    assert!(!lock.contains("source = \"git+"), "no git sources in Cargo.lock");
}
