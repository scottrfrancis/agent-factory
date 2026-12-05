//! Acceptance tests for B-23: the gate runs the one binary in a rig's workspace, as the
//! controller does (docs/plan.md#gate). Standard library only; the tests call the real
//! `cargo metadata` on small throwaway crates, offline, with no dependencies.
//!
//! The spec names no Rust items, so these tests fix one public function of the `aoc-gate`
//! library (`aoc_gate`), which the program's `DockerSandbox` uses in place of looking for a
//! binary in the package at the root `Cargo.toml`:
//!
//! * `aoc_gate::release_binary(metadata: &str) -> Result<std::path::PathBuf, aoc_gate::Error>`.
//!   `metadata` is the output of `cargo metadata --offline --no-deps --format-version 1`, run
//!   in the rig's crate directory. The function looks at the targets of kind `bin` of every
//!   workspace member (single package, `common` plus the day's binary, or a virtual
//!   workspace) and returns `<target_directory>/release/<binary name>`, the executable cargo
//!   builds there and the controller runs. Examples, tests, benches and libraries are not
//!   binaries. With no binary target, or more than one (in one package or across packages),
//!   it returns `Err(Error::Build(reason))`, where the reason is not empty and, for several
//!   binaries, names each of them.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use aoc_gate::{Error, release_binary};

static N: AtomicUsize = AtomicUsize::new(0);

fn tmp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("b23-{}-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst), name));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

fn write(root: &Path, rel: &str, body: &str) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, body).unwrap();
}

fn package(root: &Path, dir: &str, name: &str, extra: &str, files: &[&str]) {
    let prefix = if dir.is_empty() { String::new() } else { format!("{dir}/") };
    write(
        root,
        &format!("{prefix}Cargo.toml"),
        &format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n{extra}\n"),
    );
    for f in files {
        let body = if f.ends_with("lib.rs") { "pub fn f() {}\n" } else { "fn main() {}\n" };
        write(root, &format!("{prefix}{f}"), body);
    }
}

fn workspace(root: &Path, members: &[&str]) {
    let list: Vec<String> = members.iter().map(|m| format!("\"{m}\"")).collect();
    write(root, "Cargo.toml", &format!("[workspace]\nresolver = \"2\"\nmembers = [{}]\n", list.join(", ")));
}

fn metadata(root: &Path) -> String {
    let out = Command::new("cargo")
        .args(["metadata", "--offline", "--no-deps", "--format-version", "1"])
        .current_dir(root)
        .output()
        .expect("cargo runs");
    assert!(out.status.success(), "cargo metadata: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

fn found(root: &Path) -> PathBuf {
    release_binary(&metadata(root)).expect("one binary")
}

fn build_error(root: &Path) -> String {
    match release_binary(&metadata(root)) {
        Err(Error::Build(why)) => why,
        other => panic!("expected Error::Build, got {other:?}"),
    }
}

fn assert_release(path: &Path, root: &Path, name: &str) {
    assert_eq!(path.file_name().unwrap(), name, "{path:?}");
    let release = path.parent().unwrap();
    assert_eq!(release.file_name().unwrap(), "release", "{path:?}");
    assert_eq!(release.parent().unwrap().file_name().unwrap(), "target", "{path:?}");
    assert!(path.is_absolute());
    let canon = fs::canonicalize(root).unwrap();
    assert!(
        path.starts_with(root) || path.starts_with(&canon),
        "{path:?} is not under the workspace {root:?}"
    );
}

#[test]
fn a_single_package_gives_its_binary() {
    let root = tmp("single");
    package(&root, "", "day01", "", &["src/main.rs"]);
    assert_release(&found(&root), &root, "day01");
}

#[test]
fn a_workspace_of_common_and_one_binary_gives_the_binary_not_the_library() {
    let root = tmp("ws");
    workspace(&root, &["common", "day05"]);
    package(&root, "common", "common", "", &["src/lib.rs"]);
    package(&root, "day05", "day05", "", &["src/main.rs"]);
    let path = found(&root);
    assert_release(&path, &root, "day05");
    // The workspace's target directory sits at its root, where cargo builds it.
    assert_eq!(path.parent().unwrap().parent().unwrap().parent().unwrap(), fs::canonicalize(&root).unwrap_or(root.clone()));
}

#[test]
fn the_binary_may_sit_in_the_first_or_the_last_member() {
    let root = tmp("order");
    workspace(&root, &["aaa", "common"]);
    package(&root, "aaa", "aaa", "", &["src/main.rs"]);
    package(&root, "common", "common", "", &["src/lib.rs"]);
    assert_release(&found(&root), &root, "aaa");
}

#[test]
fn the_binary_name_is_the_target_name_not_the_package_name() {
    let root = tmp("renamed");
    package(&root, "", "package-name", "[[bin]]\nname = \"solve\"\npath = \"src/main.rs\"", &["src/main.rs"]);
    assert_release(&found(&root), &root, "solve");
}

#[test]
fn a_package_with_a_library_and_a_binary_gives_the_binary() {
    let root = tmp("libbin");
    package(&root, "", "day02", "", &["src/lib.rs", "src/main.rs"]);
    assert_release(&found(&root), &root, "day02");
}

#[test]
fn examples_tests_and_benches_are_not_binaries() {
    let root = tmp("extras");
    package(&root, "", "day03", "", &["src/main.rs", "examples/demo.rs", "benches/b.rs"]);
    write(&root, "tests/t.rs", "#[test]\nfn t() {}\n");
    assert_release(&found(&root), &root, "day03");
}

#[test]
fn a_virtual_workspace_with_one_binary_gives_it() {
    let root = tmp("virtual");
    workspace(&root, &["crates/common", "crates/day07"]);
    package(&root, "crates/common", "common", "", &["src/lib.rs"]);
    package(&root, "crates/day07", "day07", "", &["src/main.rs"]);
    assert_release(&found(&root), &root, "day07");
}

#[test]
fn a_workspace_with_two_binaries_is_build_failed_naming_both() {
    let root = tmp("two");
    workspace(&root, &["common", "part1", "part2"]);
    package(&root, "common", "common", "", &["src/lib.rs"]);
    package(&root, "part1", "part-one", "", &["src/main.rs"]);
    package(&root, "part2", "part-two", "", &["src/main.rs"]);
    let why = build_error(&root);
    assert!(why.contains("part-one") && why.contains("part-two"), "{why}");
}

#[test]
fn a_package_with_two_binary_targets_is_build_failed() {
    let root = tmp("twobins");
    package(&root, "", "day04", "", &["src/main.rs", "src/bin/other.rs"]);
    let why = build_error(&root);
    assert!(why.contains("day04") && why.contains("other"), "{why}");
}

#[test]
fn a_workspace_with_no_binary_is_build_failed_with_a_reason() {
    let root = tmp("none");
    workspace(&root, &["common", "util"]);
    package(&root, "common", "common", "", &["src/lib.rs"]);
    package(&root, "util", "util", "", &["src/lib.rs"]);
    assert!(!build_error(&root).trim().is_empty());
}

#[test]
fn text_that_is_not_cargo_metadata_is_an_error_not_a_binary() {
    assert!(release_binary("").is_err());
    assert!(release_binary("not json").is_err());
    assert!(release_binary("{}").is_err());
}
