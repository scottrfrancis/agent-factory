//! The run record: its JSONL row, the run directory, the JSONL file and the
//! scoreboard (docs/plan.md, "Record").

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::Error;
use crate::thread::{VERDICT_RESULTS, is_answer};

/// The record's verdict for an answer that failed its pattern. It appears only
/// in run records, never in a verdict comment.
pub const INVALID_ANSWER: &str = "invalid-answer";

/// The words a row's `role` takes: a solver, the validator, or the explainer,
/// whose run is a full row so each chapter's cost is in the record (B-46).
pub const ROLES: &[&str] = &["solver", "validator", "explainer"];

/// The words a row's `mode` takes: a live night, a backfill of an earlier
/// day, a rerun of a part AoC already accepted, or a dry run on a past
/// year's puzzle. A dry-run or rerun row says so on its scoreboard line and in
/// its run directory's name, so reports keep it apart.
pub const MODES: &[&str] = &["live", "backfill", "rerun", "dry-run"];

/// One run of one rig on one issue.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunRecord {
    pub rig: String,
    /// The rig class the run's rig or role named, or `""` for an unnamed class (B-88). Absent
    /// in rows written before B-88, whose class an analysis derives from harness and model.
    #[serde(default)]
    pub class: String,
    pub harness: String,
    pub harness_version: String,
    pub model: String,
    pub provider: String,
    pub effort: String,
    pub controller: String,
    pub controller_version: String,
    pub language: String,
    /// `puzzle` or `build`.
    pub issue_kind: String,
    pub issue_id: String,
    /// `solver`, `validator` or `explainer`: one of [`ROLES`].
    pub role: String,
    pub started_at: String,
    pub ended_at: String,
    pub wall_seconds: f64,
    /// The harness's own model time, `null` when it reports none, as pi and
    /// Codex do (B-48). The key is required: a row holds a number or `null`.
    #[serde(deserialize_with = "number_or_null")]
    pub model_seconds: Option<f64>,
    /// Time spent queued for a local model; absent for cloud rigs.
    #[serde(default)]
    pub queue_wait_seconds: Option<f64>,
    pub tokens_input: u64,
    pub tokens_cached: u64,
    pub tokens_output: u64,
    pub tokens_reasoning: u64,
    /// Cost at list price.
    pub cost_usd: f64,
    pub tool_calls: u64,
    pub test_runs: u64,
    pub failed_builds: u64,
    pub failed_attempts: u64,
    #[serde(default)]
    pub answer: Option<String>,
    /// The gate's verdict word.
    #[serde(default)]
    pub verdict: Option<String>,
    pub build_seconds: f64,
    pub run_seconds: f64,
    pub lines_of_code: u64,
    /// One of [`MODES`]: `live`, `backfill`, `rerun` or `dry-run`.
    pub mode: String,
    /// SHA-256 of the recipe as written to the workspace
    /// (docs/plan.md#prompt-layers). Absent in rows written before B-44.
    #[serde(default)]
    pub recipe_sha256: String,
    /// SHA-256 of `prompts/harness/<harness>.md`.
    #[serde(default)]
    pub harness_adapter_sha256: String,
    /// SHA-256 of `prompts/model/<model>.md` with its settings.
    #[serde(default)]
    pub model_adapter_sha256: String,
    /// SHA-256 of the user template in `prompts/user/`.
    #[serde(default)]
    pub user_template_sha256: String,
}

/// Reads a number or `null`. As a `deserialize_with` it keeps the key
/// required, where `Option`'s own reading would take a missing key as `None`.
fn number_or_null<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<f64>, D::Error> {
    Option::<f64>::deserialize(d)
}

fn one_of(field: &str, value: &str, allowed: &[&str]) -> Result<(), Error> {
    if allowed.contains(&value) {
        Ok(())
    } else {
        Err(Error::RunRecord(format!("{field} {value:?} is not one of {allowed:?}")))
    }
}

