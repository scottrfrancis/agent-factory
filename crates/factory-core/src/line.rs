//! A line's files (docs/line-backlogs.md, 2.2 to 2.6; ADR-0021): the backlog of items a line
//! drains, its controls, the runner's own files, its results and each consumer's verdicts, kept
//! under `~/af/lines/<L>/` on dev.
//!
//! ```text
//! control.json          controller  the line's and its rigs' switches, fill mode, the runner's pin
//! backlog.jsonl         controller  append-only log of operations: add, move, remove, reset
//! current.json          runner      the item in progress
//! runs/<id>/            runner      the item's run directory
//! results/<id>.json     runner      one per ended item
//! verdicts/<consumer>/  controller  one file per result that consumer has handled
//! status.json           runner      the line's state for the Control Tower
//! ```
//!
//! Every file has one writer, and the two handles keep it so: [`Controller`] appends to the
//! backlog and writes controls and verdicts, [`Runner`] writes `current.json`, runs, results and
//! status, and both deref to [`LineReader`], which only reads.
//!
//! The backlog is a GoF Command log: each [`Op`] is one line of JSON, and the backlog's order is
//! a [`fold`] over the log. Done-ness is never stored. An item is pending while it has no result
//! file, and a result awaits a consumer while that consumer has no verdict file for it: the
//! backlog query of the medallion-ingest-pipeline pattern.
//!
//! Every write is atomic. A whole file is written to a hidden temporary name in its own
//! directory and renamed into place, and an operation is appended to the log with one `write` of
//! its JSON and a newline. A reader ignores a last log line with no newline, and lists only names
//! `<id>.json` that do not start with a dot, so a temporary file is never a result.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{ErrorKind, Write};
use std::ops::Deref;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::de::{DeserializeOwned, Error as _};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::error::Error;

/// The directory under `$AF_HOME` that holds one directory per line, named by its letter.
pub const LINES_DIR: &str = "lines";

const BACKLOG_FILE: &str = "backlog.jsonl";
const CONTROL_FILE: &str = "control.json";
const CURRENT_FILE: &str = "current.json";
const STATUS_FILE: &str = "status.json";
/// The directory of a line's directory that holds each ended item's result, `results/<id>.json`.
pub const RESULTS_DIR: &str = "results";
/// The directory of a line's directory that holds each item's run directory, `runs/<id>/`.
pub const RUNS_DIR: &str = "runs";
const VERDICTS_DIR: &str = "verdicts";
/// The directory of the items' bundles, `items/<id>/` (2.3).
const ITEMS_DIR: &str = "items";
/// The link to the line's pinned runner, which its systemd unit starts (2.10).
const RUNNER_LINK: &str = "bin/af-line";

/// The settings an item was rendered from (2.2): the factory commit, and the hash of each layer
/// it produced, by layer name.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pin {
    pub commit: String,
    pub layers: BTreeMap<String, String>,
}

/// An item's limits, for the whole item and shared by its nodes (B-78).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limits {
    pub wall_seconds: u64,
    pub tokens: u64,
}

/// One backlog item (2.2), a GoF Command: it carries everything its run needs, so a runner reads
/// no issue, no rig config, no graph and no prompt from a checkout.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    /// The line's letter and a sequence number, such as `G-0007`, never reused.
    pub id: String,
    /// The data repo issue the run answers.
    pub issue: u64,
    pub year: u16,
    pub day: u8,
    pub part: u8,
    /// `live`, `backfill`, `dry-run` or `rerun`, for the record only.
    pub mode: String,
    /// The run number on the issue for this line.
    pub run: u32,
    /// B-66's feedback round.
    pub round: u32,
    /// For a part 2, the id of the part 1 item whose crate it starts from; empty for a part 1.
    pub after: String,
    /// The starting crate: `after`'s crate, `empty` or `main`.
    pub start: String,
    pub pin: Pin,
    pub limits: Limits,
    /// The rendered `{feedback}`, or empty.
    pub feedback: String,
    /// The item's directory of rendered materials.
    pub bundle: PathBuf,
    /// The fill policy, campaign or person that added the item.
    pub added_by: String,
    pub added_at: String,
}

