//! Filling the lines' backlogs from the issue thread (docs/line-backlogs.md 2.7, B-83).
//!
//! An issue's labels give its mode ([`mode_of`]) and, on a rerun, the lines it names
//! ([`rerun_rigs`]), as the puzzle pass reads them. [`fill_issue`] applies the default policy to
//! the lines: a live, backfill or dry-run issue goes to the front of every line with
//! `fill = auto`, behind the live-class items already pending, and preempts a rerun item in
//! progress; a rerun goes to the back of each line it names. The backlog's order is the only
//! priority, so the policy is the one place that sets it. Every write goes through the line's
//! controller handle. On its pass the controller fills the lines a runner drains from their open
//! rerun issues ([`fill_rerun`], B-84); live parts move to the lines with B-86.

use std::collections::BTreeSet;
use std::fmt::Display;
use std::fs;
use std::path::Path;

use factory_core::PuzzleIssue;
use factory_core::graph::line_letter;
use factory_core::line::{Controller, Fill, Item, LINES_DIR, LineReader, Op, Position};

use crate::controls::{DataClone, issue_facts, now};
use crate::line_runner::START_AFTER;
use crate::render::{RenderRequest, render_item};

/// The label intake gives a backfill day's issues (docs/plan.md#intake).
pub const BACKFILL_LABEL: &str = "backfill";
/// The label `aoc-intake rerun DD P` gives a rerun's issue (docs/plan.md#gate).
pub const RERUN_LABEL: &str = "rerun";
/// An item's mode on a rerun, which a live-class item goes ahead of.
const RERUN: &str = "rerun";
/// The factory checkout under `$AF_HOME` whose `HEAD` the pass renders the lines' items from:
/// dev's `~/af/agent-factory`, which a deploy pulls.
pub const CHECKOUT_DIR: &str = "agent-factory";
/// The modes that go to the front of a line and preempt a rerun item in progress.
const LIVE_CLASS: [&str; 3] = ["live", "backfill", "dry-run"];

/// The record's mode for a puzzle issue's rows: `dry-run` for a dry run on a
/// past year's puzzle, `rerun` when the issue carries the `rerun` label,
/// `backfill` when it carries the `backfill` label, else `live`
/// (docs/plan.md#record).
pub fn mode_of(labels: &[String], dry_run: bool) -> &'static str {
    if dry_run {
        "dry-run"
    } else if labels.iter().any(|l| l == RERUN_LABEL) {
        "rerun"
    } else if labels.iter().any(|l| l == BACKFILL_LABEL) {
        "backfill"
    } else {
        "live"
    }
}

/// The rigs a rerun's `rig:<name>` labels limit it to (B-56), in the labels'
/// order, or `None` for an issue that seats every rig: one without the
/// `rerun` label, or a rerun with no `rig:` label.
pub fn rerun_rigs(labels: &[String]) -> Result<Option<Vec<String>>, String> {
    if !labels.iter().any(|l| l == RERUN_LABEL) {
        return Ok(None);
    }
    let rigs = factory_core::thread::rig_labels(labels).map_err(|e| e.to_string())?;
    Ok((!rigs.is_empty()).then_some(rigs))
}

/// An issue as the fill policy sees it: its number, its mode, and the rigs a rerun names
/// (`rig-b`), in order, empty for none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FillIssue {
    pub number: u64,
    pub mode: String,
    pub rigs: Vec<String>,
}

impl FillIssue {
    /// The issue `number` with `labels`, read as the puzzle pass reads them: [`mode_of`], and the
    /// rigs of [`rerun_rigs`] on a rerun only. An invalid `rig:` label is an error.
    pub fn from_labels(number: u64, labels: &[String], dry_run: bool) -> Result<FillIssue, String> {
        let mode = mode_of(labels, dry_run);
        let rigs = rerun_rigs(labels)?.filter(|_| mode == RERUN).unwrap_or_default();
        Ok(FillIssue { number, mode: mode.to_string(), rigs })
    }
}

