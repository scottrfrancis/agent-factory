//! The controls and backlog subcommands (docs/line-backlogs.md 2.5 and 2.7, B-83). Every control
//! is a subcommand of the controller binary, so the controller stays the one writer of `STOP`,
//! `control.json` and `backlog.jsonl` even when Scott types the command: each writes under a line
//! only through the line's controller handle, and touches no file of the runner's.
//!
//! ```text
//! controller stop [REASON] | start
//! controller line <L> stop | start | fill auto | fill manual | reset [ID] | pin SHA
//! controller rig <R> stop | start
//! controller backlog <L> add --issue N [--front | --back | --before ID] [--commit SHA]
//! controller backlog <L> move ID --front | --back | --before ID2
//! controller backlog <L> remove ID | show
//! controller campaign add FILE
//! ```
//!
//! [`Command::parse`] reads the command line and refuses one that does not parse, which the
//! binary exits 2 for; [`Command::run`] checks what it needs before it writes, so a command that
//! fails changes nothing. A subcommand logs nothing, and what it clones of the data repo goes to a
//! temporary directory it removes.

use std::fmt::Display;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use factory_core::PuzzleIssue;
use factory_core::graph::is_position;
use factory_core::line::{Control, Controller, Fill, LINES_DIR, LineReader, Op, Position, Switch};

use crate::fill::{mode_of, next_id, run_of};
use crate::github::{DATA_REPO, GhCli};
use crate::puzzle::read_regular;
use crate::render::{Commit, IssueFacts, RenderRequest, scratch_dir};
use crate::usage::utc_rfc3339;

mod campaign;

/// The words that start a control subcommand.
pub const COMMANDS: [&str; 6] = ["stop", "start", "line", "rig", "backlog", "campaign"];

/// The factory's stop file under `$AF_HOME`: while it exists, no line starts an item.
pub const STOP_FILE: &str = "STOP";

/// What the subcommands take.
pub const USAGE: &str = "usage: controller stop [REASON] | start
       controller line <L> stop | start | fill auto | fill manual | reset [ID] | pin SHA
       controller rig <R> stop | start
       controller backlog <L> add --issue N [--front | --back | --before ID] [--commit SHA]
       controller backlog <L> move ID --front | --back | --before ID2
       controller backlog <L> remove ID | show
       controller campaign add FILE";

/// The event year, a dry run's own aside.
const EVENT_YEAR: u16 = 2026;
/// What a person's add records as its `added_by`.
const ADDED_BY_HAND: &str = "backlog add";

/// A control subcommand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Writes `STOP`, holding the reason.
    Stop(String),
    /// Deletes `STOP`.
    Start,
    Line(char, LineAction),
    /// Sets one rig's switch in its line's controls: the rig, such as `B3`, and the switch.
    Rig(String, Switch),
    Backlog(char, BacklogAction),
    /// Adds an eval campaign's items from its file.
    CampaignAdd(PathBuf),
}

/// What `controller line <L>` does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LineAction {
    Switch(Switch),
    Fill(Fill),
    /// A reset of the item named, or of the item in progress.
    Reset(Option<String>),
    /// Points the line's runner at `$AF_HOME/bin/af-line-<SHA>`.
    Pin(String),
}

/// What `controller backlog <L>` does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BacklogAction {
    Add { issue: u64, position: Position, commit: Option<String> },
    Move { id: String, position: Position },
    Remove(String),
    Show,
}

