//! Acceptance tests for B-88, the validator and the explainer as roles in `config/rigs.toml`
//! (docs/plan.md#rigs-in-configuration, ADR-0022): the validator's seat runs its role's class, key
//! and token limit; the explainer's container runs its role's model, key, image and limits; the
//! explainer's role is refused with a harness other than Claude Code; a role's row records its
//! class; the budget check reads each role's key; the control tower labels the validator's and
//! the explainer's runs from their roles' classes.
//!
//! The real `controller` binary runs a live day 5 part 1 from `$AF_HOME` (tests/b88_common), with
//! the fake `docker` of B-78. The validator's container is the one on its role's key (`key-validator`
//! unless a test names another); a detached explainer container is a `docker run -d` line in
//! `docker.log`, with its key as `ANTHROPIC_API_KEY=<key>`, its model as `--model <model>` and its
//! image as a word. The explainer starts once two rigs have both printed 42, as in B-51.
//!
//! Interfaces fixed here, beyond the configuration's own: a role's row, the validator's on
//! `records/puzzle.jsonl` and the explainer's on `records/explainer.jsonl`, has `class` set to the
//! role's class; the explainer's row `model` is the class's model; a role whose class does not
//! exist, or whose harness its runner does not accept, starts nothing and is named in the
//! controller's log or standard error; the controller's status, `status/metrics`, labels a run's
//! `af_run_active` with the harness and model of the run's class, the validator's while its seat
//! runs and the explainer's while its container runs.

mod b88_common;

use std::fs;
use std::time::Duration;

use b88_common::*;

const RIG_A: &str = "rig-a = { class = \"claude-code-opus\", provider = \"anthropic\" }";
const RIG_B: &str = "rig-b = { class = \"pi-opus\", provider = \"litellm\" }";

fn roles(validator: &str, explainer: &str) -> String {
    format!("validator = {validator}\nexplainer = {explainer}\n")
}

fn role(class: &str, key: &str, extra: &str) -> String {
    format!("{{ class = \"{class}\", provider = \"anthropic\", key = \"{key}\"{extra} }}")
}

/// One live rig, so that only the validator's seat is about a role.
fn validator_world(name: &str, validator: &str) -> World {
    let rigs = rigs_toml(LIMITS, RIG_A, &roles(validator, &role("claude-code-sonnet", "LITELLM_KEY_EXPLAINER", "")));
    live_world(name, &rigs, &classes_toml())
}

/// Two live rigs that agree on 42, so that the explainer starts.
fn explainer_world(name: &str, explainer: &str) -> World {
    let rigs = rigs_toml(LIMITS, &format!("{RIG_A}\n{RIG_B}"), &roles(&role("claude-code-sonnet", "LITELLM_KEY_VALIDATOR", ""), explainer));
    live_world(name, &rigs, &classes_toml())
}

fn sonnet_explainer() -> String {
    role("claude-code-sonnet", "LITELLM_KEY_EXPLAINER", "")
}

// ---- the validator -----------------------------------------------------------------------

#[test]
fn the_validators_seat_runs_its_roles_harness_and_model() {
    let w = validator_world("validator-class", &role("pi-workhorse", "LITELLM_KEY_VALIDATOR", ""));
    w.run_ok(&[]);
    assert_eq!(sequence(&w, "validator"), pairs(&[("pi", "workhorse")]), "{}", w.controller_log());
}

#[test]
fn the_validators_seat_is_given_its_classs_adapters() {
    let w = validator_world("validator-adapters", &role("pi-workhorse", "LITELLM_KEY_VALIDATOR", ""));
    w.run_ok(&[]);
    let seen = seen(&w, "validator");
    assert_eq!(seen.len(), 1, "{}", w.controller_log());
    assert!(seen[0].channel().contains(model_adapter("workhorse").trim()), "{}", seen[0].channel());
    assert!(seen[0].channel().contains(harness_adapter("pi").trim()), "{}", seen[0].channel());
}

#[test]
fn the_validators_seat_runs_in_its_classs_image() {
    let w = validator_world("validator-image", &role("claude-code-sonnet-own", "LITELLM_KEY_VALIDATOR", ""));
    w.run_ok(&[]);
    let seen = seen(&w, "validator");
    assert_eq!(seen.len(), 1, "{}", w.controller_log());
    assert!(seen[0].argv.contains("af-puzzle:expl"), "{}", seen[0].argv);
}

#[test]
fn the_validators_seat_runs_on_its_roles_key() {
    let w = validator_world("validator-key", &role("claude-code-sonnet", "LITELLM_KEY_VAL2", ""));
    add_env(&w, "LITELLM_KEY_VAL2=key-val2");
    let _ = w.run(&[]);
    assert_eq!(seen(&w, "val2").len(), 1, "the role's key: {}", w.log("docker.log"));
    assert!(seen(&w, "validator").is_empty(), "not the default key: {}", w.log("docker.log"));
}

