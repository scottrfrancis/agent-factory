//! The puzzle pass: the data repo's open `puzzle` issues from hasami, each
//! part run by the validator and every rig in `config/rigs.toml`.
//!
//! For each part the pass reads the thread (Scott's results, hasami's
//! verdicts), turns the rejections into `bounds.toml`, and asks
//! [`plan_part`] which runs to start. It starts them as fresh one-shot rig
//! containers in parallel, each with its own proxy key and nothing else from
//! the controller's environment. The validator's pairs become the suite. Each
//! solver's crate is built in the toolchain container, and its binary runs on
//! every case and on the real input only through the acceptance runner's
//! container. An answer that passes the whole suite and the bounds is pushed
//! with its record to a `solve/` branch of the data repo and commented. A
//! result already on the issue is never commented again.
//!
//! Each solver's last answer and the cases its binary failed, with what it
//! printed, go into the part's state file. On a later pass with nothing to
//! start and no answer at the gate, [`plan_failure`] decides from them: rigs
//! that agree on a failing answer send their failing cases to the validator,
//! whose revised suite is applied to their last binaries without a solver
//! run; rigs that differ, or whose shared answer fails the revised suite
//! too, rerun on their own code with their own failing cases; and a part
//! with no run left is commented stuck once.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use acceptance::Suite;
use controller::github::GhCli;
use controller::{
    DockerRunner, FailedCase, FailureStep, Github, Limits, PartState, PartThread, Posted, REAL_CASE, RecheckCase,
    RigRerun, RunResult, RunSpec, RunStatus, Runner, SolverPlan, may_start_run, plan_failure, plan_part, post_result_with_retry,
    post_stuck, puzzle_result, recheck_prompt, rerun_feedback, run_suite_with_failures, solve_branch,
};
use factory_core::{PuzzleIssue, Rig, RigConfig};
use serde_json::{Value, json};

use crate::{Config, DockerCargo, NETWORK, PROXY_IN_NETWORK, VALIDATOR_MODEL, append, git, log, now, sh};

pub const DATA_REPO: &str = "scottrfrancis/agent-factory-data";
const PUZZLE_LABEL: &str = "puzzle";
/// The label intake gives a backfill day's issues (docs/plan.md#intake).
const BACKFILL_LABEL: &str = "backfill";
/// A solution's time limit on one case, and its memory.
const SOLUTION_LIMIT: Duration = Duration::from_secs(60);
const SOLUTION_MEMORY_MB: u64 = 4096;
/// The most a suite file may hold.
const SUITE_FILE_CAP: u64 = 1024 * 1024;

/// The task contract, written to each solver workspace's `CLAUDE.md` and
/// `AGENTS.md` so the static context matches across harnesses
/// (docs/plan.md#task-contract).
const CONTRACT: &str = "# Task contract

- Read `/puzzle/puzzle.md`. Your puzzle input is `/puzzle/input.txt`.
- Write tests from the puzzle's examples and make them pass with `cargo test`.
- Write the solution in Rust, as a binary that reads `input.txt` from its working directory and prints the answer, and nothing else, on standard output.
- Keep your work in a cargo workspace in `/work`; a shared library goes in its `common` crate. Build exactly one binary.
- Stay inside the workspace, using the pinned toolchain offline and only the crates already vendored in the image (`itertools`, `regex`, `rustc-hash`).
- Stop when the tests pass and `cargo run --release` prints an answer.
";

const VALIDATOR_CONTRACT: &str = "# Validator contract

- Read `/puzzle/puzzle.md`.
- Write the part's acceptance suite to `suite/` in this workspace: one pair of files per test, `NN.input` holding the input and `NN.expected` holding exactly what the solution must print, numbered `01`, `02` and on.
- The puzzle's examples come first, then the cases you can infer from the text.
- Write no solution code and no other files.
";

/// One open puzzle issue, as `gh issue list` prints it.
struct Listed {
    number: u64,
    author: String,
    body: String,
    labels: Vec<String>,
}

fn list_puzzle_issues() -> Result<Vec<Listed>, String> {
    let text = sh(
        "gh",
        &["issue", "list", "--repo", DATA_REPO, "--label", PUZZLE_LABEL, "--state", "open", "--limit", "100",
          "--json", "number,title,body,state,author,labels,comments"],
        None,
    )?;
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("gh issue list: {e}"))?;
    let s = |x: &Value| x.as_str().unwrap_or_default().to_string();
    Ok(v.as_array()
        .into_iter()
        .flatten()
        .filter(|i| i["state"] == "OPEN")
        .filter_map(|i| {
            Some(Listed {
                number: i["number"].as_u64()?,
                author: s(&i["author"]["login"]),
                body: s(&i["body"]),
                labels: i["labels"].as_array().into_iter().flatten().map(|l| s(&l["name"])).collect(),
            })
        })
        .collect())
}

/// The record's mode for a puzzle issue's rows: `backfill` when the issue
/// carries the `backfill` label, else `live` (docs/plan.md#record).
fn mode_of(labels: &[String]) -> &'static str {
    if labels.iter().any(|l| l == BACKFILL_LABEL) { "backfill" } else { "live" }
}

