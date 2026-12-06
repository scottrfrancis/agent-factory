//! A day as the factory keeps it: each line's newest run record on each part,
//! from the data repo's `2026/records/`, checked against the answers hasami's
//! ledger records as accepted.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use factory_core::{RunRecord, read_records};

use crate::Error;

/// Where the data repo keeps one file per run.
pub const RECORDS_DIR: &str = "2026/records";

/// A run record's file name, `day-DD-part-P-iN-<rig>-rR.jsonl`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordName {
    pub day: u8,
    pub part: u8,
    pub issue: u64,
    pub run: u32,
    pub rig: String,
}

impl RecordName {
    /// Reads a file name; `None` for anything that is not a run record's.
    pub fn parse(file_name: &str) -> Option<RecordName> {
        let rest = file_name.strip_prefix("day-")?.strip_suffix(".jsonl")?;
        let (day, rest) = rest.split_once("-part-")?;
        let (part, rest) = rest.split_once("-i")?;
        let (issue, rest) = rest.split_once('-')?;
        let (rig, run) = rest.rsplit_once("-r")?;
        if day.len() != 2 || !digits(day) || !digits(issue) || !digits(run) {
            return None;
        }
        let day: u8 = day.parse().ok().filter(|d| (1..=25).contains(d))?;
        let part = match part {
            "1" => 1,
            "2" => 2,
            _ => return None,
        };
        if !factory_core::thread::is_rig_name(rig) {
            return None;
        }
        Some(RecordName { day, part, issue: issue.parse().ok()?, run: run.parse().ok()?, rig: rig.to_string() })
    }
}

/// One or more ASCII digits, so no sign or space reaches `parse`.
fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// The answer the ledger records as accepted for each part of `day`, from
/// its first `accepted D P COMMIT ANSWER` line for that part, as the gate
/// reads it. Every other line is ignored.
pub fn ledger_answers(ledger: &str, day: u8) -> [Option<String>; 2] {
    let day = day.to_string();
    let mut answers: [Option<Option<String>>; 2] = [None, None];
    for line in ledger.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let [word, d, part, ..] = words[..] else { continue };
        if word != "accepted" || d != day {
            continue;
        }
        let slot = match part {
            "1" => &mut answers[0],
            "2" => &mut answers[1],
            _ => continue,
        };
        // The first line for the part rules, with or without its answer.
        slot.get_or_insert_with(|| words.get(4).map(|a| a.to_string()));
    }
    answers.map(Option::flatten)
}

/// One line's newest run on one part.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub name: RecordName,
    pub record: RunRecord,
    /// The run's answer is the one the ledger records as accepted.
    pub right: bool,
}

/// Each line's newest run on each part of one day.
#[derive(Debug, Clone, PartialEq)]
pub struct DayRuns {
    day: u8,
    answers: [Option<String>; 2],
    runs: Vec<Run>,
}

impl DayRuns {
    /// Keeps, of `records`, the newest of `day` for each rig and part: the
    /// highest issue, then the highest run.
    pub fn new(day: u8, records: Vec<(RecordName, RunRecord)>, answers: [Option<String>; 2]) -> DayRuns {
        let mut newest: BTreeMap<(String, u8), (RecordName, RunRecord)> = BTreeMap::new();
        for (name, record) in records.into_iter().filter(|(n, _)| n.day == day) {
            let key = (name.rig.clone(), name.part);
            let newer = newest.get(&key).is_none_or(|(old, _)| (name.issue, name.run) > (old.issue, old.run));
            if newer {
                newest.insert(key, (name, record));
            }
        }
        let runs = newest
            .into_values()
            .map(|(name, record)| {
                let accepted = answers[usize::from(name.part) - 1].as_deref();
                let right = accepted.is_some() && record.answer.as_deref() == accepted;
                Run { name, record, right }
            })
            .collect();
        DayRuns { day, answers, runs }
    }

    /// Reads `day` from the checkout `data_dir` and the ledger's text. A
    /// record file that does not read, or holds no row, is an error; a data
    /// repo with no `2026/records/` has no runs.
    pub fn read(data_dir: &Path, day: u8, ledger: &str) -> Result<DayRuns, Error> {
        let dir = data_dir.join(RECORDS_DIR);
        let mut records = Vec::new();
        if dir.is_dir() {
            let entries = fs::read_dir(&dir).map_err(|e| Error::Io(format!("listing {}: {e}", dir.display())))?;
            for entry in entries {
                let entry = entry.map_err(|e| Error::Io(format!("listing {}: {e}", dir.display())))?;
                let Some(name) = entry.file_name().to_str().and_then(RecordName::parse) else { continue };
                if name.day != day {
                    continue;
                }
                let path = entry.path();
                let row = read_records(&path)
                    .map_err(Error::Record)?
                    .pop()
                    .ok_or_else(|| Error::Io(format!("{} holds no row", path.display())))?;
                records.push((name, row));
            }
        }
        Ok(DayRuns::new(day, records, ledger_answers(ledger, day)))
    }

