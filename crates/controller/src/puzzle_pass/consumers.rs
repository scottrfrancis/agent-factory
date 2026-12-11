//! The consumers of the lines' results on reruns (B-84; docs/line-backlogs.md 2.8 and 2.12;
//! ADR-0021).
//!
//! A line's runner leaves each ended item's run directory and result under `$AF_HOME/lines/<L>/`,
//! and after the puzzle pass the controller drains every line's results of rerun items; a result
//! of any other mode is left for B-86. Four consumers take a result in turn, each a step with its
//! own verdict directory, `verdicts/<consumer>/<item>.json`, so its backlog is the results it has
//! no verdict for, and a step that waits or fails is taken up where it stopped on a later pass:
//!
//! - [`CHECK`] takes a `done` or `wall` result once its part has a suite, taken as the pass takes
//!   a rerun's ([`Part::read_thread`]): it builds a copy of the crate and runs the binary on the
//!   suite and the input within the bounds from the thread, as the pass's [`Part::inspect`] does,
//!   and its verdict keeps what it found for the steps after it.
//! - [`PUSH`] pushes a checked crate, its run's files and its row to the line's solve branch for
//!   the issue and run, as the pass's [`Part::push`] does.
//! - [`GATE`] comments an answer that passed the suite inside the bounds, on its own, in the
//!   pass's result format ([`Part::comment_lone`]).
//! - [`RECORD`] writes the pass's row for a rerun seat in `records/puzzle.jsonl`, with the item's
//!   fields: a checked result's once its gate is through, any other end's at once. An
//!   `interrupted` item is added again, once, at the front of its line.
//!
//! A result that is not checked gets a verdict from each other consumer that says so. The merge
//! of a line's branch into `main`, once the gate has accepted the part and closed its issue, is the
//! pass's own `to_main`, which takes each rig's last branch for a part, the lines' included.
//!
//! Under a line's directory the consumers write only their verdicts, and a re-add's line of the
//! backlog: the run directory is the runner's. Each result is taken in a work directory under
//! `$AF_HOME/work/`, which holds a copy of its crate and of its node's files as the seat's run
//! directory the pass's functions read, and which is removed once the pass is through with it.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::UNIX_EPOCH;

use controller::fill::{next_id, run_of};
use controller::github::GhCli;
use controller::line_runner::{CRATE_DIR, LAYERS_FILE};
use controller::puzzle::read_regular;
use controller::runner::STREAM_FILE;
use controller::usage::utc_rfc3339;
use controller::{Counters, PartState, RunResult, RunStatus, solve_branch};
use factory_core::Rig;
use factory_core::line::{Controller, End, Item, LINES_DIR, LineResult, Op, Position, RESULTS_DIR, RUNS_DIR};
use serde_json::{Map, Value, json};

use super::{
    Checked, Ctx, DATA_REPO, Lines, Listed, Lone, Part, PassVersions, Seat, clone_data, copy_crate, epoch_seconds, has_crate,
    list_puzzle_issues, lone_path, read_times, set_time, suite_written,
};
use crate::{Config, log, now};

/// The consumers B-84 builds, each named for its verdict directory, in the order they take a result.
const CHECK: &str = "check";
const PUSH: &str = "push";
const GATE: &str = "gate";
const RECORD: &str = "record";
const CONSUMERS: [&str; 4] = [CHECK, PUSH, GATE, RECORD];
/// The mode of the items these consumers take.
const RERUN: &str = "rerun";
/// The `added_by` of an interrupted item added again.
const READDED: &str = "fill:interrupted";
/// The file of a node's run directory that names its rig's settings.
const NODE_FILE: &str = "node.json";

/// A line's ended item that some consumer has not handled.
struct Waiting {
    line: Controller,
    letter: char,
    item: Item,
    result: LineResult,
}

