//! The explainer in the puzzle pass (docs/plan.md#explainer, B-39, B-51).
//!
//! Once every rig's line on a part has ended, passing or failing, the pass
//! starts one explainer container for the part: Claude Code on the model of
//! the explainer role's class, in its class's image, with the role's own proxy
//! key and within the role's limits (B-88), the rigs' crates,
//! `PLAN.md` files and run files from their last branches for the part, or
//! from `main` for a rig whose branch the gate merged and deleted, mounted
//! read-only at `/evidence`, a writable output directory at `/out`, and the
//! prompt read-only at `/prompt.md`. The container runs detached (B-51), so
//! the pass goes on to the next issue, and only one runs at a time, since a
//! day's two parts share its chapter. Each later pass looks at it
//! ([`controller::detached::look`]): it is stopped past its role's wall limit
//! or token budget, and once it has ended its log is saved as the run's
//! `stream.jsonl`, its row is written with the container's own times, and it
//! is removed. Then the program puts each rig's `DECISION.md` and its own
//! short `README.md` into the rig's crate and the chapter and table of
//! contents into the book, runs the pointer and coverage checks into each
//! rig's record row, and opens and merges a PR of the files into the data
//! repo's `main`. The closed pass, and a pass with `STOP` set, advance a
//! started explainer the same way and start none. A role whose class is
//! missing, or runs a harness other than Claude Code, starts no container,
//! and the pass logs why.
//!
//! The marker file in `$AF_HOME/state` names the container and is written
//! before it starts, so a restart never starts the explainer twice and finds
//! the container by its name; a publish that failed after the container ended
//! is tried again on the next pass.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use controller::detached::{Detached, DockerDetached, Look, look};
use controller::explainer::{self, LineState};
use controller::runner::{PROMPT_FILE, STDERR_FILE, STREAM_FILE};
use controller::usage::{Prices, RunContext, utc_rfc3339};
use controller::github::GhCli;
use controller::equipment::{EXPLAINER, Equipped};
use controller::{Counters, FailureStep, Github, Limits, PartState, PartThread, Quorum, RunStatus, plan_failure_limited};
use serde_json::{Value, json};

use super::{DATA_REPO, Part, alone_to_the_gate, extract, holds, origin_solve_branches, suite_has_cases, write_atomic};
use crate::{NETWORK, PROXY_IN_NETWORK, append, git, log, now, sh};

/// The file in the explainer's work directory naming the rigs it explained.
const RIGS_FILE: &str = "rigs.txt";

/// What the marker file remembers of a part's explainer.
#[derive(Debug, Clone, Default, PartialEq)]
struct Marker {
    work: PathBuf,
    /// The detached container's name; empty in a marker from before B-51,
    /// whose container the pass waited for.
    name: String,
    /// The run directory: the prompt, and the log once the container ends.
    run_dir: PathBuf,
    /// When the pass started the container, in seconds since the epoch.
    started: f64,
    /// The limit a pass stopped the container at, `WallClock` or `TokenBudget`.
    stopped: Option<String>,
    /// The container's row is written and the container removed: only the
    /// publish is left.
    collected: bool,
    published: bool,
}

impl Marker {
    fn read(path: &Path) -> Option<Marker> {
        let text = fs::read_to_string(path).ok()?;
        let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        let name = v["name"].as_str().unwrap_or_default().to_string();
        Some(Marker {
            work: PathBuf::from(v["work"].as_str().unwrap_or_default()),
            run_dir: PathBuf::from(v["run_dir"].as_str().unwrap_or_default()),
            started: v["started"].as_f64().unwrap_or_default(),
            stopped: v["stopped"].as_str().map(String::from),
            // A marker from before B-51 has no container left to look at.
            collected: v["collected"].as_bool().unwrap_or(name.is_empty()),
            name,
            published: v["published"].as_bool().unwrap_or(false),
        })
    }

    fn write(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let v = json!({
            "work": self.work.display().to_string(), "name": self.name, "run_dir": self.run_dir.display().to_string(),
            "started": self.started, "stopped": self.stopped, "collected": self.collected, "published": self.published,
        });
        write_atomic(path, &v.to_string())
    }

    /// The marker of a part no rig left a crate for: nothing to explain, so
    /// published at once.
    fn nothing() -> Marker {
        Marker { published: true, ..Marker::default() }
    }

    /// The marker of a container that starts now.
    fn start_now(work: PathBuf, name: String, run_dir: PathBuf) -> Marker {
        Marker { work, name, run_dir, started: super::epoch_seconds(), ..Marker::default() }
    }

