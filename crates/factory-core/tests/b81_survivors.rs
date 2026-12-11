//! Tests added after cargo-mutants found survivors in B-81's `crates/factory-core/src/line.rs`
//! (diff from 5104a9d, line numbers at 3b981bc). Each test names the mutants it kills.
//!
//! * `Control::stopped` (290:9 -> true, -> false; 290:19 and 290:68 `==` -> `!=`; 290:35
//!   `||` -> `&&`): `stopped_*`.
//! * `Runner::clear_current` guard `!= NotFound` -> false (416:23): `clear_current_*`.
//! * `Runner::write_run_file` `||` -> `&&` (424:28): `write_run_file_*`.
//! * `Controller::append` guard `n == line.len()` -> true (474:22): `a_short_write_*`, which
//!   re-runs itself under `ulimit -f` so the kernel cuts the write short.
//! * `name` `||` -> `&&` (511:21, 511:43): `a_name_*`.
//! * `listed` guard `== NotFound` -> true (526:19), `&&` -> `||` (534:27): `listed_*`.
//! * `read` guard `== NotFound` -> true (545:19): `a_file_that_cannot_be_read_*`.
//!
//! Not killed: `LineReader::ops` 327:86 `n + 1` -> `n * 1`. It only drops the log's final
//! newline from `whole`, and `str::lines` and `serde_json` read a last line the same with or
//! without it, so no behaviour tells the two apart.

mod b81_common;

use std::fs;
use std::process::Command;

use b81_common::{item, line_dir};
use factory_core::line::{Control, Controller, End, LineReader, LineResult, Op, Position, Runner, Switch};

fn stop() -> Switch {
    Switch::Stop
}

fn control(line: Switch, rigs: &[(&str, Switch)]) -> Control {
    Control { line, rigs: rigs.iter().map(|(k, v)| (k.to_string(), *v)).collect(), ..Control::default() }
}

#[test]
fn stopped_is_true_for_a_stopped_line_alone() {
    assert!(control(stop(), &[]).stopped());
    assert!(control(stop(), &[("G1", Switch::Run)]).stopped());
}

#[test]
fn stopped_is_true_for_a_stopped_rig_alone() {
    assert!(control(Switch::Run, &[("G1", Switch::Run), ("G2", stop())]).stopped());
    assert!(control(Switch::Run, &[("G1", stop())]).stopped());
}

#[test]
fn stopped_is_false_when_neither_the_line_nor_a_rig_is_stopped() {
    assert!(!control(Switch::Run, &[]).stopped());
    assert!(!control(Switch::Run, &[("G1", Switch::Run), ("G2", Switch::Run)]).stopped());
    assert!(!Control::default().stopped());
}

#[test]
fn clear_current_surfaces_an_error_that_is_not_a_missing_file() {
    let dir = line_dir();
    let runner = Runner::open(&dir).unwrap();
    runner.clear_current().unwrap(); // missing is fine
    fs::create_dir_all(dir.join("current.json")).unwrap();
    fs::write(dir.join("current.json").join("x"), b"x").unwrap();
    assert!(runner.clear_current().is_err());
}

#[test]
fn write_run_file_refuses_parent_paths() {
    let dir = line_dir();
    let runner = Runner::open(&dir).unwrap();
    for path in ["..", "../escape", "../../escape", "a/../../escape", "a/../escape"] {
        assert!(runner.write_run_file("G-0001", path, b"x").is_err(), "{path}");
    }
    assert!(!dir.join("runs/escape").exists());
    assert!(!dir.join("escape").exists());
}

#[test]
fn write_run_file_refuses_an_absolute_path() {
    let dir = line_dir();
    let outside = line_dir().join("outside.txt");
    let runner = Runner::open(&dir).unwrap();
    assert!(runner.write_run_file("G-0001", outside.to_str().unwrap(), b"x").is_err());
    assert!(!outside.exists());
}

#[test]
fn write_run_file_refuses_an_empty_path_and_a_dot() {
    let dir = line_dir();
    let runner = Runner::open(&dir).unwrap();
    assert!(runner.write_run_file("G-0001", "", b"x").is_err());
    assert!(runner.write_run_file("G-0001", ".", b"x").is_err());
    assert!(!dir.join("runs").join("G-0001").is_file());
}

#[test]
fn write_run_file_writes_a_nested_relative_path() {
    let dir = line_dir();
    Runner::open(&dir).unwrap().write_run_file("G-0001", "a/b.txt", b"hi").unwrap();
    assert_eq!(fs::read(dir.join("runs/G-0001/a/b.txt")).unwrap(), b"hi");
}

const CHILD_ENV: &str = "AF_B81_SHORT_WRITE_CHILD";

