//! Acceptance tests for B-81, atomic writes (docs/line-backlogs.md, 2.3): a whole file is
//! written to a temporary name and renamed into place, so a reader sees the old file or the new
//! one and never half of either; a temporary file left by a crash is never read as a result.
//!
//! API assumed: as in b81_files.rs (`Runner::write_result`, `Controller::write_control`,
//! `LineReader::result`, `results`, `control`). The temporary name is the solver's choice, but it
//! must never be `<id>.json` itself and must not make the reader list or parse it.

mod b81_common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use b81_common::*;
use factory_core::line::{Control, Controller, End, Fill, LineReader, LineResult, Op, Position, Runner, Switch};

#[test]
fn a_reader_never_sees_a_result_half_written() {
    let dir = line_dir();
    let writer = Runner::open(&dir).unwrap();
    let reader = Arc::new(LineReader::open(&dir).unwrap());
    let stop = Arc::new(AtomicBool::new(false));

    let watcher = {
        let (reader, stop) = (reader.clone(), stop.clone());
        thread::spawn(move || {
            let mut seen = 0usize;
            while !stop.load(Ordering::SeqCst) {
                for id in reader.results().expect("listing results never fails on a partial file") {
                    let r = reader.result(&id).expect("a listed result parses whole").expect("a listed result is readable");
                    assert_eq!(r.detail.len(), 2_000_000, "result {id} was read incomplete");
                    seen += 1;
                }
            }
            seen
        })
    };

    for n in 0..40 {
        let r = LineResult { item: format!("G-{n:04}"), end: End::Done, tokens: 1, seconds: 1, detail: "x".repeat(2_000_000) };
        writer.write_result(&r).unwrap();
    }
    stop.store(true, Ordering::SeqCst);
    watcher.join().unwrap();
    assert_eq!(reader.results().unwrap().len(), 40);
}

#[test]
fn a_reader_never_sees_a_control_file_half_written() {
    let dir = line_dir();
    let writer = Controller::open(&dir).unwrap();
    let a = Control::default();
    let mut b = Control { line: Switch::Stop, fill: Fill::Manual, pin: Some("p".repeat(1_000_000)), ..Control::default() };
    b.rigs.insert("G1".into(), Switch::Stop);
    writer.write_control(&a).unwrap();
    let reader = Arc::new(LineReader::open(&dir).unwrap());
    let stop = Arc::new(AtomicBool::new(false));
    let watcher = {
        let (reader, stop, a, b) = (reader.clone(), stop.clone(), a.clone(), b.clone());
        thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                let c = reader.control().expect("control.json always parses");
                assert!(c == a || c == b, "a control state that was never written");
            }
        })
    };
    for n in 0..60 {
        writer.write_control(if n % 2 == 0 { &b } else { &a }).unwrap();
    }
    stop.store(true, Ordering::SeqCst);
    watcher.join().unwrap();
}

#[test]
fn a_temporary_file_left_by_a_crash_is_not_a_result() {
    let dir = line_dir();
    let c = Controller::open(&dir).unwrap();
    let r = Runner::open(&dir).unwrap();
    c.append(&Op::Add { item: item("G-0001"), position: Position::Back }).unwrap();
    std::fs::create_dir_all(dir.join("results")).unwrap();
    for name in [".G-0001.json.tmp", "G-0001.json.tmp", "G-0001.tmp", ".G-0001.json", "G-0001.json~", "G-0001.json.partial"] {
        std::fs::write(dir.join("results").join(name), r#"{"item":"G-0001","end":"do"#).unwrap();
    }
    assert!(r.results().unwrap().is_empty());
    assert_eq!(r.result("G-0001").unwrap(), None);
    assert_eq!(c.pending().unwrap(), ["G-0001"]);
    assert_eq!(c.next().unwrap().unwrap().id, "G-0001");
    assert_eq!(c.awaiting("record").unwrap(), Vec::<String>::new());

    // The real write then lands beside the debris and counts.
    r.write_result(&LineResult { item: "G-0001".into(), end: End::Done, tokens: 1, seconds: 1, detail: String::new() }).unwrap();
    assert_eq!(r.results().unwrap(), ["G-0001"]);
    assert!(c.pending().unwrap().is_empty());
}

#[test]
fn a_finished_write_leaves_no_temporary_file_behind() {
    let dir = line_dir();
    let c = Controller::open(&dir).unwrap();
    let r = Runner::open(&dir).unwrap();
    for n in 0..5 {
        r.write_result(&LineResult { item: format!("G-{n}"), end: End::Done, tokens: 1, seconds: 1, detail: String::new() }).unwrap();
        c.write_control(&Control::default()).unwrap();
        c.write_verdict("record", &format!("G-{n}"), "ok").unwrap();
        r.write_status(&serde_json::json!({"n": n})).unwrap();
    }
    r.set_current(&factory_core::line::Current { item: "G-9".into(), node: "G1".into(), started_at: "t".into() }).unwrap();
    r.write_run_file("G-9", "stdout.log", b"x").unwrap();

    fn walk(dir: &std::path::Path, out: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let e = e.unwrap();
            if e.path().is_dir() {
                walk(&e.path(), out);
            } else {
                out.push(e.path().strip_prefix(dir.ancestors().last().unwrap()).unwrap().to_string_lossy().into_owned());
            }
        }
    }
    let mut files = Vec::new();
    walk(&dir, &mut files);
    let names: Vec<String> = files.iter().map(|f| f.rsplit('/').next().unwrap().to_string()).collect();
    for n in &names {
        assert!(n.ends_with(".json") || n == "stdout.log", "stray file {n:?} in {files:?}");
        assert!(!n.starts_with('.'), "stray hidden file {n:?}");
    }
    assert_eq!(names.iter().filter(|n| n.starts_with("G-") && n.ends_with(".json")).count(), 10, "5 results and 5 verdicts: {names:?}");
}

#[test]
fn a_backlog_line_is_appended_whole_even_with_two_controllers_writing() {
    let dir = line_dir();
    let handles: Vec<_> = (0..2)
        .map(|w| {
            let dir = dir.clone();
            thread::spawn(move || {
                let c = Controller::open(&dir).unwrap();
                for n in 0..100 {
                    c.append(&Op::Add { item: item(&format!("G-{w}-{n:03}")), position: Position::Back }).unwrap();
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    let r = LineReader::open(&dir).unwrap();
    assert_eq!(r.order().unwrap().len(), 200, "no line was torn or lost");
    let text = std::fs::read_to_string(dir.join("backlog.jsonl")).unwrap();
    assert_eq!(text.lines().count(), 200);
}
