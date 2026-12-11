//! Acceptance tests for B-81, a line's results, verdicts, controls and the runner's own files
//! (docs/line-backlogs.md, 2.3, 2.4 and 2.5).
//!
//! API assumed, in `factory_core::line` (items, ops and readers as in b81_backlog.rs):
//!
//! * `End`: `Done`, `Reset`, `Interrupted`, `PinMismatch`, `NoPart1`, `NoPlan`, `NoRoute`, `Wall`,
//!   `BudgetOut`, `Dropout(String)` (a B-55 reason such as "host unavailable"). `as_str()` gives the
//!   section 2.4 text: "done", "reset", "interrupted", "pin mismatch", "no part 1", "no plan",
//!   "no route", "wall", "budget-out", or the dropout reason. It is the JSON value of `"end"`.
//! * `LineResult { item: String, end: End, tokens: u64, seconds: u64, detail: String }`, written
//!   to `results/<item>.json` as a JSON object with those keys.
//! * `Runner::open(dir)` (derefs to `LineReader`) writes only: `set_current(&Current)` to
//!   `current.json`, `clear_current()`, `write_run_file(item, name, bytes)` to
//!   `runs/<item>/<name>`, `write_result(&LineResult)`, `write_status(&serde_json::Value)` to
//!   `status.json`. `Current { item: String, node: String, started_at: String }`.
//! * `LineReader` reads: `current() -> Option<Current>`, `result(id) -> Option<LineResult>`,
//!   `results() -> Vec<String>` (ids with a result, sorted), `verdict(consumer, id) ->
//!   Option<String>`, `awaiting(consumer) -> Vec<String>` (results with no verdict by that
//!   consumer, sorted), `control() -> Control` (the default when the file is missing).
//! * `Controller` writes: `write_control(&Control)` to `control.json`, `write_verdict(consumer,
//!   id, text)` to `verdicts/<consumer>/<id>.json`, plus `append` (b81_backlog.rs).
//! * `Control { line: Switch, rigs: BTreeMap<String, Switch>, fill: Fill, pin: Option<String> }`,
//!   `Default` is line `Run`, no rigs, `Fill::Auto`, no pin. `Switch::{Run, Stop}` is "run" and
//!   "stop" in JSON, `Fill::{Auto, Manual}` is "auto" and "manual". Rig keys are positions
//!   such as "G1" and "B3".

mod b81_common;

use std::collections::BTreeMap;

use b81_common::*;
use factory_core::line::{Control, Controller, Current, End, Fill, LineReader, LineResult, Op, Position, Runner, Switch};

fn result(id: &str, end: End) -> LineResult {
    LineResult { item: id.into(), end, tokens: 1200, seconds: 95, detail: "d".into() }
}

#[test]
fn a_result_is_read_back_with_its_end() {
    let dir = line_dir();
    let r = Runner::open(&dir).unwrap();
    let ends = [
        (End::Done, "done"),
        (End::Reset, "reset"),
        (End::Interrupted, "interrupted"),
        (End::PinMismatch, "pin mismatch"),
        (End::NoPart1, "no part 1"),
        (End::NoPlan, "no plan"),
        (End::NoRoute, "no route"),
        (End::Wall, "wall"),
        (End::BudgetOut, "budget-out"),
        (End::Dropout("host unavailable".into()), "host unavailable"),
    ];
    for (n, (end, text)) in ends.iter().enumerate() {
        let id = format!("G-{n:04}");
        r.write_result(&result(&id, end.clone())).unwrap();
        assert_eq!(end.as_str(), *text);
        assert_eq!(r.result(&id).unwrap(), Some(result(&id, end.clone())));
        let file: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join(format!("results/{id}.json"))).unwrap()).unwrap();
        assert_eq!(file["end"], *text);
        assert_eq!(file["item"], id.as_str());
    }
    assert_eq!(r.results().unwrap().len(), 10);
    assert_eq!(r.result("G-9999").unwrap(), None);
}

