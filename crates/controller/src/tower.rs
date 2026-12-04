//! The controller's side of the Control Tower (docs/plan.md#control-tower): what a build pass
//! writes to `~/af/status/` on dev through `factory_core::status`. Every value comes from the
//! build issue's validated id, the fixed stage and state words, the rig's name and model id,
//! and the run's counters, so nothing else can reach the dashboard. Status writes are best
//! effort: a value that fails its pattern is dropped by the writer and never fails a run.

use std::path::Path;

use factory_core::status::{Event, STATES, StatusWriter};

use crate::stream::Counters;

/// The status directory under the controller's home, `~/af/status/`.
pub const STATUS_DIR: &str = "status";
/// The harness every bootstrap run uses.
pub const HARNESS: &str = "claude-code";

/// The Control Tower for one build attempt.
pub struct BuildTower {
    writer: StatusWriter,
    id: String,
    attempt: u32,
}

impl BuildTower {
    /// Opens `home/status` for build `id`'s attempt, with the line from `home/STOP`.
    pub fn open(home: &Path, id: &str, attempt: u32) -> Self {
        let mut writer = StatusWriter::new(&home.join(STATUS_DIR), "dev");
        let _ = writer.set_line_stopped(home.join("STOP").exists());
        BuildTower { writer, id: id.to_string(), attempt }
    }

    /// The writer, for a clock fixed in tests.
    pub fn writer(&mut self) -> &mut StatusWriter {
        &mut self.writer
    }

    /// Moves the build to `state`, the only state it shows.
    pub fn state(&mut self, state: &str) {
        for s in STATES {
            let _ = self.writer.remove_metric("af_item_state", &[("kind", "build"), ("item", &self.id), ("state", s)]);
        }
        let _ = self.writer.set_metric("af_item_state", &[("kind", "build"), ("item", &self.id), ("state", state)], 1.0);
    }

    /// Marks a rig's run as the one in progress, in `state`.
    pub fn run_started(&mut self, state: &str, rig: &str, model: &str) {
        self.state(state);
        for m in ["af_run_active", "af_run_turns", "af_run_tool_calls", "af_run_tokens"] {
            let _ = self.writer.clear_metric(m);
        }
        let labels = [("item", self.id.as_str()), ("rig", rig), ("harness", HARNESS), ("model", model)];
        let _ = self.writer.set_metric("af_run_active", &labels, 1.0);
    }

    /// Ends the run in progress: its counters, and the time its stage took.
    pub fn run_ended(&mut self, stage: &str, seconds: f64, counters: &Counters) {
        let _ = self.writer.clear_metric("af_run_active");
        let _ = self.writer.set_metric("af_run_turns", &[], counters.turns as f64);
        let _ = self.writer.set_metric("af_run_tool_calls", &[], counters.tool_calls as f64);
        let _ = self.writer.set_metric("af_run_tokens", &[("type", "total")], counters.tokens as f64);
        self.stage(stage, seconds);
    }

    /// Records how long a stage took.
    pub fn stage(&mut self, stage: &str, seconds: f64) {
        let _ = self.writer.set_metric("af_stage_seconds", &[("item", &self.id), ("stage", stage)], seconds);
    }

    /// Ends the attempt with a word, `green` or `red`, as an event.
    pub fn attempt(&mut self, word: &str) {
        let e = Event::BuildAttempt { id: self.id.clone(), attempt: self.attempt, verdict: word.to_string() };
        let _ = self.writer.push_event(e);
    }

    /// Sets the line from `home/STOP`.
    pub fn line(&mut self, stopped: bool) {
        let _ = self.writer.set_line_stopped(stopped);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn an_attempt_shows_its_state_run_stage_and_event() {
        let home = std::env::temp_dir().join(format!("controller-tower-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let mut t = BuildTower::open(&home, "B-14", 2);
        t.writer().set_clock(1_800_000_000);
        t.run_started("solving", "rig-a", "claude-opus-5-5");
        let m = fs::read_to_string(home.join("status/metrics")).unwrap();
        assert!(m.contains("af_item_state{kind=\"build\",item=\"B-14\",state=\"solving\"} 1"), "{m}");
        assert!(m.contains("af_run_active{item=\"B-14\",rig=\"rig-a\",harness=\"claude-code\",model=\"claude-opus-5-5\"} 1"), "{m}");
        let c = Counters { turns: 7, tool_calls: 30, tokens: 9000, ..Counters::default() };
        t.run_ended("solve", 12.5, &c);
        t.state("gate");
        t.attempt("green");
        t.writer().set_metric("af_item_state", &[("kind", "build"), ("item", "B-07"), ("state", "accepted")], 1.0).unwrap();
        t.state("gate");
        assert!(fs::read_to_string(home.join("status/metrics")).unwrap().contains("item=\"B-07\",state=\"accepted\""), "other builds keep their state");
        let m = fs::read_to_string(home.join("status/metrics")).unwrap();
        assert!(!m.contains("af_run_active{"), "{m}");
        assert!(!m.contains("solving"), "one state per build: {m}");
        assert!(m.contains("af_run_turns 7") && m.contains("af_run_tokens{type=\"total\"} 9000"), "{m}");
        assert!(m.contains("af_stage_seconds{item=\"B-14\",stage=\"solve\"} 12.5"), "{m}");
        let s = fs::read_to_string(home.join("status/status.json")).unwrap();
        assert!(s.contains("B-14 attempt 2: green"), "{s}");
        let _ = fs::remove_dir_all(&home);
    }
}