    /// The marker once a pass has stopped the container at `status`.
    fn stopped_at(self, status: &RunStatus) -> Marker {
        Marker { stopped: Some(format!("{status:?}")), ..self }
    }

    fn collected(self) -> Marker {
        Marker { collected: true, ..self }
    }

    fn published(self) -> Marker {
        Marker { published: true, ..self }
    }

    /// The run's status for its row: the limit this pass stopped the container
    /// at, else the one an earlier pass stopped it at, else `Finished`.
    fn status(&self, stopped_now: Option<RunStatus>) -> String {
        stopped_now
            .map(|s| format!("{s:?}"))
            .or_else(|| self.stopped.clone())
            .unwrap_or_else(|| format!("{:?}", RunStatus::Finished))
    }
}

/// What a pass does with a part's explainer.
#[derive(Debug, PartialEq)]
enum Next {
    Nothing,
    /// The container ended on an earlier pass and its files did not reach `main`.
    Publish(Marker),
    /// The container started on an earlier pass and is not collected yet.
    Advance(Marker),
    Start,
}

impl Next {
    /// From the part's marker, if it has one, and whether the pass may start
    /// a run: only a pass that may start one starts an explainer.
    fn of(marker: Option<Marker>, may_start: bool) -> Next {
        match marker {
            Some(m) if m.published => Next::Nothing,
            Some(m) if m.collected => {
                if m.work.join("out").is_dir() { Next::Publish(m) } else { Next::Nothing }
            }
            Some(m) => Next::Advance(m),
            None if may_start => Next::Start,
            None => Next::Nothing,
        }
    }
}