#[test]
fn the_runner_writes_current_runs_and_status_at_their_paths() {
    let dir = line_dir();
    let r = Runner::open(&dir).unwrap();
    assert_eq!(r.current().unwrap(), None);
    let cur = Current { item: "G-0001".into(), node: "G1".into(), started_at: "2026-12-12T01:00:00Z".into() };
    r.set_current(&cur).unwrap();
    assert!(dir.join("current.json").is_file());
    assert_eq!(r.current().unwrap(), Some(cur.clone()));
    r.write_run_file("G-0001", "stdout.log", b"hello").unwrap();
    assert_eq!(std::fs::read(dir.join("runs/G-0001/stdout.log")).unwrap(), b"hello");
    r.write_status(&serde_json::json!({"state": "working"})).unwrap();
    let status: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("status.json")).unwrap()).unwrap();
    assert_eq!(status["state"], "working");
    r.clear_current().unwrap();
    assert!(!dir.join("current.json").exists());
    assert_eq!(r.current().unwrap(), None);
    r.clear_current().unwrap(); // already gone: not an error
}

#[test]
fn a_consumer_awaits_the_results_it_has_no_verdict_for() {
    let dir = line_dir();
    let c = Controller::open(&dir).unwrap();
    let r = Runner::open(&dir).unwrap();
    for id in ["G-1", "G-2", "G-3"] {
        r.write_result(&result(id, End::Done)).unwrap();
    }
    assert_eq!(c.awaiting("record").unwrap(), ["G-1", "G-2", "G-3"]);
    c.write_verdict("record", "G-2", "recorded").unwrap();
    assert_eq!(c.awaiting("record").unwrap(), ["G-1", "G-3"]);
    assert_eq!(c.awaiting("check").unwrap(), ["G-1", "G-2", "G-3"], "each consumer has its own directory");
    assert_eq!(c.verdict("record", "G-2").unwrap(), Some("recorded".to_string()));
    assert_eq!(c.verdict("record", "G-1").unwrap(), None);
    assert!(dir.join("verdicts/record/G-2.json").is_file());
}

#[test]
fn a_missing_control_file_reads_as_the_default() {
    let dir = line_dir();
    let r = LineReader::open(&dir).unwrap();
    let c = r.control().unwrap();
    assert_eq!(c, Control::default());
    assert_eq!(c.line, Switch::Run);
    assert_eq!(c.fill, Fill::Auto);
    assert!(c.rigs.is_empty());
    assert_eq!(c.pin, None);
}

#[test]
fn control_json_holds_line_rigs_fill_and_pin() {
    let dir = line_dir();
    let c = Controller::open(&dir).unwrap();
    let mut rigs = BTreeMap::new();
    rigs.insert("B3".to_string(), Switch::Stop);
    rigs.insert("B1".to_string(), Switch::Run);
    let want = Control { line: Switch::Stop, rigs, fill: Fill::Manual, pin: Some("5104a9d".into()) };
    c.write_control(&want).unwrap();
    assert_eq!(c.control().unwrap(), want);
    let raw: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("control.json")).unwrap()).unwrap();
    assert_eq!(raw["line"], "stop");
    assert_eq!(raw["fill"], "manual");
    assert_eq!(raw["rigs"]["B3"], "stop");
    assert_eq!(raw["rigs"]["B1"], "run");
    assert_eq!(raw["pin"], "5104a9d");
    // The runner reads what the controller wrote.
    assert_eq!(Runner::open(&dir).unwrap().control().unwrap(), want);
}

#[test]
fn a_runner_writing_everything_it_may_leaves_the_backlog_and_controls_alone() {
    let dir = line_dir();
    let c = Controller::open(&dir).unwrap();
    c.append(&Op::Add { item: item("G-1"), position: Position::Back }).unwrap();
    let control = Control { line: Switch::Stop, ..Control::default() };
    c.write_control(&control).unwrap();
    let log = std::fs::read(dir.join("backlog.jsonl")).unwrap();
    let ctl = std::fs::read(dir.join("control.json")).unwrap();

    let r = Runner::open(&dir).unwrap();
    r.set_current(&Current { item: "G-1".into(), node: "G1".into(), started_at: "t".into() }).unwrap();
    r.write_run_file("G-1", "a", b"x").unwrap();
    r.write_result(&result("G-1", End::Done)).unwrap();
    r.write_status(&serde_json::json!({})).unwrap();
    r.clear_current().unwrap();

    assert_eq!(std::fs::read(dir.join("backlog.jsonl")).unwrap(), log);
    assert_eq!(std::fs::read(dir.join("control.json")).unwrap(), ctl);
}

#[test]
fn opening_a_runner_creates_no_backlog_or_control_file() {
    let dir = line_dir();
    let r = Runner::open(&dir).unwrap();
    r.write_result(&result("G-1", End::Done)).unwrap();
    assert!(!dir.join("backlog.jsonl").exists());
    assert!(!dir.join("control.json").exists());
}