#[test]
fn the_validators_seat_stops_at_its_roles_token_limit() {
    let w = validator_world("validator-tokens", &role("claude-code-sonnet", "LITELLM_KEY_VALIDATOR", ", tokens = 100"));
    bigtokens(&w, "validator", 1);
    hang(&w, "validator", 1);
    let _ = w.run(&[]);
    let row = role_row(&w, "validator");
    assert_eq!(row["counters"]["status"], "TokenBudget", "{row}");
}

#[test]
fn the_validators_row_records_its_roles_class() {
    let w = validator_world("validator-row", &role("pi-workhorse", "LITELLM_KEY_VALIDATOR", ""));
    w.run_ok(&[]);
    let row = role_row(&w, "validator");
    assert_eq!(row["class"], "pi-workhorse", "{row}");
    assert_eq!((row["harness"].as_str(), row["model"].as_str()), (Some("pi"), Some("workhorse")), "{row}");
}

#[test]
fn a_solvers_row_in_a_live_part_records_its_rigs_class() {
    let w = validator_world("solver-row", &role("claude-code-sonnet", "LITELLM_KEY_VALIDATOR", ""));
    w.run_ok(&[]);
    assert_eq!(row_of(&w, "rig-a")["class"], "claude-code-opus");
}

#[test]
fn the_validator_is_not_started_when_its_roles_key_has_too_little_left() {
    let w = validator_world("validator-budget", &role("claude-code-sonnet", "LITELLM_KEY_VAL2", ""));
    add_env(&w, "LITELLM_KEY_VAL2=key-val2");
    fake_curl(&w);
    key_info(&w, "key-val2", 9.9, 10.0);
    let _ = w.run(&[]);
    assert!(seen(&w, "val2").is_empty(), "the role's key is spent: {}", w.log("docker.log"));
}

#[test]
fn the_control_tower_labels_the_validators_run_from_its_roles_class() {
    let w = validator_world("validator-tower", &role("pi-workhorse", "LITELLM_KEY_VALIDATOR", ""));
    let metrics = w.af.join("status/metrics");
    let mut script = format!("cp \"{}\" \"$F/metrics.validator\" 2>/dev/null\nmkdir -p \"$WS/suite\"\n", metrics.display());
    script.push_str("printf '3\\n' > \"$WS/suite/01.input\"; printf '6\\n' > \"$WS/suite/01.expected\"\n");
    on_container(&w, "validator", 1, &script);
    w.run_ok(&[]);
    let m = w.log("metrics.validator");
    assert!(m.contains("rig=\"validator\",harness=\"pi\",model=\"workhorse\""), "the validator's run while its seat ran: {m}");
}

// ---- the explainer -----------------------------------------------------------------------

#[test]
fn the_explainers_container_runs_its_roles_model() {
    let w = explainer_world("explainer-model", &sonnet_explainer());
    w.run_ok(&[]);
    let runs = explainer_runs(&w);
    assert_eq!(runs.len(), 1, "one explainer container: {}", w.log("docker.log"));
    assert!(runs[0].contains("--model claude-sonnet-5-5"), "{}", runs[0]);
    assert!(!runs[0].contains("claude-fable-5-2"), "{}", runs[0]);
}

#[test]
fn the_explainers_container_runs_on_its_roles_key() {
    let w = explainer_world("explainer-key", &role("claude-code-sonnet", "LITELLM_KEY_EXPL2", ""));
    add_env(&w, "LITELLM_KEY_EXPL2=key-expl2");
    let _ = w.run(&[]);
    let runs = explainer_runs(&w);
    assert_eq!(runs.len(), 1, "one explainer container: {}", w.log("docker.log"));
    assert!(runs[0].contains("ANTHROPIC_API_KEY=key-expl2"), "{}", runs[0]);
    assert!(!runs[0].contains("key-explainer"), "{}", runs[0]);
}

#[test]
fn the_explainers_container_runs_in_its_classs_image() {
    let w = explainer_world("explainer-image", &role("claude-code-sonnet-own", "LITELLM_KEY_EXPLAINER", ""));
    w.run_ok(&[]);
    let runs = explainer_runs(&w);
    assert_eq!(runs.len(), 1, "one explainer container: {}", w.log("docker.log"));
    assert!(runs[0].split_whitespace().any(|t| t == "af-puzzle:expl"), "{}", runs[0]);
}

#[test]
fn an_explainer_role_with_a_harness_other_than_claude_code_starts_no_container_and_says_why() {
    let w = explainer_world("explainer-refused", &role("codex-kimi", "LITELLM_KEY_EXPLAINER", ""));
    let out = w.run(&[]);
    assert!(explainer_runs(&w).is_empty(), "no explainer container: {}", w.log("docker.log"));
    let said = said(&w, &out);
    assert!(said.contains("explainer") && said.contains("codex"), "{said}");
}

