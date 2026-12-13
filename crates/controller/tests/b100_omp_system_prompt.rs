//! Acceptance tests for B-100 (docs/plan.md, "B-100 lets a class give omp the factory's layers as
//! its whole system prompt"): a model adapter's `[omp]` table may set `system_prompt` to
//! `"append"` (the default) or `"replace"`. With `"replace"` omp starts with `--system-prompt`
//! where it starts with `--append-system-prompt` today, with the same value: the layers' text on
//! dev's Docker runner, the layers file on the remote runner. A seat whose layers append nothing
//! passes neither flag. Every other argument is unchanged. On the remote runner the key travels in
//! `seat.json`'s `omp` object; `af-remote` refuses an `omp.system_prompt` that is another word;
//! `controller check-config` refuses an adapter whose `[omp]` `system_prompt` is neither word.
//!
//! No new public item. The cases are reached as tests/b101_omp_lsp.rs reaches its own: dev's
//! runner through `Layers::load`, `seat_channel` and `DockerRunner::with_layers(flags, None)
//! .command`; the remote runner through `SeatFile::parse`, `Seat::from_file`, `OmpSettings::parse`,
//! `af_remote::harness_command` and the real `af-remote`; the seat.json through the real
//! `controller` (tests/b100_common); `check-config` through the binary.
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

const APPEND: &str = "--append-system-prompt";
const REPLACE: &str = "--system-prompt";
const NO_LSP: &str = "--no-lsp";
const LAYERS_TEXT: &str = "HARNESS-OMP\nMODEL-QWEN\n";

fn dev(model_toml: &str) -> Vec<String> {
    dev_command("omp", "HARNESS-OMP\n", "MODEL-QWEN\n", model_toml)
}

fn dev_with(system_prompt: Option<&str>) -> Vec<String> {
    match system_prompt {
        Some(v) => dev(&format!("[omp]\nthinking = \"high\"\nsystem_prompt = \"{v}\"\n")),
        None => dev("[omp]\nthinking = \"high\"\n"),
    }
}

fn value_after<'a>(cmd: &'a [String], flag: &str) -> &'a str {
    let at = cmd.iter().position(|a| a == flag).unwrap_or_else(|| panic!("no {flag} in {cmd:?}"));
    &cmd[at + 1]
}

// ---- dev's runner ------------------------------------------------------------------------

#[test]
fn a_class_with_system_prompt_replace_starts_omp_on_dev_with_system_prompt_and_the_layers_text() {
    let today = dev_with(None);
    let on = dev_with(Some("replace"));
    assert_eq!(today[0], "omp", "{today:?}");
    assert_eq!(value_after(&today, APPEND), LAYERS_TEXT, "today's omp appends the layers: {today:?}");
    assert!(!has(&on, APPEND), "no --append-system-prompt: {on:?}");
    assert_eq!(value_after(&on, REPLACE), LAYERS_TEXT, "{on:?}");
    assert_eq!(on, renamed(&today, APPEND, REPLACE), "every other argument is as today, in place");
    assert!(!on.iter().any(|a| a == "replace" || a.contains("system_prompt")), "the setting is not an argument: {on:?}");
}

#[test]
fn a_class_with_system_prompt_append_or_no_key_starts_omp_on_dev_as_today() {
    let append = dev_with(Some("append"));
    let none = dev_with(None);
    assert_eq!(append, none, "append is the default");
    assert!(has(&none, APPEND) && !has(&none, REPLACE), "{none:?}");
    // The control that the key is read at all.
    assert_ne!(dev_with(Some("replace")), none);
    assert!(has(&dev_with(Some("replace")), REPLACE));
}

#[test]
fn replace_with_the_other_omp_keys_keeps_the_thinking_and_the_lsp_setting() {
    let both = dev("[omp]\nthinking = \"medium\"\nsystem_prompt = \"replace\"\nlsp = true\n");
    assert_eq!(value_after(&both, "--thinking"), "medium", "{both:?}");
    assert_eq!(value_after(&both, REPLACE), LAYERS_TEXT, "{both:?}");
    assert!(!has(&both, APPEND) && !has(&both, NO_LSP), "replace and lsp are both applied: {both:?}");
    let lsp_only = dev("[omp]\nthinking = \"medium\"\nlsp = true\n");
    assert_eq!(both, renamed(&lsp_only, APPEND, REPLACE), "only the prompt flag differs from lsp alone");
}

#[test]
fn replace_with_empty_layers_passes_neither_prompt_flag_on_dev() {
    let on = dev_command("omp", "", "", "[omp]\nsystem_prompt = \"replace\"\n");
    assert!(!has(&on, APPEND) && !has(&on, REPLACE), "{on:?}");
    // The control (fails on today's code): with layers, replace gives --system-prompt.
    assert!(has(&dev("[omp]\nsystem_prompt = \"replace\"\n"), REPLACE));
}

