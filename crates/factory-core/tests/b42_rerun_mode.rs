//! Acceptance tests for B-42, record side (docs/plan.md#gate and #record): `rerun` joins the
//! record's modes. Standard library plus `factory-core`.
//!
//! API fixed by these tests: `RunRecord::mode` takes the word `rerun`, alongside `live`,
//! `backfill` and `dry-run`. It reads back, is listed in `factory_core::record::MODES`, names
//! its run directory apart from a live run's, and survives a file append. Other words stay
//! errors.

use factory_core::RunRecord;
use factory_core::record::{MODES, append_record, read_records};

#[allow(clippy::needless_update)]
fn sample(mode: &str) -> RunRecord {
    RunRecord {
        rig: "rig-a".into(),
        harness: "pi".into(),
        harness_version: "1.0.0".into(),
        model: "coder".into(),
        provider: "litellm".into(),
        effort: "high".into(),
        controller: "factory-controller".into(),
        controller_version: "0.1.0".into(),
        language: "rust".into(),
        issue_kind: "puzzle".into(),
        issue_id: "day-05".into(),
        role: "solver".into(),
        started_at: "2026-12-05T05:00:00Z".into(),
        ended_at: "2026-12-05T05:10:00Z".into(),
        wall_seconds: 600.0,
        model_seconds: Some(400.0),
        queue_wait_seconds: None,
        tokens_input: 1,
        tokens_cached: 2,
        tokens_output: 3,
        tokens_reasoning: 0,
        cost_usd: 0.0,
        tool_calls: 5,
        test_runs: 6,
        failed_builds: 0,
        failed_attempts: 0,
        answer: Some("4815".into()),
        verdict: Some("accepted".into()),
        build_seconds: 1.0,
        run_seconds: 0.2,
        lines_of_code: 120,
        mode: mode.into(),
        ..Default::default()
    }
}

#[test]
fn rerun_is_one_of_the_modes() {
    assert!(MODES.contains(&"rerun"), "{MODES:?}");
    for m in ["live", "backfill", "dry-run"] {
        assert!(MODES.contains(&m), "{m} stays a mode");
    }
}

#[test]
fn a_rerun_row_reads_back() {
    let r = sample("rerun");
    assert_eq!(RunRecord::from_jsonl(&r.to_jsonl()).unwrap(), r);
}

#[test]
fn other_words_for_the_mode_are_still_rejected() {
    for bad in ["re-run", "Rerun", "reruns", "dry run", "test", ""] {
        assert!(RunRecord::from_jsonl(&sample(bad).to_jsonl()).is_err(), "{bad:?}");
    }
}

#[test]
fn a_rerun_row_is_appended_and_read_from_a_file() {
    let dir = std::env::temp_dir().join(format!("b42-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("records.jsonl");
    append_record(&path, &sample("rerun")).unwrap();
    append_record(&path, &sample("live")).unwrap();
    let back = read_records(&path).unwrap();
    assert_eq!(back.iter().map(|r| r.mode.as_str()).collect::<Vec<_>>(), ["rerun", "live"]);
}

#[test]
fn a_rerun_gets_its_own_run_directory() {
    let live = sample("live").run_dir_name().unwrap();
    let rerun = sample("rerun").run_dir_name().unwrap();
    assert_ne!(live, rerun);
    assert!(rerun.contains("rerun"), "{rerun}");
}
