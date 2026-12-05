//! Acceptance tests for B-36, controller side (docs/plan.md#codex-harness): the runner starts
//! Codex headless and the controller reads its JSONL events as it reads the other harnesses'.
//! Standard library, `serde_json`, `factory-core` and `controller`.
//!
//! API fixed by these tests:
//!
//! * `DockerRunner::command(&RunSpec)` for a `codex` rig ends with the image and then
//!   `codex exec --json --model <model> --skip-git-repo-check -`; the rig's proxy key is in
//!   `LITELLM_API_KEY`, and the only variables are the key and the base URL.
//! * `Counters::from_stream` and `StreamReader` read Codex events: turns, tool calls, test runs,
//!   failed builds, the last event, tokens, `red_first` and `plan_first`.
//! * `controller::usage::summarize_codex_stream(text: &str) -> Result<Usage, Error>` sums
//!   `turn.completed` usage by type: `input_tokens`, `cached_input_tokens` (as `cache_read`),
//!   `output_tokens` and `reasoning_output_tokens`. (`summarize_stream("codex", ..)` stays as
//!   B-26 left it, an error, since that test may not change.)
//! * `controller::transcript::render` numbers Codex's messages and commands in order, and keeps
//!   an `error` item as a warning.
//! * `BuildTower::live_event` switches a Codex run's activity between `model` and `tools`.
//! * `controller::probe::ollama_version_url(base) -> String` is `GET /api/version` at the
//!   Ollama address, without `/v1`; `Probed` gains `ollama_up: Option<bool>`, which
//!   `tower::backends_pass` shows on the `devai-ollama` box.

use std::fs;
use std::io::Read;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use controller::probe::{ollama_version_url, probe};
use controller::tower::{Probed, backends_pass};
use controller::usage::summarize_codex_stream;
use controller::{BuildTower, Counters, DockerRunner, Error, Limits, RunSpec, Runner};
use factory_core::Rig;
use serde_json::{Value, json};

static N: AtomicU32 = AtomicU32::new(0);