impl Item {
    /// An item `id` that answers `issue` for one part, with the rest at its defaults: mode
    /// `live`, run 1, round 0, no `after`, starting `empty`, and no pin, limits, feedback or bundle.
    pub fn new(id: &str, issue: u64, year: u16, day: u8, part: u8) -> Item {
        Item {
            id: id.to_string(),
            issue,
            year,
            day,
            part,
            mode: "live".into(),
            run: 1,
            round: 0,
            after: String::new(),
            start: "empty".into(),
            pin: Pin::default(),
            limits: Limits::default(),
            feedback: String::new(),
            bundle: PathBuf::new(),
            added_by: String::new(),
            added_at: String::new(),
        }
    }
}

/// Where an add or a move puts an item in the backlog's order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Position {
    Front,
    Back,
    /// Just before another item.
    Before(String),
}

/// One operation on the backlog, a line of `backlog.jsonl` with an `"op"` key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum Op {
    Add { item: Item, position: Position },
    Move { id: String, position: Position },
    /// Takes a pending item out of the backlog.
    Remove { id: String },
    /// Aborts the item in progress, if it is `item` and started before the reset was appended.
    Reset { item: String },
}

/// The backlog's order, folded from its log: the ids of the items added and not removed. An add
/// of an id already in the log is ignored, since an id is never reused, and an add before an id
/// not in the order goes to the back. A move or a remove of an id not in the order, and a move
/// before an id not in the order, change nothing. A reset leaves the order as it is: it ends a
/// run, and the item's result says so.
pub fn fold(ops: &[Op]) -> Vec<String> {
    let mut order: Vec<String> = Vec::new();
    let mut added = BTreeSet::new();
    for op in ops {
        match op {
            Op::Add { item, position } => {
                if added.insert(item.id.as_str()) {
                    let at = index(&order, position).unwrap_or(order.len());
                    order.insert(at, item.id.clone());
                }
            }
            Op::Move { id, position } => {
                let Some(from) = order.iter().position(|x| x == id) else { continue };
                let moved = order.remove(from);
                let at = index(&order, position).unwrap_or(from);
                order.insert(at, moved);
            }
            Op::Remove { id } => order.retain(|x| x != id),
            Op::Reset { .. } => {}
        }
    }
    order
}

/// Where `position` falls in `order`, or `None` for a `Before` an id not in it.
fn index(order: &[String], position: &Position) -> Option<usize> {
    match position {
        Position::Front => Some(0),
        Position::Back => Some(order.len()),
        Position::Before(anchor) => order.iter().position(|x| x == anchor),
    }
}

/// How an item's run ended (2.4), the `"end"` of its result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum End {
    Done,
    Reset,
    Interrupted,
    PinMismatch,
    NoPart1,
    NoPlan,
    NoRoute,
    /// B-74's rule holds: the crate is still handed over and checked.
    Wall,
    BudgetOut,
    /// A B-55 dropout, by its reason, such as `host unavailable`.
    Dropout(String),
}

/// Every end but a dropout, whose text is its reason.
const NAMED_ENDS: [End; 9] =
    [End::Done, End::Reset, End::Interrupted, End::PinMismatch, End::NoPart1, End::NoPlan, End::NoRoute, End::Wall, End::BudgetOut];

impl End {
    /// The end's text in a result: section 2.4's word, or the dropout's reason.
    pub fn as_str(&self) -> &str {
        match self {
            End::Done => "done",
            End::Reset => "reset",
            End::Interrupted => "interrupted",
            End::PinMismatch => "pin mismatch",
            End::NoPart1 => "no part 1",
            End::NoPlan => "no plan",
            End::NoRoute => "no route",
            End::Wall => "wall",
            End::BudgetOut => "budget-out",
            End::Dropout(reason) => reason,
        }
    }
}