#[test]
fn another_harness_ignores_an_omp_tables_system_prompt() {
    let toml = "[omp]\nsystem_prompt = \"replace\"\n[pi]\nthinking = \"low\"\n";
    let pi = dev_command("pi", "HARNESS-PI\n", "MODEL-QWEN\n", toml);
    assert!(has(&pi, APPEND) && !has(&pi, REPLACE), "{pi:?}");
    // The control (fails on today's code): omp on the same TOML replaces.
    assert!(has(&dev_command("omp", "H\n", "M\n", toml), REPLACE));
}

// ---- the remote runner's command ---------------------------------------------------------

fn omp_seat(omp: Option<Value>) -> String {
    match omp {
        Some(o) => seat_json_of(Some("omp"), json!({ "omp": o })),
        None => seat_json_of(Some("omp"), json!({})),
    }
}

#[test]
fn a_remote_omp_seat_with_system_prompt_replace_starts_with_system_prompt_and_the_layers_file() {
    let today = remote_command(&omp_seat(None), true);
    assert_eq!(value_after(&today, APPEND), LAYERS_FILE, "{today:?}");
    let on = remote_command(&omp_seat(Some(json!({ "system_prompt": "replace" }))), true);
    assert!(!has(&on, APPEND), "{on:?}");
    assert_eq!(value_after(&on, REPLACE), LAYERS_FILE, "{on:?}");
    assert_eq!(on, renamed(&today, APPEND, REPLACE), "every other argument as today, in place");
    // Beside other keys, with lsp, both apply.
    let both = remote_command(&omp_seat(Some(json!({ "system_prompt": "replace", "lsp": true, "tools": ["read", "bash"] }))), true);
    assert_eq!(value_after(&both, REPLACE), LAYERS_FILE, "{both:?}");
    assert!(!has(&both, NO_LSP) && !has(&both, APPEND), "{both:?}");
    assert_eq!(value_after(&both, "--tools"), "read,bash", "{both:?}");
}

#[test]
fn a_remote_omp_seat_with_system_prompt_append_or_no_key_starts_as_today() {
    let none = remote_command(&omp_seat(None), true);
    let append = remote_command(&omp_seat(Some(json!({ "system_prompt": "append" }))), true);
    let other = remote_command(&omp_seat(Some(json!({ "context_window": 32768 }))), true);
    for c in [&none, &append, &other] {
        assert!(has(c, APPEND) && !has(c, REPLACE), "{c:?}");
    }
    assert_eq!(append, none);
    // The control that the key is read at all.
    assert_ne!(remote_command(&omp_seat(Some(json!({ "system_prompt": "replace" }))), true), none);
}

#[test]
fn a_remote_omp_seat_whose_layers_append_nothing_passes_neither_prompt_flag_with_replace() {
    let on = remote_command(&omp_seat(Some(json!({ "system_prompt": "replace" }))), false);
    assert!(!has(&on, APPEND) && !has(&on, REPLACE), "{on:?}");
    assert_eq!(on, remote_command(&omp_seat(None), false), "as an unset seat without layers");
    // The control (fails on today's code): with layers, replace gives --system-prompt.
    assert!(has(&remote_command(&omp_seat(Some(json!({ "system_prompt": "replace" }))), true), REPLACE));
}

#[test]
fn omp_settings_take_append_or_replace_and_refuse_anything_else() {
    assert!(OmpSettings::parse(&json!({ "system_prompt": "append" })).is_ok());
    assert!(OmpSettings::parse(&json!({ "system_prompt": "replace" })).is_ok());
    for bad in [json!("prepend"), json!(true), json!(1), json!(null)] {
        let e = OmpSettings::parse(&json!({ "system_prompt": bad })).expect_err(&format!("system_prompt {bad} is refused"));
        assert!(e.contains("system_prompt"), "the error names the key: {e}");
    }
}

// ---- af-remote ---------------------------------------------------------------------------

#[test]
fn af_remote_starts_omp_with_system_prompt_when_the_seat_sets_replace() {
    let (_lap, on) = accepted("afr-sp-on", &omp_seat(Some(json!({ "system_prompt": "replace" }))));
    let (_lap, app) = accepted("afr-sp-append", &omp_seat(Some(json!({ "system_prompt": "append" }))));
    let (_lap, none) = accepted("afr-sp-none", &omp_seat(None));
    assert_eq!(on[0], "omp", "{on:?}");
    assert!(!has(&on, APPEND), "{on:?}");
    assert_eq!(value_after(&on, REPLACE), LAYERS_FILE, "{on:?}");
    assert!(has(&app, APPEND) && has(&none, APPEND), "{app:?} {none:?}");
    assert_eq!(app, none);
    assert_eq!(on, renamed(&none, APPEND, REPLACE), "every other argument as today");
}