fn tmp() -> PathBuf {
    let d = std::env::temp_dir().join(format!("b36c-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn rig_f() -> Rig {
    Rig { name: "rig-f".into(), harness: "codex".into(), model: "glm-5.4".into(), provider: "litellm".into(), effort: None }
}

fn spec() -> RunSpec {
    RunSpec {
        name: "af-rig-f".into(),
        image: "af-puzzle:test".into(),
        rig: rig_f(),
        workspace: "/tmp/ws".into(),
        puzzle_dir: Some("/tmp/puzzle".into()),
        network: "af-rigs".into(),
        proxy_key: "sk-rig-f-secret".into(),
        proxy_base_url: "http://litellm:4000".into(),
    }
}

// ---- the runner ---------------------------------------------------------------------------

#[test]
fn a_codex_rig_starts_codex_exec_headless_with_the_prompt_on_stdin() {
    let argv = DockerRunner::new().command(&spec());
    let i = argv.iter().position(|a| a == "af-puzzle:test").expect("the image");
    assert_eq!(
        argv[i + 1..],
        ["codex", "exec", "--json", "--model", "glm-5.4", "--skip-git-repo-check", "-"],
        "{argv:?}"
    );
    assert!(argv.iter().any(|a| a == "-i"), "stdin stays open for the prompt");
    assert!(!argv.iter().any(|a| a.contains("sk-rig-f-secret") && !a.starts_with("LITELLM_API_KEY=")), "the key only in its variable");
}

#[test]
fn a_codex_rig_gets_its_key_in_litellm_api_key_and_no_other_secret() {
    let argv = DockerRunner::new().command(&spec());
    let envs: Vec<&String> = argv.windows(2).filter(|w| w[0] == "--env" || w[0] == "-e").map(|w| &w[1]).collect();
    assert!(envs.iter().any(|e| e.as_str() == "LITELLM_API_KEY=sk-rig-f-secret"), "{envs:?}");
    assert_eq!(envs.len(), 2, "the proxy key and base URL, nothing else: {envs:?}");
    let joined = argv.join(" ");
    for banned in ["GH_TOKEN", "GITHUB_TOKEN", "docker.sock", ".config/gh", "AOC_SESSION", "ANTHROPIC_API_KEY", "OPENAI_API_KEY"] {
        assert!(!joined.contains(banned), "{banned} in {joined}");
    }
}

#[test]
fn the_codex_harness_is_no_longer_unknown() {
    let limits = Limits { wall: Duration::from_secs(1), token_budget: 1 };
    let err = DockerRunner::for_run("/nonexistent").run(&spec(), &limits).unwrap_err();
    assert!(!matches!(err, Error::UnknownHarness(_)), "{err:?}");
}

// ---- recorded Codex streams ---------------------------------------------------------------

fn line(v: Value) -> String {
    v.to_string() + "\n"
}

fn started(id: &str, item: Value) -> String {
    let mut item = item;
    item["id"] = json!(id);
    line(json!({"type":"item.started","item":item}))
}

fn completed(id: &str, item: Value) -> String {
    let mut item = item;
    item["id"] = json!(id);
    line(json!({"type":"item.completed","item":item}))
}

fn cmd_start(id: &str, command: &str) -> String {
    started(id, json!({"type":"command_execution","command":command,"aggregated_output":"","exit_code":null,"status":"in_progress"}))
}

fn cmd_done(id: &str, command: &str, output: &str, code: i64) -> String {
    completed(
        id,
        json!({"type":"command_execution","command":command,"aggregated_output":output,"exit_code":code,"status":if code == 0 {"completed"} else {"failed"}}),
    )
}

/// A whole command: its start and its completion.
fn cmd(id: &str, command: &str, output: &str, code: i64) -> String {
    cmd_start(id, command) + &cmd_done(id, command, output, code)
}

fn file_start(id: &str, path: &str) -> String {
    started(id, json!({"type":"file_change","changes":[{"path":path,"kind":"add"}],"status":"in_progress"}))
}

fn file_done(id: &str, path: &str) -> String {
    completed(id, json!({"type":"file_change","changes":[{"path":path,"kind":"add"}],"status":"completed"}))
}

fn file(id: &str, path: &str) -> String {
    file_start(id, path) + &file_done(id, path)
}

fn message(id: &str, text: &str) -> String {
    completed(id, json!({"type":"agent_message","text":text}))
}

fn turn_start() -> String {
    line(json!({"type":"turn.started"}))
}

fn turn_done(input: u64, cached: u64, output: u64, reasoning: u64) -> String {
    line(json!({"type":"turn.completed","usage":{"input_tokens":input,"cached_input_tokens":cached,"output_tokens":output,"reasoning_output_tokens":reasoning}}))
}

const RED: &str = "test tests::one ... FAILED\ntest result: FAILED. 0 passed; 1 failed";
const GREEN: &str = "test tests::one ... ok\ntest result: ok. 1 passed; 0 failed";
const COMPILE: &str = "error[E0425]: cannot find function `solve`\nerror: could not compile `day05`";
const WARNING: &str = "Model metadata for `glm-5.4` not found. Defaulting to fallback metadata; this can degrade performance and cause issues.";

fn warning() -> String {
    completed("item_0", json!({"type":"error","message":WARNING}))
}

fn session() -> String {
    line(json!({"type":"thread.started","thread_id":"t-1"}))
        + &turn_start()
        + &warning()
        + &cmd("i1", "cargo test", RED, 101)
        + &message("i2", "The test fails, as it should. Writing the code.")
        + &turn_done(1000, 0, 200, 0)
        + &turn_start()
        + &file("i3", "/work/day05/src/lib.rs")
        + &cmd("i4", "cargo build", COMPILE, 101)
        + &cmd("i5", "cargo test", GREEN, 0)
        + &message("i6", "Done.")
        + &turn_done(2000, 0, 300, 0)
}

#[test]
fn a_codex_stream_is_counted_for_turns_tool_calls_and_tokens() {
    let c = Counters::from_stream(&session());
    assert_eq!(c.turns, 2, "a turn starts at each turn.started");
    assert_eq!(c.tool_calls, 4, "each item.started that is a command or a file change; messages and errors are not calls");
    assert_eq!(c.test_runs, 2, "two cargo test commands");
    assert_eq!(c.failed_builds, 1, "cargo build with a non-zero exit code");
    assert_eq!(c.last_event, "turn.completed");
    assert_eq!(c.tokens, 1000 + 200 + 2000 + 300);
    assert!(c.red_first);
    assert!(!c.plan_first);
}

#[test]
fn another_tool_is_a_tool_call_too() {
    let text = turn_start() + &started("m1", json!({"type":"mcp_tool_call","server":"s","tool":"t","status":"in_progress"}));
    assert_eq!(Counters::from_stream(&text).tool_calls, 1);
}

#[test]
fn a_successful_build_and_a_failed_read_are_not_failed_builds() {
    let text = cmd("a", "cargo build", "Finished", 0) + &cmd("b", "cat missing.txt", "no such file", 1);
    assert_eq!(Counters::from_stream(&text).failed_builds, 0);
}

#[test]
fn usage_is_summed_by_type() {
    let text = turn_start() + &turn_done(100, 40, 10, 5) + &turn_start() + &turn_done(200, 60, 20, 7);
    let u = summarize_codex_stream(&text).unwrap();
    assert_eq!((u.input, u.cache_read, u.cache_write, u.output, u.reasoning), (300, 100, 0, 30, 12));
    assert_eq!(summarize_codex_stream("").unwrap(), Default::default());
}

#[test]
fn an_error_item_is_a_warning_and_the_run_goes_on() {
    // The warning comes first in `session()`; everything after it still counts.
    let c = Counters::from_stream(&session());
    assert_eq!((c.turns, c.test_runs), (2, 2));
    let md = controller::transcript::render(&session());
    assert!(md.contains("glm-5.4") && md.contains("fallback metadata"), "the warning is kept:\n{md}");
    assert!(md.to_lowercase().contains("warning"), "marked as a warning:\n{md}");
    let status = Counters::from_stream(&(warning() + &turn_start()));
    assert_eq!(status.turns, 1);
}

// ---- red-first and plan-first --------------------------------------------------------------

#[test]
fn red_first_reads_cargo_test_from_command_items() {
    let fail_then_pass = cmd("a", "cargo test", RED, 101) + &cmd("b", "cargo test", GREEN, 0);
    assert!(Counters::from_stream(&fail_then_pass).red_first);
    let compile_then_pass = cmd("a", "cargo test --offline", COMPILE, 101) + &cmd("b", "cargo test", GREEN, 0);
    assert!(Counters::from_stream(&compile_then_pass).red_first);
}

#[test]
fn green_first_never_green_or_a_failed_build_is_not_red_first() {
    let green_first = cmd("a", "cargo test", GREEN, 0) + &cmd("b", "cargo test", RED, 101) + &cmd("c", "cargo test", GREEN, 0);
    assert!(!Counters::from_stream(&green_first).red_first);
    assert!(!Counters::from_stream(&cmd("a", "cargo test", RED, 101)).red_first, "never green");
    let build = cmd("a", "cargo build", COMPILE, 101) + &cmd("b", "cargo test", GREEN, 0);
    assert!(!Counters::from_stream(&build).red_first, "a failed build is not a failed test");
    assert!(!Counters::from_stream("").red_first);
}

#[test]
fn plan_first_reads_the_files_a_file_change_item_writes() {
    let planned = file("a", "/work/PLAN.md") + &file("b", "/work/day05/src/main.rs");
    assert!(Counters::from_stream(&planned).plan_first);
    let later = file("a", "notes.txt") + &file("b", "PLAN.md");
    assert!(Counters::from_stream(&later).plan_first);
    let code_first = file("a", "/work/day05/src/lib.rs") + &file("b", "/work/PLAN.md");
    assert!(!Counters::from_stream(&code_first).plan_first);
    assert!(!Counters::from_stream(&file("a", "/work/OLDPLAN.md")).plan_first);
}

#[test]
fn plan_first_reads_the_files_a_command_writes() {
    let planned = cmd("a", "cat > PLAN.md <<'EOF'\n# Plan\nEOF", "", 0) + &file("b", "/work/day05/src/main.rs");
    assert!(Counters::from_stream(&planned).plan_first);
    let code_first = file("a", "/work/day05/src/main.rs") + &cmd("b", "cat > PLAN.md <<'EOF'\nx\nEOF", "", 0);
    assert!(!Counters::from_stream(&code_first).plan_first);
}

// ---- the transcript -----------------------------------------------------------------------

fn entry_number(line: &str) -> Option<usize> {
    let t = line.trim_start_matches(|c: char| c == '#' || c == '*' || c == '[' || c == ' ');
    let rest = t.strip_prefix('T')?;
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() || digits.starts_with('0') || rest[digits.len()..].chars().next().is_some_and(|c| c.is_alphanumeric()) {
        return None;
    }
    digits.parse().ok()
}

fn entries(md: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for l in md.lines() {
        match entry_number(l) {
            Some(n) if n == out.len() + 1 => out.push(l.to_string()),
            _ => {
                if let Some(last) = out.last_mut() {
                    last.push('\n');
                    last.push_str(l);
                }
            }
        }
    }
    out
}

fn index_of(es: &[String], needle: &str) -> usize {
    es.iter().position(|e| e.contains(needle)).unwrap_or_else(|| panic!("{needle:?} is in no entry of {es:#?}"))
}

#[test]
fn the_transcript_numbers_messages_and_commands_in_order() {
    let text = turn_start()
        + &message("a", "FIRST-MESSAGE")
        + &cmd("b", "cargo test --offline", RED, 101)
        + &message("c", "SECOND-MESSAGE")
        + &file("d", "/work/day05/src/lib.rs")
        + &cmd("e", "ls -la", "total 0", 0)
        + &turn_done(10, 0, 5, 0);
    let md = controller::transcript::render(&text);
    let es = entries(&md);
    assert!(es.len() >= 4, "{md}");
    let (m1, c1, m2, c2) = (
        index_of(&es, "FIRST-MESSAGE"),
        index_of(&es, "cargo test --offline"),
        index_of(&es, "SECOND-MESSAGE"),
        index_of(&es, "ls -la"),
    );
    assert!(m1 < c1 && c1 < m2 && m2 < c2, "in order:\n{md}");
    let call = &es[c1];
    assert!(call.lines().next().unwrap().contains("cargo test --offline"), "a command is one line:\n{call}");
    assert_eq!(md.matches("FIRST-MESSAGE").count(), 1, "each message once");
    // Without a started item for a message, and with no events at all, nothing breaks.
    assert!(entries(&controller::transcript::render("")).is_empty());
}

// ---- activity ------------------------------------------------------------------------------

fn metrics(h: &PathBuf) -> String {
    fs::read_to_string(h.join("status/metrics")).unwrap()
}

fn has(m: &str, l: &str) -> bool {
    m.lines().any(|x| x == l)
}

#[test]
fn activity_switches_between_model_and_tools_at_each_item() {
    let h = tmp();
    let mut t = BuildTower::open(&h, "B-36", 1);
    let act = |code: u8, h: &PathBuf, why: &str| {
        let m = metrics(h);
        assert!(has(&m, &format!("af_activity{{component=\"rig-f\"}} {code}")), "{why}\n{m}");
    };
    t.live_start("rig-f", 1000);
    act(4, &h, "model from the start");
    t.live_event("rig-f", turn_start().trim(), 1006);
    act(4, &h, "model in a turn");
    assert!(has(&metrics(&h), "af_live_turns{rig=\"rig-f\"} 1"), "{}", metrics(&h));
    t.live_event("rig-f", cmd_start("a", "cargo test").trim(), 1012);
    act(5, &h, "tools from an item's start");
    assert!(has(&metrics(&h), "af_live_tool_calls{rig=\"rig-f\"} 1"), "{}", metrics(&h));
    t.live_event("rig-f", cmd_done("a", "cargo test", RED, 101).trim(), 1018);
    act(4, &h, "model once the item completes");
    t.live_event("rig-f", file_start("b", "PLAN.md").trim(), 1024);
    act(5, &h, "a file change is a tool too");
    t.live_event("rig-f", file_done("b", "PLAN.md").trim(), 1030);
    act(4, &h, "model again");
    t.live_event("rig-f", message("c", "hello").trim(), 1036);
    act(4, &h, "a message is not a tool");
    t.live_end("rig-f");
    act(0, &h, "idle at the end");
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn a_run_on_glm_5_4_is_waiting_on_devai_ollama_while_in_model() {
    let h = tmp();
    let mut t = BuildTower::open(&h, "B-36", 1);
    t.run_started("solving", "rig-f", "glm-5.4");
    t.live_start("rig-f", 2000);
    let m = metrics(&h);
    assert!(has(&m, "af_backend_waiting{backend=\"devai-ollama\"} 1"), "{m}");
    t.live_event("rig-f", cmd_start("a", "ls").trim(), 2006);
    assert!(has(&metrics(&h), "af_backend_waiting{backend=\"devai-ollama\"} 0"), "{}", metrics(&h));
    let _ = fs::remove_dir_all(&h);
}

// ---- the Ollama probe ------------------------------------------------------------------------

#[test]
fn the_probe_asks_api_version_at_the_address_without_v1() {
    assert_eq!(ollama_version_url("http://192.168.7.235:11434"), "http://192.168.7.235:11434/api/version");
    assert_eq!(ollama_version_url("http://192.168.7.235:11434/v1"), "http://192.168.7.235:11434/api/version");
    assert_eq!(ollama_version_url("http://h:11434/v1/"), "http://h:11434/api/version");
    assert_eq!(ollama_version_url("http://h:11434/"), "http://h:11434/api/version");
}

#[test]
fn an_answering_ollama_shows_up_with_its_waiting_count() {
    let h = tmp();
    backends_pass(&h, &Probed { ollama_up: Some(true), ..Default::default() });
    let m = metrics(&h);
    assert!(has(&m, "af_backend_up{backend=\"devai-ollama\"} 1"), "{m}");
    let s = fs::read_to_string(h.join("status/status.json")).unwrap();
    assert!(s.contains("devai-ollama · up · 0 waiting"), "{s}");
    assert!(s.contains("\"devai-ollama_state\": 0"), "{s}");
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn a_timed_out_ollama_shows_down() {
    let h = tmp();
    backends_pass(&h, &Probed { ollama_up: Some(false), ..Default::default() });
    let m = metrics(&h);
    assert!(has(&m, "af_backend_up{backend=\"devai-ollama\"} 0"), "{m}");
    let s = fs::read_to_string(h.join("status/status.json")).unwrap();
    assert!(s.contains("devai-ollama · down\""), "no waiting count when down: {s}");
    assert!(s.contains("\"devai-ollama_state\": 3"), "failed state: {s}");
    let _ = fs::remove_dir_all(&h);
}

fn curl_exists() -> bool {
    std::process::Command::new("curl").arg("--version").output().is_ok_and(|o| o.status.success())
}

#[test]
fn a_probe_of_a_silent_ollama_ends_at_its_three_second_timeout() {
    if !curl_exists() {
        eprintln!("no curl on this host; the timeout is checked where curl is");
        return;
    }
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        // Accept and never answer, until the client gives up.
        if let Ok((mut s, _)) = listener.accept() {
            let mut buf = [0u8; 1024];
            let _ = s.set_read_timeout(Some(Duration::from_secs(6)));
            while s.read(&mut buf).map(|n| n > 0).unwrap_or(false) {}
        }
    });
    let started = Instant::now();
    let r = probe(&ollama_version_url(&format!("http://127.0.0.1:{port}/v1")), &[]);
    let took = started.elapsed();
    assert!(r.is_none() || !r.unwrap().up(), "a silent server is not up");
    assert!(took < Duration::from_millis(4500), "the pass is not delayed beyond the timeout: {took:?}");
    let _ = server.join();
}