/// Drains every line's results of rerun items through the consumers (module docs), after the
/// puzzle pass. A result whose step fails is logged, holds back no other, and is taken again on
/// the next pass.
pub(super) fn drain(cfg: &Config, rigs: &factory_core::RigConfig, lines: &Lines, versions: &PassVersions) -> Result<(), String> {
    let waiting = waiting(&cfg.home)?;
    if waiting.is_empty() {
        return Ok(());
    }
    let mut issues: BTreeMap<u64, Listed> = BTreeMap::new();
    for listed in list_puzzle_issues("open")?.into_iter().chain(list_puzzle_issues("closed")?) {
        issues.entry(listed.number).or_insert(listed);
    }
    let root = cfg.home.join("work").join(format!("lines-{}", now()));
    let no_remote = AtomicBool::new(false);
    let mut data = None;
    let mut failed = Vec::new();
    for w in &waiting {
        let Some(listed) = issues.get(&w.item.issue) else {
            log(cfg, &format!("line {} {}: puzzle issue #{} is not listed, so its result waits", w.letter, w.item.id, w.item.issue));
            continue;
        };
        let Some(part) = Part::of(cfg, listed, rigs, lines, versions, &no_remote) else { continue };
        let taken = Taken { part: &part, w, root: &root, work: root.join(&w.item.id) };
        if let Err(e) = taken.go(&mut data) {
            log(cfg, &format!("{}: line {} {}: {e}", part.item(), w.letter, w.item.id));
            failed.push(e);
        }
    }
    let _ = fs::remove_dir_all(&root);
    if failed.is_empty() { Ok(()) } else { Err(failed.join("; ")) }
}

/// Every line's ended rerun items that some consumer has not handled, line by line and in the
/// order of their ids.
fn waiting(home: &Path) -> Result<Vec<Waiting>, String> {
    let mut dirs: Vec<(char, PathBuf)> = fs::read_dir(home.join(LINES_DIR))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| {
            let name = e.file_name().to_str()?.to_string();
            let mut chars = name.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) if c.is_ascii_uppercase() => Some((c, e.path())),
                _ => None,
            }
        })
        .collect();
    dirs.sort();
    let mut out = Vec::new();
    for (letter, dir) in dirs {
        let line = Controller::open(&dir).map_err(text)?;
        let mut ids = Vec::new();
        for c in CONSUMERS {
            ids.extend(line.awaiting(c).map_err(text)?);
        }
        if ids.is_empty() {
            continue;
        }
        ids.sort();
        ids.dedup();
        let ops = line.ops().map_err(text)?;
        for id in ids {
            let added = ops.iter().find_map(|o| match o {
                Op::Add { item, .. } if item.id == id => Some(item.clone()),
                _ => None,
            });
            let (Some(item), Some(result)) = (added, line.result(&id).map_err(text)?) else { continue };
            if item.mode == RERUN {
                out.push(Waiting { line: line.clone(), letter, item, result });
            }
        }
    }
    Ok(out)
}

/// One result being taken: its part, and its work directory under the drain's `root`.
struct Taken<'t, 'a> {
    part: &'t Part<'a>,
    w: &'t Waiting,
    root: &'t Path,
    work: PathBuf,
}

impl Taken<'_, '_> {
    fn go(&self, data: &mut Option<(PathBuf, String)>) -> Result<(), String> {
        match self.w.result.end {
            End::Done | End::Wall => self.checked(data),
            _ => self.not_checked(),
        }
    }

    fn verdict(&self, consumer: &str) -> Result<Option<String>, String> {
        self.w.line.verdict(consumer, &self.w.item.id).map_err(text)
    }

    fn write(&self, consumer: &str, verdict: &str) -> Result<(), String> {
        self.w.line.write_verdict(consumer, &self.w.item.id, verdict).map_err(text)
    }

    fn note(&self, msg: &str) {
        log(self.part.cfg, &format!("{}: line {} {} {msg}", self.part.item(), self.w.letter, self.w.item.id));
    }