impl Serialize for End {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for End {
    /// Section 2.4's word, or else a dropout's reason; an empty text is neither.
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<End, D::Error> {
        let text = String::deserialize(d)?;
        if text.is_empty() {
            return Err(D::Error::custom("an empty end"));
        }
        Ok(NAMED_ENDS.into_iter().find(|e| e.as_str() == text).unwrap_or(End::Dropout(text)))
    }
}

/// An ended item's result, `results/<item>.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LineResult {
    pub item: String,
    pub end: End,
    pub tokens: u64,
    pub seconds: u64,
    pub detail: String,
}

/// The item in progress, `current.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Current {
    pub item: String,
    pub node: String,
    pub started_at: String,
}

/// A line's or a rig's switch.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Switch {
    #[default]
    Run,
    Stop,
}

/// Whether the controller's fill policies add items to the line (2.7).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fill {
    #[default]
    Auto,
    Manual,
}

/// A line's controls, `control.json` (2.5): the line's switch, each rig's by its position (`G1`,
/// `B3`), the fill mode, and the runner version the line is pinned to.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Control {
    pub line: Switch,
    pub rigs: BTreeMap<String, Switch>,
    pub fill: Fill,
    pub pin: Option<String>,
}

impl Control {
    /// Whether the line starts no item: it is stopped, or any of its rigs is, since a seat needs
    /// every position its graph can reach (2.5).
    pub fn stopped(&self) -> bool {
        self.line == Switch::Stop || self.rigs.values().any(|s| *s == Switch::Stop)
    }
}

/// A consumer's verdict file, `verdicts/<consumer>/<item>.json`.
#[derive(Serialize, Deserialize)]
struct VerdictFile {
    item: String,
    verdict: String,
}

/// Reads a line's files and writes none. Each call reads the files again, and a missing file
/// reads as empty, or as the default for `control.json`.
#[derive(Debug, Clone)]
pub struct LineReader {
    dir: PathBuf,
}

impl LineReader {
    /// A reader of the line kept in `dir`, which need not exist yet.
    pub fn open(dir: &Path) -> Result<LineReader, Error> {
        if dir.exists() && !dir.is_dir() {
            return Err(Error::Line(format!("{} is not a directory", dir.display())));
        }
        Ok(LineReader { dir: dir.to_path_buf() })
    }

