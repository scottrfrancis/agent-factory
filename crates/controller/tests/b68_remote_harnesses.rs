//! Acceptance tests for B-68, `af-remote` side (docs/plan.md#line-g-on-bladerunner14): the
//! remote runner starts pi and Claude Code as well as omp, each against the laptop's model server.
//! The real `af-remote` runs against the fake laptop of tests/b68_common (a copy of b65_common
//! whose fake `docker` also keeps the pi models file a rig container mounts, as
//! `pimodels.NAME.json`, and the bundle's `seat.json`, as `seatjson.NAME`).
//!
//! Interfaces fixed by these tests (B-55's, B-63's and B-65's stand):
//!
//! * `seat.json` gains an optional `"harness"`: a string, one of `omp`, `pi` and `claude-code`.
//!   A seat without the key is an omp seat, so a seat.json of B-65 still runs. Any other value
//!   (`codex`, an unknown word, `Pi`, the empty string, a value that is not a string, `null`) is
//!   refused: exit 2, nothing on standard output, no `docker run` at all, and a note on standard
//!   error that names the offender. `thinking`, `server` and `omp` keep their B-65 meanings; the
//!   model's settings for pi and Claude Code reach `af-remote` through `thinking` only.
//! * The rig container is the one of B-55: image `af-puzzle:omp`, network `af-g`, the workspace at
//!   `/work` (the `--workdir`), the puzzle and the layers read-only, no key, no `--env-file`, the
//!   prompt on standard input. Only the command after the image depends on the harness.
//! * pi: `pi -p --mode json --provider llama --model <model>`, then, when the bundle holds the
//!   adapters, `--append-system-prompt /layers/append-system-prompt.md` (the layers file, as for
//!   omp), then `--thinking <t>` when the seat's thinking is not `default`. Before the image a
//!   `--mount` binds a models file at `dst=/home/rig/.pi/agent/models.json`. `af-remote` writes
//!   that file in the run's directory (not a bundle member): JSON, `{"providers": {...}}`, with
//!   each provider of the image's `images/puzzle/pi-models.json` unchanged and a `llama` provider
//!   `{"baseUrl": "http://af-llama:8080/v1", "api": "openai-completions", "apiKey": <a
//!   placeholder, not empty>, "models": [{"id": <the seat's model>}]}`.
//! * Claude Code: exactly rig A's command `claude -p --model <model> --output-format stream-json
//!   --verbose --dangerously-skip-permissions --bare`, then, when the bundle holds the adapters,
//!   `--append-system-prompt-file /layers/append-system-prompt.md`. Claude Code reads its
//!   adapters from a file, as the Docker runner passes them (`prompts::harness_flags`); a path
//!   given to `--append-system-prompt` would be appended as text, so that flag is not used. The
//!   environment is set with `-e NAME=value` pairs before the image: `ANTHROPIC_BASE_URL=
//!   http://af-llama:8080`, a placeholder `ANTHROPIC_API_KEY`, `ANTHROPIC_DEFAULT_HAIKU_MODEL`
//!   and `ANTHROPIC_SMALL_FAST_MODEL` both the seat's model, and
//!   `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1`. No `-e NAME` without a value (which would
//!   pass the helper's own variable on), no `--env-file`, and no key or variable of dev.
//! * omp: the argv of B-55 to B-65, with or without `"harness":"omp"`.
//!
//! A refusal test first runs the same seat made valid and expects it accepted: a seat with an
//! unknown field is refused today, so a refusal alone would pass for the wrong reason.

#![allow(dead_code)]

mod b68_common;

use std::fs;

use b68_common::*;
use serde_json::{Value, json};

const NAME: &str = "seat-b68";
const IMAGE_MODELS: &str = include_str!("../../../images/puzzle/pi-models.json");