/// Every part's explainer marker in `home/state`, with its file's name.
fn named_markers(home: &Path) -> Vec<(String, Marker)> {
    fs::read_dir(home.join("state"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some((e.file_name().to_str()?.to_string(), e.path())))
        .filter(|(n, _)| n.starts_with("explainer-") && n.ends_with(".json"))
        .filter_map(|(n, p)| Some((n, Marker::read(&p)?)))
        .collect()
}

/// Every part's explainer marker in `home/state`.
fn markers(home: &Path) -> Vec<Marker> {
    named_markers(home).into_iter().map(|(_, m)| m).collect()
}

/// The part's item a marker's file names, `explainer-day-05-part-1-i12.json` naming
/// `day-05-part-1`, if the name holds a valid one.
fn marker_item(file: &str) -> Option<String> {
    let slug = file.strip_prefix("explainer-")?.strip_suffix(".json")?;
    let (item, _) = slug.rsplit_once("-i")?;
    factory_core::status::is_part_item(item).then(|| item.to_string())
}

/// A marker whose container runs: started, and not yet collected.
fn is_running(m: &Marker) -> bool {
    !m.collected && !m.published
}

/// Does a part's explainer container run: started, and not yet collected?
fn explainer_running(home: &Path) -> bool {
    markers(home).iter().any(is_running)
}

/// The item of the part whose explainer container runs, for the Control Tower's
/// `af_run_active` (B-53).
pub(crate) fn running_explainer(home: &Path) -> Option<String> {
    named_markers(home).into_iter().filter(|(_, m)| is_running(m)).find_map(|(n, _)| marker_item(&n))
}

/// Has a part's explainer started without its files reaching `main` yet?
pub(super) fn explainer_pending(home: &Path) -> bool {
    markers(home).iter().any(|m| !m.published)
}

impl Part<'_> {
    fn explainer_marker(&self) -> PathBuf {
        self.cfg.home.join("state").join(format!("explainer-{}.json", self.slug()))
    }

    /// The state file that says the part's explanation is missing while the
    /// explainer's key is spent.
    fn explanation_missing_path(&self) -> PathBuf {
        self.cfg.home.join("state").join(format!("explanation-missing-{}.json", self.slug()))
    }

    /// `2026`, or `dryrun/YYYY` for a dry run: where the part's crates and book sit.
    fn book_root(&self) -> String {
        match self.issue.dry_run_year() {
            Some(y) => format!("dryrun/{y}"),
            None => "2026".into(),
        }
    }

    /// Advances the part's explainer: looks at its running container,
    /// collects one that has ended and publishes what it wrote. When
    /// `may_start`, it starts the container, once per part, once every rig's
    /// line has ended and no other explainer runs. A part already explained
    /// costs nothing.
    pub(super) fn explain(&self, may_start: bool) -> Result<(), String> {
        // A rerun limited to named rigs starts no explainer, so it has none to advance (B-56).
        if self.named.is_some() {
            return Ok(());
        }
        let path = self.explainer_marker();
        match Next::of(Marker::read(&path), may_start) {
            Next::Nothing => Ok(()),
            Next::Publish(m) => {
                self.publish(&m.work)?;
                m.published().write(&path)
            }
            Next::Advance(m) => self.advance_explainer(m, &path),
            Next::Start => self.start_explainer(&path),
        }
    }

    /// Starts the part's explainer detached, once every rig's line has ended
    /// and no other explainer runs.
    fn start_explainer(&self, marker_path: &Path) -> Result<(), String> {
        let cfg = self.cfg;
        // A part whose lines end while another explainer runs starts its own on a later pass.
        if explainer_running(&cfg.home) || !self.lines_ended()? {
            return Ok(());
        }
        let key_name = self.rigs.key(EXPLAINER);
        let started = self.lines.explainer.clone().and_then(|e| cfg.key(&key_name).map(|k| (e, k)));
        let (ex, key) = match started {
            Ok(ek) => ek,
            Err(e) => {
                log(cfg, &format!("{}: explainer not started: {e}", self.item()));
                return Ok(());
            }
        };
        let missing = self.explanation_missing_path();
        if !self.has_budget(EXPLAINER) {
            // With the explainer out, the explanation is recorded as missing, and it runs on a
            // later pass once the key has budget again (B-41).
            log(cfg, &format!("{}: explainer not started, {}: the explanation is missing", self.item(), controller::budget::BUDGET_OUT));
            if !missing.is_file() {
                let row = json!({
                    "kind": "explainer", "issue": self.number, "day": self.issue.day, "part": self.issue.part,
                    "status": controller::budget::BUDGET_OUT, "explanation": "missing", "ended": now(),
                });
                write_atomic(&missing, &row.to_string())?;
                append(&cfg.home.join("records/explainer.jsonl"), &row.to_string())?;
            }
            return Ok(());
        }
        let _ = fs::remove_file(&missing);
        let ts = now();
        let work = cfg.home.join(format!("work/{}-explain-{ts}", self.slug()));
        let _ = fs::remove_dir_all(&work);
        fs::create_dir_all(&work).map_err(|e| e.to_string())?;
        let rigs = self.gather_evidence(&work)?;
        if rigs.is_empty() {
            log(cfg, &format!("{}: no rig left a crate; nothing to explain", self.item()));
            return Marker::nothing().write(marker_path);
        }
        let out = work.join("out");
        fs::create_dir_all(&out).map_err(|e| e.to_string())?;
        // The container's user may not be the controller's.
        let _ = fs::set_permissions(&out, fs::Permissions::from_mode(0o777));

        let run_dir = cfg.home.join(format!("records/{}-explain-{ts}", self.slug()));
        fs::create_dir_all(&run_dir).map_err(|e| e.to_string())?;
        let names: Vec<&str> = rigs.iter().map(String::as_str).collect();
        let mut prompt = explainer::prompt_in(&self.book_root(), self.issue.day, self.issue.part, &names);
        prompt.push_str(&explainer::mounts_note());
        let prompt_path = run_dir.join(PROMPT_FILE);
        fs::write(&prompt_path, &prompt).map_err(|e| e.to_string())?;
        let _ = fs::set_permissions(&prompt_path, fs::Permissions::from_mode(0o644));
        let name = format!("af-{}-explainer-{ts}", self.slug());
        let argv = explainer::container_command(
            &ex.rig.model,
            &ex.class.image,
            &name,
            NETWORK,
            &key,
            PROXY_IN_NETWORK,
            &work.join("evidence"),
            &out,
            &prompt_path,
        );
        // Recorded before the container starts, so a restart never starts it twice and finds it
        // by its name. A container that did not start is found gone on the next pass.
        Marker::start_now(work, name.clone(), run_dir).write(marker_path)?;
        DockerDetached.start(&argv).map_err(|e| format!("explainer {name}: {e}"))?;
        log(cfg, &format!("{}: explainer started on {names:?}, detached as {name}", self.item()));
        Ok(())
    }

    /// Looks at the part's running explainer: stops it past its limits, and
    /// once it has ended writes its row from its log, removes it and
    /// publishes what it wrote. One gone with no log is recorded failed with
    /// its explanation missing, and marked published, so no pass waits on it.
    fn advance_explainer(&self, m: Marker, marker_path: &Path) -> Result<(), String> {
        let cfg = self.cfg;
        let ex = self.lines.explainer.as_ref().map_err(|e| format!("explainer {} not advanced: {e}", m.name))?;
        let limits = Limits::of(&self.rigs.limits(EXPLAINER));
        let mut row = json!({
            "kind": "explainer", "issue": self.number, "day": self.issue.day, "part": self.issue.part,
            "class": ex.class_name, "model": ex.rig.model, "ended": now(),
        });
        let (logs, started, finished, stopped) = match look(&DockerDetached, &m.name, &limits, m.started, super::epoch_seconds()) {
            Look::Running => return Ok(()),
            Look::Stopping(status) => {
                log(cfg, &format!("{}: explainer {} stopped at {status:?}", self.item(), m.name));
                return m.stopped_at(&status).write(marker_path);
            }
            Look::Gone => {
                row["status"] = json!("failed: the container is gone with no log");
                row["explanation"] = json!("missing");
                append(&cfg.home.join("records/explainer.jsonl"), &row.to_string())?;
                log(cfg, &format!("{}: explainer {} is gone with no log: the explanation is missing", self.item(), m.name));
                return m.published().write(marker_path);
            }
            Look::Ended { logs, started, finished, stopped } => (logs, started, finished, stopped),
        };
        let status = m.status(stopped);
        fs::write(m.run_dir.join(STREAM_FILE), &logs.stdout).map_err(|e| format!("{}: {e}", m.run_dir.display()))?;
        let _ = fs::write(m.run_dir.join(STDERR_FILE), &logs.stderr);
        let counters = Counters::from_stream(&logs.stdout);
        row["status"] = json!(status);
        row["turns"] = json!(counters.turns);
        row["tool_calls"] = json!(counters.tool_calls);
        row["tokens"] = json!(counters.tokens);
        // The container's own times, or the controller's when the daemon reports none.
        let started = started.unwrap_or(m.started);
        let ended = finished.unwrap_or_else(super::epoch_seconds).max(started);
        if let (Value::Object(r), Some(Value::Object(full))) = (&mut row, self.explainer_record(ex, &m.run_dir, started, ended)) {
            r.extend(full);
        }
        append(&cfg.home.join("records/explainer.jsonl"), &row.to_string())?;
        log(cfg, &format!("{}: explainer {status}", self.item()));
        let m = m.collected();
        m.write(marker_path)?;
        DockerDetached.remove(&m.name);
        self.publish(&m.work)?;
        m.published().write(marker_path)
    }

    /// The explainer run's full record row (B-46), from its own stream, priced
    /// from `config/litellm.yaml` at the explainer model's prices like any
    /// Claude Code row, with its role's class (B-88). A run the config cannot
    /// price keeps every other field, with `cost_usd` null; a stream that cannot
    /// be read gives `None`. Both are logged.
    fn explainer_record(&self, ex: &Equipped, run_dir: &Path, started: f64, ended: f64) -> Option<Value> {
        let cfg = self.cfg;
        let stream = fs::read_to_string(run_dir.join(controller::runner::STREAM_FILE)).unwrap_or_default();
        let ctx = RunContext {
            harness_version: String::new(),
            controller_version: controller::VERSION.into(),
            language: "rust".into(),
            issue_kind: "puzzle".into(),
            issue_id: format!("{DATA_REPO}#{}", self.number),
            role: explainer::RIG.into(),
            started_at: utc_rfc3339(started),
            ended_at: utc_rfc3339(ended),
            mode: self.mode.into(),
        };
        let priced = super::config_text(cfg, "litellm.yaml")
            .ok_or_else(|| "no config/litellm.yaml".to_string())
            .and_then(|t| Prices::from_litellm_yaml(&t).map_err(|e| e.to_string()))
            .and_then(|p| explainer::run_row(&ex.rig, &p, &ctx, &stream).map_err(|e| e.to_string()));
        let mut row = match priced {
            Ok(r) => serde_json::to_value(&r).ok()?,
            Err(e) => {
                log(cfg, &format!("{}: explainer run not priced: {e}", self.item()));
                let r = match explainer::unpriced_row(&ex.rig, &ctx, &stream) {
                    Ok(r) => r,
                    Err(e) => {
                        log(cfg, &format!("{}: explainer stream not counted: {e}", self.item()));
                        return None;
                    }
                };
                let mut v = serde_json::to_value(&r).ok()?;
                v["cost_usd"] = Value::Null;
                v
            }
        };
        row["class"] = json!(ex.class_name);
        Some(row)
    }

    /// Has every rig's line on the part ended? A line runs while its rig has
    /// not run yet, has a run to start, or would rerun on its failing cases;
    /// the validator about to revise the suite holds every line open.
    fn lines_ended(&self) -> Result<bool, String> {
        let gh = GhCli::new(DATA_REPO).with_log(self.cfg.home.join("logs/controller.log"));
        let comments = gh.comments(self.number).map_err(|e| e.to_string())?;
        let thread = PartThread::read(self.issue.part, &comments);
        let state = PartState::from_json(&fs::read_to_string(self.state_path()).unwrap_or_default());
        let names = self.seated();
        let suite_dir = self.suite_dir();
        let plan = self.plan(&thread, &state);
        if plan.validator {
            return Ok(false);
        }
        let mut reruns = Vec::new();
        if plan.is_empty() && !thread.at_the_gate() {
            let mut next = state.clone();
            next.empty_suite = !suite_has_cases(&suite_dir);
            let runs = |rig: &str| self.rigs.limits(rig).runs;
            if let FailureStep::Rerun(r) = plan_failure_limited(&mut next, alone_to_the_gate(self.mode), &Quorum::AnyTwo, &runs) {
                reruns = r.into_iter().map(|r| r.rig).collect();
            }
        }
        let lines: Vec<LineState> = names
            .iter()
            .map(|n| {
                let s = state.rigs.get(n).cloned().unwrap_or_default();
                // A `budget-out` seat starts nothing more on the part, so its line has ended.
                let running = s.runs == 0 || plan.solvers.iter().any(|p| &p.rig == n) || reruns.contains(n);
                if running && !s.budget_out {
                    LineState::Running
                } else if s.answer.is_some() && s.failed.is_empty() {
                    LineState::Passed
                } else {
                    LineState::Failed
                }
            })
            .collect();
        Ok(explainer::due(&lines, false))
    }

    /// Lays out the evidence as the data repo is, in `work/evidence`: each
    /// rig's crate from its last branch for the part, with that run's files
    /// and record, and the book and any decision record already on `main`. A
    /// rig with no branch for the part's issue whose run record for it is on
    /// `main` is taken from `main`, at its highest run. Returns the rigs that
    /// left a crate, and names them in `work/rigs.txt`.
    fn gather_evidence(&self, work: &Path) -> Result<Vec<String>, String> {
        let (day, part) = (self.issue.day, self.issue.part);
        let clone = work.join("data");
        sh("git", &["clone", "-q", &format!("git@github.com:{DATA_REPO}.git"), &clone.display().to_string()], None)?;
        let evidence = work.join("evidence");
        fs::create_dir_all(&evidence).map_err(|e| e.to_string())?;
        let all = origin_solve_branches(&clone)?;
        let records = git(&clone, &["ls-tree", "-r", "--name-only", "origin/main", "--", controller::RECORDS_DIR])?;
        let records: Vec<&str> = records.lines().collect();
        let mut rigs = Vec::new();
        for rig in &self.rigs.rigs {
            let dir = self.crate_dir(&rig.name);
            let holding: Vec<&str> = all
                .iter()
                .map(String::as_str)
                .filter(|b| controller::solve_branch_run(b, day, part, &rig.name).is_some_and(|(i, _)| i == self.number))
                .filter(|b| holds(&clone, &format!("origin/{b}"), &dir))
                .collect();
            // The rig's last branch for the issue, or else `main` at its last
            // run record for the issue when `main` holds its crate: the gate
            // merged the submitted rig's branch into `main` and deleted it (B-49).
            let found = match controller::last_branch(&holding, day, part, &rig.name, Some(self.number)) {
                Some(branch) => controller::solve_branch_run(&branch, day, part, &rig.name)
                    .map(|(_, run)| (format!("origin/{branch}"), run)),
                None => controller::last_record(&records, day, part, &rig.name, Some(self.number))
                    .filter(|_| holds(&clone, "origin/main", &dir))
                    .map(|(_, run)| ("origin/main".to_string(), run)),
            };
            let Some((rev, run)) = found else { continue };
            extract(&clone, &rev, &dir, &evidence)?;
            let run_id = format!("{}-{}-r{run}", self.slug(), rig.name);
            for p in [format!("2026/runs/{run_id}"), format!("2026/records/{run_id}.jsonl")] {
                if git_has(&clone, &rev, &p) {
                    extract(&clone, &rev, &p, &evidence)?;
                }
            }
            // An earlier part's decision record, which this part's extends.
            let record = format!("{dir}/{}", explainer::DECISION_FILE);
            if !evidence.join(&record).exists() && git_has(&clone, "origin/main", &record) {
                extract(&clone, "origin/main", &record, &evidence)?;
            }
            rigs.push(rig.name.clone());
        }
        let book = format!("{}/book", self.book_root());
        if holds(&clone, "origin/main", &book) {
            extract(&clone, "origin/main", &book, &evidence)?;
        }
        let _ = fs::remove_dir_all(&clone);
        fs::write(work.join(RIGS_FILE), rigs.join("\n")).map_err(|e| e.to_string())?;
        Ok(rigs)
    }

    /// Puts what the explainer wrote beside the evidence, with each crate's
    /// `README.md` and the table of contents, runs both checks into each
    /// rig's record row, and merges a PR of the files into `main`.
    fn publish(&self, work: &Path) -> Result<(), String> {
        let cfg = self.cfg;
        let (day, part) = (self.issue.day, self.issue.part);
        let rigs: Vec<String> =
            fs::read_to_string(work.join(RIGS_FILE)).unwrap_or_default().lines().filter(|l| !l.is_empty()).map(String::from).collect();
        let (evidence, out) = (work.join("evidence"), work.join("out"));
        let root = self.book_root();
        let chapter_rel = format!("{root}/book/day-{day:02}.md");
        let toc_rel = format!("{root}/book/README.md");
        let mut paths = Vec::new();

        let mut records = Vec::new();
        let mut rig_records: Vec<(String, String)> = Vec::new();
        for rig in &rigs {
            let dir = self.crate_dir(rig);
            let record_rel = format!("{dir}/{}", explainer::DECISION_FILE);
            if let Some(text) = read_out(&out, &record_rel) {
                write_file(&evidence, &record_rel, &text)?;
                paths.push(record_rel.clone());
                rig_records.push((rig.clone(), text.clone()));
                records.push(text);
            }
            let readme_rel = format!("{dir}/README.md");
            write_file(&evidence, &readme_rel, &explainer::crate_readme(rig, day))?;
            paths.push(readme_rel);
        }
        if let Some(chapter) = read_out(&out, &chapter_rel) {
            // The rigs' plan checks side by side, from the decision records.
            let pairs: Vec<(&str, &str)> = rig_records.iter().map(|(r, d)| (r.as_str(), d.as_str())).collect();
            let chapter = explainer::with_plan_check_table(&chapter, part, &pairs);
            write_file(&evidence, &chapter_rel, &chapter)?;
            paths.push(chapter_rel.clone());
            let base = read_out(&out, &toc_rel)
                .or_else(|| fs::read_to_string(evidence.join(&toc_rel)).ok())
                .unwrap_or_else(|| "# The book\n".into());
            let refs: Vec<&str> = records.iter().map(String::as_str).collect();
            let cats = explainer::categories(&refs);
            let cats: Vec<&str> = cats.iter().map(String::as_str).collect();
            let toc = explainer::add_to_toc(&base, day, &explainer::chapter_title(&chapter, day), &cats);
            write_file(&evidence, &toc_rel, &toc)?;
            paths.push(toc_rel.clone());
        }

        // The checks run on the evidence with the explainer's files in place.
        let (parent, year) = explainer::split_root(&root).ok_or(format!("{root} names no year"))?;
        let check_root = if parent.is_empty() { evidence.clone() } else { evidence.join(parent) };
        let mut fields = Vec::new();
        for rig in &rigs {
            let pointers = explainer::check_pointers(&check_root, year, day, &[rig.as_str()]);
            let coverage = explainer::check_coverage(&check_root, year, day, part, &[rig.as_str()]);
            for p in pointers.iter().chain(&coverage) {
                log(cfg, &format!("{}: explainer check: {p}", self.item()));
            }
            let record = fs::read_to_string(evidence.join(self.crate_dir(rig)).join(explainer::DECISION_FILE)).unwrap_or_default();
            let mut row = explainer::row_fields(&record, part, pointers.is_empty(), coverage.is_empty());
            row.extend(explainer::plan_check_fields(&record));
            fields.push((rig.clone(), row));
        }
        self.write_row_fields(&fields)?;

        if paths.is_empty() {
            return Ok(());
        }
        self.merge_explanation(work, &evidence, &paths)
    }

    /// Sets each rig's fields on its last solver row of the part in
    /// `records/puzzle.jsonl`.
    fn write_row_fields(&self, fields: &[(String, serde_json::Map<String, Value>)]) -> Result<(), String> {
        let path = self.cfg.home.join("records/puzzle.jsonl");
        let Ok(text) = fs::read_to_string(&path) else { return Ok(()) };
        let mut rows: Vec<Result<Value, String>> =
            text.lines().filter(|l| !l.trim().is_empty()).map(|l| serde_json::from_str(l).map_err(|_| l.to_string())).collect();
        let mut changed = false;
        for (rig, f) in fields {
            let last = rows.iter().rposition(|r| {
                r.as_ref().is_ok_and(|r| {
                    r["kind"] == "puzzle"
                        && r["issue"] == self.number
                        && r["part"] == self.issue.part
                        && r["role"] == "solver"
                        && r["rig"] == rig.as_str()
                })
            });
            if let Some(Ok(Value::Object(m))) = last.map(|i| &mut rows[i]) {
                m.extend(f.clone());
                changed = true;
            }
        }
        if !changed {
            return Ok(());
        }
        let mut out = String::new();
        for r in rows {
            out.push_str(&match r {
                Ok(v) => v.to_string(),
                Err(line) => line,
            });
            out.push('\n');
        }
        write_atomic(&path, &out)
    }

    /// Commits `paths` from the evidence on an `explain/` branch from `main`,
    /// pushes it and merges its PR.
    fn merge_explanation(&self, work: &Path, evidence: &Path, paths: &[String]) -> Result<(), String> {
        let (day, part) = (self.issue.day, self.issue.part);
        let clone = work.join("publish");
        let _ = fs::remove_dir_all(&clone);
        sh("git", &["clone", "-q", &format!("git@github.com:{DATA_REPO}.git"), &clone.display().to_string()], None)?;
        let branch = format!("explain/{}", self.slug());
        git(&clone, &["checkout", "-q", "-B", &branch, "origin/main"])?;
        for p in paths {
            let text = fs::read_to_string(evidence.join(p)).map_err(|e| format!("{p}: {e}"))?;
            write_file(&clone, p, &text)?;
        }
        let mut add = vec!["add", "--"];
        add.extend(paths.iter().map(String::as_str));
        git(&clone, &add)?;
        let result = if super::git_ok(&clone, &["diff", "--cached", "--quiet"]) {
            log(self.cfg, &format!("{}: the explanation is on main already", self.item()));
            Ok(())
        } else {
            git(&clone, &["commit", "-q", "-m", &format!("docs(day-{day:02}): explain part {part}")])?;
            git(&clone, &["push", "-q", "origin", &format!("+{branch}:refs/heads/{branch}")])?;
            let title = format!("docs(day-{day:02}): part {part}, the decision records and the chapter");
            let body = format!(
                "The explainer's files for day {day} part {part} (issue #{}): each rig's decision record and crate README, the day's chapter and the table of contents.",
                self.number
            );
            self.merge_pr_titled(&branch, &title, &body)
        };
        let _ = fs::remove_dir_all(&clone);
        result
    }
}