/// Applies the default policy of 2.7 for `issue` to the lines `<home>/lines/<L>/`, one for each
/// letter of `lines`, and returns the ids of the items it added, re-adds included, in the order
/// added. `render(line, id, run)` makes a line's item; the policy sets its `added_by` to
/// `fill:<mode>` and its `added_at` to `now`.
///
/// A line with `fill = manual`, or whose log already adds the issue (an item Scott removed
/// included), gets nothing. A live-class issue goes to every other line, a stopped one included,
/// before the first pending rerun item, or at the back; when the line runs a rerun item that has
/// no result, the live item preempts it ([`preempt`]). A rerun goes to the back of each line it
/// names, or of every line when it names none, and resets nothing. A failed render adds nothing
/// to its line, and ends the fill with its error.
pub fn fill_issue(
    home: &Path,
    issue: &FillIssue,
    lines: &[char],
    now: &str,
    render: &mut dyn FnMut(char, &str, u32) -> Result<Item, String>,
) -> Result<Vec<String>, String> {
    let live = LIVE_CLASS.contains(&issue.mode.as_str());
    if !live && issue.mode != RERUN {
        return Err(format!("issue {}: mode {:?} is not live, backfill, dry-run or rerun", issue.number, issue.mode));
    }
    let named: BTreeSet<char> = issue.rigs.iter().filter_map(|r| line_letter(r)).collect();
    let mut added = Vec::new();
    for &letter in lines {
        let dir = home.join(LINES_DIR).join(letter.to_string());
        let reader = LineReader::open(&dir).map_err(text)?;
        let ops = reader.ops().map_err(text)?;
        let takes = live || named.is_empty() || named.contains(&letter);
        if !takes || reader.control().map_err(text)?.fill == Fill::Manual || run_of(&ops, issue.number) > 1 {
            continue;
        }
        let id = next_id(&reader, letter)?;
        let mut item = render(letter, &id, run_of(&ops, issue.number))?;
        item.added_by = format!("fill:{}", issue.mode);
        item.added_at = now.to_string();
        let position = if live { first_pending_rerun(&reader)?.map_or(Position::Back, Position::Before) } else { Position::Back };
        let line = Controller::open(&dir).map_err(text)?;
        let id = item.id.clone();
        line.append(&Op::Add { item, position }).map_err(text)?;
        added.push(id.clone());
        if live && let Some(again) = preempt(&line, letter, &id, now)? {
            added.push(again);
        }
    }
    Ok(added)
}

/// The pass's fill of `lines`, the lines a runner drains, from the open puzzle issue `number`
/// with `labels` (B-84): on a rerun, [`fill_issue`]'s policy, each item rendered with
/// [`render_item`] from `HEAD` of `<home>/agent-factory` as run [`run_of`] of the issue, with no
/// feedback. A part 1 starts empty. A part 2 starts `after` the line's newest item for the same
/// day's part 1 ([`newest_part1`]), or with an empty `after`, which its runner ends `no part 1`.
/// Any other mode adds nothing. The data repo is cloned for the input only when a line takes the
/// issue. Returns the ids added.
pub fn fill_rerun(home: &Path, number: u64, issue: &PuzzleIssue, labels: &[String], lines: &[char]) -> Result<Vec<String>, String> {
    let fill = FillIssue::from_labels(number, labels, issue.dry_run_year().is_some())?;
    if fill.mode != RERUN || lines.is_empty() {
        return Ok(Vec::new());
    }
    let checkout = home.join(CHECKOUT_DIR);
    let at = now();
    let mut data: Option<DataClone> = None;
    fill_issue(home, &fill, lines, &at, &mut |letter, id, run| {
        let dir = home.join(LINES_DIR).join(letter.to_string());
        let clone = match data.take() {
            Some(d) => d,
            None => DataClone::new()?,
        };
        let input = clone.input(&issue.input);
        data = Some(clone);
        let mut facts = issue_facts(number, issue, RERUN, input?, run);
        if issue.part == 2 {
            let ops = LineReader::open(&dir).and_then(|l| l.ops()).map_err(text)?;
            facts.after = newest_part1(&ops, facts.year, issue.day).unwrap_or_default();
            facts.start = START_AFTER.into();
        }
        let req = RenderRequest { checkout: &checkout, commit: "HEAD", id, facts: &facts, added_by: "", added_at: &at };
        render_item(&Controller::open(&dir).map_err(text)?, &req)
    })
}

/// The newest item for `year`'s `day`, part 1, in a line's log `ops`: the last one it adds.
pub fn newest_part1(ops: &[Op], year: u16, day: u8) -> Option<String> {
    ops.iter().rev().find_map(|o| match o {
        Op::Add { item, .. } if (item.year, item.day, item.part) == (year, day, 1) => Some(item.id.clone()),
        _ => None,
    })
}

/// A live item's arrival on a line running a rerun item that has no result (2.7): appends a
/// reset for that item, and re-adds it as a copy with a new id and `run` one higher, `added_by`
/// `fill:reset`, before the first pending item behind the live item `live` other than the
/// aborted one, or at the back. Returns the re-add's id; `None` when the line runs nothing, runs
/// a live-class item, or runs an item already ended.
fn preempt(line: &Controller, letter: char, live: &str, now: &str) -> Result<Option<String>, String> {
    let Some(current) = line.current().map_err(text)? else { return Ok(None) };
    let Some(aborted) = line.item(&current.item).map_err(text)? else { return Ok(None) };
    if aborted.mode != RERUN || line.result(&aborted.id).map_err(text)?.is_some() {
        return Ok(None);
    }
    line.append(&Op::Reset { item: aborted.id.clone() }).map_err(text)?;
    let pending = line.pending().map_err(text)?;
    let behind = pending.iter().skip_while(|id| *id != live).skip(1).find(|id| **id != aborted.id).cloned();
    let id = next_id(line, letter)?;
    let again = Item { id: id.clone(), run: aborted.run + 1, added_by: "fill:reset".into(), added_at: now.to_string(), ..aborted };
    line.append(&Op::Add { item: again, position: behind.map_or(Position::Back, Position::Before) }).map_err(text)?;
    Ok(Some(id))
}

