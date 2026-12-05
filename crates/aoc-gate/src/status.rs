//! The gate's side of the Control Tower (docs/plan.md#control-tower): what each pass writes to
//! `~/af/status/` on hasami through `factory_core::status`. Every value comes from the job's
//! validated fields, the fixed job names and the verdict word, so nothing else can reach the
//! dashboard. Status writes are best effort and never change a pass's word or exit code.

use std::collections::BTreeMap;
use std::path::Path;

use factory_core::Verdict;
use factory_core::activity;
use factory_core::status::{Night, STATES, StatusWriter, floor_label_gate, part_item};

use crate::ThreadComment;

/// The status directory under the gate's state directory, `~/af/status/`.
pub const STATUS_DIR: &str = "status";
/// The gate station's state codes on the floor.
const STATION_IDLE: u8 = 0;
const STATION_STOPPED: u8 = 4;

/// The item state a verdict word leaves an item in: `accepted` for an accepted part or a
/// merged build, `submitted` while AoC asks the gate to wait, and `rejected` for the rest.
pub fn state_for_verdict(verdict: &str) -> &'static str {
    match verdict {
        "accepted" => "accepted",
        "wait" => "submitted",
        _ => "rejected",
    }
}

/// The item a pass checked: a build id, or a day and part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Checked {
    Build(String),
    Part { day: u8, part: u8 },
}

impl Checked {
    fn kind_and_id(&self) -> Option<(&'static str, String)> {
        match self {
            Checked::Build(id) => Some(("build", id.clone())),
            Checked::Part { day, part } => part_item(*day, *part).map(|i| ("part", i)),
        }
    }
}

/// Records one pass of a gate job in `af_dir/status`: the line from `af_dir/STOP`, the job's
/// last run, the gate's activity (`idle` after a pass, `stopped` when `STOP` exists) and its
/// station on the floor, and, when the pass wrote a verdict, the item's state and code and the
/// gate stage's time.
pub fn report(af_dir: &Path, now: u64, job: &str, ok: bool, verdict: Option<(&Checked, &str)>, seconds: f64) {
    let mut w = StatusWriter::new(&af_dir.join(STATUS_DIR), "hasami");
    w.set_clock(now);
    w.hold();
    let stopped = af_dir.join(crate::STOP_FILE).exists();
    let _ = w.set_line_stopped(stopped);
    let _ = w.set_metric("af_job_last_run", &[("job", job), ("outcome", if ok { "ok" } else { "failed" })], now as f64);
    let _ = w.remove_metric("af_job_last_run", &[("job", job), ("outcome", if ok { "failed" } else { "ok" })]);
    let code = if stopped { activity::STOPPED } else { activity::IDLE };
    let _ = w.set_metric("af_activity", &[("component", "gate")], f64::from(code));
    let word = activity::word(code).unwrap_or("idle");
    let _ = w.set_station("gate", if stopped { STATION_STOPPED } else { STATION_IDLE }, &floor_label_gate(word, None));
    if let Some((item, word)) = verdict {
        if let Some((kind, id)) = item.kind_and_id() {
            for s in STATES {
                let _ = w.remove_metric("af_item_state", &[("kind", kind), ("item", &id), ("state", s)]);
            }
            let state = state_for_verdict(word);
            let _ = w.set_metric("af_item_state", &[("kind", kind), ("item", &id), ("state", state)], 1.0);
            if let Some(code) = STATES.iter().position(|s| *s == state) {
                let _ = w.set_metric("af_item_code", &[("kind", kind), ("item", &id)], code as f64);
            }
            let stage = if kind == "part" { "submit" } else { "gate" };
            let _ = w.set_metric("af_stage_seconds", &[("item", &id), ("stage", stage)], seconds);
        }
    }
    let _ = w.release();
}

/// The verdict words that count as a wrong answer on a night.
pub const WRONG_ANSWERS: &[&str] = &["too-high", "too-low", "wrong"];