#[test]
fn an_explainer_role_naming_a_class_that_does_not_exist_starts_no_container_and_names_the_class() {
    let w = explainer_world("explainer-no-class", &role("claude-code-ghost", "LITELLM_KEY_EXPLAINER", ""));
    let out = w.run(&[]);
    assert!(explainer_runs(&w).is_empty(), "no explainer container: {}", w.log("docker.log"));
    assert!(said(&w, &out).contains("claude-code-ghost"), "{}", said(&w, &out));
}

#[test]
fn a_container_past_its_roles_wall_limit_is_stopped_by_a_later_pass() {
    let w = explainer_world("explainer-wall", &role("claude-code-sonnet", "LITELLM_KEY_EXPLAINER", ", wall_seconds = 1"));
    w.run_ok(&[]);
    let names = explainer_names(&w);
    assert_eq!(names.len(), 1, "{}", w.log("docker.log"));
    std::thread::sleep(Duration::from_millis(2500));
    let _ = w.run(&[]);
    assert!(w.log("docker-stop.log").contains(&format!("kill {}", names[0])), "stopped: {}", w.log("docker-stop.log"));
}

#[test]
fn a_container_whose_log_passes_its_roles_token_limit_is_stopped_by_a_later_pass() {
    let w = explainer_world("explainer-tokens", &role("claude-code-sonnet", "LITELLM_KEY_EXPLAINER", ", tokens = 100"));
    w.run_ok(&[]);
    let names = explainer_names(&w);
    assert_eq!(names.len(), 1, "{}", w.log("docker.log"));
    fs::write(w.fake.join("ctr").join(&names[0]).join("logs"), claude_stream(5000, 1000, 1)).unwrap();
    let _ = w.run(&[]);
    assert!(w.log("docker-stop.log").contains(&format!("kill {}", names[0])), "stopped: {}", w.log("docker-stop.log"));
}

#[test]
fn a_container_under_its_roles_limits_is_left_running() {
    let w = explainer_world("explainer-under", &role("claude-code-sonnet", "LITELLM_KEY_EXPLAINER", ", tokens = 100000000, wall_seconds = 3000"));
    w.run_ok(&[]);
    let names = explainer_names(&w);
    assert_eq!(names.len(), 1, "{}", w.log("docker.log"));
    fs::write(w.fake.join("ctr").join(&names[0]).join("logs"), claude_stream(5000, 1000, 1)).unwrap();
    let _ = w.run(&[]);
    assert!(!w.log("docker-stop.log").contains(&names[0]), "the control: not stopped: {}", w.log("docker-stop.log"));
}

#[test]
fn the_explainers_row_records_its_roles_class_and_model() {
    let w = explainer_world("explainer-row", &sonnet_explainer());
    w.run_ok(&[]);
    let names = explainer_names(&w);
    assert_eq!(names.len(), 1, "{}", w.log("docker.log"));
    let d = w.fake.join("ctr").join(&names[0]);
    fs::write(d.join("status"), "exited\n").unwrap();
    fs::write(d.join("finished"), format!("{}\n", docker_time_ago(0))).unwrap();
    fs::write(d.join("exit"), "0\n").unwrap();
    fs::write(d.join("logs"), claude_stream(1000, 8000, 2)).unwrap();
    let _ = w.run(&[]);
    let rows = explainer_rows(&w);
    assert_eq!(rows.len(), 1, "{rows:?}\n{}", w.controller_log());
    assert_eq!(rows[0]["class"], "claude-code-sonnet", "{}", rows[0]);
    assert_eq!(rows[0]["model"], "claude-sonnet-5-5", "{}", rows[0]);
    assert_eq!(rows[0]["rig"], "explainer", "{}", rows[0]);
}

#[test]
fn the_explainer_is_held_when_its_roles_key_has_too_little_left() {
    let w = explainer_world("explainer-budget", &role("claude-code-sonnet", "LITELLM_KEY_EXPL2", ""));
    add_env(&w, "LITELLM_KEY_EXPL2=key-expl2");
    fake_curl(&w);
    key_info(&w, "key-expl2", 9.9, 10.0);
    let _ = w.run(&[]);
    assert!(explainer_runs(&w).is_empty(), "the role's key is spent: {}", w.log("docker.log"));
    let rows = explainer_rows(&w);
    assert!(rows.iter().any(|r| r["explanation"] == "missing"), "recorded as missing: {rows:?}\n{}", w.controller_log());
}

#[test]
fn the_control_tower_labels_the_running_explainer_from_its_roles_class() {
    let w = explainer_world("explainer-tower", &sonnet_explainer());
    w.run_ok(&[]);
    assert_eq!(explainer_runs(&w).len(), 1, "{}", w.log("docker.log"));
    let metrics = fs::read_to_string(w.af.join("status/metrics")).unwrap_or_default();
    assert!(metrics.contains("rig=\"explainer\",harness=\"claude-code\",model=\"claude-sonnet-5-5\""), "{metrics}");
    assert!(!metrics.contains("claude-fable-5-2"), "{metrics}");
}
