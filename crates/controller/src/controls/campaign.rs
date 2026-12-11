//! `controller campaign add FILE` (docs/line-backlogs.md 2.7, B-83): an eval campaign is a TOML
//! file naming its line, each setting's commit and its items in the order to run.
//!
//! ```toml
//! line = "D"
//! [settings]
//! base = "<commit>"
//! [[items]]
//! day = 5
//! part = 1
//! setting = "base"
//! round = 1
//! issue = 311     # the rerun issue intake opened for the item
//! ```
//!
//! Each item is rendered from its setting's commit as run 1 of a rerun, and a part 2 starts from
//! the crate of the part 1 item of its day, setting and round, which must come earlier in the
//! file. Everything is checked and rendered before anything is written, so a campaign that cannot
//! be added whole changes nothing. Then the bundles are written, the line is set to
//! `fill = manual`, so no fill policy also adds the campaign's rerun issues, and the items are
//! appended at the back in the file's order.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use factory_core::line::{Controller, Fill, LineReader, Op, Position};

use super::{DataClone, issue_facts, letter, line_dir, now, read_issue, text};
use crate::fill::{item_id, next_number};
use crate::render::{Commit, RenderRequest};

/// The mode of every campaign item.
const MODE: &str = "rerun";

/// One item of the file.
struct Entry {
    day: u8,
    part: u8,
    setting: String,
    round: u32,
    issue: u64,
}

/// The campaign file: its line, each setting's commit, and its items in order.
struct Campaign {
    line: char,
    settings: BTreeMap<String, String>,
    items: Vec<Entry>,
}

/// Adds the campaign in `file` to its line, its items rendered from `checkout`, and prints their
/// ids, one to a line.
pub(super) fn add(home: &Path, checkout: &Path, file: &Path) -> Result<String, String> {
    let at = |e: String| format!("{}: {e}", file.display());
    let c = parse(&fs::read_to_string(file).map_err(|e| at(e.to_string()))?).map_err(at)?;
    let afters = part_ones(&c)?;
    let mut commits: BTreeMap<&str, Commit> = BTreeMap::new();
    for e in &c.items {
        if !commits.contains_key(e.setting.as_str()) {
            commits.insert(e.setting.as_str(), Commit::read(checkout, &c.settings[&e.setting])?);
        }
    }
    let mut issues = Vec::new();
    for e in &c.items {
        let (issue, _) = read_issue(e.issue)?;
        if (issue.day, issue.part) != (e.day, e.part) {
            return Err(format!("issue {} is day {} part {}, and its item day {} part {}", e.issue, issue.day, issue.part, e.day, e.part));
        }
        issues.push(issue);
    }
    let data = DataClone::new()?;
    let dir = line_dir(home, c.line);
    let first = next_number(&LineReader::open(&dir).map_err(text)?, c.line)?;
    let ids: Vec<String> = (0..c.items.len()).map(|n| item_id(c.line, first + n as u32)).collect();
    let added_by = format!("campaign:{}", file.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned()));
    let added_at = now();
    let mut rendered = Vec::new();
    for (n, (e, issue)) in c.items.iter().zip(&issues).enumerate() {
        let mut facts = issue_facts(e.issue, issue, MODE, data.input(&issue.input)?, 1);
        facts.round = e.round;
        if let Some(p1) = afters[n] {
            (facts.after, facts.start) = (ids[p1].clone(), "after".into());
        }
        let req = RenderRequest { checkout, commit: &commits[e.setting.as_str()].id, id: &ids[n], facts: &facts, added_by: &added_by, added_at: &added_at };
        rendered.push(commits[e.setting.as_str()].render(c.line, &req)?);
    }
    let line = Controller::open(&dir).map_err(text)?;
    let items = rendered.into_iter().map(|r| r.write(&line)).collect::<Result<Vec<_>, _>>()?;
    let mut control = line.control().map_err(text)?;
    control.fill = Fill::Manual;
    line.write_control(&control).map_err(text)?;
    for item in items {
        line.append(&Op::Add { item, position: Position::Back }).map_err(text)?;
    }
    Ok(ids.iter().map(|id| format!("{id}\n")).collect())
}