/// `config/rigs.toml` from the working directory, or from `$AF_HOME/config`.
pub(crate) fn load_rigs(cfg: &Config) -> Result<RigConfig, String> {
    let candidates = [PathBuf::from("config/rigs.toml"), cfg.home.join("config/rigs.toml")];
    let path = candidates.iter().find(|p| p.is_file()).ok_or("no config/rigs.toml")?;
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    RigConfig::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// The env-file name of a rig's proxy key.
pub(crate) fn key_name(rig: &str) -> String {
    format!("LITELLM_KEY_{}", rig.to_uppercase().replace('-', "_"))
}

pub fn pass(cfg: &Config) -> Result<(), String> {
    let issues = list_puzzle_issues()?;
    if issues.is_empty() {
        return Ok(());
    }
    let rigs = load_rigs(cfg)?;
    let mut failed = Vec::new();
    for listed in issues {
        if !may_start_run(&cfg.home) {
            break;
        }
        let issue = match PuzzleIssue::parse(&listed.author, &listed.body) {
            Ok(i) => i,
            Err(e) => {
                log(cfg, &format!("puzzle issue #{} ignored: {e}", listed.number));
                continue;
            }
        };
        let mode = mode_of(&listed.labels);
        let part = Part { cfg, number: listed.number, issue, rigs: &rigs, mode };
        if let Err(e) = part.go() {
            log(cfg, &format!("{}: {e}", part.item()));
            failed.push(e);
        }
    }
    if failed.is_empty() { Ok(()) } else { Err(failed.join("; ")) }
}

/// A seat to start: the validator or one solver rig.
struct Seat {
    rig: Rig,
    validator: bool,
    run: u32,
    name: String,
    ws: PathBuf,
    puzzle: PathBuf,
    run_dir: PathBuf,
    key: String,
    tokens: u64,
}

/// One round's directories, the data repo cloned at main with its base
/// commit and the committed input, and the puzzle as the rigs see it.
struct Ctx {
    work: PathBuf,
    records: PathBuf,
    data: PathBuf,
    base: String,
    input: String,
    puzzle: PathBuf,
    puzzle_text: PathBuf,
    ts: u64,
}

/// The answers hasami has rejected on the part, with the verdict word.
fn rejected(thread: &PartThread) -> Vec<String> {
    thread
        .verdicts
        .iter()
        .filter(|(_, v)| controller::part::BOUND_VERDICTS.contains(&v.result.as_str()))
        .filter_map(|(_, v)| v.answer.as_ref().map(|a| format!("{a} ({})", v.result)))
        .collect()
}

struct Part<'a> {
    cfg: &'a Config,
    number: u64,
    issue: PuzzleIssue,
    rigs: &'a RigConfig,
    /// The record's mode for every row of the part: `live` or `backfill`.
    mode: &'static str,
}

