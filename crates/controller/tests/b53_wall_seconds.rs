//! Acceptance tests for B-53, controller side (docs/plan.md#control-tower): the controller exports
//! `af_rig_wall_seconds{rig, quantile}` for the quantiles 0.5 and 0.9 of each rig's wall time over
//! this event's solver rows in `records/puzzle.jsonl`. Standard library, `factory-core` and
//! `controller`.
//!
//! The spec names no function, so these tests fix one, in the module of the other passes:
//!
//! * `controller::tower::rig_wall_pass(home: &Path)` reads `home/records/puzzle.jsonl` (one
//!   `RunRecord` per line) and rewrites `af_rig_wall_seconds` in `home/status/metrics` as the other
//!   passes do. It counts only rows whose `role` is `solver` and whose `mode` is not `dry-run` (a
//!   dry run replays an earlier event's puzzle). A rig with fewer than five such rows gets no
//!   `af_rig_wall_seconds` sample at all, so the alarm helper's "once the rig has five rows" is
//!   "the metric exists". A rig whose rows have gone from five to fewer, or a missing record file,
//!   leaves no sample for it. Each rig's samples are rewritten on every call, so a rig that no
//!   longer qualifies loses its lines.
//! * Each sample line is `af_rig_wall_seconds{rig="rig-a",quantile="0.5"} 500` and likewise for
//!   `"0.9"`, in `wall_seconds` units. The fixture's values are chosen so that the nearest-rank
//!   and the linearly interpolated quantile agree, so either method passes.
//!
//! The fixture rows are made up.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use controller::tower::rig_wall_pass;
use factory_core::RunRecord;

static N: AtomicU32 = AtomicU32::new(0);

fn home() -> PathBuf {
    let d = std::env::temp_dir().join(format!("b53w-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(d.join("records")).unwrap();
    d
}

fn row(rig: &str, role: &str, mode: &str, wall: f64) -> String {
    RunRecord {
        rig: rig.into(),
        harness: "claude-code".into(),
        harness_version: "2.1.0".into(),
        model: "opus-5.5".into(),
        provider: "anthropic".into(),
        effort: "high".into(),
        controller: "factory-controller".into(),
        controller_version: "0.1.0".into(),
        language: "rust".into(),
        issue_kind: "puzzle".into(),
        issue_id: "day-01-part-1".into(),
        role: role.into(),
        started_at: "2026-12-01T05:00:00Z".into(),
        ended_at: "2026-12-01T05:10:00Z".into(),
        wall_seconds: wall,
        model_seconds: Some(1.0),
        mode: mode.into(),
        ..Default::default()
    }
    .to_jsonl()
}

fn write_rows(h: &PathBuf, rows: &[String]) {
    fs::write(h.join("records/puzzle.jsonl"), rows.join("\n") + "\n").unwrap();
}

fn metrics(h: &PathBuf) -> String {
    fs::read_to_string(h.join("status/metrics")).unwrap_or_default()
}

/// The value of the sample `af_rig_wall_seconds{rig=RIG,quantile=Q}`, if the file has it.
fn sample(m: &str, rig: &str, q: &str) -> Option<f64> {
    let prefix = format!("af_rig_wall_seconds{{rig=\"{rig}\",quantile=\"{q}\"}} ");
    m.lines().find_map(|l| l.strip_prefix(prefix.as_str())?.trim().parse().ok())
}

const TEN: [f64; 10] = [100.0, 200.0, 300.0, 400.0, 500.0, 500.0, 600.0, 700.0, 900.0, 900.0];

#[test]
fn the_controller_exports_the_median_and_the_ninetieth_percentile_of_a_rigs_wall_time() {
    let h = home();
    let rows: Vec<String> = TEN.iter().map(|w| row("rig-a", "solver", "live", *w)).collect();
    write_rows(&h, &rows);
    rig_wall_pass(&h);
    let m = metrics(&h);
    assert_eq!(sample(&m, "rig-a", "0.5"), Some(500.0), "{m}");
    assert_eq!(sample(&m, "rig-a", "0.9"), Some(900.0), "{m}");
}

#[test]
fn a_rig_with_four_solver_rows_gets_no_wall_time_samples() {
    let h = home();
    let mut rows: Vec<String> = TEN.iter().map(|w| row("rig-a", "solver", "live", *w)).collect();
    rows.extend([100.0, 200.0, 300.0, 400.0].iter().map(|w| row("rig-b", "solver", "live", *w)));
    write_rows(&h, &rows);
    rig_wall_pass(&h);
    let m = metrics(&h);
    assert_eq!(sample(&m, "rig-a", "0.5"), Some(500.0), "a rig with ten rows is exported: {m}");
    assert!(!m.contains("rig=\"rig-b\""), "rig-b has four rows: {m}");
}

#[test]
fn a_rig_with_exactly_five_solver_rows_is_exported() {
    let h = home();
    let rows: Vec<String> = [100.0, 200.0, 300.0, 400.0, 500.0].iter().map(|w| row("rig-b", "solver", "live", *w)).collect();
    write_rows(&h, &rows);
    rig_wall_pass(&h);
    let m = metrics(&h);
    assert_eq!(sample(&m, "rig-b", "0.5"), Some(300.0), "{m}");
}

#[test]
fn validator_explainer_and_dry_run_rows_do_not_count_toward_a_rigs_wall_time() {
    let h = home();
    let mut rows: Vec<String> = [100.0, 200.0, 300.0, 400.0].iter().map(|w| row("rig-a", "solver", "live", *w)).collect();
    rows.push(row("rig-a", "validator", "live", 5000.0));
    rows.push(row("rig-a", "explainer", "live", 5000.0));
    rows.push(row("rig-a", "solver", "dry-run", 5000.0));
    write_rows(&h, &rows);
    rig_wall_pass(&h);
    let m = metrics(&h);
    assert!(!m.contains("af_rig_wall_seconds"), "four live solver rows are fewer than five: {m}");
    // The fifth live solver row brings the rig in, and the other rows still do not move its quantiles.
    rows.push(row("rig-a", "solver", "live", 500.0));
    write_rows(&h, &rows);
    rig_wall_pass(&h);
    let m = metrics(&h);
    assert_eq!(sample(&m, "rig-a", "0.5"), Some(300.0), "{m}");
    assert_eq!(sample(&m, "rig-a", "0.9"), Some(500.0), "the 5000 s rows are not counted: {m}");
}

#[test]
fn a_new_pass_rewrites_the_wall_time_samples_from_the_current_record() {
    let h = home();
    let rows: Vec<String> = TEN.iter().map(|w| row("rig-a", "solver", "live", *w)).collect();
    write_rows(&h, &rows);
    rig_wall_pass(&h);
    let slow: Vec<String> = [1000.0, 1000.0, 1000.0, 1000.0, 1000.0].iter().map(|w| row("rig-a", "solver", "live", *w)).collect();
    write_rows(&h, &slow);
    rig_wall_pass(&h);
    let m = metrics(&h);
    assert_eq!(sample(&m, "rig-a", "0.5"), Some(1000.0), "{m}");
    assert_eq!(m.matches("af_rig_wall_seconds{rig=\"rig-a\",quantile=\"0.5\"}").count(), 1, "one sample per rig and quantile: {m}");
    fs::remove_file(h.join("records/puzzle.jsonl")).unwrap();
    rig_wall_pass(&h);
    assert!(!metrics(&h).contains("af_rig_wall_seconds"), "no record, no samples");
}
