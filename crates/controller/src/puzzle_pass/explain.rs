//! The explainer in the puzzle pass (docs/plan.md#explainer, B-39).
//!
//! Once every rig's line on a part has ended, passing or failing, the pass
//! starts one explainer container for the part: Claude Code on Sonnet 5.5
//! with the explainer's own proxy key, the rigs' crates, `PLAN.md` files and
//! run files from their last branches for the part, or from `main` for a rig
//! whose branch the gate merged and deleted, mounted read-only at
//! `/evidence`, and a writable output directory at `/out`. When it ends, the
//! program puts each rig's `DECISION.md` and its own short `README.md` into
//! the rig's crate and the chapter and table of contents into the book, runs
//! the pointer and coverage checks into each rig's record row, and opens and
//! merges a PR of the files into the data repo's `main`.
//!
//! The marker file in `$AF_HOME/state` is written before the container
//! starts, so a restart never starts the explainer twice; a publish that
//! failed after the container ended is tried again on the next pass.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use controller::explainer::{self, LineState};
use controller::usage::{Prices, RunContext, utc_rfc3339};
use controller::github::GhCli;
use controller::{DockerRunner, FailureStep, Github, Limits, PartState, PartThread, plan_failure, plan_part};
use serde_json::{Value, json};

use super::{DATA_REPO, Part, VALIDATED_MARKER, extract, holds, origin_solve_branches, suite_has_cases, write_atomic};
use crate::{NETWORK, PROXY_IN_NETWORK, append, git, log, now, sh};

/// The explainer's wall-clock limit, unless `AF_EXPLAINER_SECONDS` says otherwise.
const EXPLAINER_WALL: Duration = Duration::from_secs(2700);

/// The file in the explainer's work directory naming the rigs it explained.
const RIGS_FILE: &str = "rigs.txt";

/// What the marker file remembers of a part's explainer.
struct Marker {
    work: PathBuf,
    published: bool,
}

impl Marker {
    fn read(path: &Path) -> Option<Marker> {
        let text = fs::read_to_string(path).ok()?;
        let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        Some(Marker {
            work: PathBuf::from(v["work"].as_str().unwrap_or_default()),
            published: v["published"].as_bool().unwrap_or(false),
        })
    }

    fn write(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let v = json!({ "started": now(), "work": self.work.display().to_string(), "published": self.published });
        write_atomic(path, &v.to_string())
    }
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

    /// Starts the part's explainer once every rig's line has ended, once per
    /// part, and publishes what it wrote. A part already explained costs
    /// nothing.
    pub(super) fn explain(&self) -> Result<(), String> {
        let cfg = self.cfg;
        let marker_path = self.explainer_marker();
        if let Some(m) = Marker::read(&marker_path) {
            if m.published || !m.work.join("out").is_dir() {
                return Ok(());
            }
            // The container ended on an earlier pass and its files did not reach main.
            return self.publish(&m.work).and_then(|()| Marker { published: true, ..m }.write(&marker_path));
        }
        if !self.lines_ended()? {
            return Ok(());
        }
        let key = match cfg.key(explainer::KEY_ENV) {
            Ok(k) => k,
            Err(e) => {
                log(cfg, &format!("{}: explainer not started: {e}", self.item()));
                return Ok(());
            }
        };
        let missing = self.explanation_missing_path();
        if !crate::has_budget(cfg, explainer::KEY_ENV) {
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
            return Marker { work, published: true }.write(&marker_path);
        }
        // Recorded before the container starts, so a restart never starts it twice.
        Marker { work: work.clone(), published: false }.write(&marker_path)?;
        let out = work.join("out");
        fs::create_dir_all(&out).map_err(|e| e.to_string())?;
        // The container's user may not be the controller's.
        let _ = fs::set_permissions(&out, fs::Permissions::from_mode(0o777));

        let run_dir = cfg.home.join(format!("records/{}-explain-{ts}", self.slug()));
        fs::create_dir_all(&run_dir).map_err(|e| e.to_string())?;
        let names: Vec<&str> = rigs.iter().map(String::as_str).collect();
        let mut prompt = explainer::prompt_in(&self.book_root(), self.issue.day, self.issue.part, &names);
        prompt.push_str(&explainer::mounts_note());
        fs::write(run_dir.join(controller::runner::PROMPT_FILE), &prompt).map_err(|e| e.to_string())?;
        let name = format!("af-{}-explainer-{ts}", self.slug());
        let argv = explainer::container_command(
            &cfg.puzzle_image,
            &name,
            NETWORK,
            &key,
            PROXY_IN_NETWORK,
            &work.join("evidence"),
            &out,
        );
        let wall = std::env::var("AF_EXPLAINER_SECONDS").ok().and_then(|v| v.parse().ok()).map_or(EXPLAINER_WALL, Duration::from_secs);
        let limits = Limits { wall, token_budget: cfg.validator_tokens };
        log(cfg, &format!("{}: explainer started on {names:?}", self.item()));
        let started = super::epoch_seconds();
        let result = DockerRunner::for_run(&run_dir).run_argv_observed(&argv, &name, &limits, &mut |_| {});
        let ended = super::epoch_seconds().max(started);
        let mut row = match &result {
            Ok(r) => json!({
                "kind": "explainer", "issue": self.number, "day": self.issue.day, "part": self.issue.part,
                "model": explainer::MODEL, "status": format!("{:?}", r.status), "turns": r.counters.turns,
                "tool_calls": r.counters.tool_calls, "tokens": r.counters.tokens, "ended": now(),
            }),
            Err(e) => json!({
                "kind": "explainer", "issue": self.number, "day": self.issue.day, "part": self.issue.part,
                "model": explainer::MODEL, "status": format!("failed: {e}"), "ended": now(),
            }),
        };
        if let (Value::Object(m), Some(Value::Object(full))) = (&mut row, self.explainer_record(&run_dir, started, ended)) {
            m.extend(full);
        }
        append(&cfg.home.join("records/explainer.jsonl"), &row.to_string())?;
        log(cfg, &format!("{}: explainer {}", self.item(), row["status"].as_str().unwrap_or_default()));
        self.publish(&work)?;
        Marker { work, published: true }.write(&marker_path)
    }

    /// The explainer run's full record row (B-46), from its own stream, priced
    /// from `config/litellm.yaml` at the explainer model's prices like any
    /// Claude Code row. A run the config cannot price keeps every other field,
    /// with `cost_usd` null; a stream that cannot be read gives `None`. Both are
    /// logged.
    fn explainer_record(&self, run_dir: &Path, started: f64, ended: f64) -> Option<Value> {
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
            .and_then(|p| explainer::run_row(&p, &ctx, &stream).map_err(|e| e.to_string()));
        let row = match priced {
            Ok(r) => serde_json::to_value(&r).ok()?,
            Err(e) => {
                log(cfg, &format!("{}: explainer run not priced: {e}", self.item()));
                let r = match explainer::unpriced_row(&ctx, &stream) {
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
        let names: Vec<String> = self.rigs.rigs.iter().map(|r| r.name.clone()).collect();
        let suite_dir = self.suite_dir();
        let suite_written = suite_has_cases(&suite_dir) || suite_dir.join(VALIDATED_MARKER).is_file();
        let plan = plan_part(&thread, &names, &state, suite_written);
        if plan.validator {
            return Ok(false);
        }
        let mut reruns = Vec::new();
        if plan.is_empty() && !thread.at_the_gate() {
            let mut next = state.clone();
            next.empty_suite = !suite_has_cases(&suite_dir);
            if let FailureStep::Rerun(r) = plan_failure(&mut next, false) {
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