#[test]
fn af_remote_refuses_a_seat_whose_omp_system_prompt_is_prepend() {
    // The control: the same seat with a known word is accepted.
    accepted("afr-sp-control", &omp_seat(Some(json!({ "system_prompt": "replace", "context_window": 32768 }))));
    refused("afr-sp-prepend", &omp_seat(Some(json!({ "system_prompt": "prepend", "context_window": 32768 }))), "system_prompt");
    refused("afr-sp-prepend-alone", &omp_seat(Some(json!({ "system_prompt": "prepend" }))), "system_prompt");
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
fn the_controller_writes_system_prompt_into_a_remote_omp_seats_omp_object_from_the_adapter() {
    let (w, seat) = seated("seat-sp", "[omp]\nthinking = \"high\"\ntools = [\"read\", \"bash\"]\nsystem_prompt = \"replace\"\n");
    assert_eq!(seat["thinking"], "high", "thinking stays top-level: {seat}");
    assert_eq!(seat["omp"], json!({ "tools": ["read", "bash"], "system_prompt": "replace" }), "{seat}");
    let cmd = laptop_command(&w);
    assert!(!has(&cmd, APPEND), "the laptop did not append: {cmd:?}");
    assert_eq!(value_after(&cmd, REPLACE), LAYERS_FILE, "{cmd:?}");
    let row = w.row("rig-g", 12);
    assert!(row.get("dropout").is_none_or(Value::is_null), "the seat ran: {row}");
}

#[test]
fn the_controller_sends_system_prompt_alone_and_appends_when_the_adapter_sets_none() {
    let (_w, seat) = seated("seat-sp-alone", "[omp]\nsystem_prompt = \"replace\"\n");
    assert_eq!(seat["omp"], json!({ "system_prompt": "replace" }), "{seat}");
    // An adapter without the key: the laptop appends the layers as today.
    let (w, none) = seated("seat-sp-none", "[omp]\nthinking = \"high\"\n");
    assert!(none.get("omp").is_none(), "{none}");
    let cmd = laptop_command(&w);
    assert!(has(&cmd, APPEND) && !has(&cmd, REPLACE), "{cmd:?}");
}

#[test]
fn the_controller_seats_system_prompt_append_with_the_append_flag() {
    let (w, _seat) = seated("seat-sp-append", "[omp]\nthinking = \"high\"\nsystem_prompt = \"append\"\n");
    let cmd = laptop_command(&w);
    assert!(has(&cmd, APPEND) && !has(&cmd, REPLACE), "{cmd:?}");
    // The control: replace flips it, in the same world.
    let (t, _) = seated("seat-sp-append-control", "[omp]\nthinking = \"high\"\nsystem_prompt = \"replace\"\n");
    assert!(has(&laptop_command(&t), REPLACE));
}

#[test]
fn the_controller_applies_replace_and_lsp_together_on_the_laptop() {
    let (w, seat) = seated("seat-sp-lsp", "[omp]\nsystem_prompt = \"replace\"\nlsp = true\n");
    assert_eq!(seat["omp"], json!({ "system_prompt": "replace", "lsp": true }), "{seat}");
    let cmd = laptop_command(&w);
    assert_eq!(value_after(&cmd, REPLACE), LAYERS_FILE, "{cmd:?}");
    assert!(!has(&cmd, APPEND) && !has(&cmd, NO_LSP), "{cmd:?}");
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
fn check_config_refuses_an_adapter_whose_system_prompt_is_prepend() {
    for ok in ["append", "replace"] {
        let dir = checkout(&format!("sp-ok-{ok}"), &format!("[omp]\nsystem_prompt = \"{ok}\"\n"));
        let (out, said) = check_config(&dir);
        assert!(out.status.success(), "the control {ok} passes: {said}");
    }
    let dir = checkout("sp-prepend", "[omp]\nsystem_prompt = \"prepend\"\n");
    let (out, said) = check_config(&dir);
    assert!(!out.status.success(), "check-config passed: {said}");
    assert_ne!(out.status.code(), Some(2), "a command the controller knows: {said}");
    assert!(said.contains("system_prompt"), "the output names the key: {said}");
}

#[test]
fn check_config_refuses_a_system_prompt_that_is_not_a_word() {
    for (i, bad) in ["true", "1", "[\"replace\"]"].into_iter().enumerate() {
        let dir = checkout(&format!("sp-type-{i}"), &format!("[omp]\nsystem_prompt = {bad}\n"));
        let (out, said) = check_config(&dir);
        assert!(!out.status.success(), "system_prompt = {bad} passed: {said}");
        assert!(said.contains("system_prompt"), "{bad}: the output names the key: {said}");
    }
}