/// A made-up pi stream: what the rig's container prints for a pi run.
const PI_STREAM: [&str; 6] = [
    r#"{"type":"session","version":3,"id":"p-1","cwd":"/work"}"#,
    r#"{"type":"agent_start"}"#,
    r#"{"type":"turn_start"}"#,
    r#"{"type":"message_end","message":{"role":"assistant","content":[{"type":"text","text":"Reading the puzzle."}],"usage":{"input":10,"output":5,"cacheRead":0,"cacheWrite":0,"totalTokens":15}}}"#,
    r#"{"type":"turn_end"}"#,
    r#"{"type":"agent_end"}"#,
];

fn laptop(name: &str) -> Laptop {
    Laptop::new(&tmp(name))
}

fn text(o: &std::process::Output) -> String {
    format!("status {:?}, stdout {:?}, stderr {}", o.status.code(), String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
}

/// A seat.json with `"harness"` set to `harness` as given (any JSON), or without the key.
fn seat(harness: Option<Value>, thinking: &str) -> String {
    let mut v = json!({ "run": NAME, "model": MODEL_ALIAS, "thinking": thinking, "wall_seconds": 600 });
    if let Some(h) = harness {
        v["harness"] = h;
    }
    v.to_string()
}

fn run_with(lap: &Laptop, harness: Option<Value>, thinking: &str) -> std::process::Output {
    lap.run("run", &bundle_with(&seat(harness, thinking)))
}

fn docker_runs(lap: &Laptop) -> Vec<Vec<String>> {
    lap.calls().into_iter().filter(|c| c.first().is_some_and(|w| w == "run")).collect()
}

/// The rig container's argv after `docker`, once it ran.
fn rig_argv(lap: &Laptop) -> Vec<String> {
    let runs = lap.runs_named(NAME);
    assert_eq!(runs.len(), 1, "one rig container: {:?}", lap.calls());
    runs.into_iter().next().unwrap()
}

/// The command and arguments after the rig image.
fn command_of(argv: &[String]) -> &[String] {
    let at = argv.iter().position(|w| w == RIG_IMAGE).unwrap_or_else(|| panic!("no {RIG_IMAGE} in {argv:?}"));
    &argv[at + 1..]
}

fn strs(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

fn accepted(name: &str, harness: &str) -> Laptop {
    let lap = laptop(name);
    let o = run_with(&lap, Some(json!(harness)), "default");
    assert_eq!(o.status.code(), Some(0), "{name}: a seat naming {harness} is accepted: {}", text(&o));
    lap
}

/// Asserts a seat naming `harness` is refused before any `docker run`, and that the note names
/// `offender`.
fn refused(name: &str, harness: Value, offender: &str) {
    let lap = laptop(name);
    let o = run_with(&lap, Some(harness.clone()), "default");
    assert_eq!(o.status.code(), Some(2), "{name}: {harness} is refused: {}", text(&o));
    assert!(o.stdout.is_empty(), "{name}: nothing on standard output: {}", text(&o));
    assert!(docker_runs(&lap).is_empty(), "{name}: refused before any docker run: {:?}", lap.calls());
    assert!(String::from_utf8_lossy(&o.stderr).contains(offender), "{name}: the note names {offender:?}: {}", text(&o));
}

// ---- the harness field ----------------------------------------------------------------------

#[test]
fn a_seat_naming_each_of_omp_pi_and_claude_code_is_accepted() {
    for h in ["omp", "pi", "claude-code"] {
        let lap = accepted(&format!("accept-{h}"), h);
        assert_eq!(lap.runs_named(NAME).len(), 1, "{h}: its rig container started: {:?}", lap.calls());
    }
}

#[test]
fn a_seat_naming_codex_or_an_unknown_harness_is_refused_with_exit_2_before_any_docker_run() {
    // The control: the same seat naming pi is accepted, so the refusals below are about the word.
    accepted("refuse-control", "pi");
    refused("refuse-codex", json!("codex"), "codex");
    refused("refuse-unknown", json!("zed-agent"), "zed-agent");
    refused("refuse-case", json!("Pi"), "Pi");
    refused("refuse-spaced", json!("omp pi"), "omp pi");
}

#[test]
fn a_harness_that_is_empty_or_not_a_string_is_refused_too() {
    accepted("refuse-nonstring-control", "claude-code");
    for (name, v) in [("empty", json!("")), ("number", json!(7)), ("null", json!(null)), ("list", json!(["pi"])), ("object", json!({}))] {
        let lap = laptop(&format!("refuse-{name}"));
        let o = run_with(&lap, Some(v.clone()), "default");
        assert_eq!(o.status.code(), Some(2), "{name}: {v} is refused: {}", text(&o));
        assert!(o.stdout.is_empty() && docker_runs(&lap).is_empty(), "{name}: nothing started: {}", text(&o));
    }
}

// ---- pi -------------------------------------------------------------------------------------

#[test]
fn a_pi_seat_runs_pi_headless_on_the_llama_provider_with_the_prompt_on_stdin() {
    let lap = laptop("pi-argv");
    fs::write(lap.f.join("stream.jsonl"), PI_STREAM.join("\n") + "\n").unwrap();
    let o = run_with(&lap, Some(json!("pi")), "default");
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert_eq!(String::from_utf8_lossy(&o.stdout), PI_STREAM.join("\n") + "\n", "pi's events reach standard output as printed");
    let argv = rig_argv(&lap);
    let cmd = command_of(&argv);
    let head = strs(&["pi", "-p", "--mode", "json", "--provider", "llama", "--model", MODEL_ALIAS]);
    assert_eq!(&cmd[..head.len()], head.as_slice(), "pi's command as the Docker runner builds it: {argv:?}");
    assert_eq!(
        &cmd[head.len()..],
        strs(&["--append-system-prompt", "/layers/append-system-prompt.md"]).as_slice(),
        "then the adapters from the layers file and nothing else (thinking is default): {argv:?}"
    );
    assert!(!argv.iter().any(|w| w == "omp" || w == "--tools" || w == "--config"), "none of omp's flags: {argv:?}");
    assert_eq!(lap.file(&format!("rig-stdin.{NAME}")), PROMPT, "the prompt arrives on standard input");
}

#[test]
fn a_pi_seat_has_the_rig_container_of_b55_and_no_key() {
    let lap = accepted("pi-container", "pi");
    let argv = rig_argv(&lap);
    assert!(has_pair(&argv, "--network", "af-g"), "{argv:?}");
    assert!(has_pair(&argv, "--workdir", "/work"), "{argv:?}");
    let mounts = all_after(&argv, "--mount");
    assert!(mounts.iter().any(|m| m.contains("dst=/work") && !m.contains("readonly")), "the workspace is writable: {mounts:?}");
    assert!(mounts.iter().any(|m| m.contains("dst=/puzzle") && m.contains("readonly")), "{mounts:?}");
    assert!(mounts.iter().any(|m| m.contains("dst=/layers") && m.contains("readonly")), "{mounts:?}");
    assert!(!argv.iter().any(|w| w == "--env-file" || w == "--gpus" || w == "--privileged"), "{argv:?}");
    let image = argv.iter().position(|w| w == RIG_IMAGE).unwrap();
    assert!(argv[..image].windows(2).all(|w| w[0] != "-e" || w[1].contains('=')), "no variable passed on from the helper: {argv:?}");
    assert!(lap.file(&format!("seen-layers.{NAME}")).contains("append-system-prompt.md"), "the layers reach the container");
}

#[test]
fn a_pi_seat_mounts_a_models_file_over_the_images_with_the_llama_provider_at_af_llama() {
    let lap = accepted("pi-models", "pi");
    let argv = rig_argv(&lap);
    let mounts = all_after(&argv, "--mount");
    assert_eq!(
        mounts.iter().filter(|m| m.contains("dst=/home/rig/.pi/agent/models.json")).count(),
        1,
        "one mount over the image's models file: {mounts:?}"
    );
    let kept = lap.file(&format!("pimodels.{NAME}.json"));
    assert!(!kept.is_empty(), "the mounted file existed when the container started: {:?}", lap.calls());
    let models: Value = serde_json::from_str(&kept).unwrap_or_else(|e| panic!("the models file is JSON: {e}: {kept}"));
    let image: Value = serde_json::from_str(IMAGE_MODELS).unwrap();
    let (got, want) = (models["providers"].as_object().expect("providers"), image["providers"].as_object().unwrap());
    for (name, provider) in want {
        assert_eq!(got.get(name), Some(provider), "the image's {name} provider is kept as it is");
    }
    let llama = &got["llama"];
    assert_eq!(llama["baseUrl"], "http://af-llama:8080/v1", "the laptop's server on af-g");
    assert_eq!(llama["api"], "openai-completions");
    assert!(llama["apiKey"].as_str().is_some_and(|k| !k.is_empty()), "a placeholder key, not empty: {llama}");
    let ids: Vec<&str> = llama["models"].as_array().expect("models").iter().filter_map(|m| m["id"].as_str()).collect();
    assert_eq!(ids, [MODEL_ALIAS], "the seat's model and no other: {llama}");
    assert_eq!(got.len(), want.len() + 1, "the image's providers and llama, nothing else: {:?}", got.keys().collect::<Vec<_>>());
}

#[test]
fn a_pi_seat_passes_its_thinking_setting_after_the_adapters() {
    let lap = laptop("pi-thinking");
    let o = run_with(&lap, Some(json!("pi")), "low");
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    let argv = rig_argv(&lap);
    let cmd = command_of(&argv);
    assert_eq!(&cmd[cmd.len() - 2..], strs(&["--thinking", "low"]).as_slice(), "{argv:?}");
    assert!(has_pair(cmd, "--append-system-prompt", "/layers/append-system-prompt.md"), "{argv:?}");
}

// ---- Claude Code ----------------------------------------------------------------------------

/// The `-e NAME=value` pairs before the image, in order.
fn env_of(argv: &[String]) -> Vec<(String, String)> {
    let image = argv.iter().position(|w| w == RIG_IMAGE).unwrap();
    argv[..image]
        .windows(2)
        .filter(|w| w[0] == "-e" || w[0] == "--env")
        .map(|w| match w[1].split_once('=') {
            Some((k, v)) => (k.to_string(), v.to_string()),
            None => panic!("a variable passed on without a value: {:?}", w[1]),
        })
        .collect()
}

#[test]
fn a_claude_code_seat_runs_rig_as_command_with_the_adapters_from_the_layers_file() {
    let lap = laptop("claude-argv");
    let stream = [r#"{"type":"system","subtype":"init","session_id":"c-1"}"#, r#"{"type":"result","subtype":"success"}"#];
    fs::write(lap.f.join("stream.jsonl"), stream.join("\n") + "\n").unwrap();
    let o = run_with(&lap, Some(json!("claude-code")), "default");
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert_eq!(String::from_utf8_lossy(&o.stdout), stream.join("\n") + "\n", "Claude Code's events reach standard output as printed");
    let argv = rig_argv(&lap);
    let want = strs(&[
        "claude", "-p", "--model", MODEL_ALIAS, "--output-format", "stream-json", "--verbose", "--dangerously-skip-permissions", "--bare",
        "--append-system-prompt-file", "/layers/append-system-prompt.md",
    ]);
    assert_eq!(command_of(&argv), want.as_slice(), "rig A's command and the adapters file: {argv:?}");
    assert_eq!(lap.file(&format!("rig-stdin.{NAME}")), PROMPT, "the prompt arrives on standard input");
}

#[test]
fn a_claude_code_seat_has_the_rig_container_of_b55() {
    let lap = accepted("claude-container", "claude-code");
    let argv = rig_argv(&lap);
    assert!(has_pair(&argv, "--network", "af-g"), "{argv:?}");
    assert!(has_pair(&argv, "--workdir", "/work"), "{argv:?}");
    let mounts = all_after(&argv, "--mount");
    assert!(mounts.iter().any(|m| m.contains("dst=/work") && !m.contains("readonly")), "{mounts:?}");
    assert!(mounts.iter().any(|m| m.contains("dst=/puzzle") && m.contains("readonly")), "{mounts:?}");
    assert!(mounts.iter().any(|m| m.contains("dst=/layers") && m.contains("readonly")), "{mounts:?}");
    assert!(!mounts.iter().any(|m| m.contains("models.json")), "no pi models file for Claude Code: {mounts:?}");
    assert!(!argv.iter().any(|w| w == "--env-file" || w == "--gpus"), "{argv:?}");
}

#[test]
fn a_claude_code_seat_reaches_only_the_laptops_server_with_the_small_model_pointed_at_it_too() {
    let lap = accepted("claude-env", "claude-code");
    let argv = rig_argv(&lap);
    let env = env_of(&argv);
    let get = |k: &str| env.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    assert_eq!(get("ANTHROPIC_BASE_URL"), Some("http://af-llama:8080"), "the server's Anthropic endpoint, without /v1: {env:?}");
    assert!(get("ANTHROPIC_API_KEY").is_some_and(|k| !k.is_empty()), "a placeholder key is set: {env:?}");
    assert!(get("ANTHROPIC_API_KEY").is_some_and(|k| !k.starts_with("sk-ant")), "and it is a placeholder: {env:?}");
    assert_eq!(get("ANTHROPIC_DEFAULT_HAIKU_MODEL"), Some(MODEL_ALIAS), "{env:?}");
    assert_eq!(get("ANTHROPIC_SMALL_FAST_MODEL"), Some(MODEL_ALIAS), "{env:?}");
    assert_eq!(get("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC"), Some("1"), "{env:?}");
    for (name, _) in &env {
        let lower = name.to_ascii_lowercase();
        assert!(
            !["litellm", "openai", "gh_token", "github", "af_remote", "aoc", "session"].iter().any(|bad| lower.contains(bad)),
            "no key or variable from dev: {name}"
        );
    }
    let text = argv.join(" ");
    for secret in ["key-rig", "key-validator", "leak"] {
        assert!(!text.contains(secret), "{secret} from dev is not in the argv: {argv:?}");
    }
}

#[test]
fn a_seat_without_adapters_passes_no_append_flag_to_pi_or_claude_code() {
    for h in ["pi", "claude-code"] {
        let lap = laptop(&format!("bare-{h}"));
        let bundle = tar(&[
            file("seat.json", &seat(Some(json!(h)), "default")),
            file("prompt.md", PROMPT),
            dir("work/"),
            file("work/CLAUDE.md", RECIPE),
            dir("puzzle/"),
            file("puzzle/puzzle.md", PUZZLE_TEXT),
            dir("layers/"),
        ]);
        let o = lap.run("run", &bundle);
        assert_eq!(o.status.code(), Some(0), "{h}: {}", text(&o));
        let argv = rig_argv(&lap);
        assert!(!argv.iter().any(|w| w.starts_with("--append-system-prompt")), "{h}: no adapters, no flag: {argv:?}");
        assert_eq!(command_of(&argv)[0], if h == "pi" { "pi" } else { "claude" }, "{argv:?}");
    }
}

// ---- omp ------------------------------------------------------------------------------------

#[test]
fn omps_argv_is_unchanged_with_the_harness_named_or_left_out() {
    let want = strs(&[
        "omp", "-p", "--mode", "json", "--no-session", "--no-title", "--no-lsp", "--offline", "--no-extensions", "--no-skills",
        "--no-rules", "--tools", "read,edit,write,bash,grep,glob,todo", "--model", &format!("llama/{MODEL_ALIAS}"), "--config",
        "/home/rig/.omp/config.yml", "--append-system-prompt", "/layers/append-system-prompt.md", "--max-time", "600",
    ]);
    // Naming omp is accepted: today a seat.json with a harness field is refused.
    let named = accepted("omp-named", "omp");
    assert_eq!(command_of(&rig_argv(&named)), want.as_slice(), "a seat naming omp");
    let bare = laptop("omp-bare");
    let o = run_with(&bare, None, "default");
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert_eq!(command_of(&rig_argv(&bare)), want.as_slice(), "a seat without the key, as before");
    assert!(
        named.file(&format!("models.{NAME}.yml")).contains("http://af-llama:8080/v1"),
        "omp's models.yml is still written for omp"
    );
}