    /// The line's directory.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The backlog's operations, in the order they were appended. A last line with no newline is
    /// a write not yet whole, and is left out.
    pub fn ops(&self) -> Result<Vec<Op>, Error> {
        let path = self.dir.join(BACKLOG_FILE);
        let Some(bytes) = read(&path)? else { return Ok(Vec::new()) };
        let whole = &bytes[..bytes.iter().rposition(|b| *b == b'\n').map_or(0, |n| n + 1)];
        let text = std::str::from_utf8(whole).map_err(|e| Error::Line(format!("{}: {e}", path.display())))?;
        let lines = text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty());
        lines.map(|(n, l)| serde_json::from_str(l).map_err(|e| Error::Line(format!("{} line {}: {e}", path.display(), n + 1)))).collect()
    }

    /// The backlog's order: the [`fold`] of its operations.
    pub fn order(&self) -> Result<Vec<String>, Error> {
        Ok(fold(&self.ops()?))
    }

    /// The item `id` as the log added it.
    pub fn item(&self, id: &str) -> Result<Option<Item>, Error> {
        Ok(added(&self.ops()?, id))
    }

    /// The items in the backlog's order that have no result.
    pub fn pending(&self) -> Result<Vec<String>, Error> {
        let done = self.done()?;
        Ok(fold(&self.ops()?).into_iter().filter(|id| !done.contains(id)).collect())
    }

    /// The item a runner takes next: the first pending one whose `after` is empty or has a
    /// result, of any end.
    pub fn next(&self) -> Result<Option<Item>, Error> {
        let (ops, done) = (self.ops()?, self.done()?);
        let mut pending = fold(&ops).into_iter().filter(|id| !done.contains(id)).filter_map(|id| added(&ops, &id));
        Ok(pending.find(|item| item.after.is_empty() || done.contains(&item.after)))
    }

    /// The item in progress.
    pub fn current(&self) -> Result<Option<Current>, Error> {
        read_json(&self.dir.join(CURRENT_FILE))
    }

    /// The result of item `id`.
    pub fn result(&self, id: &str) -> Result<Option<LineResult>, Error> {
        read_json(&self.dir.join(RESULTS_DIR).join(json_name(id)?))
    }

    /// The ids of the items with a result, sorted.
    pub fn results(&self) -> Result<Vec<String>, Error> {
        listed(&self.dir.join(RESULTS_DIR))
    }

    /// The verdict `consumer` wrote for item `id`'s result.
    pub fn verdict(&self, consumer: &str, id: &str) -> Result<Option<String>, Error> {
        let path = self.dir.join(VERDICTS_DIR).join(name(consumer)?).join(json_name(id)?);
        Ok(read_json::<VerdictFile>(&path)?.map(|v| v.verdict))
    }

    /// The ids of the results `consumer` has no verdict for, sorted: that consumer's backlog.
    pub fn awaiting(&self, consumer: &str) -> Result<Vec<String>, Error> {
        let handled: BTreeSet<String> = listed(&self.dir.join(VERDICTS_DIR).join(name(consumer)?))?.into_iter().collect();
        Ok(self.results()?.into_iter().filter(|id| !handled.contains(id)).collect())
    }

    /// The line's controls, the default while the controller has written none.
    pub fn control(&self) -> Result<Control, Error> {
        Ok(read_json(&self.dir.join(CONTROL_FILE))?.unwrap_or_default())
    }

    fn done(&self) -> Result<BTreeSet<String>, Error> {
        Ok(self.results()?.into_iter().collect())
    }
}

/// The runner's handle (2.4): it writes only `current.json`, its runs, its results and
/// `status.json`, and reads the rest through [`LineReader`].
#[derive(Debug, Clone)]
pub struct Runner {
    reader: LineReader,
}

impl Runner {
    /// The runner's handle on the line in `dir`. Opening writes nothing.
    pub fn open(dir: &Path) -> Result<Runner, Error> {
        Ok(Runner { reader: LineReader::open(dir)? })
    }

    /// Records the item in progress.
    pub fn set_current(&self, current: &Current) -> Result<(), Error> {
        replace(&self.dir().join(CURRENT_FILE), &to_json(current)?)
    }

    /// Records that no item is in progress.
    pub fn clear_current(&self) -> Result<(), Error> {
        let path = self.dir().join(CURRENT_FILE);
        match fs::remove_file(&path) {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(io(&path, e)),
            _ => Ok(()),
        }
    }

    /// Writes `path`, relative to item `item`'s run directory, `runs/<item>/`.
    pub fn write_run_file(&self, item: &str, path: &str, bytes: &[u8]) -> Result<(), Error> {
        let rel = Path::new(path);
        if path.is_empty() || !rel.components().all(|c| matches!(c, Component::Normal(_))) {
            return Err(Error::Line(format!("{path:?} is not a path inside a run directory")));
        }
        replace(&self.dir().join(RUNS_DIR).join(name(item)?).join(rel), bytes)
    }

    /// Writes an ended item's result, once its run directory is complete.
    pub fn write_result(&self, result: &LineResult) -> Result<(), Error> {
        replace(&self.dir().join(RESULTS_DIR).join(json_name(&result.item)?), &to_json(result)?)
    }

    /// Writes the line's state for the Control Tower.
    pub fn write_status(&self, status: &serde_json::Value) -> Result<(), Error> {
        replace(&self.dir().join(STATUS_FILE), &to_json(status)?)
    }
}