    /// A `done` or `wall` result, through the four consumers in turn.
    fn checked(&self, data: &mut Option<(PathBuf, String)>) -> Result<(), String> {
        let part = self.part;
        let gh = GhCli::new(DATA_REPO).with_log(part.cfg.home.join("logs/controller.log"));
        let found = self.verdict(CHECK)?.map(|v| serde_json::from_str::<Value>(&v).map_err(|e| format!("its check's verdict: {e}"))).transpose()?;
        if found.is_none() {
            // The check waits for the part's suite, which a rerun takes as the pass does.
            if let Err(e) = part.read_thread(&gh) {
                self.note(&format!("waits for its check: {e}"));
                return Ok(());
            }
            if !suite_written(&part.suite_dir()) {
                self.note("waits for its check: the part has no suite yet");
                return Ok(());
            }
        }
        let ctx = if found.is_none() || self.verdict(PUSH)?.is_none() { Some(self.ctx(data)?) } else { None };
        let base = match &ctx {
            Some(c) => part.branch_base(c, &self.rig()?.name)?.0,
            None => String::new(),
        };
        let times = found.as_ref().and_then(|f| f["times"].as_object().cloned()).unwrap_or_default();
        let seat = self.seat(base, &times)?;
        let run = self.run(&seat.run_dir);

        let found = match (found, &ctx) {
            (Some(f), _) => f,
            (None, Some(ctx)) => {
                let f = match part.inspect(&seat, run.as_ref(), &ctx.input) {
                    Ok((checked, lone)) => json!({
                        "verdict": checked.verdict, "answer": checked.answer, "examples_failed": checked.examples_failed,
                        "lone": lone.map(|l| l.has_cases), "times": read_times(&seat.run_dir),
                    }),
                    Err(e) => json!({ "verdict": format!("check failed: {e}"), "answer": null, "examples_failed": [], "lone": null, "times": {} }),
                };
                self.write(CHECK, &f.to_string())?;
                self.note(&format!("checked: {}", f["verdict"].as_str().unwrap_or_default()));
                f
            }
            (None, None) => return Err("no data repo to check against".into()),
        };
        let verdict = found["verdict"].as_str().unwrap_or_default();
        let answer = found["answer"].as_str();
        let examples_failed: Vec<String> = found["examples_failed"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).collect();
        let lone = found["lone"].as_bool();

        let pushed = match (self.verdict(PUSH)?, &ctx) {
            (Some(v), _) => serde_json::from_str::<Value>(&v).map_err(|e| format!("its push's verdict: {e}"))?,
            (None, Some(ctx)) => {
                let p = if has_crate(&seat.ws) {
                    let (day, n) = (part.issue.day, part.issue.part);
                    let branch = solve_branch(day, n, &seat.rig.name, part.number, seat.run);
                    let (said, path, failed) = match lone {
                        Some(has_cases) => {
                            let (path, pushed, _) = lone_path(has_cases);
                            (pushed.to_string(), Some(path), Vec::new())
                        }
                        None => (verdict.to_string(), None, examples_failed.clone()),
                    };
                    let commit = part.push(&seat, &ctx.data, &branch, answer, run.as_ref(), &said, path, &failed)?;
                    self.note(&format!("pushed {commit} on {branch}"));
                    // A closed part the pass has done with looks for this branch again, to merge it.
                    let mut state = PartState::from_json(&fs::read_to_string(part.state_path()).unwrap_or_default());
                    if state.closed_idle {
                        state.closed_idle = false;
                        part.save(&state)?;
                    }
                    json!({ "branch": branch, "base": seat.base, "commit": commit })
                } else {
                    self.note("left no crate to push");
                    json!({ "commit": null })
                };
                self.write(PUSH, &p.to_string())?;
                p
            }
            (None, None) => return Err("no data repo to push to".into()),
        };
        let commit = pushed["commit"].as_str();

        let gate = match self.verdict(GATE)? {
            Some(v) => v,
            None => {
                let said = match (lone, commit, answer) {
                    (Some(has_cases), Some(commit), Some(answer)) => {
                        let branch = pushed["branch"].as_str().unwrap_or_default().to_string();
                        let lone = Lone { branch, answer: answer.to_string(), has_cases };
                        part.comment_lone(&gh, &seat.rig.name, pushed["base"].as_str().unwrap_or_default(), &lone, commit)?
                    }
                    _ => "not commented".to_string(),
                };
                self.write(GATE, &said)?;
                said
            }
        };

        if self.verdict(RECORD)?.is_none() {
            let commented = lone.filter(|_| commit.is_some()).map(|has_cases| lone_path(has_cases).0);
            let checked = Checked {
                verdict: if commented.is_some() { gate } else { verdict.to_string() },
                answer: answer.map(String::from),
                examples_failed,
                gate_path: commented,
                ..Checked::default()
            };
            self.record(&seat, run.as_ref(), &checked)?;
        }
        Ok(())
    }

