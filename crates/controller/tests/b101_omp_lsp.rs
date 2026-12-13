//! Acceptance tests for B-101 (docs/plan.md, "B-101 lets a class start omp with its language
//! server"): a model adapter's `[omp]` table may set `lsp = true`. omp then starts without
//! `--no-lsp`, on dev's Docker runner and on the remote runner; `lsp = false` or no key keeps
//! `--no-lsp`, and every other argument is unchanged. On the remote runner `lsp` travels in
//! `seat.json`'s `omp` object with the other keys `af-remote` reads.
//!
//! No new public item. The cases are reached through:
//!
//! * dev's runner: `prompts::Layers::load`, `prompts::seat_channel` and
//!   `DockerRunner::with_layers(flags, None).command(&spec)`, as `puzzle_pass` starts a seat; the
//!   setting must reach the argv through those flags (`with_layers`' signature stays). The final
//!   argv holds no word of the setting itself: no `--lsp`, no `lsp`, no `true`.
//! * the remote runner: `SeatFile::parse`, `Seat::from_file`, `OmpSettings::parse` and
//!   `af_remote::harness_command`; the real `af-remote` against the fake laptop of
//!   tests/b68_common; the real `controller` seating an omp rig on BladeRunner14
//!   (tests/b100_common) for the `seat.json` it writes.
//! * `controller check-config` reads `prompts/model/<adapter>.toml` of each class and refuses an
//!   `[omp]` `lsp` that is not a boolean, with the output naming `lsp`.
//!
//! A test of a case that passes on today's code is paired with an assertion that fails on it.

#![allow(dead_code)]

mod b100_common;
mod b68_common;
mod b88_common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use b100_common::*;
use b88_common::{LIMITS, ROLES, classes_toml, rigs_toml, temp_dir, write_class_prompts, write_prompts};
use controller::af_remote::OmpSettings;
use serde_json::{Value, json};

const NO_LSP: &str = "--no-lsp";

fn dev(model_toml: &str) -> Vec<String> {
    dev_command("omp", "HARNESS-OMP\n", "MODEL-QWEN\n", model_toml)
}

fn dev_with(lsp: Option<&str>) -> Vec<String> {
    match lsp {
        Some(v) => dev(&format!("[omp]\nthinking = \"high\"\nlsp = {v}\n")),
        None => dev("[omp]\nthinking = \"high\"\n"),
    }
}

// ---- dev's runner ------------------------------------------------------------------------

#[test]
fn a_class_with_lsp_true_starts_omp_on_dev_without_no_lsp_and_with_every_other_argument_as_today() {
    let on = dev_with(Some("true"));
    let today = dev_with(None);
    assert_eq!(today[0], "omp", "{today:?}");
    assert!(has(&today, NO_LSP), "today's omp has --no-lsp: {today:?}");
    assert!(!has(&on, NO_LSP), "{on:?}");
    assert_eq!(on, without(&today, NO_LSP), "nothing else changes, and the setting is not an argument");
    assert!(!on.iter().any(|a| a.contains("lsp") && a != "--no-lsp"), "{on:?}");
}

#[test]
fn a_class_with_lsp_false_or_no_key_starts_omp_on_dev_with_no_lsp() {
    let off = dev_with(Some("false"));
    let none = dev_with(None);
    assert!(has(&off, NO_LSP) && has(&none, NO_LSP), "{off:?} {none:?}");
    assert_eq!(off, none, "false is the default");
    // The control that the key is read at all.
    assert_ne!(dev_with(Some("true")), none);
}

#[test]
fn lsp_with_the_other_omp_keys_keeps_the_thinking_and_the_adapters() {
    let on = dev("[omp]\nthinking = \"medium\"\nlsp = true\n");
    let idx = |w: &str| on.iter().position(|a| a == w).unwrap_or_else(|| panic!("no {w} in {on:?}"));
    assert_eq!(on[idx("--thinking") + 1], "medium", "{on:?}");
    assert_eq!(on[idx("--append-system-prompt") + 1], "HARNESS-OMP\nMODEL-QWEN\n", "{on:?}");
    assert!(!has(&on, NO_LSP), "{on:?}");
}

#[test]
fn another_harness_ignores_an_omp_tables_lsp() {
    let toml = "[omp]\nlsp = true\n[pi]\nthinking = \"low\"\n";
    let pi = dev_command("pi", "HARNESS-PI\n", "MODEL-QWEN\n", toml);
    assert!(!pi.iter().any(|a| a.contains("lsp")), "{pi:?}");
    // The control: omp on the same TOML starts with its language server.
    assert!(!has(&dev_command("omp", "H\n", "M\n", toml), NO_LSP));
}