impl RunRecord {
    /// Parses one JSONL row. Every field but `queue_wait_seconds`, `answer`
    /// and `verdict` is required, `model_seconds` as a number or `null`;
    /// unknown fields, words outside each field's list and negative durations
    /// or costs are errors.
    pub fn from_jsonl(line: &str) -> Result<Self, Error> {
        let r: Self = serde_json::from_str(line).map_err(|e| Error::RunRecord(e.to_string()))?;
        r.validate()?;
        Ok(r)
    }

    /// Renders the row as one line of JSON with no trailing newline. An answer
    /// that fails its pattern is written as absent, with the verdict
    /// [`INVALID_ANSWER`], so the row can always be read back and the bad
    /// answer never reaches the record.
    pub fn to_jsonl(&self) -> String {
        serde_json::to_string(&self.recorded()).expect("a record of plain fields always serializes")
    }

    fn validate(&self) -> Result<(), Error> {
        one_of("issue_kind", &self.issue_kind, &["puzzle", "build"])?;
        one_of("role", &self.role, ROLES)?;
        one_of("mode", &self.mode, MODES)?;
        if let Some(v) = &self.verdict
            && v != INVALID_ANSWER
        {
            one_of("verdict", v, VERDICT_RESULTS)?;
        }
        if let Some(a) = &self.answer
            && !is_answer(a)
        {
            return Err(Error::RunRecord("answer is not 1 to 64 letters, digits, '-' or ','".into()));
        }
        let amounts = [
            ("wall_seconds", Some(self.wall_seconds)),
            ("model_seconds", self.model_seconds),
            ("queue_wait_seconds", self.queue_wait_seconds),
            ("cost_usd", Some(self.cost_usd)),
            ("build_seconds", Some(self.build_seconds)),
            ("run_seconds", Some(self.run_seconds)),
        ];
        for (field, v) in amounts {
            if let Some(v) = v
                && !(v.is_finite() && v >= 0.0)
            {
                return Err(Error::RunRecord(format!("{field} is negative")));
            }
        }
        Ok(())
    }
}


/// The files of one run, written into its run directory by
/// [`RunRecord::write_run_dir`].
#[derive(Debug, Clone, Default)]
pub struct RunFiles {
    pub prompt: String,
    pub transcript: String,
    pub diff: String,
    pub gate_output: String,
    /// The proxy's usage rows, one JSON object per line.
    pub usage: String,
}

/// A name that can sit in a path as a single segment: 1 to 64 ASCII letters,
/// digits, `.`, `_` or `-`, starting with a letter or digit, with no `..`.
fn is_path_segment(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && !s.contains("..")
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_' || b == b'-')
}

fn io_error(what: &str, path: &Path, e: std::io::Error) -> Error {
    Error::Io(format!("{what} {}: {e}", path.display()))
}

impl RunRecord {
    /// The run directory's name: issue id, rig, role, mode and the start time
    /// with its separators removed. The issue id, rig, role and mode must each
    /// be a single safe path segment, so the name can never leave its root.
    pub fn run_dir_name(&self) -> Result<String, Error> {
        let parts = [
            ("issue_id", &self.issue_id),
            ("rig", &self.rig),
            ("role", &self.role),
            ("mode", &self.mode),
        ];
        for (field, value) in parts {
            if !is_path_segment(value) {
                return Err(Error::RunRecord(format!("{field} {value:?} cannot name a run directory")));
            }
        }
        let stamp: String = self.started_at.chars().filter(char::is_ascii_alphanumeric).collect();
        let mut name = format!("{}_{}_{}_{}", self.issue_id, self.rig, self.role, self.mode);
        if !stamp.is_empty() {
            name.push('_');
            name.push_str(&stamp);
        }
        Ok(name)
    }

    /// Creates this run's directory directly under `root` and writes the
    /// run's files into it. Fails if the directory already exists, so an
    /// earlier run is never overwritten. Returns the directory.
    pub fn write_run_dir(&self, root: &Path, files: &RunFiles) -> Result<PathBuf, Error> {
        let dir = root.join(self.run_dir_name()?);
        fs::create_dir(&dir).map_err(|e| io_error("creating run directory", &dir, e))?;
        let contents = [
            ("prompt.txt", &files.prompt),
            ("transcript.txt", &files.transcript),
            ("diff.patch", &files.diff),
            ("gate.txt", &files.gate_output),
            ("usage.jsonl", &files.usage),
        ];
        for (name, text) in contents {
            let path = dir.join(name);
            let mut f = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
                .map_err(|e| io_error("creating", &path, e))?;
            f.write_all(text.as_bytes()).map_err(|e| io_error("writing", &path, e))?;
        }
        Ok(dir)
    }

