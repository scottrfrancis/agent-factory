//! Acceptance tests for B-54, harness side (docs/plan.md#line-g-on-bladerunner14): the runner
//! starts `omp` headless and the controller reads its JSON stream as it reads pi's.
//! Standard library, `serde_json`, `toml`, `factory-core` and `controller`. The recorded streams
//! under `tests/fixtures/` come from omp 19.1.1 on the laptop's local model, with made-up tasks.
//!
//! API fixed by these tests:
//!
//! * `DockerRunner::command(&RunSpec)` for an `omp` rig ends with the image and then
//!   `omp -p --mode json --no-session --no-title --no-lsp --offline --no-extensions --no-skills
//!   --no-rules --tools read,edit,write,bash,grep,glob,todo --model <provider>/<model>`, followed
//!   in any order by `--config <path>` and the layer flags. The tool list has no `web_search`,
//!   `eval` or `task`. The prompt is on stdin, so `-i` stays and no prompt is in the argv.
//! * `DockerRunner::run` adds `--max-time <seconds>` (the limit's wall clock, in whole seconds) to
//!   an omp rig's argv, so omp stops itself at the wall limit, and no longer answers
//!   `Error::UnknownHarness` for `omp`.
//! * The overlay and the time to first token are in `b54_omp_overlay.rs` and `b54_omp_ttft.rs`,
//!   which need a new public item each and so cannot compile on the base commit.
//! * `controller::prompts::harness_flags` for the harness `omp` passes `--append-system-prompt
//!   <text>` (the harness adapter, then the model adapter) and `--thinking <v>` from the model's
//!   `[omp]` table, as for pi. `Layers::load` reads `prompts/harness/omp.md` for it.
//! * `usage::summarize_stream("omp", ..)` sums the assistant `message_end` usage as pi's is.
//! * `usage::model_seconds_reported("omp", ..)` is the sum of the assistant `message_end`
//!   `duration` (milliseconds) over 1000, `None` when none carries one.
//! * `usage::unpriced_row` fills an omp row from the stream: tokens by type, tool calls and
//!   `model_seconds`.
//! * `config/rigs.toml` holds `rig-g` with `host = "bladerunner"`; `RigConfig::parse` accepts a
//!   `host` key (the `Rig` struct stays as it is, since existing tests build it by hand).

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use controller::prompts::{Fallbacks, Layers, Role, harness_flags};
use controller::usage::{RunContext, model_seconds_reported, summarize_stream, unpriced_row};
use controller::{Counters, DockerRunner, Error, Limits, RunSpec, Runner};
use factory_core::{Rig, RigConfig};

const TWO_TOOLS: &str = include_str!("fixtures/omp-two-tools.jsonl");
const NO_TOOLS: &str = include_str!("fixtures/omp-no-tools.jsonl");

static N: AtomicU32 = AtomicU32::new(0);