// ---- the remote runner's command ---------------------------------------------------------

fn omp_seat(omp: Option<Value>) -> String {
    match omp {
        Some(o) => seat_json_of(Some("omp"), json!({ "omp": o })),
        None => seat_json_of(Some("omp"), json!({})),
    }
}

#[test]
fn a_remote_omp_seat_with_lsp_true_starts_without_no_lsp_and_with_every_other_argument_as_today() {
    let today = remote_command(&omp_seat(None), true);
    assert!(has(&today, NO_LSP), "{today:?}");
    let on = remote_command(&omp_seat(Some(json!({ "lsp": true }))), true);
    assert!(!has(&on, NO_LSP), "{on:?}");
    assert_eq!(on, without(&today, NO_LSP));
    // With other keys beside it the tools stay the seat's.
    let tools = remote_command(&omp_seat(Some(json!({ "lsp": true, "tools": ["read", "bash"] }))), true);
    assert!(!has(&tools, NO_LSP), "{tools:?}");
    let at = tools.iter().position(|a| a == "--tools").unwrap();
    assert_eq!(tools[at + 1], "read,bash", "{tools:?}");
}

#[test]
fn a_remote_omp_seat_with_lsp_false_or_no_key_starts_with_no_lsp() {
    let none = remote_command(&omp_seat(None), true);
    let off = remote_command(&omp_seat(Some(json!({ "lsp": false }))), true);
    let other = remote_command(&omp_seat(Some(json!({ "context_window": 32768 }))), true);
    for c in [&none, &off, &other] {
        assert!(has(c, NO_LSP), "{c:?}");
    }
    assert_eq!(off, none);
    // The control that the key is read at all.
    assert_ne!(remote_command(&omp_seat(Some(json!({ "lsp": true }))), true), none);
}

#[test]
fn omp_settings_take_a_boolean_lsp_and_refuse_anything_else() {
    assert!(OmpSettings::parse(&json!({ "lsp": true })).is_ok());
    assert!(OmpSettings::parse(&json!({ "lsp": false })).is_ok());
    for bad in [json!("yes"), json!("true"), json!(1), json!(null), json!([true])] {
        let e = OmpSettings::parse(&json!({ "lsp": bad })).expect_err(&format!("lsp {bad} is refused"));
        assert!(e.contains("lsp"), "the error names the key: {e}");
    }
}

// ---- af-remote ---------------------------------------------------------------------------

#[test]
fn af_remote_starts_omp_without_no_lsp_when_the_seat_sets_lsp_true() {
    let (_lap, on) = accepted("afr-lsp-on", &omp_seat(Some(json!({ "lsp": true }))));
    let (_lap, off) = accepted("afr-lsp-off", &omp_seat(Some(json!({ "lsp": false }))));
    let (_lap, none) = accepted("afr-lsp-none", &omp_seat(None));
    assert_eq!(on[0], "omp", "{on:?}");
    assert!(!has(&on, NO_LSP), "{on:?}");
    assert!(has(&off, NO_LSP) && has(&none, NO_LSP), "{off:?} {none:?}");
    assert_eq!(off, none);
    assert_eq!(on, without(&none, NO_LSP), "every other argument as today");
}

#[test]
fn af_remote_refuses_a_seat_whose_omp_lsp_is_not_a_boolean() {
    // The control: the same seat with a boolean is accepted.
    accepted("afr-lsp-control", &omp_seat(Some(json!({ "lsp": true, "context_window": 32768 }))));
    refused("afr-lsp-yes", &omp_seat(Some(json!({ "lsp": "yes", "context_window": 32768 }))), "lsp");
    refused("afr-lsp-string-true", &omp_seat(Some(json!({ "lsp": "true" }))), "lsp");
    refused("afr-lsp-number", &omp_seat(Some(json!({ "lsp": 1 }))), "lsp");
    refused("afr-lsp-null", &omp_seat(Some(json!({ "lsp": null }))), "lsp");
}

// ---- the controller's seat.json ----------------------------------------------------------

fn seated(name: &str, model_toml: &str) -> (World, Value) {
    let w = World::new(name, "omp", model_toml);
    w.puzzle_issue(5, 12);
    w.run_ok(&[]);
    let seat = seat_of(&w);
    (w, seat)
}

