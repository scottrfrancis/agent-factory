//! Acceptance tests for B-79, runner side (docs/plan.md#lines-with-several-positions): omp runs on
//! dev in the Docker runner, with the LiteLLM proxy as its only provider. The seats are line B's
//! omp positions as the plan names them, omp on `claude-opus-5-5` (plan) and on
//! `claude-haiku-5-5` (build), each with the line's proxy key, on the rig network whose only
//! other member is the proxy.
//!
//! Each run goes through `DockerRunner::run` against a fake `docker` on `PATH`, which keeps the
//! argv it is given and a copy of each mount's source as it is when the container starts, then
//! prints the stream scripted for the container's name. Standard library, `serde_json`,
//! `factory-core` and `controller`. No new public item.
//!
//! Contracts fixed by these tests:
//!
//! * An omp seat's container mounts a directory inside its run directory, writable, at
//!   `/home/rig/.omp`, as `af-remote` does on the laptop (B-55): omp writes a native addon under
//!   `~/.omp` when it starts.
//! * When the container starts, that directory holds `agent/models.yml`, block-style YAML or
//!   JSON. It declares exactly one provider, with `api: openai-completions`, a `baseUrl` that is
//!   the spec's `proxy_base_url` or that with `/v1`, the seat's model as its only model, and an
//!   `apiKey` that names a variable the container's environment sets to the line's key. The
//!   file holds no key. omp's `--model` is `<that provider>/<the seat's model>`.
//! * Every `baseUrl` in the files the runner gives omp names the proxy.
//! * omp's command after the image is the remote runner's (`af_remote::harness_command`) word for
//!   word, except the values of `--model`, `--config` and `--append-system-prompt`, which on dev
//!   carries the adapters' text (B-54). `--config` names a file in a mounted directory, and that
//!   file is the overlay.
//! * The container's environment carries the line's key once and no other secret.
//! * A recorded omp stream run through the Docker runner is counted for turns, tool calls and
//!   tokens, and its row holds tokens by type and tool calls.

#![allow(dead_code)]

mod b79_common;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use b79_common::*;
use controller::af_remote::{OmpSettings, Seat, harness_command, models_yml};
use controller::remote::SeatFile;
use controller::usage::{RunContext, summarize_stream, unpriced_row};
use controller::{DockerRunner, Limits, RunResult, RunSpec, RunStatus, Runner};
use factory_core::Rig;
use serde_json::json;

const KEY: &str = "sk-line-b-proxy-key-b79";
const PROXY: &str = "http://litellm:4000";
const IMAGE: &str = "af-puzzle:omp";
const NETWORK: &str = "af-rigs";
const PLAN_MODEL: &str = "claude-opus-5-5";
const BUILD_MODEL: &str = "claude-haiku-5-5";
const TWO_TOOLS: &str = include_str!("fixtures/omp-two-tools.jsonl");

// ---- the fake docker ----------------------------------------------------------------------------

