//! Acceptance tests for B-08: the record and the scoreboard (docs/plan.md#record).
//! Standard library only, on top of the API of `b01_core_types.rs` and `b12_hardening.rs`.
//!
//! API fixed by these tests, all in `factory_core::record` and re-exported at the crate root:
//!
//! * `RunFiles { prompt, transcript, diff, gate_output, usage }`, all `String`, pub fields,
//!   `Debug + Clone + Default`. `usage` holds the proxy's usage rows, one JSON object per line.
//! * `RunRecord::write_run_dir(&self, root: &Path, files: &RunFiles) -> Result<PathBuf, E>`
//!   creates one new directory directly under `root` (its name contains the issue id and the
//!   rig, and never lets a field escape `root`: a bad name is an `Err` or is sanitized) and
//!   writes `prompt.txt`, `transcript.txt`, `diff.patch`, `gate.txt` and `usage.jsonl` into it
//!   with exactly the given contents. It returns the directory. It fails if the directory
//!   already exists, and never overwrites an earlier run.
//! * `append_record(path: &Path, r: &RunRecord) -> Result<(), E>` appends `r.to_jsonl()` and
//!   a newline, creating the file if needed. `read_records(path: &Path) -> Result<Vec<RunRecord>, E>`
//!   reads every row back in order and fails on any row that does not parse. Blank lines are skipped.
//! * `Scoreboard::from_records(&[RunRecord]) -> Scoreboard`;
//!   `Scoreboard::render(&self, with_answers: bool) -> String`, Markdown, deterministic and
//!   independent of the input order. It has one line starting with `| ` per rig that holds the
//!   rig name and that rig's total cost over all its records as `$X.XX`, and one line starting
//!   with `| ` per record that holds the issue id, the rig, the verdict word and, for a backfill
//!   record, the word `backfill`. With `with_answers` true each record's answer appears too;
//!   with it false no answer appears anywhere. A record with no answer shows none.
//! * `E` implements `Debug`.

use std::fs;
use std::path::{Path, PathBuf};

use factory_core::record::{RunFiles, Scoreboard, append_record, read_records};
use factory_core::RunRecord;

#[allow(clippy::needless_update)]
fn sample() -> RunRecord {
    RunRecord {
        rig: "rig-a".into(),
        harness: "claude-code".into(),
        harness_version: "2.1.0".into(),
        model: "opus-5.5".into(),
        provider: "anthropic".into(),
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
        tokens_input: 1000,
        tokens_cached: 200,
        tokens_output: 300,
        tokens_reasoning: 40,
        cost_usd: 0.5,
        tool_calls: 5,
        test_runs: 6,
        failed_builds: 0,
        failed_attempts: 0,
        answer: Some("48151623420".into()),
        verdict: Some("accepted".into()),
        build_seconds: 1.0,
        run_seconds: 0.2,
        lines_of_code: 120,
        mode: "live".into(),
        // Fields added after this test default, so a new field does not break it.
        ..Default::default()
    }
}

