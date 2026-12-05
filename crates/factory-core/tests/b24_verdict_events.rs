//! Acceptance tests for B-24, `factory-core` side (docs/plan.md#control-tower): the events a
//! puzzle pass and the gate write, and a dry-run part's item name. Standard library only.
//!
//! API fixed by these tests, beside `factory_core::status`'s B-14 items:
//!
//! * `Event` gains four variants, each rendered from its template only:
//!   - `RigFailedSuite { day: u8, part: u8, rig: String }`: `day 5 part 1: rig-b failed the suite`;
//!   - `PartVerdict { day: u8, part: u8, verdict: String }`: `day 5 part 1: accepted`, the gate's
//!     verdict word for a part;
//!   - `BuildVerdict { id: String, verdict: String }`: `B-07: not-red`, the gate's verdict for a build;
//!   - `DryRunVerdict { year: u16, day: u8, part: u8, verdict: String }`:
//!     `dry run 2023 day 5 part 1: accepted`.
//!   A verdict is a word of `is_verdict_word`; an invalid field drops the event and the call is `Err`.
//!   `Event::parse` reads every rendering back to its event.
//! * `factory_core::status::dryrun_part_item(year: u16, day: u8, part: u8) -> Option<String>`:
//!   `dryrun-YYYY-day-NN-part-P`, with a four-digit year, a day from 1 to 25 and a part 1 or 2.
//!   `is_item` accepts it, so every metric that takes an item takes it.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use factory_core::status::{Event, StatusWriter, dryrun_part_item, is_item, part_item};

static N: AtomicU32 = AtomicU32::new(0);

fn dir() -> PathBuf {
    let d = std::env::temp_dir().join(format!("b24fc-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let _ = fs::remove_dir_all(&d);
    d
}

fn events(w: &StatusWriter) -> Vec<String> {
    let v: serde_json::Value = serde_json::from_str(&w.status_json()).unwrap();
    v["events"].as_array().unwrap().iter().map(|e| e["text"].as_str().unwrap().to_string()).collect()
}

#[test]
fn each_event_is_rendered_from_its_template() {
    let d = dir();
    let mut w = StatusWriter::new(&d, "dev");
    w.set_clock(1_800_000_000);
    w.push_event(Event::RigFailedSuite { day: 5, part: 1, rig: "rig-b".into() }).unwrap();
    w.push_event(Event::PartVerdict { day: 5, part: 1, verdict: "accepted".into() }).unwrap();
    w.push_event(Event::PartVerdict { day: 12, part: 2, verdict: "too-high".into() }).unwrap();
    w.push_event(Event::BuildVerdict { id: "B-07".into(), verdict: "not-red".into() }).unwrap();
    w.push_event(Event::DryRunVerdict { year: 2023, day: 5, part: 1, verdict: "accepted".into() }).unwrap();
    assert_eq!(
        events(&w),
        [
            "day 5 part 1: rig-b failed the suite",
            "day 5 part 1: accepted",
            "day 12 part 2: too-high",
            "B-07: not-red",
            "dry run 2023 day 5 part 1: accepted",
        ]
    );
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn every_rendering_parses_back_to_its_event() {
    let all = [
        Event::RigFailedSuite { day: 5, part: 1, rig: "rig-b".into() },
        Event::RigPassedSuite { day: 5, part: 1, rig: "rig-a".into() },
        Event::PartVerdict { day: 5, part: 2, verdict: "wait".into() },
        Event::BuildVerdict { id: "B-24".into(), verdict: "accepted".into() },
        Event::BuildAttempt { id: "B-07".into(), attempt: 1, verdict: "green".into() },
        Event::DryRunVerdict { year: 2024, day: 25, part: 2, verdict: "wrong".into() },
    ];
    let d = dir();
    for e in all {
        let mut w = StatusWriter::new(&d, "dev");
        w.push_event(e.clone()).unwrap();
        let text = events(&w).pop().unwrap();
        assert_eq!(Event::parse(&text), Some(e), "{text}");
        let _ = fs::remove_dir_all(&d);
    }
}

#[test]
fn an_event_with_a_field_that_fails_its_pattern_is_dropped() {
    let d = dir();
    let mut w = StatusWriter::new(&d, "hasami");
    let bad = [
        Event::RigFailedSuite { day: 5, part: 1, rig: "Rig B".into() },
        Event::RigFailedSuite { day: 0, part: 1, rig: "rig-b".into() },
        Event::PartVerdict { day: 5, part: 1, verdict: "the answer is 42".into() },
        Event::PartVerdict { day: 26, part: 1, verdict: "accepted".into() },
        Event::PartVerdict { day: 5, part: 3, verdict: "accepted".into() },
        Event::BuildVerdict { id: "B-7".into(), verdict: "accepted".into() },
        Event::BuildVerdict { id: "B-07".into(), verdict: "42".into() },
        Event::DryRunVerdict { year: 23, day: 5, part: 1, verdict: "accepted".into() },
        Event::DryRunVerdict { year: 2023, day: 5, part: 1, verdict: "11 is too high".into() },
    ];
    for e in bad {
        assert!(w.push_event(e.clone()).is_err(), "{e:?}");
    }
    assert!(events(&w).is_empty());
    for t in ["day 5 part 1: 42", "B-07: free text here", "dry run 23 day 5 part 1: accepted"] {
        assert_eq!(Event::parse(t), None, "{t}");
    }
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn a_dry_run_part_has_its_own_item_name() {
    assert_eq!(dryrun_part_item(2023, 5, 1).as_deref(), Some("dryrun-2023-day-05-part-1"));
    assert_eq!(dryrun_part_item(2024, 25, 2).as_deref(), Some("dryrun-2024-day-25-part-2"));
    assert_ne!(dryrun_part_item(2026, 5, 1), part_item(5, 1), "it never collides with this year's part");
    for (y, d, p) in [(2023u16, 0u8, 1u8), (2023, 26, 1), (2023, 5, 3), (999, 5, 1), (10000, 5, 1)] {
        assert_eq!(dryrun_part_item(y, d, p), None, "{y} {d} {p}");
    }
    assert!(is_item("dryrun-2023-day-05-part-1"));
    for s in ["dryrun-23-day-05-part-1", "dryrun-2023-day-5-part-1", "dryrun-2023-day-05-part-3", "dryrun-2023-day-26-part-1", "dryrun-2023-day-05-part-1x"] {
        assert!(!is_item(s), "{s}");
    }
}

#[test]
fn metrics_take_the_dry_run_item() {
    let d = dir();
    let mut w = StatusWriter::new(&d, "dev");
    let item = "dryrun-2023-day-05-part-1";
    w.set_metric("af_item_state", &[("kind", "part"), ("item", item), ("state", "gate")], 1.0).unwrap();
    w.set_metric("af_item_code", &[("kind", "part"), ("item", item)], 5.0).unwrap();
    w.set_metric("af_stage_seconds", &[("item", item), ("stage", "solve")], 12.0).unwrap();
    let m = w.metrics_text();
    assert!(m.lines().any(|l| l == "af_item_state{kind=\"part\",item=\"dryrun-2023-day-05-part-1\",state=\"gate\"} 1"), "{m}");
    assert!(m.lines().any(|l| l == "af_item_code{kind=\"part\",item=\"dryrun-2023-day-05-part-1\"} 5"), "{m}");
    assert!(w.set_metric("af_item_code", &[("kind", "part"), ("item", "dryrun-23-day-05-part-1")], 5.0).is_err());
    let _ = fs::remove_dir_all(&d);
}
