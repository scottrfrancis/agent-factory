//! Acceptance tests for B-26, record side (docs/plan.md#record): "live, backfill or dry run".
//! Standard library plus `factory-core`.
//!
//! API fixed by these tests: `RunRecord::mode` takes a third word, `dry-run` (the plan's
//! "dry run", hyphenated so it can sit in a run directory's name). It reads back, names its run
//! directory, and the scoreboard shows it on the record's line so reports keep dry runs apart.
//! `dry run` with a space, and any other word, stay errors.

use factory_core::RunRecord;
use factory_core::record::{Scoreboard, append_record, read_records};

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
        // Fields added after this test default, so a new field does not break it.
        ..Default::default()
    }
}

#[test]
fn a_dry_run_row_reads_back() {
    let r = sample("dry-run");
    assert_eq!(RunRecord::from_jsonl(&r.to_jsonl()).unwrap(), r);
}

#[test]
fn other_words_for_the_mode_are_still_rejected() {
    for bad in ["dry run", "dry", "dryrun", "test"] {
        assert!(RunRecord::from_jsonl(&sample(bad).to_jsonl()).is_err(), "{bad}");
    }
}

#[test]
fn a_dry_run_row_is_appended_and_read_from_a_file() {
    let dir = std::env::temp_dir().join(format!("b26-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("records.jsonl");
    append_record(&path, &sample("dry-run")).unwrap();
    append_record(&path, &sample("live")).unwrap();
    let back = read_records(&path).unwrap();
    assert_eq!(back.iter().map(|r| r.mode.as_str()).collect::<Vec<_>>(), ["dry-run", "live"]);
}

#[test]
fn a_dry_run_gets_its_own_run_directory() {
    let live = sample("live").run_dir_name().unwrap();
    let dry = sample("dry-run").run_dir_name().unwrap();
    assert_ne!(live, dry);
    assert!(dry.contains("dry-run"), "{dry}");
}

#[test]
fn the_scoreboard_marks_a_dry_run_record_and_not_a_live_one() {
    let text = Scoreboard::from_records(&[sample("dry-run")]).render(false);
    let line = text.lines().find(|l| l.starts_with("| day-05")).expect("a record line");
    assert!(line.contains("dry-run"), "{line}");
    let live = Scoreboard::from_records(&[sample("live")]).render(false);
    assert!(!live.contains("dry-run"), "{live}");
}