    /// The row as the record keeps it: an answer that fails its pattern is
    /// absent, with the verdict [`INVALID_ANSWER`].
    fn recorded(&self) -> Self {
        match &self.answer {
            Some(a) if !is_answer(a) => {
                Self { answer: None, verdict: Some(INVALID_ANSWER.to_string()), ..self.clone() }
            }
            _ => self.clone(),
        }
    }
}

/// Appends `r` as one JSONL row to `path`, creating the file if needed. A row
/// that would not read back (an unknown word, a negative duration) is refused
/// and nothing is written.
pub fn append_record(path: &Path, r: &RunRecord) -> Result<(), Error> {
    let line = r.to_jsonl();
    RunRecord::from_jsonl(&line)?;
    let mut f = OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)
        .map_err(|e| io_error("opening", path, e))?;
    f.write_all(format!("{line}\n").as_bytes()).map_err(|e| io_error("appending to", path, e))
}

/// Reads every row of a JSONL record file in order. Blank lines are skipped;
/// any row that does not parse fails the whole file.
pub fn read_records(path: &Path) -> Result<Vec<RunRecord>, Error> {
    let text = fs::read_to_string(path).map_err(|e| io_error("reading", path, e))?;
    text.lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
        .map(|(i, l)| {
            RunRecord::from_jsonl(l).map_err(|e| Error::RunRecord(format!("{} line {}: {e}", path.display(), i + 1)))
        })
        .collect()
}

/// The scoreboard over a set of run records, rendered with answers for the
/// private data repo and without them for the public repo.
#[derive(Debug, Clone, PartialEq)]
pub struct Scoreboard {
    /// The records as the record keeps them, in a fixed order.
    rows: Vec<RunRecord>,
}

fn sort_key(r: &RunRecord) -> (String, String, String, String, String, String) {
    (
        r.issue_id.clone(),
        r.rig.clone(),
        r.role.clone(),
        r.mode.clone(),
        r.started_at.clone(),
        r.to_jsonl(),
    )
}

/// A Markdown table cell: pipes escaped, line breaks flattened.
fn cell(s: &str) -> String {
    s.replace('\\', "\\\\").replace('|', "\\|").replace(['\r', '\n'], " ")
}

impl Scoreboard {
    /// Builds the scoreboard. The result does not depend on the order of
    /// `records`, and an answer that fails its pattern counts as absent.
    pub fn from_records(records: &[RunRecord]) -> Self {
        let mut rows: Vec<RunRecord> = records.iter().map(RunRecord::recorded).collect();
        rows.sort_by_cached_key(sort_key);
        Scoreboard { rows }
    }

