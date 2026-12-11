//! A day as the factory keeps it: each line's newest run record on each part,
//! from the data repo's `2026/records/`, checked against the answers hasami's
//! ledger records as accepted. Each row is read as plain JSON and only the
//! fields publishing uses are taken (B-61), so the explainer's and the plan
//! check's fields, objects, arrays and `null` numbers do not fail a day.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use factory_core::record::MODES;
use serde_json::Value;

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

/// What publishing takes from one row of a run record: the fields the board
/// and the rightness check use. Every other field is left unread, and a
/// `null`, missing or mistyped value is `None`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Row {
    /// One of the factory's [`MODES`]; any other word is `None`, so only a
    /// known word reaches the public board.
    pub mode: Option<String>,
    pub answer: Option<String>,
    pub wall_seconds: Option<f64>,
    pub tokens_input: Option<u64>,
    pub tokens_output: Option<u64>,
    pub cost_usd: Option<f64>,
}

impl Row {
    /// Reads one line of a record file. A line that is not a JSON object is
    /// an error.
    pub fn parse(line: &str) -> Result<Row, String> {
        let Value::Object(row) = serde_json::from_str(line).map_err(|e| e.to_string())? else {
            return Err("not a JSON object".into());
        };
        let text = |key: &str| row.get(key).and_then(Value::as_str);
        let count = |key: &str| row.get(key).and_then(Value::as_u64);
        let amount = |key: &str| row.get(key).and_then(Value::as_f64);
        Ok(Row {
            mode: text("mode").filter(|m| MODES.contains(m)).map(String::from),
            answer: text("answer").map(String::from),
            wall_seconds: amount("wall_seconds"),
            tokens_input: count("tokens_input"),
            tokens_output: count("tokens_output"),
            cost_usd: amount("cost_usd"),
        })
    }
}

/// The rows of the record file at `path`, blank lines skipped. A line that
/// does not read is an error naming the file and the line.
fn read_rows(path: &Path) -> Result<Vec<Row>, Error> {
    let text = fs::read_to_string(path).map_err(|e| Error::Io(format!("reading {}: {e}", path.display())))?;
    text.lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
        .map(|(i, l)| {
            Row::parse(l).map_err(|e| {
                Error::Record(factory_core::Error::RunRecord(format!("{} line {}: {e}", path.display(), i + 1)))
            })
        })
        .collect()
}

/// A board cell: the value as `show` writes it, or a dash for no value.
pub(crate) fn cell<T>(value: Option<T>, show: impl FnOnce(T) -> String) -> String {
    value.map_or_else(|| "-".to_string(), show)
}