#[test]
fn the_controller_writes_lsp_into_a_remote_omp_seats_omp_object_from_the_adapter() {
    let (w, seat) = seated("seat-lsp", "[omp]\nthinking = \"high\"\ntools = [\"read\", \"bash\"]\nlsp = true\n");
    assert_eq!(seat["thinking"], "high", "thinking stays top-level: {seat}");
    assert_eq!(seat["omp"], json!({ "tools": ["read", "bash"], "lsp": true }), "{seat}");
    let cmd = laptop_command(&w);
    assert!(!has(&cmd, NO_LSP), "the laptop started omp with its language server: {cmd:?}");
    let row = w.row("rig-g", 12);
    assert!(row.get("dropout").is_none_or(Value::is_null), "the seat ran: {row}");
}

#[test]
fn the_controller_sends_lsp_alone_in_the_omp_object_and_keeps_no_lsp_when_the_adapter_sets_none() {
    let (_w, seat) = seated("seat-lsp-alone", "[omp]\nlsp = true\n");
    assert_eq!(seat["omp"], json!({ "lsp": true }), "{seat}");
    // An adapter without the key sends none, and the laptop keeps --no-lsp.
    let (w, none) = seated("seat-lsp-none", "[omp]\nthinking = \"high\"\n");
    assert!(none.get("omp").is_none(), "{none}");
    assert!(has(&laptop_command(&w), NO_LSP));
}

#[test]
fn the_controller_seats_lsp_false_with_no_lsp() {
    let (w, seat) = seated("seat-lsp-false", "[omp]\nthinking = \"high\"\nlsp = false\n");
    assert!(has(&laptop_command(&w), NO_LSP), "{seat}");
    // The control: true takes it off, in the same world.
    let (t, _) = seated("seat-lsp-false-control", "[omp]\nthinking = \"high\"\nlsp = true\n");
    assert!(!has(&laptop_command(&t), NO_LSP));
}

// ---- controller check-config -------------------------------------------------------------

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

/// A checkout that passes `controller check-config`, as tests/b88_check_config.rs builds one, with
/// an omp class `omp-coder` on the model `coder-omp` whose adapter TOML holds `model_toml`.
fn checkout(name: &str, model_toml: &str) -> PathBuf {
    let dir = temp_dir(name).join("checkout");
    fs::create_dir_all(dir.join("config/graphs")).unwrap();
    let classes = format!("{}omp-coder = {{ harness = \"omp\", model = \"coder-omp\" }}\n", classes_toml());
    fs::write(dir.join("config/classes.toml"), classes).unwrap();
    fs::write(dir.join("config/rigs.toml"), rigs_toml(LIMITS, RIGS, ROLES)).unwrap();
    fs::write(dir.join("config/graphs/b.toml"), GRAPH).unwrap();
    write_prompts(&dir.join("prompts"));
    write_class_prompts(&dir.join("prompts"));
    fs::write(dir.join("prompts/harness/omp.md"), "HARNESS-OMP\n").unwrap();
    fs::write(dir.join("prompts/model/coder-omp.md"), "MODEL-CODER-OMP\n").unwrap();
    fs::write(dir.join("prompts/model/coder-omp.toml"), model_toml).unwrap();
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
fn check_config_refuses_an_adapter_whose_lsp_is_yes() {
    let ok = checkout("lsp-yes-control", "[omp]\nlsp = true\n");
    assert!(check_config(&ok).0.status.success(), "the control passes");
    let dir = checkout("lsp-yes", "[omp]\nlsp = \"yes\"\n");
    let (out, said) = check_config(&dir);
    assert!(!out.status.success(), "check-config passed: {said}");
    assert_ne!(out.status.code(), Some(2), "a command the controller knows: {said}");
    assert!(said.contains("lsp"), "the output names the key: {said}");
}

#[test]
fn check_config_refuses_an_lsp_that_is_not_a_boolean() {
    for (i, bad) in ["\"true\"", "1", "[true]"].into_iter().enumerate() {
        let dir = checkout(&format!("lsp-type-{i}"), &format!("[omp]\nlsp = {bad}\n"));
        let (out, said) = check_config(&dir);
        assert!(!out.status.success(), "lsp = {bad} passed: {said}");
        assert!(said.contains("lsp"), "{bad}: the output names the key: {said}");
    }
}