const FAKE_DOCKER: &str = r#"#!/bin/sh
# B-79's fake docker. `run` keeps its argv, NUL-separated, and a copy of each mount's source as it
# is when the container starts, reads the prompt from standard input, and prints the stream
# scripted for the container's name. Any other command succeeds and does nothing.
root=__ROOT__
__KEEP_MOUNTS__
[ "$1" = run ] || exit 0
name=; prev=
for a in "$@"; do
  [ "$prev" = --name ] && name=$a
  case "$a" in --name=*) name=${a#--name=};; esac
  prev=$a
done
[ -n "$name" ] || exit 9
d=$root/seen/$name
rm -rf "$d"; mkdir -p "$d"
printf '%s\0' "$@" > "$d/argv"
keep_mounts "$d" "$@"
cat > "$d/stdin"
[ -f "$root/streams/$name" ] && cat "$root/streams/$name"
exit 0
"#;

static FAKE: OnceLock<PathBuf> = OnceLock::new();
static N: AtomicU32 = AtomicU32::new(0);

/// The fake's root, with the fake first on `PATH`. Every test that starts a run calls this
/// first, and the lock holds the others until `PATH` is set.
fn fake() -> &'static Path {
    FAKE.get_or_init(|| {
        let root = std::env::temp_dir().join(format!("b79-fake-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let bin = root.join("bin");
        for d in [&bin, &root.join("seen"), &root.join("streams")] {
            fs::create_dir_all(d).unwrap();
        }
        let docker = bin.join("docker");
        let text = FAKE_DOCKER.replace("__KEEP_MOUNTS__", KEEP_MOUNTS).replace("__ROOT__", &root.display().to_string());
        fs::write(&docker, text).unwrap();
        fs::set_permissions(&docker, fs::Permissions::from_mode(0o755)).unwrap();
        let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
        unsafe { std::env::set_var("PATH", path) };
        root
    })
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("b79-{}-{}-{name}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

// ---- the seats --------------------------------------------------------------------------------

/// Line B's position on dev: omp on `model` through the proxy, as `config/rigs.toml` names it.
fn position(model: &str, provider: &str) -> Rig {
    Rig { name: "rig-b".into(), harness: "omp".into(), model: model.into(), provider: provider.into(), effort: None }
}

fn plan_position() -> Rig {
    position(PLAN_MODEL, "anthropic")
}

fn build_position() -> Rig {
    position(BUILD_MODEL, "anthropic")
}

/// A run as the Docker runner started it: docker's argv after the program, the fake's copies of
/// the mounts, the run's directory and its result.
struct Started {
    argv: Vec<String>,
    seen: PathBuf,
    run_dir: PathBuf,
    result: RunResult,
}

impl Started {
    fn docker_args(&self) -> &[String] {
        &self.argv[..image_at(&self.argv)]
    }

    fn after_image(&self) -> &[String] {
        &self.argv[image_at(&self.argv) + 1..]
    }

    fn local(&self, container_path: &str) -> Option<PathBuf> {
        local(&self.argv, &self.seen, container_path)
    }

    fn models_text(&self) -> String {
        models_text(&self.argv, &self.seen)
    }
}

fn image_at(argv: &[String]) -> usize {
    argv.iter().position(|a| a == IMAGE).unwrap_or_else(|| panic!("{IMAGE} is not in {argv:?}"))
}

fn start_with(name: &str, rig: Rig, proxy: &str, flags: Vec<String>, stream: &str, wall: u64) -> Started {
    let root = fake();
    let base = tmp(name);
    let run_dir = base.join("run");
    for d in [&run_dir, &base.join("ws"), &base.join("puzzle")] {
        fs::create_dir_all(d).unwrap();
    }
    fs::write(run_dir.join(controller::runner::PROMPT_FILE), "Solve the puzzle.\n").unwrap();
    fs::write(root.join("streams").join(name), stream).unwrap();
    let spec = RunSpec {
        name: name.into(),
        image: IMAGE.into(),
        rig,
        workspace: base.join("ws"),
        puzzle_dir: Some(base.join("puzzle")),
        network: NETWORK.into(),
        proxy_key: KEY.into(),
        proxy_base_url: proxy.into(),
    };
    let limits = Limits { wall: Duration::from_secs(wall), token_budget: 100_000_000 };
    let result = DockerRunner::for_run(&run_dir)
        .with_layers(flags, None)
        .run(&spec, &limits)
        .unwrap_or_else(|e| panic!("the run of {name} ends: {e}"));
    let seen = root.join("seen").join(name);
    let argv = read_argv(&seen.join("argv"));
    Started { argv, seen, run_dir, result }
}

fn start(name: &str, rig: Rig) -> Started {
    start_with(name, rig, PROXY, Vec::new(), "", 600)
}

// ---- the omp home and models.yml ---------------------------------------------------------------

#[test]
fn an_omp_seat_on_dev_mounts_a_writable_omp_home_from_its_run_directory() {
    let s = start("af-b79-home", plan_position());
    let homes = homes(s.docker_args());
    assert_eq!(homes.len(), 1, "one mount at {OMP_HOME}, before the image: {:?}", mounts(&s.argv));
    let home = &homes[0];
    assert!(!home.readonly, "omp writes its native addon under ~/.omp, so the mount is writable: {home:?}");
    assert!(
        Path::new(&home.src).starts_with(&s.run_dir),
        "the omp home is a directory of the run's own directory {}: {home:?}",
        s.run_dir.display()
    );
}

#[test]
fn the_omp_home_holds_models_yml_when_the_container_starts() {
    let s = start("af-b79-models", plan_position());
    assert!(!s.models_text().trim().is_empty(), "models.yml is empty");
}

#[test]
fn models_yml_declares_one_openai_compatible_provider_at_the_proxy() {
    let s = start("af-b79-provider", plan_position());
    let text = s.models_text();
    let (name, entry) = the_provider(&text);
    assert_eq!(entry["api"], "openai-completions", "{name} is OpenAI-compatible:\n{text}");
    let url = entry["baseUrl"].as_str().unwrap_or_else(|| panic!("{name} has no baseUrl:\n{text}"));
    assert!(is_proxy(url, PROXY), "{name}'s baseUrl {url:?} is the proxy, {PROXY} or {PROXY}/v1");
}

#[test]
fn the_model_flag_names_the_provider_of_models_yml_and_the_seats_model_alone() {
    let s = start("af-b79-model-flag", plan_position());
    let text = s.models_text();
    let (name, entry) = the_provider(&text);
    let args = s.after_image();
    assert_eq!(value_of(args, "--model"), Some(format!("{name}/{PLAN_MODEL}").as_str()), "{args:?}");
    assert_eq!(model_ids(&entry), [PLAN_MODEL], "the seat's model and no other:\n{text}");
}

#[test]
fn models_yml_takes_the_lines_key_from_a_variable_the_container_is_given_and_holds_no_key() {
    let s = start("af-b79-key", plan_position());
    let text = s.models_text();
    let (name, entry) = the_provider(&text);
    assert!(!text.contains(KEY), "the key belongs in the container's environment, not in a file:\n{text}");
    let var = entry["apiKey"].as_str().unwrap_or_else(|| panic!("{name} has no apiKey:\n{text}"));
    assert!(is_var_name(var), "apiKey names an environment variable: {var:?}");
    let envs = envs(s.docker_args());
    assert!(envs.contains(&format!("{var}={KEY}")), "the container's {var} holds the line's key: {envs:?}");
}

#[test]
fn models_yml_follows_the_positions_model_the_provider_and_the_proxys_address() {
    let proxy = "http://proxy.test:4100";
    let s = start_with("af-b79-follows", position(BUILD_MODEL, "litellm"), proxy, Vec::new(), "", 600);
    let text = s.models_text();
    let (name, entry) = the_provider(&text);
    let args = s.after_image();
    assert_eq!(value_of(args, "--model"), Some(format!("{name}/{BUILD_MODEL}").as_str()), "{args:?}");
    assert_eq!(model_ids(&entry), [BUILD_MODEL], "{text}");
    assert!(is_proxy(entry["baseUrl"].as_str().unwrap_or_default(), proxy), "the spec's proxy address:\n{text}");
    for stale in [PLAN_MODEL, "litellm:4000"] {
        assert!(!text.contains(stale), "{stale} in:\n{text}");
    }
    let var = entry["apiKey"].as_str().unwrap_or_default();
    let envs = envs(s.docker_args());
    assert!(envs.contains(&format!("{var}={KEY}")), "{var} holds the key: {envs:?}");
}

#[test]
fn every_base_url_omp_is_given_on_dev_is_the_proxys() {
    let s = start("af-b79-only-proxy", build_position());
    let homes = homes(s.docker_args());
    assert_eq!(homes.len(), 1, "{:?}", mounts(&s.argv));
    let mut files = Vec::new();
    files_under(&s.seen.join(format!("mount.{}", homes[0].n)), &mut files);
    if let Some(config) = value_of(s.after_image(), "--config").and_then(|p| s.local(p)) {
        files.push(config);
    }
    let mut urls = Vec::new();
    for f in &files {
        let Ok(text) = fs::read_to_string(f) else { continue };
        if f.extension().is_some_and(|e| e == "yml" || e == "yaml" || e == "json") {
            base_urls(&yaml(&text), &mut urls);
        }
    }
    assert!(!urls.is_empty(), "models.yml names the proxy: {files:?}");
    for url in &urls {
        assert!(is_proxy(url, PROXY), "omp is given a provider at {url:?}, which is not the proxy");
    }
}

// ---- omp's command -------------------------------------------------------------------------------

#[test]
fn omps_command_on_dev_is_the_remote_runners_but_for_the_provider_the_config_path_and_the_adapters_text() {
    let flags = vec!["--append-system-prompt".to_string(), "ADAPTERS\n".to_string(), "--thinking".to_string(), "high".to_string()];
    let s = start_with("af-b79-argv", plan_position(), PROXY, flags, "", 600);
    let dev = s.after_image().to_vec();
    let seat = json!({ "run": "seat-b79", "model": PLAN_MODEL, "thinking": "high", "wall_seconds": 600 });
    let seat = Seat::from_file(SeatFile::parse(&seat.to_string()).unwrap()).unwrap();
    let remote = harness_command(&seat, true);
    assert_eq!(dev.len(), remote.len(), "dev: {dev:?}\nremote: {remote:?}");
    for i in 0..dev.len() {
        let valued = i > 0 && matches!(remote[i - 1].as_str(), "--model" | "--config" | "--append-system-prompt");
        if !valued {
            assert_eq!(dev[i], remote[i], "word {i}\ndev: {dev:?}\nremote: {remote:?}");
        }
    }
    let model = value_of(&dev, "--model").unwrap();
    assert!(model.ends_with(&format!("/{PLAN_MODEL}")) && !model.starts_with('/'), "{model}");
    assert_eq!(value_of(&dev, "--append-system-prompt"), Some("ADAPTERS\n"));
    assert_eq!(value_of(&dev, "--max-time"), Some("600"), "omp stops itself at the wall limit");
}

#[test]
fn the_config_flag_names_the_overlay_in_a_mounted_directory() {
    let s = start("af-b79-config", plan_position());
    let path = value_of(s.after_image(), "--config").expect("--config");
    let file = s.local(path).unwrap_or_else(|| panic!("--config {path} is in no mounted directory: {:?}", mounts(&s.argv)));
    let text = fs::read_to_string(&file).unwrap_or_else(|e| panic!("{path} is not in the container when it starts: {e}"));
    let doc = yaml(&text);
    assert_eq!(doc["edit"]["mode"], "replace", "{text}");
    assert_eq!(doc["tools"]["approvalMode"], "yolo", "{text}");
}

// ---- the environment -------------------------------------------------------------------------------

#[test]
fn an_omp_seat_on_dev_gets_the_lines_key_once_and_no_other_secret() {
    let s = start("af-b79-env", plan_position());
    let docker = s.docker_args();
    assert!(!docker.iter().any(|a| a == "--env-file" || a.starts_with("--env-file=")), "no env file: {docker:?}");
    let envs = envs(docker);
    for e in &envs {
        let (name, _) = e.split_once('=').unwrap_or_else(|| panic!("{e:?} passes on a variable of the controller's own"));
        assert!(!name.is_empty(), "{e:?}");
    }
    let holding: Vec<&String> = envs.iter().filter(|e| e.split_once('=').is_some_and(|(_, v)| v == KEY)).collect();
    assert_eq!(holding.len(), 1, "the line's key in one variable: {envs:?}");
    let key_var = holding[0].split_once('=').unwrap().0;
    assert_eq!(s.argv.iter().filter(|a| a.contains(KEY)).count(), 1, "the key nowhere else: {:?}", s.argv);
    for e in &envs {
        let name = e.split_once('=').unwrap().0;
        if name == key_var {
            continue;
        }
        let upper = name.to_ascii_uppercase();
        for word in ["KEY", "TOKEN", "SECRET", "PASSWORD", "SESSION", "COOKIE", "CREDENTIAL"] {
            assert!(!upper.contains(word), "{name} looks like a second secret: {envs:?}");
        }
    }
    let joined = s.argv.join(" ");
    for banned in ["GH_TOKEN", "GITHUB_TOKEN", "AOC_SESSION", "AF_REMOTE_KEY", "docker.sock", ".config/gh", ".ssh"] {
        assert!(!joined.contains(banned), "{banned} in {joined}");
    }
    let networks: Vec<&str> = docker.windows(2).filter(|w| w[0] == "--network").map(|w| w[1].as_str()).collect();
    assert_eq!(networks, [NETWORK], "the rig network, whose only other member is the proxy");
}

// ---- the stream -------------------------------------------------------------------------------------

#[test]
fn the_docker_runner_counts_a_recorded_omp_stream_for_turns_tool_calls_and_tokens() {
    let s = start_with("af-b79-stream", build_position(), PROXY, Vec::new(), TWO_TOOLS, 600);
    assert_eq!(s.result.status, RunStatus::Finished);
    let c = &s.result.counters;
    assert_eq!(c.turns, 3, "a turn at each turn_start");
    assert_eq!(c.tool_calls, 2, "the write and the bash call");
    assert_eq!(c.tokens, 4936 + 120 + 9683, "input, output and cache reads of the assistant messages");
    assert_eq!(c.last_event, "agent_end");
    let kept = fs::read_to_string(s.run_dir.join(controller::runner::STREAM_FILE)).unwrap();
    assert_eq!(kept.lines().collect::<Vec<_>>(), TWO_TOOLS.lines().collect::<Vec<_>>(), "the run keeps the stream");
}

#[test]
fn an_omp_row_on_dev_holds_the_streams_tokens_by_type_and_tool_calls() {
    let ctx = RunContext {
        harness_version: String::new(),
        controller_version: "0.1.0".into(),
        language: "rust".into(),
        issue_kind: "puzzle".into(),
        issue_id: "day-05".into(),
        role: "solver".into(),
        started_at: "2026-12-09T05:00:00Z".into(),
        ended_at: "2026-12-09T05:10:00Z".into(),
        mode: "rerun".into(),
    };
    let (row, usage, _) = unpriced_row(&build_position(), &ctx, TWO_TOOLS).expect("a row for omp on dev");
    assert_eq!((row.harness.as_str(), row.model.as_str(), row.provider.as_str()), ("omp", BUILD_MODEL, "anthropic"));
    assert_eq!((row.tokens_input, row.tokens_cached, row.tokens_output, row.tokens_reasoning), (4936, 9683, 120, 0));
    assert_eq!((row.tool_calls, row.test_runs, row.failed_builds), (2, 0, 0));
    assert_eq!(usage, summarize_stream("omp", TWO_TOOLS).unwrap());
}

// ---- this file's readers ------------------------------------------------------------------------------

#[test]
fn the_yaml_reader_here_reads_the_laptops_models_yml_and_json() {
    let laptop = OmpSettings { context_window: Some(131072), ..OmpSettings::default() };
    let doc = yaml(&models_yml("m-1", &laptop));
    let llama = &doc["providers"]["llama"];
    assert_eq!(llama["baseUrl"], "http://af-llama:8080/v1", "{doc}");
    assert_eq!(llama["api"], "openai-completions");
    assert_eq!(llama["apiKey"], "none");
    assert_eq!(model_ids(llama), ["m-1"]);
    assert_eq!(llama["models"][0]["contextWindow"], 131072);
    let doc = yaml("providers:\n  litellm:\n    baseUrl: http://litellm:4000/v1 # the proxy\n    models:\n      - id: 'a'\n      - id: b\n");
    assert_eq!(doc["providers"]["litellm"]["baseUrl"], "http://litellm:4000/v1", "{doc}");
    assert_eq!(model_ids(&doc["providers"]["litellm"]), ["a", "b"]);
    let doc = yaml(r#"{"providers":{"x":{"baseUrl":"u","models":[{"id":"m"}]}}}"#);
    assert_eq!(model_ids(&doc["providers"]["x"]), ["m"]);
}

#[test]
fn the_fake_keeps_each_mount_as_the_container_finds_it() {
    let s = start("af-b79-fake", plan_position());
    let work = mounts(&s.argv).into_iter().find(|m| m.dst == controller::runner::RIG_WORKSPACE).expect("the workspace is mounted");
    assert!(s.seen.join(format!("mount.{}", work.n)).is_dir(), "the fake copied the workspace: {:?}", mounts(&s.argv));
    assert_eq!(fs::read_to_string(s.seen.join("stdin")).unwrap(), "Solve the puzzle.\n", "the prompt on standard input");
}
