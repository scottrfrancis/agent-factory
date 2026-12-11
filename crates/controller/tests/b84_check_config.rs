//! Acceptance tests for `controller check-config` on B-84's `runner` key (docs/line-backlogs.md
//! 2.13 step 1, and B-88's check): the check a pull request runs accepts a rig with
//! `runner = "line"` and refuses any other runner, naming the key. The checkout is B-88's world of
//! classes and prompts (tests/b88_common) with two lines and no graph. B-88's own test of this
//! repository's files covers the live config once rig G has the key.

mod b88_common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use b88_common::*;

const RIGS: &str = "rig-a = { class = \"claude-code-opus\", provider = \"anthropic\" }
rig-d = { class = \"pi-coder\", provider = \"litellm\", runner = \"line\" }";

fn checkout(name: &str, rigs: &str) -> PathBuf {
    let dir = temp_dir(name).join("checkout");
    fs::create_dir_all(dir.join("config")).unwrap();
    fs::write(dir.join("config/classes.toml"), classes_toml()).unwrap();
    fs::write(dir.join("config/rigs.toml"), rigs_toml(LIMITS, rigs, ROLES)).unwrap();
    write_prompts(&dir.join("prompts"));
    write_class_prompts(&dir.join("prompts"));
    dir
}

fn check_config(dir: &Path) -> (Output, String) {
    let home = temp_dir("check-home");
    let out = Command::new(env!("CARGO_BIN_EXE_controller"))
        .arg("check-config")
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
fn check_config_accepts_a_rig_run_by_its_line() {
    let (out, said) = check_config(&checkout("runner-line", RIGS));
    assert!(out.status.success(), "{:?}\n{said}", out.status);
}

#[test]
fn check_config_refuses_any_other_runner_and_names_the_key() {
    let (out, said) = check_config(&checkout("runner-control", RIGS));
    assert!(out.status.success(), "the control: runner = \"line\" passes: {:?}\n{said}", out.status);
    let (out, said) = check_config(&checkout("runner-other", &RIGS.replace("runner = \"line\"", "runner = \"pass\"")));
    assert!(!out.status.success(), "runner = \"pass\" passed: {said}");
    assert_ne!(out.status.code(), Some(2), "check-config is a command the controller knows: {said}");
    assert!(said.contains("runner"), "the output names the key: {said}");
}