/// The nights for `status.json`, counted from the verdicts in the puzzle issues' threads: each
/// issue is its day and its comments, and its night is `2026-12-DD`. Only verdicts from the
/// gate's account count; an `accepted` verdict counts one part accepted, and `too-high`,
/// `too-low` or `wrong` one wrong answer.
pub fn nights_from_threads(issues: &[(u8, &[ThreadComment])]) -> Vec<Night> {
    let mut nights: BTreeMap<u8, Night> = BTreeMap::new();
    for (day, comments) in issues {
        if !(1..=25).contains(day) {
            continue;
        }
        let n = nights.entry(*day).or_insert_with(|| Night {
            night: format!("2026-12-{day:02}"),
            accepted: 0,
            wrong_answers: 0,
        });
        for c in comments.iter() {
            let Ok(v) = Verdict::parse(&c.author, &c.body) else { continue };
            if v.result == "accepted" {
                n.accepted += 1;
            } else if WRONG_ANSWERS.contains(&v.result.as_str()) {
                n.wrong_answers += 1;
            }
        }
    }
    nights.into_values().collect()
}

/// Rewrites `nights` in `af_dir/status`.
pub fn report_nights(af_dir: &Path, nights: Vec<Night>) {
    let mut w = StatusWriter::new(&af_dir.join(STATUS_DIR), "hasami");
    let _ = w.set_nights(nights);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn verdicts_map_to_item_states() {
        assert_eq!(state_for_verdict("accepted"), "accepted");
        assert_eq!(state_for_verdict("wait"), "submitted");
        for w in ["too-high", "too-low", "wrong", "mismatch", "build-failed", "tests-failed", "not-red", "out-of-scope"] {
            assert_eq!(state_for_verdict(w), "rejected");
        }
    }

    #[test]
    fn a_pass_writes_the_line_the_job_and_the_item() {
        let d = std::env::temp_dir().join(format!("gate-status-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let b = Checked::Build("B-07".into());
        report(&d, 1_800_000_000, "af-gate-build", true, Some((&b, "not-red")), 30.0);
        let p = Checked::Part { day: 5, part: 1 };
        report(&d, 1_800_000_060, "af-gate-puzzle", false, Some((&p, "accepted")), 4.0);
        let m = fs::read_to_string(d.join("status/metrics")).unwrap();
        assert!(m.contains("af_line_stopped{host=\"hasami\"} 0"), "{m}");
        assert!(m.contains("af_job_last_run{job=\"af-gate-build\",outcome=\"ok\"} 1800000000"), "{m}");
        assert!(m.contains("af_job_last_run{job=\"af-gate-puzzle\",outcome=\"failed\"} 1800000060"), "{m}");
        assert!(m.contains("af_item_state{kind=\"build\",item=\"B-07\",state=\"rejected\"} 1"), "{m}");
        assert!(m.contains("af_item_state{kind=\"part\",item=\"day-05-part-1\",state=\"accepted\"} 1"), "{m}");
        assert!(m.contains("af_stage_seconds{item=\"day-05-part-1\",stage=\"submit\"} 4"), "{m}");
        report(&d, 1_800_000_120, "af-gate-build", true, Some((&b, "accepted")), 31.0);
        let m = fs::read_to_string(d.join("status/metrics")).unwrap();
        assert!(!m.contains("state=\"rejected\""), "one state per item: {m}");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn nights_count_the_gates_verdicts() {
        use factory_core::{HASAMI_ACCOUNT, SCOTT_ACCOUNT};
        let verdict = |result: &str, author: &str| {
            let v = Verdict {
                commit: "a".repeat(40),
                answer: Some("42".into()),
                result: result.into(),
                wait_seconds: None,
            };
            ThreadComment { author: author.into(), body: v.render() }
        };
        let d4 = vec![verdict("too-high", HASAMI_ACCOUNT), verdict("accepted", HASAMI_ACCOUNT)];
        let d4b = vec![verdict("accepted", HASAMI_ACCOUNT), verdict("wrong", SCOTT_ACCOUNT)];
        let d5 = vec![ThreadComment { author: HASAMI_ACCOUNT.into(), body: "the answer is 42".into() }];
        let nights = nights_from_threads(&[(4, &d4), (4, &d4b), (5, &d5), (26, &d4)]);
        assert_eq!(
            nights,
            vec![
                Night { night: "2026-12-04".into(), accepted: 2, wrong_answers: 1 },
                Night { night: "2026-12-05".into(), accepted: 0, wrong_answers: 0 },
            ]
        );
    }
}