fn files() -> RunFiles {
    RunFiles {
        prompt: "the prompt\n".into(),
        transcript: "line one\nline two\n".into(),
        diff: "--- a\n+++ b\n".into(),
        gate_output: "gate: ok\n".into(),
        usage: "{\"in\":1}\n{\"in\":2}\n".into(),
    }
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("b08-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn lines_with<'a>(text: &'a str, needle: &str) -> Vec<&'a str> {
    text.lines().filter(|l| l.starts_with("| ") && l.contains(needle)).collect()
}

// ---------- run directory ----------

#[test]
fn a_run_directory_holds_the_five_files_with_their_contents() {
    let root = scratch("dir");
    let dir = sample().write_run_dir(&root, &files()).unwrap();
    assert_eq!(dir.parent().unwrap(), root);
    let name = dir.file_name().unwrap().to_string_lossy().to_string();
    assert!(name.contains("day-05") && name.contains("rig-a"), "{name}");
    let read = |f: &str| fs::read_to_string(dir.join(f)).unwrap();
    assert_eq!(read("prompt.txt"), "the prompt\n");
    assert_eq!(read("transcript.txt"), "line one\nline two\n");
    assert_eq!(read("diff.patch"), "--- a\n+++ b\n");
    assert_eq!(read("gate.txt"), "gate: ok\n");
    assert_eq!(read("usage.jsonl"), "{\"in\":1}\n{\"in\":2}\n");
}

#[test]
fn runs_of_different_rigs_get_different_directories() {
    let root = scratch("two");
    let a = sample().write_run_dir(&root, &files()).unwrap();
    let b = RunRecord { rig: "rig-b".into(), ..sample() }.write_run_dir(&root, &files()).unwrap();
    assert_ne!(a, b);
    assert!(a.is_dir() && b.is_dir());
}

#[test]
fn a_run_directory_is_never_overwritten() {
    let root = scratch("twice");
    let dir = sample().write_run_dir(&root, &files()).unwrap();
    let other = RunFiles { prompt: "changed".into(), ..files() };
    assert!(sample().write_run_dir(&root, &other).is_err());
    assert_eq!(fs::read_to_string(dir.join("prompt.txt")).unwrap(), "the prompt\n");
}

#[test]
fn a_hostile_rig_name_cannot_escape_the_root() {
    let root = scratch("escape");
    let inner = root.join("inner");
    fs::create_dir_all(&inner).unwrap();
    for rig in ["../../evil", "/tmp/evil", "a/b", ".."] {
        let r = RunRecord { rig: rig.into(), ..sample() };
        match r.write_run_dir(&inner, &files()) {
            Err(_) => {}
            Ok(dir) => assert_eq!(dir.parent().unwrap(), inner, "rig {rig:?} escaped to {dir:?}"),
        }
    }
    // nothing was written outside `inner`
    let outside: Vec<_> = fs::read_dir(&root)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .filter(|n| n != "inner")
        .collect();
    assert!(outside.is_empty(), "{outside:?}");
    assert!(!Path::new("/tmp/evil").join("prompt.txt").exists());
}

// ---------- JSONL file ----------

#[test]
fn appended_records_read_back_in_order() {
    let root = scratch("jsonl");
    let path = root.join("records.jsonl");
    let a = sample();
    let b = RunRecord { rig: "rig-b".into(), queue_wait_seconds: Some(3.5), answer: None, verdict: None, ..sample() };
    append_record(&path, &a).unwrap();
    append_record(&path, &b).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    assert_eq!(text.lines().count(), 2);
    assert!(text.ends_with('\n'));
    assert_eq!(read_records(&path).unwrap(), vec![a, b]);
}

#[test]
fn an_unreadable_answer_is_recorded_as_invalid_answer_in_the_file() {
    let root = scratch("invalid");
    let path = root.join("records.jsonl");
    let bad = RunRecord { answer: Some("1 2".into()), verdict: Some("accepted".into()), ..sample() };
    append_record(&path, &bad).unwrap();
    assert!(!fs::read_to_string(&path).unwrap().contains("1 2"));
    let back = read_records(&path).unwrap();
    assert_eq!(back.len(), 1);
    assert_eq!(back[0].answer, None);
    assert_eq!(back[0].verdict.as_deref(), Some("invalid-answer"));
}

#[test]
fn a_file_with_one_bad_row_is_rejected_whole() {
    let root = scratch("badrow");
    let path = root.join("records.jsonl");
    append_record(&path, &sample()).unwrap();
    let mut text = fs::read_to_string(&path).unwrap();
    text.push_str("{\"rig\":\"rig-a\"}\n");
    fs::write(&path, text).unwrap();
    assert!(read_records(&path).is_err());
}

#[test]
fn blank_lines_are_skipped_and_a_missing_file_is_an_error() {
    let root = scratch("blank");
    let path = root.join("records.jsonl");
    fs::write(&path, format!("\n{}\n\n", sample().to_jsonl())).unwrap();
    assert_eq!(read_records(&path).unwrap(), vec![sample()]);
    assert!(read_records(&root.join("missing.jsonl")).is_err());
}

// ---------- scoreboard ----------

fn day() -> Vec<RunRecord> {
    vec![
        sample(),
        RunRecord { rig: "rig-b".into(), cost_usd: 1.0, answer: Some("48151623420".into()), ..sample() },
        RunRecord {
            rig: "rig-a".into(),
            issue_id: "day-06".into(),
            cost_usd: 1.0,
            answer: Some("12,34,56".into()),
            verdict: Some("wrong".into()),
            mode: "backfill".into(),
            ..sample()
        },
        RunRecord {
            rig: "rig-c".into(),
            issue_id: "day-06".into(),
            cost_usd: 0.0,
            answer: Some("1 2".into()),
            verdict: Some("accepted".into()),
            ..sample()
        },
    ]
}

#[test]
fn the_private_scoreboard_shows_every_answer() {
    let text = Scoreboard::from_records(&day()).render(true);
    assert!(text.contains("48151623420"));
    assert!(text.contains("12,34,56"));
}

#[test]
fn the_public_scoreboard_holds_no_answer() {
    let text = Scoreboard::from_records(&day()).render(false);
    assert!(!text.contains("48151623420"), "{text}");
    assert!(!text.contains("12,34,56"), "{text}");
    assert!(!text.contains("1 2"), "{text}");
}

#[test]
fn both_renderings_show_rigs_issues_and_verdicts() {
    for with in [true, false] {
        let text = Scoreboard::from_records(&day()).render(with);
        assert_eq!(lines_with(&text, "day-05").len(), 2, "{text}");
        assert_eq!(lines_with(&text, "day-06").len(), 2, "{text}");
        let wrong = lines_with(&text, "wrong");
        assert_eq!(wrong.len(), 1, "{text}");
        assert!(wrong[0].contains("rig-a") && wrong[0].contains("day-06"));
        assert!(wrong[0].contains("backfill"));
        let live = lines_with(&text, "day-05");
        assert!(live.iter().all(|l| !l.contains("backfill")));
    }
}

#[test]
fn each_rig_line_totals_its_cost() {
    let text = Scoreboard::from_records(&day()).render(false);
    assert_eq!(lines_with(&text, "$1.50").len(), 1, "{text}");
    assert!(lines_with(&text, "$1.50")[0].contains("rig-a"));
    assert_eq!(lines_with(&text, "$1.00").len(), 1, "{text}");
    assert!(lines_with(&text, "$1.00")[0].contains("rig-b"));
    assert_eq!(lines_with(&text, "$0.00").len(), 1, "{text}");
    assert!(lines_with(&text, "$0.00")[0].contains("rig-c"));
}

#[test]
fn the_rendering_does_not_depend_on_input_order() {
    let mut rev = day();
    rev.reverse();
    for with in [true, false] {
        assert_eq!(
            Scoreboard::from_records(&day()).render(with),
            Scoreboard::from_records(&rev).render(with)
        );
    }
}

#[test]
fn a_record_with_no_answer_shows_none_and_an_empty_day_renders() {
    let r = RunRecord { answer: None, verdict: Some("invalid-answer".into()), ..sample() };
    let text = Scoreboard::from_records(&[r]).render(true);
    assert!(text.contains("invalid-answer"));
    assert!(!text.contains("48151623420"));
    let empty = Scoreboard::from_records(&[]).render(false);
    assert!(!empty.contains("rig-a"));
}

#[test]
fn a_scoreboard_built_from_a_file_matches_one_built_from_memory() {
    let root = scratch("board");
    let path = root.join("records.jsonl");
    // only rows that survive the write: skip the one with the unreadable answer
    let rows: Vec<RunRecord> = day().into_iter().filter(|r| r.rig != "rig-c").collect();
    for r in &rows {
        append_record(&path, r).unwrap();
    }
    let from_file = Scoreboard::from_records(&read_records(&path).unwrap());
    assert_eq!(from_file.render(true), Scoreboard::from_records(&rows).render(true));
    assert_eq!(from_file.render(false), Scoreboard::from_records(&rows).render(false));
}