impl Command {
    /// Reads a subcommand's arguments, the program's name left out. A command line that does not
    /// parse is an error saying so.
    pub fn parse(args: &[String]) -> Result<Command, String> {
        let a: Vec<&str> = args.iter().map(String::as_str).collect();
        let usage = || format!("{} does not parse", a.join(" "));
        let switch = |w: &str| match w {
            "stop" => Some(Switch::Stop),
            "start" => Some(Switch::Run),
            _ => None,
        };
        match a.as_slice() {
            ["stop", reason @ ..] => Ok(Command::Stop(reason.join(" "))),
            ["start"] => Ok(Command::Start),
            ["line", l, rest @ ..] => {
                let line = letter(l).ok_or_else(usage)?;
                let action = match rest {
                    [w @ ("stop" | "start")] => switch(w).map(LineAction::Switch),
                    ["fill", "auto"] => Some(LineAction::Fill(Fill::Auto)),
                    ["fill", "manual"] => Some(LineAction::Fill(Fill::Manual)),
                    ["reset"] => Some(LineAction::Reset(None)),
                    ["reset", id] => item_word(id).map(|id| LineAction::Reset(Some(id))),
                    ["pin", sha] if is_sha(sha) => Some(LineAction::Pin(sha.to_string())),
                    _ => None,
                };
                action.map(|act| Command::Line(line, act)).ok_or_else(usage)
            }
            ["rig", r, w] if r.chars().next().is_some_and(|l| l.is_ascii_uppercase() && is_position(r, l)) => {
                switch(w).map(|s| Command::Rig(r.to_string(), s)).ok_or_else(usage)
            }
            ["backlog", l, rest @ ..] => {
                let line = letter(l).ok_or_else(usage)?;
                let action = match rest {
                    ["add", opts @ ..] => add_options(opts),
                    ["move", id, pos @ ..] => item_word(id).zip(position(pos)).map(|(id, position)| BacklogAction::Move { id, position }),
                    ["remove", id] => item_word(id).map(BacklogAction::Remove),
                    ["show"] => Some(BacklogAction::Show),
                    _ => None,
                };
                action.map(|act| Command::Backlog(line, act)).ok_or_else(usage)
            }
            ["campaign", "add", file] => Ok(Command::CampaignAdd(PathBuf::from(file))),
            _ => Err(usage()),
        }
    }

    /// Runs the subcommand on the factory under `home`, with the factory checkout `checkout` for
    /// what it renders, and returns what it prints on standard output.
    pub fn run(&self, home: &Path, checkout: &Path) -> Result<String, String> {
        match self {
            Command::Stop(reason) => {
                let text = if reason.is_empty() { String::new() } else { format!("{reason}\n") };
                fs::create_dir_all(home).and_then(|()| fs::write(home.join(STOP_FILE), text)).map_err(|e| io(home.join(STOP_FILE), e))?;
                Ok(String::new())
            }
            Command::Start => match fs::remove_file(home.join(STOP_FILE)) {
                Err(e) if e.kind() != ErrorKind::NotFound => Err(io(home.join(STOP_FILE), e)),
                _ => Ok(String::new()),
            },
            Command::Line(l, LineAction::Switch(s)) => control(home, *l, |c| c.line = *s),
            Command::Line(l, LineAction::Fill(f)) => control(home, *l, |c| c.fill = *f),
            Command::Line(l, LineAction::Reset(id)) => reset(home, *l, id.as_deref()),
            Command::Line(l, LineAction::Pin(sha)) => pin(home, *l, sha),
            Command::Rig(rig, s) => {
                let l = rig.chars().next().unwrap_or_default();
                control(home, l, |c| {
                    c.rigs.insert(rig.clone(), *s);
                })
            }
            Command::Backlog(l, BacklogAction::Add { issue, position, commit }) => add(home, checkout, *l, *issue, position, commit.as_deref()),
            Command::Backlog(l, BacklogAction::Move { id, position }) => move_item(home, *l, id, position),
            Command::Backlog(l, BacklogAction::Remove(id)) => remove(home, *l, id),
            Command::Backlog(l, BacklogAction::Show) => show(home, *l),
            Command::CampaignAdd(file) => campaign::add(home, checkout, file),
        }
    }
}

/// A line's letter: one capital letter.
fn letter(w: &str) -> Option<char> {
    let mut chars = w.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_ascii_uppercase() => Some(c),
        _ => None,
    }
}

