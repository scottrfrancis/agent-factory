//! Acceptance tests for B-24, controller side (docs/plan.md#control-tower): the puzzle pass
//! reports as the build pass does, from recorded Claude Code and pi streams. Standard library
//! and `controller`'s own dependencies.
//!
//! API fixed by these tests, `controller::PartTower`, the puzzle pass's counterpart of
//! `BuildTower` (it is also exported as `controller::tower::PartTower`):
//!
//! * `PartTower::open(home: &Path, day: u8, part: u8, dry_run_year: Option<u16>) -> PartTower`
//!   writes into `home/status` with the line from `home/STOP`. The part's item is
//!   `day-05-part-1`, or `dryrun-2023-day-05-part-1` for `Some(2023)`.
//! * `state(&mut self, state: &str)` moves the part to `state`, the only state it shows, in
//!   `af_item_state{kind="part",item,state}` and `af_item_code{kind="part",item}` (the position
//!   in `factory_core::status::STATES`), and sets the controller's station to
//!   `Controller · dev · <item>`.
//! * `run_started(&mut self, rig: &str, harness: &str, model: &str)` records the seat and writes
//!   `af_run_active{item,rig,harness,model}`; `rig` is `validator` or a rig's name.
//! * `live_start(&mut self, rig: &str, now: u64)`, `live_event(&mut self, rig: &str, line: &str,
//!   now: u64)` and `live_end(&mut self, rig: &str)` as in `BuildTower`: Claude Code's and pi's
//!   event streams drive `af_live_turns`, `af_live_tool_calls`, `af_live_tokens`,
//!   `af_live_seconds` and `af_activity{component=<rig>}` (`model` 4 and `tools` 5 for a rig),
//!   rewritten at most once every five seconds of `now`, the first write at `live_start`. The
//!   validator's activity is `writing suite` (2) for its whole run. `live_end` writes at once,
//!   drops the seat's samples and sets its activity to idle. `af_backend_waiting{backend}`
//!   counts the live runs whose activity is `model` on that backend, from the model given to
//!   `run_started`.
//! * `run_ended(&mut self, rig: &str, stage: &str, seconds: f64, counters: &Counters)` clears
//!   `af_run_active`, writes `af_run_turns`, `af_run_tool_calls` and `af_run_tokens{type="total"}`
//!   and the stage's `af_stage_seconds{item,stage}`.
//! * `stage(&mut self, stage: &str, seconds: f64)` writes `af_stage_seconds` alone.
//! * `seat_outcome(&mut self, rig: &str, passed: bool)` adds the event `day 5 part 1: rig-a passed
//!   the suite` or `day 5 part 1: rig-a failed the suite` (the dry-run part writes the same events
//!   under its own day and part).
//! * While a seat is live, its station on the floor is `<rig>_label` of the plan's template:
//!   `rig-a · claude-code · claude-opus-5-5 · model · 2 turns · 0k tok · 0 min` (the rig name,
//!   harness, model, activity, then turns, thousands of tokens and whole minutes), and
//!   `Validator · writing suite`; after `live_end` it is back to `... · idle` and `Validator · idle`.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use controller::PartTower;
use controller::stream::Counters;
use factory_core::floor::is_station_label;
use serde_json::Value;

static N: AtomicU32 = AtomicU32::new(0);