fn tmp() -> PathBuf {
    let d = std::env::temp_dir().join(format!("b54-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn rig_g() -> Rig {
    Rig {
        name: "rig-g".into(),
        harness: "omp".into(),
        model: "qwen3.6-35b-a3b-mtp".into(),
        provider: "llama".into(),
        effort: None,
    }
}

fn spec() -> RunSpec {
    RunSpec {
        name: "af-rig-g".into(),
        image: "af-puzzle:omp".into(),
        rig: rig_g(),
        workspace: "/tmp/ws".into(),
        puzzle_dir: Some("/tmp/puzzle".into()),
        network: "af-g".into(),
        proxy_key: "sk-rig-g-secret".into(),
        proxy_base_url: "http://llama:8080/v1".into(),
    }
}

/// What the runner passes after the image.
fn after_image(argv: &[String]) -> Vec<String> {
    let i = argv.iter().position(|a| a == "af-puzzle:omp").expect("the image is in the argv");
    argv[i + 1..].to_vec()
}

fn value_of<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    let at = args.iter().position(|a| a == flag)?;
    args.get(at + 1).map(String::as_str)
}

// ---- the runner's argv --------------------------------------------------------------------

#[test]
fn an_omp_rig_starts_omp_headless_with_its_fixed_flags_tools_and_model() {
    let args = after_image(&DockerRunner::new().command(&spec()));
    let want = [
        "omp", "-p", "--mode", "json", "--no-session", "--no-title", "--no-lsp", "--offline", "--no-extensions",
        "--no-skills", "--no-rules", "--tools", "read,edit,write,bash,grep,glob,todo", "--model",
        "llama/qwen3.6-35b-a3b-mtp",
    ];
    assert_eq!(args[..want.len().min(args.len())], want, "{args:?}");
}

#[test]
fn the_model_flag_is_the_rigs_provider_and_model() {
    let mut s = spec();
    s.rig.provider = "other".into();
    s.rig.model = "m-2".into();
    let args = after_image(&DockerRunner::new().command(&s));
    assert_eq!(value_of(&args, "--model"), Some("other/m-2"), "{args:?}");
}

#[test]
fn no_web_search_eval_or_task_tool_is_offered() {
    let argv = DockerRunner::new().command(&spec());
    let args = after_image(&argv);
    let tools: Vec<&str> = value_of(&args, "--tools").expect("--tools").split(',').collect();
    assert_eq!(tools, ["read", "edit", "write", "bash", "grep", "glob", "todo"]);
    for banned in ["web_search", "eval", "task"] {
        assert!(!tools.contains(&banned), "{banned} in the tool list");
        assert!(!argv.iter().any(|a| a == banned), "{banned} as an argument");
    }
    assert!(!argv.join(" ").contains("web_search"));
    assert_eq!(args.iter().filter(|a| *a == "--tools").count(), 1);
}

#[test]
fn the_prompt_stays_on_stdin_and_the_key_stays_in_its_variable() {
    let argv = DockerRunner::new().command(&spec());
    assert!(argv.iter().any(|a| a == "-i"), "stdin stays open for the prompt");
    assert_eq!(after_image(&argv).first().map(String::as_str), Some("omp"), "{argv:?}");
    assert!(!argv.iter().any(|a| a.contains("sk-rig-g-secret") && !a.contains('=')), "the key is not an argument of its own");
    let joined = argv.join(" ");
    for banned in ["GH_TOKEN", "GITHUB_TOKEN", "docker.sock", ".config/gh", "AOC_SESSION", "ANTHROPIC_API_KEY"] {
        assert!(!joined.contains(banned), "{banned} in {joined}");
    }
}

#[test]
fn the_config_overlay_is_passed_with_dash_dash_config() {
    let args = after_image(&DockerRunner::new().command(&spec()));
    assert_eq!(args.iter().filter(|a| *a == "--config").count(), 1, "{args:?}");
    let path = value_of(&args, "--config").expect("a path follows --config");
    assert!(!path.is_empty() && !path.starts_with("--"), "{path:?}");
}

#[test]
fn the_omp_harness_is_no_longer_unknown() {
    let limits = Limits { wall: Duration::from_secs(1), token_budget: 1 };
    let err = DockerRunner::for_run("/nonexistent").run(&spec(), &limits).unwrap_err();
    assert!(!matches!(err, Error::UnknownHarness(_)), "{err:?}");
}

// ---- --max-time -----------------------------------------------------------------------------

#[test]
fn a_run_passes_the_wall_limit_to_omp_as_max_time_in_seconds() {
    let dir = tmp();
    let log = dir.join("docker.args");
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let docker = bin.join("docker");
    fs::write(&docker, format!("#!/bin/sh\nprintf '%s\\n' \"$@\" > {}\nexit 0\n", log.display())).unwrap();
    fs::set_permissions(&docker, fs::Permissions::from_mode(0o755)).unwrap();
    let run = dir.join("run");
    fs::create_dir_all(&run).unwrap();
    fs::write(run.join(controller::runner::PROMPT_FILE), "prompt\n").unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
    // Only this test starts a process, and the fake answers to no other name.
    unsafe { std::env::set_var("PATH", path) };
    let limits = Limits { wall: Duration::from_secs(5400), token_budget: 1_000_000 };
    let result = DockerRunner::for_run(&run).run(&spec(), &limits);
    assert!(result.is_ok(), "{:?}", result.err());
    let argv: Vec<String> = fs::read_to_string(&log).expect("docker was started").lines().map(String::from).collect();
    assert_eq!(value_of(&argv, "--max-time"), Some("5400"), "{argv:?}");
    assert_eq!(value_of(&argv, "--mode"), Some("json"));
}

// ---- adapters through --append-system-prompt ------------------------------------------------

fn prompts_tree(harness_md: &str, model_md: &str, model_toml: &str) -> PathBuf {
    let root = tmp().join("prompts");
    for d in ["harness", "model", "recipe", "user"] {
        fs::create_dir_all(root.join(d)).unwrap();
    }
    fs::write(root.join("harness/omp.md"), harness_md).unwrap();
    fs::write(root.join("model/qwen3.6-35b-a3b-mtp.md"), model_md).unwrap();
    fs::write(root.join("model/qwen3.6-35b-a3b-mtp.toml"), model_toml).unwrap();
    fs::write(root.join("recipe/plan.md"), "PLAN\n").unwrap();
    fs::write(root.join("recipe/build.md"), "BUILD\n").unwrap();
    fs::write(root.join("user/omp.md"), "Solve {year} day {day} part {part}.\n").unwrap();
    root
}

fn layers_of(root: &Path) -> Layers {
    Layers::load(&[root.to_path_buf()], Role::Solver, "omp", "qwen3.6-35b-a3b-mtp", Fallbacks::default())
}

#[test]
fn the_adapters_go_through_append_system_prompt_and_the_thinking_setting_through_thinking() {
    let root = prompts_tree("HARNESS-OMP\n", "MODEL-QWEN\n", "[claude-code]\n[pi]\n[omp]\nthinking = \"high\"\n[codex]\n");
    let layers = layers_of(&root);
    assert_eq!(layers.harness, "omp");
    assert_eq!(layers.harness_adapter, "HARNESS-OMP\n");
    assert_eq!(layers.settings.len(), 1, "{:?}", layers.settings);
    let flags = harness_flags(&layers, "/layers/append-system-prompt.md");
    assert_eq!(flags, ["--append-system-prompt", "HARNESS-OMP\nMODEL-QWEN\n", "--thinking", "high"]);
    assert!(!flags.iter().any(|f| f == "--append-system-prompt-file" || f == "-c"), "no other channel");
}

#[test]
fn empty_adapters_pass_no_append_flag_and_an_absent_setting_passes_nothing() {
    let root = prompts_tree("", "", "[omp]\nthinking = \"high\"\n");
    assert_eq!(harness_flags(&layers_of(&root), "/layers/x"), ["--thinking", "high"]);
    let root = prompts_tree("H\n", "", "[omp]\n");
    assert_eq!(harness_flags(&layers_of(&root), "/layers/x"), ["--append-system-prompt", "H\n"]);
}

#[test]
fn a_pi_table_does_not_set_omps_thinking() {
    let root = prompts_tree("H\n", "", "[pi]\nthinking = \"low\"\n[omp]\n");
    assert_eq!(harness_flags(&layers_of(&root), "/layers/x"), ["--append-system-prompt", "H\n"]);
}

#[test]
fn the_runner_places_the_layer_flags_among_omps_arguments() {
    let root = prompts_tree("HARNESS-OMP\n", "MODEL-QWEN\n", "[omp]\nthinking = \"medium\"\n");
    let flags = harness_flags(&layers_of(&root), "/layers/x");
    let argv = DockerRunner::new().with_layers(flags, None).command(&spec());
    let args = after_image(&argv);
    assert_eq!(value_of(&args, "--append-system-prompt"), Some("HARNESS-OMP\nMODEL-QWEN\n"), "{args:?}");
    assert_eq!(value_of(&args, "--thinking"), Some("medium"));
    assert_eq!(args[0], "omp");
    assert_eq!(value_of(&args, "--tools"), Some("read,edit,write,bash,grep,glob,todo"));
}

// ---- the recorded streams -------------------------------------------------------------------

#[test]
fn the_two_tool_stream_is_counted_for_turns_tool_calls_and_tokens() {
    let c = Counters::from_stream(TWO_TOOLS);
    assert_eq!(c.turns, 3, "a turn starts at each turn_start");
    assert_eq!(c.tool_calls, 2, "the write and the bash call");
    assert_eq!(c.test_runs, 0);
    assert_eq!(c.failed_builds, 0);
    assert_eq!(c.last_event, "agent_end");
    assert_eq!(c.tokens, 4936 + 120 + 9683, "input, output and cache reads of the three assistant messages");
}

#[test]
fn the_one_reply_stream_has_a_turn_no_tool_calls_and_its_tokens() {
    let c = Counters::from_stream(NO_TOOLS);
    assert_eq!((c.turns, c.tool_calls, c.test_runs, c.failed_builds), (1, 0, 0, 0));
    assert_eq!(c.last_event, "agent_end");
    assert_eq!(c.tokens, 3005 + 16);
}

#[test]
fn tokens_are_summed_by_type_from_the_assistant_messages() {
    let u = summarize_stream("omp", TWO_TOOLS).expect("omp is a known harness");
    assert_eq!((u.input, u.cache_read, u.cache_write, u.output, u.reasoning), (4936, 9683, 0, 120, 0));
    let u = summarize_stream("omp", NO_TOOLS).unwrap();
    assert_eq!((u.input, u.cache_read, u.cache_write, u.output, u.reasoning), (3005, 0, 0, 16, 0));
    assert_eq!(summarize_stream("omp", "").unwrap(), Default::default());
}

#[test]
fn a_user_or_tool_result_message_is_not_counted_as_usage() {
    let text = "{\"type\":\"message_end\",\"message\":{\"role\":\"user\",\"usage\":{\"input\":7}}}\n\
                {\"type\":\"message_end\",\"message\":{\"role\":\"toolResult\",\"usage\":{\"input\":9}}}\n";
    assert_eq!(summarize_stream("omp", text).unwrap(), Default::default());
}

#[test]
fn model_time_is_the_sum_of_the_messages_durations() {
    let s = model_seconds_reported("omp", TWO_TOOLS).expect("omp reports durations");
    assert!(close(s, (16952.659306 + 1713.026791 + 1336.921989) / 1000.0), "{s}");
    let s = model_seconds_reported("omp", NO_TOOLS).unwrap();
    assert!(close(s, 10.024456606), "{s}");
}

#[test]
fn model_time_is_none_without_a_duration_and_zero_when_it_reports_zero() {
    let none = "{\"type\":\"message_end\",\"message\":{\"role\":\"assistant\",\"usage\":{\"input\":1}}}\n";
    assert_eq!(model_seconds_reported("omp", none), None);
    assert_eq!(model_seconds_reported("omp", ""), None);
    let zero = "{\"type\":\"message_end\",\"message\":{\"role\":\"assistant\",\"duration\":0}}\n";
    assert_eq!(model_seconds_reported("omp", zero), Some(0.0));
    let user_only = "{\"type\":\"message_end\",\"message\":{\"role\":\"user\",\"duration\":5000}}\n";
    assert_eq!(model_seconds_reported("omp", user_only), None, "only assistant messages count");
}

#[test]
fn pis_model_time_stays_unreported() {
    assert_eq!(model_seconds_reported("pi", TWO_TOOLS), None, "B-48: pi holds null");
}

fn ctx() -> RunContext {
    RunContext {
        harness_version: String::new(),
        controller_version: "0.1.0".into(),
        language: "rust".into(),
        issue_kind: "puzzle".into(),
        issue_id: "day-08".into(),
        role: "solver".into(),
        started_at: "2026-12-08T05:00:00Z".into(),
        ended_at: "2026-12-08T05:10:00Z".into(),
        mode: "live".into(),
    }
}

#[test]
fn an_omp_row_carries_the_streams_tokens_calls_and_model_time() {
    let (row, usage, _) = unpriced_row(&rig_g(), &ctx(), TWO_TOOLS).expect("a row for an omp rig");
    assert_eq!((row.rig.as_str(), row.harness.as_str(), row.model.as_str(), row.provider.as_str()), ("rig-g", "omp", "qwen3.6-35b-a3b-mtp", "llama"));
    assert_eq!((row.tokens_input, row.tokens_cached, row.tokens_output, row.tokens_reasoning), (4936, 9683, 120, 0));
    assert_eq!(usage.input, 4936);
    assert_eq!((row.tool_calls, row.test_runs, row.failed_builds), (2, 0, 0));
    assert!(close(row.model_seconds.expect("omp reports model time"), 20.002608086), "{:?}", row.model_seconds);
    assert!(close(row.wall_seconds, 600.0));
    assert_eq!(row.harness_version, "", "the pass fills it from `omp --version`");
}

// ---- the transcript -------------------------------------------------------------------------

#[test]
fn the_transcript_numbers_the_messages_and_tool_calls_in_order() {
    let md = controller::transcript::render(TWO_TOOLS);
    let at = |needle: &str| md.find(needle).unwrap_or_else(|| panic!("{needle:?} is not in:\n{md}"));
    let (write, bash, last) = (at("write"), at("cat hello.txt"), at("`hello.txt` created with `hi` and verified via `cat`."));
    assert!(write < bash && bash < last, "in order:\n{md}");
    assert!(md.contains("The user wants me to create a file called hello.txt"), "the thinking is kept:\n{md}");
    assert!(md.contains("T1") && md.contains("T2"), "entries are numbered:\n{md}");
    assert!(!md.contains("toolcall_delta"), "stream events are not transcript text:\n{md}");
    let short = controller::transcript::render(NO_TOOLS);
    assert!(short.contains("OK"), "{short}");
}

// ---- rig G ----------------------------------------------------------------------------------

fn rigs_text() -> String {
    fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config/rigs.toml")).expect("config/rigs.toml")
}

#[test]
fn rig_g_is_in_the_rig_config_with_its_host() {
    let text = rigs_text();
    assert!(
        text.contains(r#"rig-g = { harness = "omp", model = "qwen3.6-35b-a3b-mtp", provider = "llama", host = "bladerunner" }"#),
        "{text}"
    );
    let value: toml::Value = text.trim().parse().expect("the file reads as one toml value");
    let g = &value["rigs"]["rig-g"];
    assert_eq!(g["harness"].as_str(), Some("omp"));
    assert_eq!(g["model"].as_str(), Some("qwen3.6-35b-a3b-mtp"));
    assert_eq!(g["provider"].as_str(), Some("llama"));
    assert_eq!(g["host"].as_str(), Some("bladerunner"));
}

#[test]
fn the_rig_config_parses_with_rig_g_and_the_six_rigs_before_it() {
    let cfg = RigConfig::parse(&rigs_text()).expect("the config parses with a host key");
    let names: Vec<&str> = cfg.rigs.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["rig-a", "rig-b", "rig-c", "rig-d", "rig-e", "rig-f", "rig-g"]);
    let g = cfg.rigs.iter().find(|r| r.name == "rig-g").unwrap();
    assert_eq!((g.harness.as_str(), g.model.as_str(), g.provider.as_str()), ("omp", "qwen3.6-35b-a3b-mtp", "llama"));
    let f = cfg.rigs.iter().find(|r| r.name == "rig-f").unwrap();
    assert_eq!((f.harness.as_str(), f.model.as_str(), f.provider.as_str()), ("codex", "glm-5.4", "litellm"));
}

#[test]
fn a_host_key_is_accepted_and_an_empty_one_is_not() {
    let ok = "{ rigs = { rig-g = { harness = \"omp\", model = \"m\", provider = \"llama\", host = \"bladerunner\" } } }";
    assert!(RigConfig::parse(ok).is_ok());
    let empty = "{ rigs = { rig-g = { harness = \"omp\", model = \"m\", provider = \"llama\", host = \"\" } } }";
    assert!(RigConfig::parse(empty).is_err());
    let unknown = "{ rigs = { rig-g = { harness = \"omp\", model = \"m\", provider = \"llama\", hots = \"x\" } } }";
    assert!(RigConfig::parse(unknown).is_err(), "other unknown keys stay errors");
}