    /// The runs, by rig and then part.
    pub fn runs(&self) -> &[Run] {
        &self.runs
    }

    /// The rigs right on both parts, sorted.
    pub fn passing(&self) -> Vec<String> {
        let mut rigs: Vec<String> = Vec::new();
        for r in self.runs.iter().filter(|r| r.name.part == 1 && r.right) {
            let on_two = self.runs.iter().any(|o| o.name.rig == r.name.rig && o.name.part == 2 && o.right);
            if on_two {
                rigs.push(r.name.rig.clone());
            }
        }
        rigs
    }

    /// The day's accepted answers, for the filter.
    pub fn accepted_answers(&self) -> Vec<String> {
        self.answers.iter().flatten().cloned().collect()
    }

    /// The scoreboard: each line's newest run on each part, with its mode,
    /// wall time, tokens, cost and whether it was right. Answers appear only
    /// when `with_answers` is true.
    pub fn render(&self, with_answers: bool) -> String {
        let mut out = format!(
            "# Day {} scoreboard\n\n\
             Each line's newest run on each part. A run is right when its answer is the one AoC accepted.\n\n\
             | Rig | Part | Mode | Result | Wall s | Tokens in | Tokens out | Cost |",
            self.day
        );
        out.push_str(if with_answers { " Answer |\n" } else { "\n" });
        out.push_str("| --- | ---: | --- | --- | ---: | ---: | ---: | ---: |");
        out.push_str(if with_answers { " --- |\n" } else { "\n" });
        for run in &self.runs {
            let r = &run.record;
            out.push_str(&format!(
                "| {} | {} | {} | {} | {:.0} | {} | {} | ${:.2} |",
                run.name.rig,
                run.name.part,
                r.mode,
                if run.right { "right" } else { "wrong" },
                r.wall_seconds,
                r.tokens_input,
                r.tokens_output,
                r.cost_usd,
            ));
            if with_answers {
                out.push_str(&format!(" {} |", r.answer.as_deref().unwrap_or("-")));
            }
            out.push('\n');
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(rig: &str, part: u8, issue: u64, run: u32) -> RecordName {
        RecordName { day: 5, part, issue, run, rig: rig.into() }
    }

    fn record(rig: &str, wall: f64, answer: Option<&str>) -> RunRecord {
        RunRecord {
            rig: rig.into(),
            issue_kind: "puzzle".into(),
            issue_id: "day-05".into(),
            role: "solver".into(),
            mode: "live".into(),
            wall_seconds: wall,
            model_seconds: Some(1.0),
            tokens_input: 1234,
            tokens_output: 567,
            cost_usd: 1.5,
            answer: answer.map(String::from),
            ..Default::default()
        }
    }

    fn answers() -> [Option<String>; 2] {
        [Some("111".into()), Some("222".into())]
    }

    #[test]
    fn a_record_name_gives_its_day_part_issue_rig_and_run() {
        assert_eq!(RecordName::parse("day-05-part-1-i12-rig-a-r3.jsonl"), Some(name("rig-a", 1, 12, 3)));
        assert_eq!(
            RecordName::parse("day-25-part-2-i210-rig-r2-r10.jsonl"),
            Some(RecordName { day: 25, part: 2, issue: 210, run: 10, rig: "rig-r2".into() })
        );
    }

    #[test]
    fn other_names_are_not_run_records() {
        for bad in [
            "day-05-part-1-i12-rig-a-r3.json",
            "day-05-part-1-i12-rig-a-r3.jsonl.gz",
            "day-5-part-1-i12-rig-a-r3.jsonl",
            "day-00-part-1-i12-rig-a-r3.jsonl",
            "day-26-part-1-i12-rig-a-r3.jsonl",
            "day-05-part-3-i12-rig-a-r3.jsonl",
            "day-05-part-0-i12-rig-a-r3.jsonl",
            "day-05-part-01-i12-rig-a-r3.jsonl",
            "day-05-part-1-iX-rig-a-r3.jsonl",
            "day-05-part-1-i-rig-a-r3.jsonl",
            "day-05-part-1-i+12-rig-a-r3.jsonl",
            "day-05-part-1-i12-rig-a-rX.jsonl",
            "day-05-part-1-i12-rig-a-r.jsonl",
            "day-05-part-1-i12-rig-a-r+3.jsonl",
            "day-05-part-1-i12-rig-a-3.jsonl",
            "day-05-part-1-i12-Rig-A-r3.jsonl",
            "day-05-part-1-i12--r3.jsonl",
            "xday-05-part-1-i12-rig-a-r3.jsonl",
            "day-05-part-1-i99999999999999999999-rig-a-r3.jsonl",
        ] {
            assert_eq!(RecordName::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_ledger_gives_the_first_accepted_answer_of_each_part_of_the_day() {
        let ledger = "build B-12 accepted abc\n\
                      accepted 4 1 abc 999\n\
                      rerun-accepted 5 1 abc 888\n\
                      dry-accepted 2025 5 1 777\n\
                      accepted 5 1 abc 111\n\
                      done 5 1 verdict\n\
                      accepted 5 1 def 333\n\
                      accepted 15 2 abc 444\n\
                      accepted 5 2 abc 222\n";
        assert_eq!(ledger_answers(ledger, 5), [Some("111".to_string()), Some("222".to_string())]);
        assert_eq!(ledger_answers(ledger, 4), [Some("999".to_string()), None]);
        assert_eq!(ledger_answers(ledger, 15), [None, Some("444".to_string())]);
        assert_eq!(ledger_answers("", 5), [None, None]);
    }

    #[test]
    fn a_ledger_line_without_its_answer_gives_none() {
        assert_eq!(ledger_answers("accepted 5 1 abc\naccepted 5 2\n", 5), [None, None]);
    }

    #[test]
    fn the_newest_run_is_the_highest_issue_then_run_as_numbers() {
        let records = vec![
            (name("rig-a", 1, 11, 1), record("rig-a", 1.0, Some("111"))),
            (name("rig-a", 1, 9, 5), record("rig-a", 2.0, Some("000"))),
            (name("rig-a", 2, 12, 10), record("rig-a", 3.0, Some("222"))),
            (name("rig-a", 2, 12, 9), record("rig-a", 4.0, Some("000"))),
        ];
        let d = DayRuns::new(5, records, answers());
        let walls: Vec<f64> = d.runs().iter().map(|r| r.record.wall_seconds).collect();
        assert_eq!(walls, [1.0, 3.0]);
        assert!(d.runs().iter().all(|r| r.right));
    }

    #[test]
    fn another_days_records_are_left_out() {
        let mut other = name("rig-a", 1, 50, 1);
        other.day = 6;
        let d = DayRuns::new(5, vec![(other, record("rig-a", 1.0, Some("111")))], answers());
        assert!(d.runs().is_empty());
    }

    #[test]
    fn runs_are_ordered_by_rig_then_part() {
        let records = vec![
            (name("rig-b", 2, 1, 1), record("rig-b", 4.0, None)),
            (name("rig-a", 2, 1, 1), record("rig-a", 2.0, None)),
            (name("rig-b", 1, 1, 1), record("rig-b", 3.0, None)),
            (name("rig-a", 1, 1, 1), record("rig-a", 1.0, None)),
        ];
        let d = DayRuns::new(5, records, answers());
        let walls: Vec<f64> = d.runs().iter().map(|r| r.record.wall_seconds).collect();
        assert_eq!(walls, [1.0, 2.0, 3.0, 4.0]);
    }

    #[test]
    fn a_run_is_right_only_with_the_parts_accepted_answer() {
        let records = vec![
            (name("rig-a", 1, 1, 1), record("rig-a", 1.0, Some("111"))),
            (name("rig-a", 2, 1, 1), record("rig-a", 1.0, Some("111"))),
            (name("rig-b", 1, 1, 1), record("rig-b", 1.0, None)),
            (name("rig-c", 2, 1, 1), record("rig-c", 1.0, Some("222"))),
            (name("rig-d", 2, 1, 1), record("rig-d", 1.0, None)),
        ];
        let d = DayRuns::new(5, records.clone(), answers());
        let right: Vec<bool> = d.runs().iter().map(|r| r.right).collect();
        assert_eq!(right, [true, false, false, true, false]);
        // With no accepted answer for a part, nothing on it is right, not even a run without one.
        let d = DayRuns::new(5, records, [Some("111".into()), None]);
        let right: Vec<bool> = d.runs().iter().map(|r| r.right).collect();
        assert_eq!(right, [true, false, false, false, false]);
    }

    #[test]
    fn a_line_passes_when_right_on_both_parts() {
        let records = vec![
            (name("rig-b", 1, 1, 1), record("rig-b", 1.0, Some("111"))),
            (name("rig-b", 2, 1, 1), record("rig-b", 1.0, Some("222"))),
            (name("rig-a", 1, 1, 1), record("rig-a", 1.0, Some("111"))),
            (name("rig-a", 2, 1, 1), record("rig-a", 1.0, Some("222"))),
            (name("rig-c", 1, 1, 1), record("rig-c", 1.0, Some("111"))),
            (name("rig-d", 2, 1, 1), record("rig-d", 1.0, Some("222"))),
            (name("rig-e", 1, 1, 1), record("rig-e", 1.0, Some("111"))),
            (name("rig-e", 2, 1, 1), record("rig-e", 1.0, Some("111"))),
        ];
        assert_eq!(DayRuns::new(5, records, answers()).passing(), ["rig-a", "rig-b"]);
    }

    #[test]
    fn the_accepted_answers_are_the_ledgers_for_the_day() {
        assert_eq!(DayRuns::new(5, Vec::new(), answers()).accepted_answers(), ["111", "222"]);
        assert_eq!(DayRuns::new(5, Vec::new(), [None, Some("222".into())]).accepted_answers(), ["222"]);
        assert!(DayRuns::new(5, Vec::new(), [None, None]).accepted_answers().is_empty());
    }

    #[test]
    fn the_board_lists_each_run_and_holds_answers_only_when_asked() {
        let mut rerun = record("rig-b", 61.4, Some("999"));
        rerun.mode = "rerun".into();
        let records = vec![
            (name("rig-a", 1, 1, 1), record("rig-a", 6101.0, Some("111"))),
            (name("rig-b", 2, 3, 1), rerun),
        ];
        let d = DayRuns::new(5, records, answers());
        let public = d.render(false);
        assert_eq!(
            public,
            "# Day 5 scoreboard\n\n\
             Each line's newest run on each part. A run is right when its answer is the one AoC accepted.\n\n\
             | Rig | Part | Mode | Result | Wall s | Tokens in | Tokens out | Cost |\n\
             | --- | ---: | --- | --- | ---: | ---: | ---: | ---: |\n\
             | rig-a | 1 | live | right | 6101 | 1234 | 567 | $1.50 |\n\
             | rig-b | 2 | rerun | wrong | 61 | 1234 | 567 | $1.50 |\n"
        );
        let private = d.render(true);
        assert!(private.contains("| Rig | Part | Mode | Result | Wall s | Tokens in | Tokens out | Cost | Answer |\n"));
        assert!(private.contains("| --- | ---: | --- | --- | ---: | ---: | ---: | ---: | --- |\n"));
        assert!(private.contains("| rig-a | 1 | live | right | 6101 | 1234 | 567 | $1.50 | 111 |\n"));
        assert!(private.contains("| rig-b | 2 | rerun | wrong | 61 | 1234 | 567 | $1.50 | 999 |\n"));
    }

    #[test]
    fn a_run_without_an_answer_shows_a_dash_on_the_private_board() {
        let d = DayRuns::new(5, vec![(name("rig-a", 1, 1, 1), record("rig-a", 1.0, None))], answers());
        assert!(d.render(true).contains("| rig-a | 1 | live | wrong | 1 | 1234 | 567 | $1.50 | - |\n"));
    }

    fn tmp(name: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("b60-day-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(p.join(RECORDS_DIR)).unwrap();
        p
    }

    #[test]
    fn reading_takes_the_days_record_files_and_skips_other_names() {
        let dir = tmp("read");
        let r = dir.join(RECORDS_DIR);
        fs::write(r.join("day-05-part-1-i11-rig-a-r1.jsonl"), format!("{}\n", record("rig-a", 7.0, Some("111")).to_jsonl())).unwrap();
        fs::write(r.join("day-04-part-1-i1-rig-a-r1.jsonl"), format!("{}\n", record("rig-a", 8.0, Some("111")).to_jsonl())).unwrap();
        fs::write(r.join("notes.txt"), "not a record\n").unwrap();
        let d = DayRuns::read(&dir, 5, "accepted 5 1 abc 111\n").unwrap();
        assert_eq!(d.runs().len(), 1);
        assert_eq!(d.runs()[0].record.wall_seconds, 7.0);
        assert!(d.runs()[0].right);
    }

    #[test]
    fn a_record_that_does_not_read_or_holds_no_row_fails() {
        let dir = tmp("bad");
        fs::write(dir.join(RECORDS_DIR).join("day-05-part-1-i11-rig-a-r1.jsonl"), "{not json}\n").unwrap();
        assert!(DayRuns::read(&dir, 5, "").is_err());
        let dir = tmp("empty");
        fs::write(dir.join(RECORDS_DIR).join("day-05-part-1-i11-rig-a-r1.jsonl"), "\n").unwrap();
        assert!(DayRuns::read(&dir, 5, "").is_err());
    }

    #[test]
    fn a_data_repo_without_records_has_no_runs() {
        let dir = std::env::temp_dir().join(format!("b60-day-{}-none", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        assert!(DayRuns::read(&dir, 5, "").unwrap().runs().is_empty());
    }
}