/// One line's newest run on one part.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub name: RecordName,
    pub record: Row,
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
    pub fn new(day: u8, records: Vec<(RecordName, Row)>, answers: [Option<String>; 2]) -> DayRuns {
        let mut newest: BTreeMap<(String, u8), (RecordName, Row)> = BTreeMap::new();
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
                let row =
                    read_rows(&path)?.pop().ok_or_else(|| Error::Io(format!("{} holds no row", path.display())))?;
                records.push((name, row));
            }
        }
        Ok(DayRuns::new(day, records, ledger_answers(ledger, day)))
    }

    /// The day these are the runs of.
    pub fn day(&self) -> u8 {
        self.day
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
    /// wall time, tokens, cost and whether it was right, and a dash for a
    /// value the row does not hold. Answers appear only when `with_answers`
    /// is true.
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
                "| {} | {} | {} | {} | {} | {} | {} | {} |",
                run.name.rig,
                run.name.part,
                r.mode.as_deref().unwrap_or("-"),
                if run.right { "right" } else { "wrong" },
                cell(r.wall_seconds, |w| format!("{w:.0}")),
                cell(r.tokens_input, |t| t.to_string()),
                cell(r.tokens_output, |t| t.to_string()),
                cell(r.cost_usd, |c| format!("${c:.2}")),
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

    fn record(_rig: &str, wall: f64, answer: Option<&str>) -> Row {
        Row {
            mode: Some("live".into()),
            answer: answer.map(String::from),
            wall_seconds: Some(wall),
            tokens_input: Some(1234),
            tokens_output: Some(567),
            cost_usd: Some(1.5),
        }
    }

    /// A row as the factory's own writer emits it.
    fn factory_row(rig: &str, wall: f64, answer: Option<&str>) -> String {
        let r = factory_core::RunRecord {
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
        };
        format!("{}\n", r.to_jsonl())
    }

    /// A row with keys `RunRecord` does not know, an object, an array and
    /// `null` numbers, as the explainer and the plan check leave them.
    const REAL_ROW: &str = concat!(
        r#"{"answer":"111","build_seconds":null,"category":"parsing","cost_usd":null,"#,
        r#""counters":{"edits":12,"reads":{"files":3,"lines":null}},"day":5,"#,
        r#""failed_examples":[{"name":"ex1","got":"1"},"ex2"],"mode":"rerun","model_seconds":null,"#,
        r#""plan_missing":[],"principle":"divide","rig":"rig-a","tokens_cached":1000,"#,
        r#""tokens_input":18303,"tokens_output":null,"verdict":null,"wall_seconds":6101.5}"#
    );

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
        let walls: Vec<Option<f64>> = d.runs().iter().map(|r| r.record.wall_seconds).collect();
        assert_eq!(walls, [Some(1.0), Some(3.0)]);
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
        let walls: Vec<Option<f64>> = d.runs().iter().map(|r| r.record.wall_seconds).collect();
        assert_eq!(walls, [Some(1.0), Some(2.0), Some(3.0), Some(4.0)]);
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
        rerun.mode = Some("rerun".into());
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
        fs::write(r.join("day-05-part-1-i11-rig-a-r1.jsonl"), factory_row("rig-a", 7.0, Some("111"))).unwrap();
        fs::write(r.join("day-04-part-1-i1-rig-a-r1.jsonl"), factory_row("rig-a", 8.0, Some("111"))).unwrap();
        fs::write(r.join("notes.txt"), "not a record\n").unwrap();
        let d = DayRuns::read(&dir, 5, "accepted 5 1 abc 111\n").unwrap();
        assert_eq!(d.runs().len(), 1);
        assert_eq!(d.runs()[0].record.wall_seconds, Some(7.0));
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
    fn a_row_takes_only_the_fields_publishing_uses() {
        assert_eq!(
            Row::parse(REAL_ROW),
            Ok(Row {
                mode: Some("rerun".into()),
                answer: Some("111".into()),
                wall_seconds: Some(6101.5),
                tokens_input: Some(18303),
                tokens_output: None,
                cost_usd: None,
            })
        );
        let full = Row::parse(factory_row("rig-a", 7.0, Some("111")).trim()).unwrap();
        assert_eq!(full, record("rig-a", 7.0, Some("111")));
        for mode in MODES {
            let line = format!(r#"{{"mode":"{mode}"}}"#);
            assert_eq!(Row::parse(&line).unwrap().mode.as_deref(), Some(*mode), "{line}");
        }
    }

    #[test]
    fn a_null_missing_or_mistyped_value_is_no_value() {
        for line in [
            "{}",
            r#"{"mode":null,"answer":null,"wall_seconds":null,"tokens_input":null,"tokens_output":null,"cost_usd":null}"#,
            r#"{"mode":"later","answer":7,"wall_seconds":"61","tokens_input":-1,"tokens_output":1.5,"cost_usd":{"usd":1}}"#,
            r#"{"mode":["live"],"answer":["111"],"wall_seconds":true,"tokens_input":"12","tokens_output":[1],"cost_usd":"1.50"}"#,
        ] {
            assert_eq!(Row::parse(line), Ok(Row::default()), "{line}");
        }
    }

    #[test]
    fn a_line_that_is_not_a_json_object_does_not_read() {
        for bad in
            ["{not json}", "this is not json", "[]", "[{}]", "42", r#""live""#, "null", "{} {}", r#"{"mode":"live"} x"#]
        {
            assert!(Row::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_missing_value_shows_a_dash_on_both_boards() {
        let d = DayRuns::new(5, vec![(name("rig-a", 1, 1, 1), Row::default())], answers());
        assert!(d.render(false).ends_with("\n| rig-a | 1 | - | wrong | - | - | - | - |\n"), "{}", d.render(false));
        assert!(d.render(true).ends_with("\n| rig-a | 1 | - | wrong | - | - | - | - | - |\n"), "{}", d.render(true));
        let partial = Row { tokens_input: Some(18303), cost_usd: Some(6.201), ..Row::default() };
        let d = DayRuns::new(5, vec![(name("rig-b", 1, 1, 1), partial)], answers());
        assert!(
            d.render(false).ends_with("\n| rig-b | 1 | - | wrong | - | 18303 | - | $6.20 |\n"),
            "{}",
            d.render(false)
        );
    }

    #[test]
    fn a_real_shaped_record_file_reads_and_its_last_row_is_the_run() {
        let dir = tmp("real");
        let first = factory_row("rig-a", 7.0, Some("000"));
        fs::write(dir.join(RECORDS_DIR).join("day-05-part-1-i11-rig-a-r1.jsonl"), format!("{first}\n{REAL_ROW}\n\n"))
            .unwrap();
        let d = DayRuns::read(&dir, 5, "accepted 5 1 abc 111\n").unwrap();
        assert_eq!(d.runs().len(), 1);
        assert_eq!(d.runs()[0].record, Row::parse(REAL_ROW).unwrap());
        assert!(d.runs()[0].right);
    }

    #[test]
    fn a_bad_line_after_a_good_row_fails_naming_the_file_and_line() {
        let dir = tmp("badline");
        let file = dir.join(RECORDS_DIR).join("day-05-part-1-i11-rig-a-r1.jsonl");
        fs::write(&file, format!("{REAL_ROW}\n\nthis is not json\n")).unwrap();
        let e = DayRuns::read(&dir, 5, "").unwrap_err().to_string();
        assert!(e.contains(&format!("{} line 3:", file.display())), "{e}");
    }

    #[test]
    fn a_data_repo_without_records_has_no_runs() {
        let dir = std::env::temp_dir().join(format!("b60-day-{}-none", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        assert!(DayRuns::read(&dir, 5, "").unwrap().runs().is_empty());
    }
}