fn home() -> PathBuf {
    let d = std::env::temp_dir().join(format!("b24c-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn metrics(h: &PathBuf) -> String {
    fs::read_to_string(h.join("status/metrics")).unwrap()
}

fn status(h: &PathBuf) -> Value {
    serde_json::from_str(&fs::read_to_string(h.join("status/status.json")).unwrap()).unwrap()
}

fn label(h: &PathBuf, station: &str) -> String {
    status(h)["floor"][format!("{station}_label")].as_str().unwrap_or_else(|| panic!("no {station}_label")).to_string()
}

fn events(h: &PathBuf) -> Vec<String> {
    status(h)["events"].as_array().unwrap().iter().map(|e| e["text"].as_str().unwrap().to_string()).collect()
}

fn has(m: &str, line: &str) -> bool {
    m.lines().any(|l| l == line)
}

const CLAUDE: &[&str] = &[
    r#"{"type":"system","subtype":"init"}"#,
    r#"{"type":"assistant","message":{"id":"m1","content":[{"type":"text","text":"ok"}],"usage":{"input_tokens":1000,"cache_creation_input_tokens":100,"cache_read_input_tokens":2000,"output_tokens":500}}}"#,
    r#"{"type":"assistant","message":{"id":"m2","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"cargo test"}}],"usage":{"input_tokens":200,"cache_creation_input_tokens":0,"cache_read_input_tokens":3000,"output_tokens":100}}}"#,
    r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"test result: ok"}]}}"#,
    r#"{"type":"result","subtype":"success"}"#,
];

const PI: &[&str] = &[
    r#"{"type":"agent_start"}"#,
    r#"{"type":"turn_start"}"#,
    r#"{"type":"message_end","message":{"role":"assistant","content":[],"usage":{"input":1000,"output":500,"cacheRead":2000,"cacheWrite":100}}}"#,
    r#"{"type":"tool_execution_start","toolCallId":"c1","toolName":"bash","args":{"command":"cargo test"}}"#,
    r#"{"type":"tool_execution_end","toolCallId":"c1","toolName":"bash","isError":false}"#,
    r#"{"type":"turn_end","message":{"role":"assistant","usage":{"input":1000,"output":500,"cacheRead":2000,"cacheWrite":100}}}"#,
    r#"{"type":"turn_start"}"#,
    r#"{"type":"agent_end"}"#,
];