/// For each item, the index of the part 1 item a part 2 starts from: the earlier item of the same
/// day, setting and round. A part 2 with none is an error that names its issue.
fn part_ones(c: &Campaign) -> Result<Vec<Option<usize>>, String> {
    let mut out = Vec::new();
    for (n, e) in c.items.iter().enumerate() {
        if e.part == 1 {
            out.push(None);
            continue;
        }
        let same = |p: &Entry| p.part == 1 && (p.day, &p.setting, p.round) == (e.day, &e.setting, e.round);
        let p1 = c.items[..n].iter().rposition(same).ok_or_else(|| {
            format!("the item of issue {} is a part 2 with no part 1 of day {}, setting {}, round {} before it", e.issue, e.day, e.setting, e.round)
        })?;
        out.push(Some(p1));
    }
    Ok(out)
}

/// Reads the file: `line`, a capital letter; `[settings]`, each a commit; and `[[items]]`, each
/// with exactly `day` (1 to 25), `part` (1 or 2), `setting` (one `[settings]` holds), `round` and
/// `issue`. Any other key is an error.
fn parse(text: &str) -> Result<Campaign, String> {
    let t: toml::Table = text.parse().map_err(|e: toml::de::Error| e.message().to_string())?;
    if let Some(k) = t.keys().find(|k| !["line", "settings", "items"].contains(&k.as_str())) {
        return Err(format!("{k} is not a campaign's key"));
    }
    let line = t.get("line").and_then(toml::Value::as_str).and_then(letter).ok_or("line is not a line's letter")?;
    let mut settings = BTreeMap::new();
    for (name, v) in t.get("settings").and_then(toml::Value::as_table).ok_or("[settings] is missing")? {
        let commit = v.as_str().filter(|c| !c.is_empty()).ok_or_else(|| format!("setting {name} names no commit"))?;
        settings.insert(name.clone(), commit.to_string());
    }
    let raw = t.get("items").and_then(toml::Value::as_array).filter(|a| !a.is_empty()).ok_or("[[items]] is missing")?;
    let mut items = Vec::new();
    for (n, v) in raw.iter().enumerate() {
        let item = v.as_table().ok_or_else(|| format!("item {} is not a table", n + 1))?;
        if let Some(k) = item.keys().find(|k| !["day", "part", "setting", "round", "issue"].contains(&k.as_str())) {
            return Err(format!("item {}: {k} is not an item's key", n + 1));
        }
        let whole = |k: &str| item.get(k).and_then(toml::Value::as_integer).ok_or_else(|| format!("item {}: {k} is not a whole number", n + 1));
        let issue = u64::try_from(whole("issue")?).map_err(|_| format!("item {}: issue is not an issue's number", n + 1))?;
        let at = |what: &str| format!("item {} (issue {issue}): {what}", n + 1);
        let day = u8::try_from(whole("day")?).ok().filter(|d| (1..=25).contains(d)).ok_or_else(|| at("day is not 1 to 25"))?;
        let part = u8::try_from(whole("part")?).ok().filter(|p| (1..=2).contains(p)).ok_or_else(|| at("part is not 1 or 2"))?;
        let round = u32::try_from(whole("round")?).map_err(|_| at("round is not a round's number"))?;
        let setting = item.get("setting").and_then(toml::Value::as_str).ok_or_else(|| at("setting is not a name"))?;
        if !settings.contains_key(setting) {
            return Err(at(&format!("setting {setting:?} is not one [settings] holds")));
        }
        items.push(Entry { day, part, setting: setting.to_string(), round, issue });
    }
    Ok(Campaign { line, settings, items })
}