    /// Any end but `done` and `wall`: recorded at once, neither checked, pushed nor commented, and
    /// an `interrupted` item added again.
    fn not_checked(&self) -> Result<(), String> {
        let end = self.w.result.end.as_str();
        for c in [CHECK, PUSH, GATE] {
            if self.verdict(c)?.is_none() {
                self.write(c, &format!("not taken: {end}"))?;
            }
        }
        if self.w.result.end == End::Interrupted {
            self.add_again()?;
        }
        if self.verdict(RECORD)?.is_none() {
            let seat = self.seat(String::new(), &Map::new())?;
            let run = self.run(&seat.run_dir);
            self.record(&seat, run.as_ref(), &Checked { verdict: end.to_string(), ..Checked::default() })?;
        }
        Ok(())
    }

    /// The row of the item's run, written once.
    fn record(&self, seat: &Seat, run: Option<&RunResult>, checked: &Checked) -> Result<(), String> {
        self.part.record(seat, run, checked)?;
        self.note(&format!("recorded, ended {}", self.w.result.end.as_str()));
        self.write(RECORD, "recorded")
    }

    /// Adds an interrupted item again at the front of its line, once (2.7): with the line's next
    /// id and the issue's next run, and everything else its own. An item that was itself added
    /// again is not.
    fn add_again(&self) -> Result<(), String> {
        let (line, item) = (&self.w.line, &self.w.item);
        let ops = line.ops().map_err(text)?;
        let again = |o: &Op| matches!(o, Op::Add { item: a, .. } if a.added_by == READDED && a.bundle == item.bundle && a.issue == item.issue);
        if item.added_by == READDED || ops.iter().any(again) {
            return Ok(());
        }
        let id = next_id(line, self.w.letter)?;
        let added_at = utc_rfc3339(epoch_seconds());
        let readded = Item { id: id.clone(), run: run_of(&ops, item.issue), added_by: READDED.into(), added_at, ..item.clone() };
        line.append(&Op::Add { item: readded, position: Position::Front }).map_err(text)?;
        self.note(&format!("was interrupted, and is added again as {id}"));
        Ok(())
    }

    /// The rig of the item's line in `config/rigs.toml`, `rig-<l>`.
    fn rig(&self) -> Result<&Rig, String> {
        let name = format!("rig-{}", self.w.letter.to_ascii_lowercase());
        self.part.rigs.rigs.iter().find(|r| r.name == name).ok_or_else(|| format!("config/rigs.toml holds no {name}"))
    }

    /// The data repo, cloned once for the drain, and the part's context on it: its base and input.
    fn ctx(&self, data: &mut Option<(PathBuf, String)>) -> Result<Ctx, String> {
        let (repo, base) = match data {
            Some(d) => d.clone(),
            None => {
                fs::create_dir_all(self.root).map_err(|e| e.to_string())?;
                data.insert(clone_data(self.root)?).clone()
            }
        };
        let input = read_regular(&repo.join(&self.part.issue.input))?;
        let puzzle = self.work.join("puzzle");
        Ok(Ctx { work: self.work.clone(), records: self.work.clone(), data: repo, base, input, puzzle_text: puzzle.clone(), puzzle, ts: 0 })
    }

