//! The gate's side of the Control Tower (docs/plan.md#control-tower): what each pass writes to
//! `~/af/status/` on hasami through `factory_core::status`. Every value comes from the job's
//! validated fields, the fixed job names and the verdict word, so nothing else can reach the
//! dashboard. Status writes are best effort and never change a pass's word or exit code.

use std::path::Path;

use factory_core::status::{STATES, StatusWriter, part_item};

/// The status directory under the gate's state directory, `~/af/status/`.
pub const STATUS_DIR: &str = "status";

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
/// last run, and, when the pass wrote a verdict, the item's state and the gate stage's time.
pub fn report(af_dir: &Path, now: u64, job: &str, ok: bool, verdict: Option<(&Checked, &str)>, seconds: f64) {
    let mut w = StatusWriter::new(&af_dir.join(STATUS_DIR), "hasami");
    w.set_clock(now);
    let _ = w.set_line_stopped(af_dir.join(crate::STOP_FILE).exists());
    let _ = w.set_metric("af_job_last_run", &[("job", job), ("outcome", if ok { "ok" } else { "failed" })], now as f64);
    let _ = w.remove_metric("af_job_last_run", &[("job", job), ("outcome", if ok { "failed" } else { "ok" })]);
    let Some((item, word)) = verdict else { return };
    let Some((kind, id)) = item.kind_and_id() else { return };
    for s in STATES {
        let _ = w.remove_metric("af_item_state", &[("kind", kind), ("item", &id), ("state", s)]);
    }
    let _ = w.set_metric("af_item_state", &[("kind", kind), ("item", &id), ("state", state_for_verdict(word))], 1.0);
    let stage = if kind == "part" { "submit" } else { "gate" };
    let _ = w.set_metric("af_stage_seconds", &[("item", &id), ("stage", stage)], seconds);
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
}