/// A file the explainer wrote under `out`, if it is a regular file.
fn read_out(out: &Path, rel: &str) -> Option<String> {
    let p = out.join(rel);
    fs::symlink_metadata(&p).ok().filter(|m| m.file_type().is_file())?;
    fs::read_to_string(p).ok()
}

fn write_file(root: &Path, rel: &str, text: &str) -> Result<(), String> {
    let p = root.join(rel);
    if let Some(d) = p.parent() {
        fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    fs::write(&p, text).map_err(|e| format!("{}: {e}", p.display()))
}

/// Does `rev` hold `path`, a file or a directory?
fn git_has(clone: &Path, rev: &str, path: &str) -> bool {
    git(clone, &["ls-tree", "-r", "--name-only", rev, "--", path]).is_ok_and(|t| !t.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("explain-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("state")).unwrap();
        d
    }

    fn running(name: &str) -> Marker {
        Marker { work: "/w".into(), name: name.into(), run_dir: "/r".into(), started: 1_796_000_000.5, ..Marker::default() }
    }

    #[test]
    fn a_marker_reads_back_as_written() {
        let path = tmp("roundtrip").join("state/explainer-a.json");
        for m in [running("af-x"), Marker { stopped: Some("WallClock".into()), collected: true, published: true, ..running("af-y") }] {
            m.write(&path).unwrap();
            assert_eq!(Marker::read(&path), Some(m));
        }
    }

    #[test]
    fn a_marker_from_before_b51_names_no_container_and_has_only_its_publish_left() {
        let path = tmp("legacy").join("state/explainer-a.json");
        fs::write(&path, r#"{"started":1796000000,"work":"/w","published":false}"#).unwrap();
        assert_eq!(Marker::read(&path), Some(Marker { work: "/w".into(), started: 1_796_000_000.0, collected: true, ..Marker::default() }));
    }

    #[test]
    fn only_a_started_uncollected_explainer_runs_and_only_an_unpublished_one_is_pending() {
        let home = tmp("scan");
        assert!(!explainer_running(&home) && !explainer_pending(&home));
        // Neither the missing explanation's state file nor the part's state is a marker.
        fs::write(home.join("state/explanation-missing-day-05-part-1-i12.json"), r#"{"name":"x"}"#).unwrap();
        fs::write(home.join("state/puzzle-day-05-part-1-i12.json"), "{}").unwrap();
        assert!(!explainer_running(&home) && !explainer_pending(&home));
        let path = home.join("state/explainer-day-05-part-1-i12.json");
        running("af-x").write(&path).unwrap();
        assert!(explainer_running(&home) && explainer_pending(&home));
        Marker { collected: true, ..running("af-x") }.write(&path).unwrap();
        assert!(!explainer_running(&home) && explainer_pending(&home));
        Marker { collected: true, published: true, ..running("af-x") }.write(&path).unwrap();
        assert!(!explainer_running(&home) && !explainer_pending(&home));
        // A container gone with no log is published without being collected.
        Marker { published: true, ..running("af-x") }.write(&path).unwrap();
        assert!(!explainer_running(&home) && !explainer_pending(&home));
    }

    #[test]
    fn the_running_explainer_is_named_by_its_parts_item() {
        let home = tmp("item");
        assert_eq!(running_explainer(&home), None);
        Marker { collected: true, ..running("af-x") }.write(&home.join("state/explainer-day-04-part-2-i9.json")).unwrap();
        assert_eq!(running_explainer(&home), None, "a collected explainer no longer runs");
        running("af-y").write(&home.join("state/explainer-day-05-part-1-i12.json")).unwrap();
        assert_eq!(running_explainer(&home).as_deref(), Some("day-05-part-1"));
    }

    #[test]
    fn a_marker_names_a_part_only_through_a_valid_slug() {
        assert_eq!(marker_item("explainer-day-05-part-1-i12.json").as_deref(), Some("day-05-part-1"));
        assert_eq!(marker_item("explainer-day-25-part-2-i3.json").as_deref(), Some("day-25-part-2"));
        for bad in ["explainer-day-05-part-1.json", "explainer-day-26-part-1-i1.json", "day-05-part-1-i12.json", "explainer-day-05-part-1-i12.txt"] {
            assert_eq!(marker_item(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_pass_starts_an_explainer_only_for_a_part_with_no_marker_and_only_when_it_may_start() {
        assert_eq!(Next::of(None, true), Next::Start);
        assert_eq!(Next::of(None, false), Next::Nothing);
    }

    #[test]
    fn a_started_explainer_is_advanced_whether_or_not_the_pass_may_start() {
        for may_start in [true, false] {
            assert_eq!(Next::of(Some(running("af-x")), may_start), Next::Advance(running("af-x")));
        }
    }

    #[test]
    fn a_collected_explainer_is_published_once_its_output_exists_and_a_published_one_is_left_alone() {
        let work = tmp("next");
        let m = Marker { work: work.clone(), ..running("af-x") }.collected();
        assert_eq!(Next::of(Some(m.clone()), true), Next::Nothing, "no output directory, nothing to publish");
        fs::create_dir_all(work.join("out")).unwrap();
        assert_eq!(Next::of(Some(m.clone()), false), Next::Publish(m.clone()), "a publish that failed is tried again");
        assert_eq!(Next::of(Some(m.published()), true), Next::Nothing);
        assert_eq!(Next::of(Some(running("af-x").published()), true), Next::Nothing, "a container gone with no log");
        assert_eq!(Next::of(Some(Marker::nothing()), true), Next::Nothing, "a part no rig left a crate for");
    }

    #[test]
    fn a_started_marker_names_its_container_and_when_it_started() {
        let before = super::super::epoch_seconds();
        let m = Marker::start_now("/w".into(), "af-x".into(), "/r".into());
        assert!(m.started >= before && m.started <= super::super::epoch_seconds(), "{m:?}");
        assert_eq!(m, Marker { started: m.started, ..running("af-x") });
    }

    #[test]
    fn the_row_records_the_limit_a_container_was_stopped_at_on_this_pass_or_an_earlier_one() {
        assert_eq!(running("af-x").status(None), "Finished");
        assert_eq!(running("af-x").status(Some(RunStatus::TokenBudget)), "TokenBudget");
        let earlier = running("af-x").stopped_at(&RunStatus::WallClock);
        assert_eq!(earlier.stopped.as_deref(), Some("WallClock"));
        assert_eq!(earlier.status(None), "WallClock");
        assert_eq!(earlier.status(Some(RunStatus::TokenBudget)), "TokenBudget");
    }
}
