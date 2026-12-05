//! Acceptance tests for B-24, gate side (docs/plan.md#control-tower): every station the gate owns
//! has a state and a label on every pass, an idle one included; each verdict is an event and the
//! item's state; a dry-run part has its own item and stays out of the stars. Standard library,
//! `serde_json` and `factory-core`, on the API of `aoc_gate::status::report` from B-14 and B-20.
//!
//! API fixed by these tests:
//!
//! * `report` also writes, in `status.json`'s `floor`, `<station>_state` and `<station>_label` for
//!   `aoc_in`, `intake`, `gate`, `submit` and `aoc_out`. State is 0 (4 when `STOP` exists). Labels
//!   follow the plan's templates and pass `factory_core::floor::is_station_label`:
//!   - `aoc_in`: `AoC 2026 · day {day} unlocked {time}`, the day being the unlock day of `now`
//!     (the EST calendar day, 05:00 UTC to 05:00 UTC);
//!   - `intake`: `Intake · hasami · last run {time}, {outcome}` once a pass of the job `af-intake`
//!     has been reported, the outcome being `ok` or `failed`;
//!   - `submit`: `Submit · last: {verdict word}, {time}` once a part's verdict has been reported,
//!     kept by later passes, and left alone by a build's verdict or a dry run's;
//!   - `aoc_out`: `AoC verdicts · {count} stars`.
//! * A verdict is also an event: `day 5 part 1: too-high` for `Checked::Part`, `B-07: not-red`
//!   for `Checked::Build`, and `dry run 2023 day 5 part 1: accepted` for the new
//!   `Checked::DryRun { year: u16, day: u8, part: u8 }`, whose item is
//!   `dryrun-2023-day-05-part-1` in `af_item_state`, `af_item_code` and `af_stage_seconds`.

use std::fs;
use std::path::PathBuf;

use aoc_gate::status::{Checked, report};
use factory_core::floor::is_station_label;
use serde_json::Value;

/// 2026-12-05 00:00 UTC, five hours before day 5 unlocks.
const D5: u64 = 1_796_428_800;
const STATIONS: [&str; 5] = ["aoc_in", "intake", "gate", "submit", "aoc_out"];

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("b24g-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn status(d: &PathBuf) -> Value {
    serde_json::from_str(&fs::read_to_string(d.join("status/status.json")).unwrap()).unwrap()
}

fn label(d: &PathBuf, station: &str) -> String {
    status(d)["floor"][format!("{station}_label")].as_str().unwrap_or_else(|| panic!("no {station}_label")).to_string()
}

fn events(d: &PathBuf) -> Vec<String> {
    status(d)["events"].as_array().unwrap().iter().map(|e| e["text"].as_str().unwrap().to_string()).collect()
}

fn has(m: &str, line: &str) -> bool {
    m.lines().any(|l| l == line)
}

