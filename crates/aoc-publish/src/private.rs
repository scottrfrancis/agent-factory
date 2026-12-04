//! The private side: the night's records and the scoreboard with answers,
//! written to the data repo checkout.

use std::fs;
use std::path::Path;

use factory_core::{RunRecord, Scoreboard};

use crate::{Error, check_day};

/// The answers of the records whose verdict is `accepted`, sorted and
/// without duplicates.
pub fn accepted_answers(records: &[RunRecord]) -> Vec<String> {
    let mut answers: Vec<String> = records
        .iter()
        .filter(|r| r.verdict.as_deref() == Some("accepted"))
        .filter_map(|r| r.answer.clone())
        .filter(|a| !a.is_empty())
        .collect();
    answers.sort();
    answers.dedup();
    answers
}

/// Writes `data_dir/2026/day-NN/records.jsonl` and `scoreboard.md` (with
/// answers). A record that would not read back is refused before anything
/// is written. A file whose contents already match is left alone, so a
/// second run with the same records changes nothing.
pub fn write_private(data_dir: &Path, day: u8, records: &[RunRecord]) -> Result<(), Error> {
    check_day(day)?;
    let mut jsonl = String::new();
    for r in records {
        let line = r.to_jsonl();
        RunRecord::from_jsonl(&line).map_err(Error::Record)?;
        jsonl.push_str(&line);
        jsonl.push('\n');
    }
    let board = Scoreboard::from_records(records).render(true);

    let dir = data_dir.join(format!("2026/day-{day:02}"));
    fs::create_dir_all(&dir).map_err(|e| Error::Io(format!("creating {}: {e}", dir.display())))?;
    write_if_changed(&dir.join("records.jsonl"), &jsonl)?;
    write_if_changed(&dir.join("scoreboard.md"), &board)
}

fn write_if_changed(path: &Path, text: &str) -> Result<(), Error> {
    if fs::read(path).ok().as_deref() == Some(text.as_bytes()) {
        return Ok(());
    }
    fs::write(path, text).map_err(|e| Error::Io(format!("writing {}: {e}", path.display())))
}