impl Deref for Runner {
    type Target = LineReader;

    fn deref(&self) -> &LineReader {
        &self.reader
    }
}

/// The controller's handle (2.3, 2.5): it appends to the backlog and writes `control.json` and
/// each consumer's verdicts, and reads the rest through [`LineReader`]. The controller is the one
/// writer of these files, even when Scott types the command.
#[derive(Debug, Clone)]
pub struct Controller {
    reader: LineReader,
}

impl Controller {
    /// The controller's handle on the line in `dir`, which it makes if missing.
    pub fn open(dir: &Path) -> Result<Controller, Error> {
        fs::create_dir_all(dir).map_err(|e| io(dir, e))?;
        Ok(Controller { reader: LineReader::open(dir)? })
    }

    /// Appends `op` to the backlog: its JSON and a newline, in one `write`.
    pub fn append(&self, op: &Op) -> Result<(), Error> {
        if let Op::Add { item, .. } = op {
            name(&item.id)?;
        }
        let mut line = serde_json::to_vec(op).map_err(|e| Error::Line(e.to_string()))?;
        line.push(b'\n');
        let path = self.dir().join(BACKLOG_FILE);
        let mut file = fs::OpenOptions::new().create(true).append(true).open(&path).map_err(|e| io(&path, e))?;
        match file.write(&line) {
            Ok(n) if n == line.len() => file.sync_data().map_err(|e| io(&path, e)),
            Ok(n) => Err(Error::Line(format!("{}: wrote {n} of {} bytes", path.display(), line.len()))),
            Err(e) => Err(io(&path, e)),
        }
    }

    /// Writes the line's controls.
    pub fn write_control(&self, control: &Control) -> Result<(), Error> {
        replace(&self.dir().join(CONTROL_FILE), &to_json(control)?)
    }

    /// Records that `consumer` has handled item `id`'s result, with its verdict.
    pub fn write_verdict(&self, consumer: &str, id: &str, verdict: &str) -> Result<(), Error> {
        let path = self.dir().join(VERDICTS_DIR).join(name(consumer)?).join(json_name(id)?);
        replace(&path, &to_json(&VerdictFile { item: id.to_string(), verdict: verdict.to_string() })?)
    }

    /// Writes item `id`'s bundle, `items/<id>/`, whole, before its add is appended (2.3): each of
    /// `files`, by its path relative to the bundle, into a hidden temporary directory beside it,
    /// renamed into place once every file is written, so a reader finds no bundle or all of it. A
    /// bundle already there is an error, since an id is never reused. Returns the bundle's path
    /// relative to the line's directory, as an item's `bundle` names it.
    pub fn write_bundle(&self, id: &str, files: &BTreeMap<String, Vec<u8>>) -> Result<PathBuf, Error> {
        static N: AtomicU64 = AtomicU64::new(0);
        let rel = Path::new(ITEMS_DIR).join(name(id)?);
        let dest = self.dir().join(&rel);
        if let Some(bad) = files.keys().find(|p| p.is_empty() || !Path::new(p).components().all(|c| matches!(c, Component::Normal(_)))) {
            return Err(Error::Line(format!("{bad:?} is not a path inside a bundle")));
        }
        if fs::symlink_metadata(&dest).is_ok() {
            return Err(Error::Line(format!("{} is there already", dest.display())));
        }
        let n = N.fetch_add(1, Ordering::Relaxed);
        let tmp = self.dir().join(ITEMS_DIR).join(format!(".{id}.{}.{n}.tmp", std::process::id()));
        let written = fs::create_dir_all(&tmp)
            .and_then(|()| {
                files.iter().try_for_each(|(path, bytes)| {
                    let path = tmp.join(path);
                    fs::create_dir_all(path.parent().unwrap_or(&tmp))?;
                    let mut f = fs::File::create(&path)?;
                    f.write_all(bytes)?;
                    f.sync_all()
                })
            })
            .and_then(|()| fs::rename(&tmp, &dest));
        if written.is_err() {
            let _ = fs::remove_dir_all(&tmp);
        }
        written.map_err(|e| io(&dest, e))?;
        Ok(rel)
    }

