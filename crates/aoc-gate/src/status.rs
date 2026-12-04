//! The gate's side of the Control Tower (docs/plan.md#control-tower): what it writes to
//! `~/af/status/` on hasami after each pass. Every value comes from the job's validated fields
//! and the verdict word, so nothing else can reach the dashboard.

use control_tower::Tower;

/// The status directory under the gate's state directory.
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

/// A part's item id, `day-05-part-1`.
pub fn part_item(day: u8, part: u8) -> String {
    format!("day-{day:02}-part-{part}")
}

/// Records one pass of a gate job: the line, the job's last run and, when the pass wrote a
/// verdict, the item's state. Status writes are best effort and never fail a pass; a value
/// that fails its pattern is dropped by the tower.
pub fn report(tower: &mut Tower, job: &str, stopped: bool, item: Option<(&str, &str, &str)>, ok: bool) {
    let _ = tower.set_line_stopped(stopped);
    let _ = tower.set_job_last_run(job, if ok { "ok" } else { "failed" });
    if let Some((kind, id, verdict)) = item {
        let _ = tower.set_item_state(kind, id, state_for_verdict(verdict));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verdicts_map_to_item_states() {
        assert_eq!(state_for_verdict("accepted"), "accepted");
        assert_eq!(state_for_verdict("wait"), "submitted");
        for w in ["too-high", "too-low", "wrong", "mismatch", "build-failed", "tests-failed", "not-red", "out-of-scope"] {
            assert_eq!(state_for_verdict(w), "rejected");
        }
    }

    #[test]
    fn part_items_are_zero_padded() {
        assert_eq!(part_item(5, 1), "day-05-part-1");
        assert_eq!(part_item(25, 2), "day-25-part-2");
    }

    #[test]
    fn report_writes_the_line_the_job_and_the_item() {
        let d = std::env::temp_dir().join(format!("gate-status-{}", std::process::id()));
        let mut t = Tower::new(&d, "hasami").unwrap();
        report(&mut t, "gate-build", false, Some(("build", "B-07", "not-red")), true);
        let m = std::fs::read_to_string(d.join("metrics")).unwrap();
        assert!(m.contains("af_line_stopped{host=\"hasami\"} 0"));
        assert!(m.contains("af_job_last_run{job=\"gate-build\",outcome=\"ok\"}"));
        assert!(m.contains("af_item_state{kind=\"build\",item=\"B-07\",state=\"rejected\"} 1"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