#[test]
fn an_idle_pass_writes_every_station_the_gate_owns() {
    let d = dir("idle");
    report(&d, D5 + 10 * 3600, "af-gate-build", true, None, 0.0);
    let s = status(&d);
    for st in STATIONS {
        assert_eq!(s["floor"][format!("{st}_state")], 0, "{st}");
        let l = label(&d, st);
        assert!(is_station_label(st, &l), "{st}: {l}");
    }
    assert!(label(&d, "aoc_in").starts_with("AoC 2026 · day 5 unlocked "), "{}", label(&d, "aoc_in"));
    assert_eq!(label(&d, "gate"), "Gate · hasami · idle");
    assert!(label(&d, "aoc_out").starts_with("AoC verdicts · "), "{}", label(&d, "aoc_out"));
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn the_unlock_day_follows_the_clock() {
    let d = dir("unlock");
    report(&d, D5 + 4 * 3600, "af-gate-build", true, None, 0.0);
    assert!(label(&d, "aoc_in").starts_with("AoC 2026 · day 4 unlocked "), "{}", label(&d, "aoc_in"));
    report(&d, D5 + 6 * 3600, "af-gate-build", true, None, 0.0);
    assert!(label(&d, "aoc_in").starts_with("AoC 2026 · day 5 unlocked "), "{}", label(&d, "aoc_in"));
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn a_stopped_line_stops_every_station() {
    let d = dir("stop");
    fs::write(d.join(aoc_gate::STOP_FILE), "").unwrap();
    report(&d, D5 + 10 * 3600, "af-gate-build", true, None, 0.0);
    let s = status(&d);
    for st in STATIONS {
        assert_eq!(s["floor"][format!("{st}_state")], 4, "{st}");
        assert!(is_station_label(st, &label(&d, st)), "{st}");
    }
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn the_intake_label_follows_its_last_run() {
    let d = dir("intake");
    report(&d, D5 + 5 * 3600 + 120, "af-intake", true, None, 0.0);
    let l = label(&d, "intake");
    assert!(l.starts_with("Intake · hasami · last run ") && l.ends_with(", ok"), "{l}");
    assert!(is_station_label("intake", &l));
    report(&d, D5 + 6 * 3600, "af-gate-build", true, None, 0.0);
    assert_eq!(label(&d, "intake"), l, "another job's pass leaves it");
    report(&d, D5 + 29 * 3600, "af-intake", false, None, 0.0);
    let l = label(&d, "intake");
    assert!(l.starts_with("Intake · hasami · last run ") && l.ends_with(", failed"), "{l}");
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn a_part_verdict_is_an_event_the_item_state_and_the_submit_label() {
    let d = dir("part");
    let p = Checked::Part { day: 5, part: 1 };
    report(&d, D5 + 10 * 3600 + 180, "af-gate-puzzle", true, Some((&p, "too-high")), 4.0);
    assert_eq!(events(&d), ["day 5 part 1: too-high"]);
    let m = fs::read_to_string(d.join("status/metrics")).unwrap();
    assert!(has(&m, "af_item_state{kind=\"part\",item=\"day-05-part-1\",state=\"rejected\"} 1"), "{m}");
    let l = label(&d, "submit");
    assert!(l.starts_with("Submit · last: too-high, ") && is_station_label("submit", &l), "{l}");
    report(&d, D5 + 11 * 3600, "af-gate-puzzle", true, None, 0.0);
    assert_eq!(label(&d, "submit"), l, "an idle pass keeps the last verdict");
    assert_eq!(events(&d).len(), 1, "an idle pass adds no event");
    report(&d, D5 + 12 * 3600, "af-gate-puzzle", true, Some((&p, "accepted")), 4.0);
    assert_eq!(events(&d), ["day 5 part 1: too-high", "day 5 part 1: accepted"]);
    assert!(label(&d, "submit").starts_with("Submit · last: accepted, "), "{}", label(&d, "submit"));
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn a_build_verdict_is_an_event_and_leaves_the_submit_station_alone() {
    let d = dir("build");
    report(&d, D5 + 10 * 3600, "af-gate-puzzle", true, None, 0.0);
    let before = label(&d, "submit");
    let b = Checked::Build("B-07".into());
    report(&d, D5 + 10 * 3600 + 60, "af-gate-build", true, Some((&b, "not-red")), 30.0);
    assert_eq!(events(&d), ["B-07: not-red"]);
    assert_eq!(label(&d, "submit"), before, "builds are not submitted to AoC");
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn a_dry_run_part_has_its_own_item_and_stays_out_of_the_stars() {
    let d = dir("dry");
    let live = Checked::Part { day: 5, part: 1 };
    let dry = Checked::DryRun { year: 2023, day: 5, part: 1 };
    report(&d, D5 + 10 * 3600, "af-gate-puzzle", true, None, 0.0);
    let (out, submit) = (label(&d, "aoc_out"), label(&d, "submit"));
    report(&d, D5 + 10 * 3600 + 60, "af-gate-puzzle", true, Some((&dry, "accepted")), 3.0);
    let m = fs::read_to_string(d.join("status/metrics")).unwrap();
    assert!(has(&m, "af_item_state{kind=\"part\",item=\"dryrun-2023-day-05-part-1\",state=\"accepted\"} 1"), "{m}");
    assert!(has(&m, "af_item_code{kind=\"part\",item=\"dryrun-2023-day-05-part-1\"} 7"), "{m}");
    assert!(m.contains("af_stage_seconds{item=\"dryrun-2023-day-05-part-1\","), "{m}");
    assert!(!m.contains("item=\"day-05-part-1\""), "this year's part is untouched\n{m}");
    assert_eq!(events(&d), ["dry run 2023 day 5 part 1: accepted"]);
    assert_eq!(label(&d, "aoc_out"), out, "no star for a dry run");
    assert_eq!(label(&d, "submit"), submit, "nothing was submitted");
    // This year's part 1 keeps its own item beside it.
    report(&d, D5 + 11 * 3600, "af-gate-puzzle", true, Some((&live, "too-low")), 4.0);
    let m = fs::read_to_string(d.join("status/metrics")).unwrap();
    assert!(has(&m, "af_item_state{kind=\"part\",item=\"day-05-part-1\",state=\"rejected\"} 1"), "{m}");
    assert!(has(&m, "af_item_state{kind=\"part\",item=\"dryrun-2023-day-05-part-1\",state=\"accepted\"} 1"), "{m}");
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn the_files_hold_no_answer() {
    let d = dir("noanswer");
    let p = Checked::Part { day: 5, part: 1 };
    report(&d, D5 + 10 * 3600, "af-gate-puzzle", true, Some((&p, "wrong")), 4.0);
    for f in ["metrics", "status.json"] {
        let t = fs::read_to_string(d.join("status").join(f)).unwrap();
        assert!(!t.contains("answer"), "{f}");
    }
    let _ = fs::remove_dir_all(&d);
}
