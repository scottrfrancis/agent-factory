//! The run record row: one JSON object per line in the run's JSONL file
//! (docs/plan.md, "Record").

use serde::{Deserialize, Serialize};

use crate::error::Error;
use crate::thread::{VERDICT_RESULTS, is_answer};

/// The record's verdict for an answer that failed its pattern. It appears only
/// in run records, never in a verdict comment.
pub const INVALID_ANSWER: &str = "invalid-answer";

/// One run of one rig on one issue.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunRecord {
    pub rig: String,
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
    /// `solver` or `validator`.
    pub role: String,
    pub started_at: String,
    pub ended_at: String,
    pub wall_seconds: f64,
    pub model_seconds: f64,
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
    /// `live` or `backfill`.
    pub mode: String,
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
    /// and `verdict` is required; unknown fields, words outside each field's
    /// list and negative durations or costs are errors.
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
        let row = match &self.answer {
            Some(a) if !is_answer(a) => {
                &Self { answer: None, verdict: Some(INVALID_ANSWER.to_string()), ..self.clone() }
            }
            _ => self,
        };
        serde_json::to_string(row).expect("a record of plain fields always serializes")
    }

    fn validate(&self) -> Result<(), Error> {
        one_of("issue_kind", &self.issue_kind, &["puzzle", "build"])?;
        one_of("role", &self.role, &["solver", "validator"])?;
        one_of("mode", &self.mode, &["live", "backfill"])?;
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
            ("model_seconds", Some(self.model_seconds)),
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

#[cfg(test)]
mod tests {
    use super::*;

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
            model_seconds: 400.0,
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
}