impl Part<'_> {
    fn item(&self) -> String {
        format!("day-{:02}-part-{} (#{})", self.issue.day, self.issue.part, self.number)
    }

    fn slug(&self) -> String {
        format!("day-{:02}-part-{}-i{}", self.issue.day, self.issue.part, self.number)
    }

    fn suite_dir(&self) -> PathBuf {
        self.cfg.home.join("suites").join(self.slug())
    }

    fn state_path(&self) -> PathBuf {
        self.cfg.home.join("state").join(format!("puzzle-{}.json", self.slug()))
    }

    fn crate_dir(&self, rig: &str) -> String {
        format!("2026/rigs/{rig}/day-{:02}", self.issue.day)
    }

    fn save(&self, state: &PartState) -> Result<(), String> {
        let path = self.state_path();
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        write_atomic(&path, &state.to_json())
    }

    fn go(&self) -> Result<(), String> {
        let cfg = self.cfg;
        let gh = GhCli::new(DATA_REPO).with_log(cfg.home.join("logs/controller.log"));
        let comments = gh.comments(self.number).map_err(|e| e.to_string())?;
        let thread = PartThread::read(self.issue.part, &comments);
        let bounds = thread.bounds();
        let suite_dir = self.suite_dir();
        fs::create_dir_all(&suite_dir).map_err(|e| e.to_string())?;
        write_atomic(&suite_dir.join("bounds.toml"), &bounds.render())?;

        let names: Vec<String> = self.rigs.rigs.iter().map(|r| r.name.clone()).collect();
        let mut state = PartState::from_json(&fs::read_to_string(self.state_path()).unwrap_or_default());
        let plan = plan_part(&thread, &names, &state, suite_has_cases(&suite_dir));
        if plan.is_empty() {
            // Every seat of the last pass has finished, since a pass waits
            // for its runs. With no answer at the gate, nothing passed the
            // suite, so the controller acts on the suite's own results.
            if thread.at_the_gate() {
                return Ok(());
            }
            return self.nothing_passed(&gh, &thread, state);
        }
        // Record the runs before they start, so a crash never repeats them.
        state.started(&plan, &thread);
        self.save(&state)?;

        let ctx = self.prepare()?;
        log(cfg, &format!("{}: start, validator {}, solvers {:?}", self.item(), plan.validator,
            plan.solvers.iter().map(|s| s.rig.as_str()).collect::<Vec<_>>()));
        let rejected = rejected(&thread);
        let mut seats = Vec::new();
        if plan.validator {
            let mut prompt = format!(
                "You are the validator for Advent of Code 2026 day {}, part {}. Read CLAUDE.md first. Read /puzzle/puzzle.md and write the acceptance suite for part {} to suite/ in this workspace, as CLAUDE.md describes: the puzzle's examples first, then the cases you can infer from the text. Write no solution code.",
                self.issue.day, self.issue.part, self.issue.part
            );
            if !rejected.is_empty() {
                prompt.push_str(&format!(
                    " AoC has rejected these answers on the real input: {}. Re-read the puzzle and revise your tests where they may be wrong.",
                    rejected.join(", ")
                ));
            }
            seats.extend(self.validator_seat(&ctx, &state, &prompt, false)?);
        }
        for SolverPlan { rig: name, feedback, .. } in &plan.solvers {
            let mut extra = String::new();
            for (answer, word) in feedback {
                extra.push_str(&format!(" Your earlier answer {answer} was judged {word}."));
            }
            if !rejected.is_empty() {
                extra.push_str(&format!(" Answers rejected for this part so far: {}.", rejected.join(", ")));
            }
            seats.extend(self.solver_seat(&ctx, &state, name, &extra, &[], None)?);
        }
        self.round(&ctx, &seats, &gh, &mut state)
    }

    /// The work and record directories of a round, the data repo cloned at
    /// main, and the puzzle as the rigs see it.
    fn prepare(&self) -> Result<Ctx, String> {
        let cfg = self.cfg;
        let ts = now();
        let slug = self.slug();
        let work = cfg.home.join(format!("work/{slug}-{ts}"));
        let records = cfg.home.join(format!("records/{slug}-{ts}"));
        fs::create_dir_all(&work).map_err(|e| e.to_string())?;
        fs::create_dir_all(&records).map_err(|e| e.to_string())?;

        // The data repo at main: the committed input, and the base of every branch.
        let data = work.join("data");
        sh("git", &["clone", "-q", &format!("git@github.com:{DATA_REPO}.git"), &data.display().to_string()], None)?;
        let base = git(&data, &["rev-parse", "HEAD"])?;
        let input = read_regular(&data.join(&self.issue.input))?;

        // The puzzle as the rigs see it, read-only: the solvers get the
        // input as well, the validator only the text.
        let puzzle = work.join("puzzle");
        let puzzle_text = work.join("puzzle-text");
        for d in [&puzzle, &puzzle_text] {
            fs::create_dir_all(d).map_err(|e| e.to_string())?;
            fs::write(d.join("puzzle.md"), &self.issue.text).map_err(|e| e.to_string())?;
        }
        fs::write(puzzle.join("input.txt"), &input).map_err(|e| e.to_string())?;
        Ok(Ctx { work, records, data, base, input, puzzle, puzzle_text, ts })
    }

    /// Starts `seats` in parallel, takes the validator's suite, checks each
    /// solver's binary against it, and keeps each solver's last answer and
    /// failed cases in the part's state file.
    fn round(&self, ctx: &Ctx, seats: &[Seat], gh: &GhCli, state: &mut PartState) -> Result<(), String> {
        let cfg = self.cfg;
        let suite_dir = self.suite_dir();
        let limits_wall = Duration::from_secs(num_env("AF_PART_SECONDS", 2700));
        let results: Vec<(usize, Result<RunResult, String>)> = thread::scope(|s| {
            let handles: Vec<_> = seats
                .iter()
                .enumerate()
                .map(|(i, seat)| {
                    s.spawn(move || {
                        let spec = RunSpec {
                            name: seat.name.clone(),
                            image: cfg.puzzle_image.clone(),
                            rig: seat.rig.clone(),
                            workspace: seat.ws.clone(),
                            puzzle_dir: Some(seat.puzzle.clone()),
                            network: NETWORK.into(),
                            proxy_key: seat.key.clone(),
                            proxy_base_url: PROXY_IN_NETWORK.into(),
                        };
                        let limits = Limits { wall: limits_wall, token_budget: seat.tokens };
                        (i, DockerRunner::for_run(&seat.run_dir).run(&spec, &limits).map_err(|e| e.to_string()))
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap_or((usize::MAX, Err("a run panicked".into())))).collect()
        });

        // The validator's pairs first, so every solver is checked against
        // the revised suite.
        for (i, r) in &results {
            if let Some(seat) = seats.get(*i).filter(|s| s.validator) {
                log(cfg, &format!("{}: validator {}", self.item(), status_word(r)));
                let verdict = if matches!(r, Ok(RunResult { status: RunStatus::Finished, .. })) {
                    let n = harvest_suite(&seat.ws.join("suite"), &suite_dir)?;
                    log(cfg, &format!("{}: suite of {n} cases", self.item()));
                    format!("suite of {n} cases")
                } else {
                    status_word(r)
                };
                let checked = Checked { verdict, ..Checked::default() };
                self.record(seat, r.as_ref().ok(), &checked)?;
            }
        }
        for (i, r) in &results {
            let Some(seat) = seats.get(*i).filter(|s| !s.validator) else { continue };
            log(cfg, &format!("{}: {} {}", self.item(), seat.rig.name, status_word(r)));
            let outcome = match r {
                Ok(run @ RunResult { status: RunStatus::Finished, .. }) => self.check(seat, Some(run), ctx, gh),
                Ok(run) => Ok(Checked::stopped(run)),
                Err(e) => Ok(Checked { verdict: format!("run failed: {e}"), ..Checked::default() }),
            };
            let checked = outcome.unwrap_or_else(|e| Checked { verdict: format!("check failed: {e}"), ..Checked::default() });
            log(cfg, &format!("{}: {} {}", self.item(), seat.rig.name, checked.verdict));
            self.record(seat, r.as_ref().ok(), &checked)?;
            self.remember(state, &seat.rig.name, &checked);
        }
        self.save(state)
    }

    /// Keeps a solver's last answer and failed cases in the state.
    fn remember(&self, state: &mut PartState, rig: &str, checked: &Checked) {
        let s = state.rigs.entry(rig.to_string()).or_default();
        s.answer = checked.answer.clone();
        s.failed = checked.failed.clone();
    }

    /// No rig's answer passed the suite and every seat has finished: send
    /// the failing cases of rigs that agree to the validator, rerun rigs
    /// that differ with their own, or say once that the part is stuck.
    fn nothing_passed(&self, gh: &GhCli, thread: &PartThread, state: PartState) -> Result<(), String> {
        let mut next = state;
        match plan_failure(&mut next, false) {
            FailureStep::Idle => Ok(()),
            FailureStep::Stuck(body) => self.stuck(gh, &next, &body),
            FailureStep::Recheck(cases) => {
                // Recorded before the run starts, so a crash never repeats it.
                self.save(&next)?;
                let ctx = self.prepare()?;
                self.recheck(&ctx, gh, thread, &mut next, &cases)
            }
            FailureStep::Rerun(reruns) => {
                self.save(&next)?;
                let ctx = self.prepare()?;
                self.rerun(&ctx, gh, thread, &mut next, &reruns)
            }
        }
    }

    /// Comments that the part is stuck, then records it, so a failed
    /// comment is tried again on the next pass and never written twice.
    fn stuck(&self, gh: &GhCli, state: &PartState, body: &str) -> Result<(), String> {
        let posted = post_stuck(gh, self.number, body).map_err(|e| e.to_string())?;
        log(self.cfg, &format!("{}: stuck ({posted:?})", self.item()));
        self.save(state)
    }

    /// The validator rechecks the cases agreeing rigs failed against the
    /// puzzle text. Its revised suite replaces the first, each failing rig's
    /// binary from its last run is checked again without rerunning the
    /// solver, and an answer that passes is commented. When none passes,
    /// the failing rigs rerun with their own cases.
    fn recheck(
        &self,
        ctx: &Ctx,
        gh: &GhCli,
        thread: &PartThread,
        state: &mut PartState,
        cases: &[RecheckCase],
    ) -> Result<(), String> {
        let cfg = self.cfg;
        log(cfg, &format!("{}: rigs agree on a failing answer; the validator rechecks {} cases", self.item(), cases.len()));
        let prompt = recheck_prompt(self.issue.day, self.issue.part, cases);
        let seats: Vec<Seat> = self.validator_seat(ctx, state, &prompt, true)?.into_iter().collect();
        self.round(ctx, &seats, gh, state)?;

        let rigs: Vec<String> = state.rigs.iter().filter(|(_, s)| !s.failed.is_empty()).map(|(r, _)| r.clone()).collect();
        for name in rigs {
            let Some(rig) = self.rigs.rigs.iter().find(|r| r.name == name) else { continue };
            let Some((ws, run_dir)) = self.last_workspace(&name) else {
                log(cfg, &format!("{}: {name} has no workspace to check again", self.item()));
                continue;
            };
            let run = state.rigs.get(&name).map_or(1, |s| s.runs);
            let seat = Seat {
                rig: rig.clone(),
                validator: false,
                run,
                name: String::new(),
                ws,
                puzzle: ctx.puzzle.clone(),
                run_dir,
                key: String::new(),
                tokens: 0,
            };
            let checked = self
                .check(&seat, None, ctx, gh)
                .unwrap_or_else(|e| Checked { verdict: format!("check failed: {e}"), ..Checked::default() });
            let checked = Checked { verdict: format!("against the revised suite, {}", checked.verdict), ..checked };
            log(cfg, &format!("{}: {name} {}", self.item(), checked.verdict));
            self.record(&seat, None, &checked)?;
            self.remember(state, &name, &checked);
        }
        self.save(state)?;

        match plan_failure(state, true) {
            FailureStep::Rerun(reruns) => {
                self.save(state)?;
                self.rerun(ctx, gh, thread, state, &reruns)
            }
            FailureStep::Stuck(body) => self.stuck(gh, state, &body),
            FailureStep::Idle | FailureStep::Recheck(_) => Ok(()),
        }
    }

    /// Each rig reruns on its own code with its own failing cases in its
    /// prompt and in `feedback/` in its workspace.
    fn rerun(
        &self,
        ctx: &Ctx,
        gh: &GhCli,
        thread: &PartThread,
        state: &mut PartState,
        reruns: &[RigRerun],
    ) -> Result<(), String> {
        log(self.cfg, &format!("{}: rerun with failing cases: {:?}", self.item(),
            reruns.iter().map(|r| r.rig.as_str()).collect::<Vec<_>>()));
        let rejected = rejected(thread);
        let mut seats = Vec::new();
        for r in reruns {
            let mut extra = String::new();
            if !rejected.is_empty() {
                extra.push_str(&format!(" Answers rejected for this part so far: {}.", rejected.join(", ")));
            }
            extra.push_str(&rerun_feedback(&r.cases));
            let prior = self.last_workspace(&r.rig).map(|(ws, _)| ws);
            seats.extend(self.solver_seat(ctx, state, &r.rig, &extra, &r.cases, prior.as_deref())?);
        }
        self.round(ctx, &seats, gh, state)
    }

    /// The workspace and run directory of `rig`'s latest run on this part
    /// that left a `target/release`.
    fn last_workspace(&self, rig: &str) -> Option<(PathBuf, PathBuf)> {
        let prefix = format!("{}-", self.slug());
        let mut rounds: Vec<(u64, String)> = fs::read_dir(self.cfg.home.join("work"))
            .ok()?
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                let ts = name.strip_prefix(&prefix)?.parse::<u64>().ok()?;
                Some((ts, name))
            })
            .collect();
        rounds.sort();
        rounds.into_iter().rev().find_map(|(_, name)| {
            let ws = self.cfg.home.join("work").join(&name).join(rig);
            ws.join("target/release").is_dir().then(|| (ws, self.cfg.home.join("records").join(&name).join(rig)))
        })
    }

    /// The validator's seat, or `None` without its key. A recheck starts
    /// from the current suite, so the validator revises it in place.
    fn validator_seat(&self, ctx: &Ctx, state: &PartState, prompt: &str, with_suite: bool) -> Result<Option<Seat>, String> {
        let cfg = self.cfg;
        let key = match cfg.key("LITELLM_KEY_VALIDATOR") {
            Ok(k) => k,
            Err(e) => {
                log(cfg, &format!("{}: validator not started: {e}", self.item()));
                return Ok(None);
            }
        };
        let ws = ctx.work.join("validator");
        fs::create_dir_all(&ws).map_err(|e| e.to_string())?;
        for f in ["CLAUDE.md", "AGENTS.md"] {
            fs::write(ws.join(f), VALIDATOR_CONTRACT).map_err(|e| e.to_string())?;
        }
        if with_suite {
            let to = ws.join("suite");
            fs::create_dir_all(&to).map_err(|e| e.to_string())?;
            for e in fs::read_dir(self.suite_dir()).map_err(|e| e.to_string())?.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if suite_file(&name) && fs::symlink_metadata(e.path()).is_ok_and(|m| m.file_type().is_file()) {
                    fs::copy(e.path(), to.join(&name)).map_err(|e| e.to_string())?;
                }
            }
        }
        let rig = Rig {
            name: "validator".into(),
            harness: "claude-code".into(),
            model: VALIDATOR_MODEL.into(),
            provider: "anthropic".into(),
            effort: None,
        };
        let run = state.validator.runs;
        Ok(Some(self.seat(rig, true, run, ws, &ctx.puzzle_text, &ctx.records, key, cfg.validator_tokens, prompt, ctx.ts)?))
    }

    /// A solver's seat, or `None` for a rig not in `rigs.toml` or without
    /// its key. `extra` follows the base prompt; `cases` go to `feedback/`;
    /// `prior` is the rig's own earlier workspace for this part, if any.
    fn solver_seat(
        &self,
        ctx: &Ctx,
        state: &PartState,
        name: &str,
        extra: &str,
        cases: &[FailedCase],
        prior: Option<&Path>,
    ) -> Result<Option<Seat>, String> {
        let cfg = self.cfg;
        let (day, part) = (self.issue.day, self.issue.part);
        let Some(rig) = self.rigs.rigs.iter().find(|r| r.name == name) else { return Ok(None) };
        let key = match cfg.key(&key_name(name)) {
            Ok(k) => k,
            Err(e) => {
                log(cfg, &format!("{}: {name} not started: {e}", self.item()));
                return Ok(None);
            }
        };
        let ws = ctx.work.join(name);
        fs::create_dir_all(&ws).map_err(|e| e.to_string())?;
        // Part 2 is a change request against the rig's own merged code; a
        // rerun on failing cases starts from the rig's own last code.
        let earlier = ctx.data.join(self.crate_dir(name));
        if let Some(prior) = prior {
            copy_crate(prior, &ws)?;
        } else if earlier.is_dir() {
            copy_crate(&earlier, &ws)?;
        }
        for f in ["CLAUDE.md", "AGENTS.md"] {
            fs::write(ws.join(f), CONTRACT).map_err(|e| e.to_string())?;
        }
        if !cases.is_empty() {
            let dir = ws.join("feedback");
            fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            for c in cases.iter().filter(|c| c.case != REAL_CASE && suite_file(&format!("{}.input", c.case))) {
                fs::write(dir.join(format!("{}.input", c.case)), &c.input).map_err(|e| e.to_string())?;
            }
        }
        let mut prompt = format!(
            "Solve Advent of Code 2026 day {day}, part {part}. Read CLAUDE.md first and follow it: the puzzle is /puzzle/puzzle.md and your input is /puzzle/input.txt."
        );
        if prior.is_some() {
            prompt.push_str(" This workspace holds your code from your last run on this part.");
        } else if earlier.is_dir() {
            prompt.push_str(" This workspace holds your accepted code for the earlier part; extend it for this part, and make the binary print this part's answer.");
        }
        prompt.push_str(extra);
        let run = state.rigs.get(name).map_or(1, |s| s.runs);
        Ok(Some(self.seat(rig.clone(), false, run, ws, &ctx.puzzle, &ctx.records, key, cfg.solver_tokens, &prompt, ctx.ts)?))
    }


    #[allow(clippy::too_many_arguments)]
    fn seat(
        &self,
        rig: Rig,
        validator: bool,
        run: u32,
        ws: PathBuf,
        puzzle: &Path,
        records: &Path,
        key: String,
        tokens: u64,
        prompt: &str,
        ts: u64,
    ) -> Result<Seat, String> {
        let run_dir = records.join(&rig.name);
        fs::create_dir_all(&run_dir).map_err(|e| e.to_string())?;
        fs::write(run_dir.join(controller::runner::PROMPT_FILE), prompt).map_err(|e| e.to_string())?;
        let name = format!("af-{}-{}-r{run}-{ts}", self.slug(), rig.name);
        Ok(Seat { rig, validator, run, name, ws, puzzle: puzzle.to_path_buf(), run_dir, key, tokens })
    }

    /// Builds a solver's crate, runs its binary on the suite and the real
    /// input in containers, and pushes and comments an answer that passes.
    fn check(
        &self,
        seat: &Seat,
        run: Option<&RunResult>,
        ctx: &Ctx,
        gh: &GhCli,
    ) -> Result<Checked, String> {
        let (data, base, input) = (&ctx.data, ctx.base.as_str(), ctx.input.as_str());
        let mut out = Checked { run: run.cloned(), ..Checked::default() };
        let cargo = DockerCargo {
            ws: &seat.ws,
            image: &self.cfg.puzzle_toolchain_image,
            log: seat.run_dir.join("cargo.log"),
        };
        let (built, _) = cargo.cargo(&["build", "--release", "--offline"]).map_err(|e| e.to_string())?;
        if !built {
            out.verdict = "build-failed".into();
            return Ok(out);
        }
        let Some(binary) = release_binary(&seat.ws.join("target/release")) else {
            out.verdict = "no single binary in target/release".into();
            return Ok(out);
        };
        let suite = match Suite::load(&self.suite_dir()) {
            Ok(s) if !s.cases.is_empty() => s,
            Ok(_) => {
                out.verdict = "no suite".into();
                return Ok(out);
            }
            Err(e) => {
                out.verdict = format!("suite unreadable: {e}");
                return Ok(out);
            }
        };
        let limit = Duration::from_secs(num_env("AF_SOLUTION_SECONDS", SOLUTION_LIMIT.as_secs()));
        let started = Instant::now();
        let (report, answer, failed) =
            run_suite_with_failures(&self.cfg.puzzle_toolchain_image, &binary, &suite, limit, SOLUTION_MEMORY_MB, Some(input))
                .map_err(|e| e.to_string())?;
        log(self.cfg, &format!("{}: {} suite ran in {:.1}s", self.item(), seat.rig.name, started.elapsed().as_secs_f64()));
        out.answer = answer.clone();
        out.failed = failed;
        let Some(answer) = answer.filter(|_| report.passed()) else {
            let failing: Vec<String> = report
                .results
                .iter()
                .chain(report.real.iter())
                .filter(|c| c.outcome != acceptance::Outcome::Pass)
                .map(|c| format!("{}: {:?}", c.name, c.outcome))
                .collect();
            out.verdict = format!("failed the suite ({})", failing.join(", "));
            return Ok(out);
        };
        // A placeholder commit only asks whether every other field fits its
        // pattern before anything is pushed.
        let branch = solve_branch(self.issue.day, self.issue.part, &seat.rig.name, self.number, seat.run);
        if puzzle_result(&report, &seat.rig.name, self.issue.part, &branch, base, base, &answer).is_none() {
            out.verdict = "answer does not fit the result format".into();
            return Ok(out);
        }
        let commit = self.push(seat, data, base, &branch, &answer, run)?;
        let comment = puzzle_result(&report, &seat.rig.name, self.issue.part, &branch, base, &commit, &answer)
            .ok_or("the result comment does not round-trip")?;
        let posted = post_result_with_retry(gh, self.number, &comment, &mut std::thread::sleep).map_err(|e| e.to_string())?;
        out.verdict = match posted {
            Posted::New => format!("passed the suite; commented {commit} on {branch}"),
            Posted::AlreadyThere => format!("passed the suite; {commit} already commented"),
        };
        Ok(out)
    }

    /// Commits the rig's crate, its record and its run directory on `branch`
    /// from `base`, pushes it, and returns the commit.
    fn push(&self, seat: &Seat, data: &Path, base: &str, branch: &str, answer: &str, run: Option<&RunResult>) -> Result<String, String> {
        let rig = &seat.rig.name;
        git(data, &["checkout", "-q", "-f", "-B", branch, base])?;
        git(data, &["clean", "-fdq"])?;
        let dest_rel = self.crate_dir(rig);
        let dest = data.join(&dest_rel);
        if dest.exists() {
            fs::remove_dir_all(&dest).map_err(|e| e.to_string())?;
        }
        fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
        copy_crate(&seat.ws, &dest)?;

        let run_id = format!("{}-{rig}-r{}", self.slug(), seat.run);
        let runs_rel = format!("2026/runs/{run_id}");
        let runs = data.join(&runs_rel);
        fs::create_dir_all(&runs).map_err(|e| e.to_string())?;
        for f in fs::read_dir(&seat.run_dir).map_err(|e| e.to_string())?.flatten() {
            if f.file_type().is_ok_and(|t| t.is_file()) {
                fs::copy(f.path(), runs.join(f.file_name())).map_err(|e| e.to_string())?;
            }
        }
        let records_rel = "2026/records".to_string();
        fs::create_dir_all(data.join(&records_rel)).map_err(|e| e.to_string())?;
        let row = self.row(seat, run, Some(answer), "suite-passed");
        fs::write(data.join(&records_rel).join(format!("{run_id}.jsonl")), format!("{row}\n")).map_err(|e| e.to_string())?;

        git(data, &["add", "-A", "--", &dest_rel, &runs_rel, &records_rel])?;
        let msg = format!("feat(day-{:02}): part {} from {rig}", self.issue.day, self.issue.part);
        git(data, &["commit", "-q", "-m", &msg])?;
        let commit = git(data, &["rev-parse", "HEAD"])?;
        git(data, &["push", "-q", "origin", &format!("{branch}:refs/heads/{branch}")])?;
        Ok(commit)
    }

    fn row(&self, seat: &Seat, run: Option<&RunResult>, answer: Option<&str>, verdict: &str) -> Value {
        let counters = run.map(|r| {
            json!({
                "status": format!("{:?}", r.status), "turns": r.counters.turns, "tool_calls": r.counters.tool_calls,
                "test_runs": r.counters.test_runs, "failed_builds": r.counters.failed_builds,
                "tokens": r.counters.tokens, "last_event": r.counters.last_event,
            })
        });
        json!({
            "kind": "puzzle", "issue": self.number, "day": self.issue.day, "part": self.issue.part,
            "role": if seat.validator { "validator" } else { "solver" },
            "rig": seat.rig.name, "harness": seat.rig.harness, "model": seat.rig.model, "provider": seat.rig.provider,
            "effort": seat.rig.effort, "run": seat.run, "controller": controller::VERSION, "language": "rust",
            "mode": self.mode, "ended": now(), "answer": answer, "verdict": verdict, "counters": counters,
        })
    }

    fn record(&self, seat: &Seat, run: Option<&RunResult>, checked: &Checked) -> Result<(), String> {
        let row = self.row(seat, run.or(checked.run.as_ref()), checked.answer.as_deref(), &checked.verdict);
        append(&self.cfg.home.join("records/puzzle.jsonl"), &row.to_string())
    }
}