    /// Renders the scoreboard as Markdown: one line per rig with its run
    /// count, accepted count and total cost, then one line per run. Answers
    /// appear only when `with_answers` is true.
    pub fn render(&self, with_answers: bool) -> String {
        let mut rigs: BTreeMap<&str, (usize, usize, f64)> = BTreeMap::new();
        for r in &self.rows {
            let e = rigs.entry(r.rig.as_str()).or_default();
            e.0 += 1;
            if r.verdict.as_deref() == Some("accepted") {
                e.1 += 1;
            }
            e.2 += r.cost_usd;
        }

        let mut out = String::from("# Scoreboard\n\n## Rigs\n\n");
        out.push_str("| Rig | Runs | Accepted | Cost |\n| --- | ---: | ---: | ---: |\n");
        for (rig, (runs, accepted, cost)) in &rigs {
            out.push_str(&format!("| {} | {runs} | {accepted} | ${cost:.2} |\n", cell(rig)));
        }

        out.push_str("\n## Runs\n\n");
        if with_answers {
            out.push_str("| Issue | Rig | Role | Mode | Verdict | Wall s | Answer |\n");
            out.push_str("| --- | --- | --- | --- | --- | ---: | --- |\n");
        } else {
            out.push_str("| Issue | Rig | Role | Mode | Verdict | Wall s |\n");
            out.push_str("| --- | --- | --- | --- | --- | ---: |\n");
        }
        for r in &self.rows {
            out.push_str(&format!(
                "| {} | {} | {} | {} | {} | {:.0} |",
                cell(&r.issue_id),
                cell(&r.rig),
                cell(&r.role),
                cell(&r.mode),
                cell(r.verdict.as_deref().unwrap_or("-")),
                r.wall_seconds,
            ));
            if with_answers {
                out.push_str(&format!(" {} |", cell(r.answer.as_deref().unwrap_or("-"))));
            }
            out.push('\n');
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_explainer_row_reads_back_and_other_roles_do_not() {
        let r = RunRecord { role: "explainer".into(), ..sample() };
        assert_eq!(RunRecord::from_jsonl(&r.to_jsonl()).unwrap().role, "explainer");
        let bad = RunRecord { role: "referee".into(), ..sample() };
        assert!(RunRecord::from_jsonl(&bad.to_jsonl()).is_err());
    }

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
            issue_kind: "build".into(),
            issue_id: "B-01".into(),
            role: "solver".into(),
            started_at: "2026-12-04T21:00:00Z".into(),
            ended_at: "2026-12-04T21:10:00Z".into(),
            wall_seconds: 600.0,
            model_seconds: Some(400.0),
            queue_wait_seconds: None,
            tokens_input: 1,
            tokens_cached: 2,
            tokens_output: 3,
            tokens_reasoning: 4,
            cost_usd: 0.5,
            tool_calls: 5,
            test_runs: 6,
            failed_builds: 0,
            failed_attempts: 0,
            answer: None,
            verdict: None,
            build_seconds: 1.0,
            run_seconds: 0.0,
            lines_of_code: 10,
            mode: "live".into(),
            ..Default::default()
        }
    }

    #[test]
    fn a_negative_duration_is_rejected() {
        let r = RunRecord { wall_seconds: -1.0, ..sample() };
        assert!(RunRecord::from_jsonl(&r.to_jsonl()).is_err());
    }

    #[test]
    fn an_unknown_verdict_word_is_rejected() {
        let r = RunRecord { verdict: Some("maybe".into()), ..sample() };
        assert!(RunRecord::from_jsonl(&r.to_jsonl()).is_err());
    }

    #[test]
    fn an_answer_outside_the_pattern_is_rejected_on_read() {
        let line = sample().to_jsonl().replace("\"answer\":null", "\"answer\":\"1 2\"");
        assert!(RunRecord::from_jsonl(&line).is_err());
    }

    #[test]
    fn an_answer_outside_the_pattern_is_written_as_invalid_answer() {
        let r = RunRecord { answer: Some("-5".into()), verdict: Some("accepted".into()), ..sample() };
        let back = RunRecord::from_jsonl(&r.to_jsonl()).unwrap();
        assert_eq!(back, RunRecord { answer: None, verdict: Some(INVALID_ANSWER.into()), ..sample() });
    }

    #[test]
    fn absent_options_serialize_as_null_and_read_back() {
        let r = sample();
        assert_eq!(RunRecord::from_jsonl(&r.to_jsonl()).unwrap(), r);
    }

    #[test]
    fn a_row_that_would_not_read_back_is_not_appended() {
        let dir = std::env::temp_dir().join(format!("record-unit-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("records.jsonl");
        let r = RunRecord { cost_usd: -1.0, ..sample() };
        assert!(append_record(&path, &r).is_err());
        assert!(!path.exists());
    }

    #[test]
    fn a_pipe_in_a_name_cannot_add_a_table_column() {
        let r = RunRecord { rig: "a|b".into(), ..sample() };
        let text = Scoreboard::from_records(&[r]).render(false);
        assert!(text.contains("a\\|b"), "{text}");
    }
}