/// The first pending item of the line whose mode is `rerun`, which a live-class item goes before.
fn first_pending_rerun(line: &LineReader) -> Result<Option<String>, String> {
    let ops = line.ops().map_err(text)?;
    let rerun = |id: &String| ops.iter().any(|o| matches!(o, Op::Add { item, .. } if item.id == *id && item.mode == RERUN));
    Ok(line.pending().map_err(text)?.into_iter().find(rerun))
}

/// The run number of a line's next item for `issue`: one more than the log's adds for it, every
/// add counted, removed or not.
pub fn run_of(ops: &[Op], issue: u64) -> u32 {
    let adds = ops.iter().filter(|o| matches!(o, Op::Add { item, .. } if item.issue == issue)).count();
    u32::try_from(adds).map_or(u32::MAX, |n| n.saturating_add(1))
}

/// The number of line `letter`'s next item: one more than the highest the log has added, every
/// add counted, removed or not, or that names a bundle under `items/`, so an id is never reused,
/// not even one whose add was never appended.
pub fn next_number(line: &LineReader, letter: char) -> Result<u32, String> {
    let number = |id: &str| id.strip_prefix(letter)?.strip_prefix('-').filter(|d| d.bytes().all(|b| b.is_ascii_digit()))?.parse::<u32>().ok();
    let logged = line.ops().map_err(text)?.into_iter().filter_map(|o| match o {
        Op::Add { item, .. } => number(&item.id),
        _ => None,
    });
    let bundles = fs::read_dir(line.dir().join("items")).into_iter().flatten().flatten();
    let rendered = bundles.filter_map(|e| e.file_name().to_str().and_then(number));
    Ok(logged.chain(rendered).max().unwrap_or(0) + 1)
}

/// The id of line `letter`'s next item, `<L>-<NNNN>` ([`next_number`]).
pub fn next_id(line: &LineReader, letter: char) -> Result<String, String> {
    Ok(item_id(letter, next_number(line, letter)?))
}

/// Item `n` of line `letter`: `G-0007`.
pub fn item_id(letter: char, n: u32) -> String {
    format!("{letter}-{n:04}")
}

fn text(e: impl Display) -> String {
    e.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_number_counts_every_add_and_every_bundle_and_nothing_else() {
        let dir = std::env::temp_dir().join(format!("fill-next-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let line = Controller::open(&dir).unwrap();
        assert_eq!(next_id(&line, 'D').unwrap(), "D-0001");
        line.append(&Op::Add { item: Item::new("D-0004", 1, 2026, 5, 1), position: Position::Back }).unwrap();
        line.append(&Op::Remove { id: "D-0004".into() }).unwrap();
        assert_eq!(next_id(&line, 'D').unwrap(), "D-0005", "a removed add still counts");
        for other in ["items/D-0009", "items/.D-0012.1.0.tmp", "items/G-0020", "items/D-x"] {
            fs::create_dir_all(dir.join(other)).unwrap();
        }
        assert_eq!(next_id(&line, 'D').unwrap(), "D-0010", "a bundle with no add counts; a temporary one and another line's do not");
    }

    #[test]
    fn a_part_2_starts_after_the_last_part_1_item_the_log_adds_for_its_day() {
        let add = |id: &str, day, part| Op::Add { item: Item::new(id, 7, 2026, day, part), position: Position::Front };
        let ops = [add("G-0001", 5, 1), add("G-0002", 5, 1), add("G-0003", 6, 1), add("G-0004", 5, 2), Op::Remove { id: "G-0002".into() }];
        assert_eq!(newest_part1(&ops, 2026, 5).as_deref(), Some("G-0002"), "the last add, wherever it sits in the order");
        assert_eq!(newest_part1(&ops, 2026, 6).as_deref(), Some("G-0003"));
        assert_eq!(newest_part1(&ops, 2025, 5), None, "another year's day");
        assert_eq!(newest_part1(&ops, 2026, 7), None);
    }

    #[test]
    fn the_run_counts_the_adds_for_the_issue() {
        let add = |issue| Op::Add { item: Item::new("D-0001", issue, 2026, 5, 1), position: Position::Back };
        assert_eq!(run_of(&[], 7), 1);
        assert_eq!(run_of(&[add(7), add(8), Op::Remove { id: "D-0001".into() }, add(7)], 7), 3);
    }
}