/// What checking one solver run found: the verdict for the record, the
/// binary's answer on the real input, and the cases it failed.
#[derive(Default)]
struct Checked {
    verdict: String,
    answer: Option<String>,
    failed: Vec<FailedCase>,
    run: Option<RunResult>,
}

impl Checked {
    fn stopped(run: &RunResult) -> Self {
        Checked { verdict: format!("stopped: {:?}", run.status), run: Some(run.clone()), ..Checked::default() }
    }
}

fn status_word(r: &Result<RunResult, String>) -> String {
    match r {
        Ok(run) => format!("{:?}", run.status),
        Err(e) => format!("failed: {e}"),
    }
}

fn num_env(k: &str, d: u64) -> u64 {
    std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d)
}

fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, text).and_then(|_| fs::rename(&tmp, path)).map_err(|e| format!("{}: {e}", path.display()))
}

/// Reads a regular file, refusing a symlink.
fn read_regular(path: &Path) -> Result<String, String> {
    let meta = fs::symlink_metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !meta.file_type().is_file() {
        return Err(format!("{} is not a regular file", path.display()));
    }
    fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn suite_has_cases(dir: &Path) -> bool {
    fs::read_dir(dir).into_iter().flatten().flatten().any(|e| e.path().extension().is_some_and(|x| x == "input"))
}

/// Is `name` a suite file the validator may write: `NN.input` or `NN.expected`?
fn suite_file(name: &str) -> bool {
    let Some((stem, ext)) = name.split_once('.') else { return false };
    (1..=3).contains(&stem.len()) && stem.bytes().all(|b| b.is_ascii_digit()) && (ext == "input" || ext == "expected")
}

/// Replaces the suite's pairs with the validator's complete pairs, and
/// returns how many there are. Symlinks, other names, oversized files and
/// unpaired files are dropped; with no complete pair the old suite stays.
fn harvest_suite(from: &Path, to: &Path) -> Result<usize, String> {
    let mut pairs = std::collections::BTreeMap::<String, (Option<String>, Option<String>)>::new();
    for e in fs::read_dir(from).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Ok(meta) = fs::symlink_metadata(e.path()) else { continue };
        if !suite_file(&name) || !meta.file_type().is_file() || meta.len() > SUITE_FILE_CAP {
            continue;
        }
        let Ok(text) = fs::read_to_string(e.path()) else { continue };
        let (stem, ext) = name.split_once('.').expect("checked by suite_file");
        let slot = pairs.entry(stem.to_string()).or_default();
        if ext == "input" { slot.0 = Some(text) } else { slot.1 = Some(text) }
    }
    let complete: Vec<(String, String, String)> =
        pairs.into_iter().filter_map(|(k, (i, x))| Some((k, i?, x?))).collect();
    if complete.is_empty() {
        return Ok(0);
    }
    for e in fs::read_dir(to).map_err(|e| e.to_string())?.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if suite_file(&name) {
            fs::remove_file(e.path()).map_err(|e| e.to_string())?;
        }
    }
    for (stem, input, expected) in &complete {
        fs::write(to.join(format!("{stem}.input")), input).map_err(|e| e.to_string())?;
        fs::write(to.join(format!("{stem}.expected")), expected).map_err(|e| e.to_string())?;
    }
    Ok(complete.len())
}