    /// The seat of the item's run, as the pass's functions take one: the rig its bundle's node ran,
    /// its crate copied into the work directory's `crate/`, its node's files, the item's layers and
    /// its times into `run/`, and its solve branch based on `base`.
    fn seat(&self, base: String, times: &Map<String, Value>) -> Result<Seat, String> {
        let (dir, item) = (self.w.line.dir(), &self.w.item);
        let configured = self.rig()?;
        let ran = dir.join(RUNS_DIR).join(&item.id);
        let node = first_node(&dir.join(&item.bundle).join("nodes"));
        let spec: Value = node
            .as_ref()
            .and_then(|n| fs::read_to_string(dir.join(&item.bundle).join("nodes").join(n).join(NODE_FILE)).ok())
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        let field = |k: &str, or: &str| spec[k].as_str().unwrap_or(or).to_string();
        let rig = Rig {
            name: configured.name.clone(),
            harness: field("harness", &configured.harness),
            model: field("model", &configured.model),
            provider: field("provider", &configured.provider),
            effort: None,
        };
        let (ws, run_dir) = (self.work.join("crate"), self.work.join("run"));
        let _ = fs::remove_dir_all(&self.work);
        for d in [&ws, &run_dir] {
            fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
        if ran.join(CRATE_DIR).is_dir() {
            copy_crate(&ran.join(CRATE_DIR), &ws)?;
        }
        let files = node.iter().map(|n| ran.join(n)).flat_map(|d| fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()));
        for from in files.chain([ran.join(LAYERS_FILE)]).filter(|p| p.is_file()) {
            let to = run_dir.join(from.file_name().unwrap_or_default());
            fs::copy(&from, &to).map_err(|e| format!("{}: {e}", from.display()))?;
        }
        let result = dir.join(RESULTS_DIR).join(format!("{}.json", item.id));
        let ended = fs::metadata(&result).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok());
        let ended = ended.map_or_else(epoch_seconds, |d| d.as_secs_f64());
        let started = (ended - self.w.result.seconds as f64).max(0.0);
        for (k, v) in [("started_at", started), ("ended_at", ended)].into_iter().chain(times.iter().filter_map(|(k, v)| Some((k.as_str(), v.as_f64()?)))) {
            set_time(&run_dir, k, v)?;
        }
        let class = self.part.lines.equipped.get(&rig.name).map(|e| e.class_name.clone()).unwrap_or_default();
        let limits = self.part.rigs.limits(&rig.name);
        let mut seat = Seat::ended(rig, item.run, ws, run_dir, base, limits, class);
        seat.item = Some(self.fields()?);
        Ok(seat)
    }

    /// The fields the item adds to its row (2.12): its id, when it was queued, the line's pinned
    /// runner as the row is written, the commit it was rendered from, and how it ended.
    fn fields(&self) -> Result<Map<String, Value>, String> {
        let (item, pin) = (&self.w.item, self.w.line.control().map_err(text)?.pin);
        let mut m = Map::new();
        m.insert("item".into(), json!(item.id));
        m.insert("queued_at".into(), json!(item.added_at));
        m.insert("runner_version".into(), json!(pin));
        m.insert("pin".into(), json!(item.pin.commit));
        m.insert("end".into(), json!(self.w.result.end.as_str()));
        Ok(m)
    }

    /// The run as the pass's row reads one: its status from the item's end, and its counters from
    /// its stream; `None` for an end that ran nothing to count.
    fn run(&self, run_dir: &Path) -> Option<RunResult> {
        let status = match self.w.result.end {
            End::Done => RunStatus::Finished,
            End::Wall => RunStatus::WallClock,
            End::BudgetOut => RunStatus::TokenBudget,
            End::Reset | End::Interrupted => RunStatus::Stopped,
            _ => return None,
        };
        let stream = fs::read_to_string(run_dir.join(STREAM_FILE)).unwrap_or_default();
        Some(RunResult { status, counters: Counters::from_stream(&stream) })
    }
}

/// The first of a bundle's nodes, in the order a runner runs them.
fn first_node(nodes: &Path) -> Option<String> {
    let mut ids: Vec<String> = fs::read_dir(nodes)
        .ok()?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| e.file_name().to_str().map(String::from))
        .collect();
    ids.sort();
    ids.into_iter().next()
}

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}