    /// Points the line's runner, `bin/af-line`, at `binary` (2.10): a symbolic link made under a
    /// hidden temporary name and renamed into place, so the link is never missing or half made.
    pub fn link_runner(&self, binary: &Path) -> Result<(), Error> {
        static N: AtomicU64 = AtomicU64::new(0);
        let link = self.dir().join(RUNNER_LINK);
        let Some(dir) = link.parent() else { return Err(Error::Line(format!("{} names no file", link.display()))) };
        let tmp = dir.join(format!(".af-line.{}.{}.tmp", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let made = fs::create_dir_all(dir).and_then(|()| std::os::unix::fs::symlink(binary, &tmp)).and_then(|()| fs::rename(&tmp, &link));
        if made.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        made.map_err(|e| io(&link, e))
    }
}

impl Deref for Controller {
    type Target = LineReader;

    fn deref(&self) -> &LineReader {
        &self.reader
    }
}

/// The item `id` as the first add of it in `ops` carries it.
fn added(ops: &[Op], id: &str) -> Option<Item> {
    ops.iter().find_map(|op| match op {
        Op::Add { item, .. } if item.id == id => Some(item.clone()),
        _ => None,
    })
}

/// `s`, when it can name a file of its own: not empty, no separator, and no leading dot, which
/// marks a temporary file.
fn name(s: &str) -> Result<&str, Error> {
    if s.is_empty() || s.starts_with('.') || s.contains(['/', '\\', '\0']) {
        return Err(Error::Line(format!("{s:?} cannot name a line's file")));
    }
    Ok(s)
}

fn json_name(id: &str) -> Result<String, Error> {
    Ok(format!("{}.json", name(id)?))
}

/// The ids `<id>.json` in `dir`, sorted; a missing directory holds none. A name with a leading
/// dot is a temporary file, and any other name is not a whole write either.
fn listed(dir: &Path) -> Result<Vec<String>, Error> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(io(dir, e)),
    };
    let mut ids = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| io(dir, e))?;
        let file = entry.file_name();
        let Some(id) = file.to_str().filter(|f| !f.starts_with('.')).and_then(|f| f.strip_suffix(".json")) else { continue };
        if !id.is_empty() && entry.file_type().map_err(|e| io(dir, e))?.is_file() {
            ids.push(id.to_string());
        }
    }
    ids.sort();
    Ok(ids)
}

fn read(path: &Path) -> Result<Option<Vec<u8>>, Error> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(io(path, e)),
    }
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, Error> {
    let Some(bytes) = read(path)? else { return Ok(None) };
    serde_json::from_slice(&bytes).map(Some).map_err(|e| Error::Line(format!("{}: {e}", path.display())))
}

fn to_json<T: Serialize>(value: &T) -> Result<Vec<u8>, Error> {
    let mut bytes = serde_json::to_vec_pretty(value).map_err(|e| Error::Line(e.to_string()))?;
    bytes.push(b'\n');
    Ok(bytes)
}

/// Writes `bytes` to `path` whole: to a hidden temporary file in the same directory, made if
/// missing, then renamed into place, so a reader sees the old file or the new one.
fn replace(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    static N: AtomicU64 = AtomicU64::new(0);
    let (Some(dir), Some(file)) = (path.parent(), path.file_name()) else {
        return Err(Error::Line(format!("{} names no file", path.display())));
    };
    let n = N.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!(".{}.{}.{n}.tmp", file.to_string_lossy(), std::process::id()));
    let written = fs::create_dir_all(dir).and_then(|()| {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        fs::rename(&tmp, path)
    });
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written.map_err(|e| io(path, e))
}

fn io(path: &Path, e: std::io::Error) -> Error {
    Error::Line(format!("{}: {e}", path.display()))
}