/// The release binary: the only executable regular file directly in `dir`.
fn release_binary(dir: &Path) -> Option<PathBuf> {
    let found: Vec<PathBuf> = fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| {
            fs::symlink_metadata(e.path()).is_ok_and(|m| m.file_type().is_file() && m.permissions().mode() & 0o111 != 0)
        })
        .map(|e| e.path())
        .collect();
    match found.as_slice() {
        [one] => Some(one.clone()),
        _ => None,
    }
}

/// Copies a rig's crate: every `Cargo.toml` and `Cargo.lock`, and every file
/// under a `src/` or `tests/` directory, as the data diode toward hasami
/// allows. `target/`, hidden directories and symlinks are skipped.
fn copy_crate(from: &Path, to: &Path) -> Result<(), String> {
    fn walk(dir: &Path, rel: &Path, to: &Path, in_code: bool) -> Result<(), String> {
        for e in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?.flatten() {
            let name = e.file_name();
            let name_s = name.to_string_lossy();
            let Ok(meta) = fs::symlink_metadata(e.path()) else { continue };
            let rel = rel.join(&name);
            if meta.is_dir() {
                if name_s == "target" || name_s.starts_with('.') {
                    continue;
                }
                walk(&e.path(), &rel, to, in_code || name_s == "src" || name_s == "tests")?;
            } else if meta.file_type().is_file() && (in_code || name_s == "Cargo.toml" || name_s == "Cargo.lock") {
                let dest = to.join(&rel);
                if let Some(p) = dest.parent() {
                    fs::create_dir_all(p).map_err(|e| e.to_string())?;
                }
                fs::copy(e.path(), &dest).map_err(|e| format!("{}: {e}", dest.display()))?;
            }
        }
        Ok(())
    }
    walk(from, Path::new(""), to, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("pp-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_backfill_label_makes_the_mode_backfill() {
        let l = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(mode_of(&l(&["puzzle", "day-03", "part-1", "backfill"])), "backfill");
        assert_eq!(mode_of(&l(&["puzzle", "day-03", "part-1"])), "live");
        assert_eq!(mode_of(&l(&["backfill-later"])), "live");
    }

    #[test]
    fn keys_are_named_from_the_rig() {
        assert_eq!(key_name("rig-a"), "LITELLM_KEY_RIG_A");
    }

    #[test]
    fn suite_files_are_numbered_pairs() {
        assert!(suite_file("01.input") && suite_file("12.expected"));
        assert!(!suite_file("bounds.toml") && !suite_file("a1.input") && !suite_file("01.input.bak"));
    }

    #[test]
    fn the_harvest_keeps_complete_regular_pairs_only() {
        let (from, to) = (tmp("hv-from"), tmp("hv-to"));
        fs::write(from.join("01.input"), "3\n").unwrap();
        fs::write(from.join("01.expected"), "6\n").unwrap();
        fs::write(from.join("02.input"), "4\n").unwrap();
        fs::write(from.join("notes.md"), "x").unwrap();
        std::os::unix::fs::symlink("/etc/passwd", from.join("03.input")).unwrap();
        fs::write(from.join("03.expected"), "x").unwrap();
        fs::write(to.join("09.input"), "old").unwrap();
        fs::write(to.join("bounds.toml"), "").unwrap();
        assert_eq!(harvest_suite(&from, &to).unwrap(), 1);
        let mut names: Vec<String> = fs::read_dir(&to).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into()).collect();
        names.sort();
        assert_eq!(names, ["01.expected", "01.input", "bounds.toml"]);
        // No complete pair leaves the old suite alone.
        assert_eq!(harvest_suite(&tmp("hv-empty"), &to).unwrap(), 0);
        assert!(to.join("01.input").exists());
    }

    #[test]
    fn a_crate_copy_keeps_manifests_and_code_only() {
        let (from, to) = (tmp("cc-from"), tmp("cc-to"));
        for (p, t) in [
            ("Cargo.toml", "[workspace]"),
            ("Cargo.lock", ""),
            ("CLAUDE.md", "contract"),
            ("day05/Cargo.toml", "[package]"),
            ("day05/src/main.rs", "fn main() {}"),
            ("day05/tests/ex.rs", ""),
            ("target/release/day05", "bin"),
            (".git/config", ""),
        ] {
            let path = from.join(p);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, t).unwrap();
        }
        copy_crate(&from, &to).unwrap();
        for p in ["Cargo.toml", "Cargo.lock", "day05/Cargo.toml", "day05/src/main.rs", "day05/tests/ex.rs"] {
            assert!(to.join(p).is_file(), "{p}");
        }
        for p in ["CLAUDE.md", "target", ".git"] {
            assert!(!to.join(p).exists(), "{p}");
        }
    }

    #[test]
    fn the_release_binary_is_the_single_executable() {
        let d = tmp("rb");
        assert!(release_binary(&d).is_none());
        fs::write(d.join("day05.d"), "").unwrap();
        fs::create_dir(d.join("deps")).unwrap();
        fs::write(d.join("day05"), "").unwrap();
        fs::set_permissions(d.join("day05"), fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(release_binary(&d), Some(d.join("day05")));
        fs::write(d.join("other"), "").unwrap();
        fs::set_permissions(d.join("other"), fs::Permissions::from_mode(0o755)).unwrap();
        assert!(release_binary(&d).is_none(), "two binaries are ambiguous");
    }
}