/// Runs inside the child of `a_short_write_is_an_error`, where the file size limit is 1 block.
#[test]
fn short_write_child() {
    if std::env::var_os(CHILD_ENV).is_none() {
        return;
    }
    let dir = line_dir();
    let controller = Controller::open(&dir).unwrap();
    let mut big = item("G-0001");
    big.feedback = "x".repeat(5000);
    let err = controller.append(&Op::Add { item: big, position: Position::Back }).expect_err("a short write must be an error");
    assert!(err.to_string().contains("wrote"), "{err}");
    // The cut-off line has no newline, so a reader leaves it out.
    assert!(LineReader::open(&dir).unwrap().ops().unwrap().is_empty());
}

#[test]
fn a_short_write_is_an_error() {
    if std::env::var_os(CHILD_ENV).is_some() {
        return;
    }
    let exe = std::env::current_exe().unwrap();
    let out = Command::new("sh")
        .args(["-c", "ulimit -f 1 && exec \"$0\" --exact short_write_child --nocapture"])
        .arg(&exe)
        .env(CHILD_ENV, "1")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{stdout}\n{}", String::from_utf8_lossy(&out.stderr));
    assert!(stdout.contains("short_write_child ... ok"), "the child test did not run: {stdout}");
}

const BAD_NAMES: [&str; 8] = ["", ".hidden", ".", "..", "a/b", "/abs", "a\\b", "a\0b"];

#[test]
fn a_name_that_is_empty_dotted_or_has_a_separator_is_refused_everywhere() {
    let dir = line_dir();
    let controller = Controller::open(&dir).unwrap();
    for bad in BAD_NAMES {
        assert!(controller.write_verdict("c", bad, "ok").is_err(), "verdict id {bad:?}");
        assert!(controller.write_verdict(bad, "G-0001", "ok").is_err(), "consumer {bad:?}");
        assert!(controller.append(&Op::Add { item: item(bad), position: Position::Back }).is_err(), "add {bad:?}");
        assert!(controller.result(bad).is_err(), "result {bad:?}");
        assert!(controller.verdict("c", bad).is_err(), "verdict read {bad:?}");
        assert!(controller.awaiting(bad).is_err(), "awaiting {bad:?}");
        let r = LineResult { item: bad.into(), end: End::Done, tokens: 0, seconds: 0, detail: String::new() };
        assert!(Runner::open(&dir).unwrap().write_result(&r).is_err(), "write_result {bad:?}");
        assert!(Runner::open(&dir).unwrap().write_run_file(bad, "f", b"x").is_err(), "run dir {bad:?}");
    }
    assert!(controller.ops().unwrap().is_empty());
    assert!(!dir.join("verdicts").exists() || fs::read_dir(dir.join("verdicts")).unwrap().next().is_none());
}

#[test]
fn a_name_with_an_inner_dot_or_dash_is_accepted() {
    let dir = line_dir();
    let controller = Controller::open(&dir).unwrap();
    controller.write_verdict("sol.v-1", "G-0001.a", "ok").unwrap();
    assert_eq!(controller.verdict("sol.v-1", "G-0001.a").unwrap().as_deref(), Some("ok"));
}

#[test]
fn listed_surfaces_an_error_that_is_not_a_missing_directory() {
    let dir = line_dir();
    let reader = LineReader::open(&dir).unwrap();
    assert!(reader.results().unwrap().is_empty());
    fs::write(dir.join("results"), b"not a directory").unwrap();
    assert!(reader.results().is_err());
    fs::create_dir_all(dir.join("verdicts")).unwrap();
    fs::write(dir.join("verdicts").join("c"), b"not a directory").unwrap();
    assert!(reader.awaiting("c").is_err());
}

#[test]
fn listed_skips_a_directory_named_like_a_result() {
    let dir = line_dir();
    fs::create_dir_all(dir.join("results/G-0002.json")).unwrap();
    fs::write(dir.join("results/G-0001.json"), b"{}").unwrap();
    fs::write(dir.join("results/.G-0003.json.tmp"), b"{}").unwrap();
    fs::write(dir.join("results/notes.txt"), b"x").unwrap();
    assert_eq!(LineReader::open(&dir).unwrap().results().unwrap(), vec!["G-0001".to_string()]);
}

#[test]
fn a_file_that_cannot_be_read_is_an_error_not_a_missing_file() {
    let dir = line_dir();
    let reader = LineReader::open(&dir).unwrap();
    for file in ["current.json", "control.json", "backlog.jsonl"] {
        fs::create_dir_all(dir.join(file)).unwrap();
    }
    assert!(reader.current().is_err());
    assert!(reader.control().is_err());
    assert!(reader.ops().is_err());
    fs::create_dir_all(dir.join("results/G-0001.json")).unwrap();
    assert!(reader.result("G-0001").is_err());
}