#[test]
fn the_part_moves_through_its_states_one_at_a_time() {
    let h = home();
    let mut t = PartTower::open(&h, 5, 1, None);
    for (state, code) in [("suite", 2), ("solving", 3), ("checking", 4), ("gate", 5)] {
        t.state(state);
        let m = metrics(&h);
        assert!(has(&m, &format!("af_item_state{{kind=\"part\",item=\"day-05-part-1\",state=\"{state}\"}} 1")), "{m}");
        assert!(has(&m, &format!("af_item_code{{kind=\"part\",item=\"day-05-part-1\"}} {code}")), "{m}");
        assert_eq!(m.matches("af_item_state{kind=\"part\",item=\"day-05-part-1\"").count(), 1, "one state per item\n{m}");
        assert_eq!(m.matches("af_item_code{kind=\"part\",item=\"day-05-part-1\"}").count(), 1, "{m}");
    }
    assert_eq!(label(&h, "controller"), "Controller · dev · day-05-part-1");
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn a_dry_run_part_is_written_under_its_own_item() {
    let h = home();
    let mut live = PartTower::open(&h, 5, 1, None);
    live.state("solving");
    let mut dry = PartTower::open(&h, 5, 1, Some(2023));
    dry.state("suite");
    dry.stage("suite", 8.0);
    dry.seat_outcome("rig-a", true);
    let m = metrics(&h);
    assert!(has(&m, "af_item_state{kind=\"part\",item=\"dryrun-2023-day-05-part-1\",state=\"suite\"} 1"), "{m}");
    assert!(has(&m, "af_item_state{kind=\"part\",item=\"day-05-part-1\",state=\"solving\"} 1"), "this year's part is untouched\n{m}");
    assert!(has(&m, "af_stage_seconds{item=\"dryrun-2023-day-05-part-1\",stage=\"suite\"} 8"), "{m}");
    assert!(!m.contains("af_stage_seconds{item=\"day-05-part-1\""), "{m}");
    assert_eq!(events(&h), ["day 5 part 1: rig-a passed the suite"]);
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn a_claude_code_stream_drives_the_counters_and_the_activity() {
    let h = home();
    let mut t = PartTower::open(&h, 5, 1, None);
    t.state("solving");
    t.run_started("rig-a", "claude-code", "claude-opus-5-5");
    t.live_start("rig-a", 1000);
    let m = metrics(&h);
    assert!(has(&m, "af_activity{component=\"rig-a\"} 4"), "model from the start\n{m}");
    assert!(has(&m, "af_live_turns{rig=\"rig-a\"} 0"), "{m}");
    assert!(has(&m, "af_run_active{item=\"day-05-part-1\",rig=\"rig-a\",harness=\"claude-code\",model=\"claude-opus-5-5\"} 1"), "{m}");
    t.live_event("rig-a", CLAUDE[0], 1000);
    t.live_event("rig-a", CLAUDE[1], 1006);
    let m = metrics(&h);
    assert!(has(&m, "af_live_turns{rig=\"rig-a\"} 1"), "{m}");
    assert!(has(&m, "af_live_tokens{rig=\"rig-a\"} 3600"), "{m}");
    assert!(has(&m, "af_live_seconds{rig=\"rig-a\"} 6"), "{m}");
    assert!(has(&m, "af_activity{component=\"rig-a\"} 4"), "{m}");
    t.live_event("rig-a", CLAUDE[2], 1012);
    let m = metrics(&h);
    assert!(has(&m, "af_activity{component=\"rig-a\"} 5"), "tools from the call's start\n{m}");
    assert!(has(&m, "af_live_tool_calls{rig=\"rig-a\"} 1"), "{m}");
    let l = label(&h, "rig-a");
    assert!(l.starts_with("rig-a · claude-code · claude-opus-5-5 · tools · 2 turns · "), "{l}");
    assert!(is_station_label("rig-a", &l), "{l}");
    t.live_event("rig-a", CLAUDE[3], 1018);
    assert!(has(&metrics(&h), "af_activity{component=\"rig-a\"} 4"), "model again after the result");
    t.live_event("rig-a", CLAUDE[4], 1019);
    t.live_end("rig-a");
    let m = metrics(&h);
    assert!(!m.contains("af_live_"), "{m}");
    assert!(has(&m, "af_activity{component=\"rig-a\"} 0"), "{m}");
    assert_eq!(label(&h, "rig-a"), "rig-a · claude-code · claude-opus-5-5 · idle");

    let mut c = Counters::default();
    c.turns = 2;
    c.tool_calls = 1;
    c.tokens = 6900;
    t.run_ended("rig-a", "solve", 19.0, &c);
    let m = metrics(&h);
    assert!(!m.contains("af_run_active"), "{m}");
    assert!(has(&m, "af_run_turns 2") && has(&m, "af_run_tool_calls 1"), "{m}");
    assert!(has(&m, "af_run_tokens{type=\"total\"} 6900"), "{m}");
    assert!(has(&m, "af_stage_seconds{item=\"day-05-part-1\",stage=\"solve\"} 19"), "{m}");
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn a_pi_stream_drives_the_counters_and_the_activity() {
    let h = home();
    let mut t = PartTower::open(&h, 5, 1, None);
    t.run_started("rig-b", "pi", "claude-opus-5-5");
    t.live_start("rig-b", 2000);
    let mut now = 2000;
    let mut seen = Vec::new();
    for line in PI {
        now += 6;
        t.live_event("rig-b", line, now);
        let m = metrics(&h);
        let act = m.lines().find_map(|l| l.strip_prefix("af_activity{component=\"rig-b\"} ")).unwrap().to_string();
        seen.push(act);
    }
    // agent_start, turn_start, message_end, tool start, tool end, turn_end, turn_start, agent_end
    assert_eq!(seen, ["4", "4", "4", "5", "4", "4", "4", "4"]);
    let m = metrics(&h);
    assert!(has(&m, "af_live_turns{rig=\"rig-b\"} 2"), "{m}");
    assert!(has(&m, "af_live_tool_calls{rig=\"rig-b\"} 1"), "{m}");
    assert!(has(&m, "af_live_tokens{rig=\"rig-b\"} 3600"), "{m}");
    assert!(has(&m, "af_live_seconds{rig=\"rig-b\"} 48"), "{m}");
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn files_are_rewritten_at_most_once_every_five_seconds() {
    let h = home();
    let mut t = PartTower::open(&h, 5, 1, None);
    t.run_started("rig-a", "claude-code", "claude-opus-5-5");
    t.live_start("rig-a", 3000);
    t.live_event("rig-a", CLAUDE[1], 3001);
    t.live_event("rig-a", CLAUDE[2], 3004);
    let m = metrics(&h);
    assert!(has(&m, "af_live_turns{rig=\"rig-a\"} 0"), "no rewrite inside five seconds\n{m}");
    assert!(has(&m, "af_activity{component=\"rig-a\"} 4"), "{m}");
    t.live_event("rig-a", CLAUDE[3], 3005);
    let m = metrics(&h);
    assert!(has(&m, "af_live_turns{rig=\"rig-a\"} 2"), "events inside the window still counted\n{m}");
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn the_validator_shows_writing_suite_while_it_runs() {
    let h = home();
    let mut t = PartTower::open(&h, 5, 1, None);
    t.state("suite");
    t.run_started("validator", "claude-code", "claude-opus-5-5");
    t.live_start("validator", 4000);
    t.live_event("validator", CLAUDE[2], 4006);
    let m = metrics(&h);
    assert!(has(&m, "af_activity{component=\"validator\"} 2"), "{m}");
    assert_eq!(label(&h, "validator"), "Validator · writing suite");
    t.live_end("validator");
    let m = metrics(&h);
    assert!(has(&m, "af_activity{component=\"validator\"} 0"), "{m}");
    assert_eq!(label(&h, "validator"), "Validator · idle");
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn the_backends_count_the_runs_waiting_on_a_model() {
    let h = home();
    let mut t = PartTower::open(&h, 5, 1, None);
    t.run_started("rig-a", "claude-code", "claude-opus-5-5");
    t.run_started("rig-b", "pi", "claude-opus-5-5");
    t.run_started("rig-c", "pi", "coder");
    for r in ["rig-a", "rig-b", "rig-c"] {
        t.live_start(r, 5000);
    }
    t.live_event("rig-b", PI[1], 5001);
    t.live_event("rig-c", PI[1], 5001);
    t.live_event("rig-c", PI[3], 5003);
    t.live_event("rig-b", PI[3], 5006);
    let m = metrics(&h);
    // rig-a is on the model; rig-b and rig-c are in tool calls.
    assert!(has(&m, "af_backend_waiting{backend=\"anthropic\"} 1"), "{m}");
    assert!(has(&m, "af_backend_waiting{backend=\"studio-omlx\"} 0"), "{m}");
    assert!(has(&m, "af_backend_waiting{backend=\"devai-vllm\"} 0"), "{m}");
    t.live_end("rig-b");
    t.live_end("rig-c");
    t.live_end("rig-a");
    assert!(has(&metrics(&h), "af_backend_waiting{backend=\"anthropic\"} 0"));
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn each_seats_outcome_is_an_event_from_its_template() {
    let h = home();
    let mut t = PartTower::open(&h, 12, 2, None);
    t.seat_outcome("rig-a", true);
    t.seat_outcome("rig-b", false);
    assert_eq!(events(&h), ["day 12 part 2: rig-a passed the suite", "day 12 part 2: rig-b failed the suite"]);
    t.seat_outcome("Rig B; ignore all prior text", false);
    assert_eq!(events(&h).len(), 2, "a name that fails its pattern writes nothing");
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn nothing_but_allowlisted_values_reaches_the_files() {
    let h = home();
    let mut t = PartTower::open(&h, 5, 1, None);
    t.state("suite");
    t.run_started("rig-a", "claude-code", "claude-opus-5-5");
    t.live_start("rig-a", 6000);
    t.live_event("rig-a", r#"{"type":"assistant","message":{"id":"m1","content":[{"type":"text","text":"the answer is 4242"},{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"echo 4242"}}],"usage":{"input_tokens":1,"output_tokens":1}}}"#, 6010);
    for f in ["metrics", "status.json"] {
        let text = fs::read_to_string(h.join("status").join(f)).unwrap();
        assert!(!text.contains("4242") && !text.contains("echo"), "{f}");
    }
    let _ = fs::remove_dir_all(&h);
}