/// An item's id as an argument: a word that is not an option.
fn item_word(w: &str) -> Option<String> {
    (!w.is_empty() && !w.starts_with('-')).then(|| w.to_string())
}

/// A runner's version: a commit's id or its abbreviation, 4 to 40 lowercase hex digits.
fn is_sha(w: &str) -> bool {
    (4..=40).contains(&w.len()) && w.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Exactly one of `--front`, `--back` and `--before ID`.
fn position(words: &[&str]) -> Option<Position> {
    match words {
        ["--front"] => Some(Position::Front),
        ["--back"] => Some(Position::Back),
        ["--before", id] => item_word(id).map(Position::Before),
        _ => None,
    }
}

/// `add`'s options: `--issue N`, at most one position (the back by default) and at most one
/// `--commit SHA`, in any order.
fn add_options(opts: &[&str]) -> Option<BacklogAction> {
    let (mut issue, mut at, mut commit) = (None, None, None);
    let mut rest = opts;
    while let Some((&word, tail)) = rest.split_first() {
        rest = match (word, tail) {
            ("--issue", [n, more @ ..]) if issue.is_none() => {
                issue = Some(n.parse::<u64>().ok()?);
                more
            }
            ("--commit", [c, more @ ..]) if commit.is_none() => {
                commit = Some(item_word(c)?);
                more
            }
            ("--before", [id, more @ ..]) if at.is_none() => {
                at = Some(Position::Before(item_word(id)?));
                more
            }
            ("--front" | "--back", _) if at.is_none() => {
                at = position(&[word]);
                tail
            }
            _ => return None,
        };
    }
    Some(BacklogAction::Add { issue: issue?, position: at.unwrap_or(Position::Back), commit })
}

fn line_dir(home: &Path, l: char) -> PathBuf {
    home.join(LINES_DIR).join(l.to_string())
}

/// Changes line `l`'s controls with `change`, keeping every other field.
fn control(home: &Path, l: char, change: impl FnOnce(&mut Control)) -> Result<String, String> {
    let line = Controller::open(&line_dir(home, l)).map_err(text)?;
    let mut c = line.control().map_err(text)?;
    change(&mut c);
    line.write_control(&c).map_err(text)?;
    Ok(String::new())
}

/// Appends a reset for `id`, or for the item in progress; with neither, nothing.
fn reset(home: &Path, l: char, id: Option<&str>) -> Result<String, String> {
    let dir = line_dir(home, l);
    let reader = LineReader::open(&dir).map_err(text)?;
    let item = match (id, reader.current().map_err(text)?) {
        (Some(id), _) => id.to_string(),
        (None, Some(c)) if reader.result(&c.item).map_err(text)?.is_none() => c.item,
        (None, _) => return Ok(String::new()),
    };
    Controller::open(&dir).and_then(|line| line.append(&Op::Reset { item })).map_err(text)?;
    Ok(String::new())
}

/// Points line `l`'s runner at the installed `$AF_HOME/bin/af-line-<sha>` and writes the pin.
fn pin(home: &Path, l: char, sha: &str) -> Result<String, String> {
    let binary = std::path::absolute(home.join("bin").join(format!("af-line-{sha}"))).map_err(text)?;
    if !binary.is_file() {
        return Err(format!("{} is not installed", binary.display()));
    }
    let line = Controller::open(&line_dir(home, l)).map_err(text)?;
    line.link_runner(&binary).map_err(text)?;
    let mut c = line.control().map_err(text)?;
    c.pin = Some(sha.to_string());
    line.write_control(&c).map_err(text)?;
    Ok(String::new())
}

/// Renders issue `number` from `commit` (by default `HEAD`) of the checkout and adds it to line
/// `l` at `position`, as run one more than the line's adds for the issue. Prints the item's id.
fn add(home: &Path, checkout: &Path, l: char, number: u64, position: &Position, commit: Option<&str>) -> Result<String, String> {
    let dir = line_dir(home, l);
    let reader = LineReader::open(&dir).map_err(text)?;
    if let Position::Before(anchor) = position {
        in_backlog(&reader, l, anchor)?;
    }
    let commit = Commit::read(checkout, commit.unwrap_or("HEAD"))?;
    let (issue, labels) = read_issue(number)?;
    let input = DataClone::new()?.input(&issue.input)?;
    let mode = mode_of(&labels, issue.dry_run_year().is_some());
    let facts = issue_facts(number, &issue, mode, input, run_of(&reader.ops().map_err(text)?, number));
    let (id, added_at) = (next_id(&reader, l)?, now());
    let req = RenderRequest { checkout, commit: &commit.id, id: &id, facts: &facts, added_by: ADDED_BY_HAND, added_at: &added_at };
    let rendered = commit.render(l, &req)?;
    let line = Controller::open(&dir).map_err(text)?;
    let item = rendered.write(&line)?;
    line.append(&Op::Add { item, position: position.clone() }).map_err(text)?;
    Ok(format!("{id}\n"))
}

/// Moves `id` to `position`; both it and an anchor must be in the backlog.
fn move_item(home: &Path, l: char, id: &str, position: &Position) -> Result<String, String> {
    let dir = line_dir(home, l);
    let reader = LineReader::open(&dir).map_err(text)?;
    in_backlog(&reader, l, id)?;
    if let Position::Before(anchor) = position {
        in_backlog(&reader, l, anchor)?;
    }
    Controller::open(&dir).and_then(|line| line.append(&Op::Move { id: id.to_string(), position: position.clone() })).map_err(text)?;
    Ok(String::new())
}

/// Takes the pending item `id` out of the backlog.
fn remove(home: &Path, l: char, id: &str) -> Result<String, String> {
    let dir = line_dir(home, l);
    let reader = LineReader::open(&dir).map_err(text)?;
    in_backlog(&reader, l, id)?;
    if reader.result(id).map_err(text)?.is_some() {
        return Err(format!("{id} has a result, so it is no longer pending"));
    }
    Controller::open(&dir).and_then(|line| line.append(&Op::Remove { id: id.to_string() })).map_err(text)?;
    Ok(String::new())
}

/// The folded backlog, one line for each item: its id, its state (`pending`, `running`, or
/// `done` and its end), its issue and its part.
fn show(home: &Path, l: char) -> Result<String, String> {
    let reader = LineReader::open(&line_dir(home, l)).map_err(text)?;
    let ops = reader.ops().map_err(text)?;
    let current = reader.current().map_err(text)?.map(|c| c.item);
    let mut out = String::new();
    for id in factory_core::line::fold(&ops) {
        let state = match reader.result(&id).map_err(text)? {
            Some(r) => format!("done {}", r.end.as_str()),
            None if current.as_deref() == Some(id.as_str()) => "running".into(),
            None => "pending".into(),
        };
        let item = ops.iter().find_map(|o| match o {
            Op::Add { item, .. } if item.id == id => Some(item),
            _ => None,
        });
        let what = item.map_or(String::new(), |i| format!("#{} day {} part {} {} run {}", i.issue, i.day, i.part, i.mode, i.run));
        out.push_str(&format!("{id}  {state:<12}  {what}\n"));
    }
    Ok(out)
}

/// An error unless `id` is in the line's backlog.
fn in_backlog(reader: &LineReader, l: char, id: &str) -> Result<(), String> {
    if reader.order().map_err(text)?.iter().any(|x| x == id) {
        Ok(())
    } else {
        Err(format!("{id} is not in line {l}'s backlog"))
    }
}

/// Issue `number` of the data repo as `gh issue view` reads it: the puzzle issue hasami wrote,
/// and its labels.
fn read_issue(number: u64) -> Result<(PuzzleIssue, Vec<String>), String> {
    let v = GhCli::new(DATA_REPO).issue(number).map_err(|e| format!("issue {number}: {e}"))?;
    let s = |x: &serde_json::Value| x.as_str().unwrap_or_default().to_string();
    let (issue, _) = PuzzleIssue::parse_marked(&s(&v["author"]["login"]), &s(&v["body"])).map_err(|e| format!("issue {number}: {e}"))?;
    let labels = v["labels"].as_array().into_iter().flatten().map(|l| s(&l["name"])).collect();
    Ok((issue, labels))
}

/// What an item of `issue` needs of it, as run `run` of `mode` from an empty start with no
/// feedback.
pub(crate) fn issue_facts(number: u64, issue: &PuzzleIssue, mode: &str, input: Vec<u8>, run: u32) -> IssueFacts {
    IssueFacts {
        number,
        year: issue.dry_run_year().unwrap_or(EVENT_YEAR),
        day: issue.day,
        part: issue.part,
        mode: mode.to_string(),
        text: issue.text.clone(),
        input,
        feedback: String::new(),
        run,
        round: 0,
        after: String::new(),
        start: "empty".into(),
    }
}

/// A clone of the data repo at `main` in a temporary directory, removed when it drops, for the
/// inputs, as the pass clones it.
pub(crate) struct DataClone {
    dir: PathBuf,
}

impl DataClone {
    pub(crate) fn new() -> Result<DataClone, String> {
        let clone = DataClone { dir: scratch_dir("data") };
        let url = format!("git@github.com:{DATA_REPO}.git");
        let out = std::process::Command::new("git")
            .args(["clone", "-q", &url, &clone.dir.display().to_string()])
            .stdin(std::process::Stdio::null())
            .output()
            .map_err(|e| format!("git: {e}"))?;
        if !out.status.success() {
            return Err(format!("git clone {url} exited {}: {}", out.status, String::from_utf8_lossy(&out.stderr).trim()));
        }
        Ok(clone)
    }

    /// The input at `rel` in the clone, a regular file.
    pub(crate) fn input(&self, rel: &str) -> Result<Vec<u8>, String> {
        read_regular(&self.dir.join(rel)).map(String::into_bytes)
    }
}

impl Drop for DataClone {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// Now, as an item's `added_at` holds it.
pub(crate) fn now() -> String {
    utc_rfc3339(SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()))
}

fn io(path: PathBuf, e: std::io::Error) -> String {
    format!("{}: {e}", path.display())
}

fn text(e: impl Display) -> String {
    e.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Result<Command, String> {
        Command::parse(&line.split_whitespace().map(String::from).collect::<Vec<_>>())
    }

    #[test]
    fn add_takes_its_options_in_any_order_and_each_once() {
        let add = |issue, position, commit: Option<&str>| {
            Ok(Command::Backlog('D', BacklogAction::Add { issue, position, commit: commit.map(String::from) }))
        };
        assert_eq!(parse("backlog D add --issue 7"), add(7, Position::Back, None));
        assert_eq!(parse("backlog D add --commit abc --before D-0002 --issue 7"), add(7, Position::Before("D-0002".into()), Some("abc")));
        assert_eq!(parse("backlog D add --front --issue 7"), add(7, Position::Front, None));
        for bad in ["backlog D add --issue 7 --issue 8", "backlog D add --issue 7 --commit a --commit b", "backlog D add --issue", "backlog D add --issue 7 --before --front", "backlog D add --issue 7 extra"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_rig_is_its_lines_letter_and_a_number_and_a_pin_is_hex() {
        assert_eq!(parse("rig B12 stop"), Ok(Command::Rig("B12".into(), Switch::Stop)));
        for bad in ["rig B0 stop", "rig B01 stop", "rig BB1 stop", "rig B1x stop", "rig  stop", "line G pin ABC1234", "line G pin abc", "line G pin ../x"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        assert_eq!(parse("line G pin abc1234"), Ok(Command::Line('G', LineAction::Pin("abc1234".into()))));
        assert_eq!(parse("stop the disk is full"), Ok(Command::Stop("the disk is full".into())));
    }
}
