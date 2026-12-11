//! The puzzle pass: the data repo's open `puzzle` issues from hasami, each
//! part run by the validator and every rig in `config/rigs.toml`.
//!
//! For each part the pass reads the thread (Scott's results, hasami's
//! verdicts), turns the rejections into `bounds.toml`, and asks
//! [`plan_part`] which runs to start. It starts them as fresh one-shot rig
//! containers in parallel, each with its own proxy key and nothing else from
//! the controller's environment. The validator copies the puzzle's examples
//! into the suite, and nothing it infers, so the suite may be empty. Each
//! solver's crate is built in the toolchain container, and its binary runs on
//! every case and on the real input only through the acceptance runner's
//! container. An answer reaches the gate when two or more rigs print it on
//! the real input inside the bounds (consensus, N-version programming without
//! the acceptance test), looked for each time a seat ends (B-59). Where the
//! suite is empty on a live, backfill or dry-run part, those rigs must name
//! two different models (the part's [`Quorum`], B-70). Only on a rerun does a
//! single rig's answer that passes the suite, an empty one included, go to the
//! gate on its own. Each such answer is pushed with its record to a `solve/`
//! branch of the data repo and commented, and the record says `suite`,
//! `consensus` or, for a rerun's lone answer on an empty suite, `unchecked`,
//! with the examples the binary failed. A result
//! already on the issue is never commented again. Every other finished rig's
//! crate is pushed to its run's branch too, uncommented, and once the gate has
//! accepted the part and every seat has ended, each rig's last branch goes to
//! `main` by a merged PR, so `main` holds every rig's crate side by side. A
//! part 1 workspace starts empty; a part 2 workspace starts from the rig's own
//! part 1 branch for the day's newest part 1 issue, or from `main` once the
//! gate has merged that branch and deleted it.
//!
//! Each solver's last answer and the cases its binary failed, with what it
//! printed, go into the part's state file. On a later pass with nothing to
//! start and no answer at the gate, [`plan_failure_under`] decides from them:
//! each rig with failing cases reruns on its own code with its own failing
//! cases, and the validator does not rerun; a part with no run left, or with
//! an empty suite and no two rigs that agree under the part's quorum, is
//! commented stuck once.
//!
//! A rerun whose issue carries `rig:<name>` labels (B-56) seats only the rigs
//! they name, takes the part's suite from its newest earlier run in place of
//! the validator's, and starts no explainer. A rerun's part 2 seat starts only
//! from its line's part 1 branch in the same rerun, never from `main`: a line
//! that left no part 1 crate there does not run, and its record says `no part
//! 1` (B-78).
//!
//! A line whose rig names a graph (B-78, ADR-0020) has its graph read and
//! checked once a pass; one that fails is refused, and seated on no part. Its
//! seat walks the graph ([`graph_run::walk`]), each node a container on the
//! seat's workspace and the line's key, and keeps one row, with the graph's
//! name and hash and an entry for each node run. A rework starts at the graph's
//! `rework_from` on only its `rework_keep` paths.
//!
//! Each rig, graph node and role names a rig class (B-88, ADR-0022), read once a pass from
//! `config/classes.toml` beside `config/rigs.toml`: a seat runs its class's harness and model,
//! with its class's model adapter, in its class's image, on its own proxy key and within its own
//! limits, and its row records the class. A rig or node naming a class the file lacks is refused,
//! and seated on no part, as a refused graph is. The validator and the explainer are the roles of
//! `[roles]`, or the controller's own when it names none ([`equipment::role`]).
//!
//! The hold file `$AF_HOME/HOLD` (B-65) names lines to keep out of the run. It
//! is read each time a part's seats are planned, so a line it names gets no
//! seat on a part that starts while it does, and `<rig> held` is logged for the
//! part. A rerun limited to named lines seats them even when held.

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use acceptance::Suite;
use controller::github::GhCli;
use controller::graph_run::{self, GraphRecord, LineGraph, NO_ROUTE, NodeRun, Session};
use controller::prompts::{self, Fallbacks, Hashes, Layers, Role, Units};
use controller::remote::{self, Dropout, PlanFile, PlanUnit, RemoteFacts, RemoteRunner, RemoteTarget, UnitTime};
use controller::usage::{
    HarnessVersions, Prices, RunContext, Usage, harness_version, lines_of_rust, unpriced_row, utc_rfc3339, version_line,
};
use controller::equipment::{self, Equipped, VALIDATOR};
use controller::{
    Counters, DockerRunner, FailedCase, FailureStep, Github, Limits, NO_PART1, Origin, PLAN_FILE, PartPlan, PartTower, PartState, PartThread, PlanFacts, Posted, Quorum, REAL_CASE, RigRerun,
    RunResult, RunSpec, RunStatus, SolverPlan, may_start_run, plan_failure_limited, plan_part_with, post_result_with_retry,
    post_stuck, puzzle_result, rerun_feedback, run_suite_timed, solve_branch, to_comment_under,
};
use factory_core::classes::Classes;
use factory_core::{PuzzleIssue, ResultComment, Rig, RigConfig, rigs};
use serde_json::{Value, json};

use crate::{Config, DockerCargo, NETWORK, PROXY_IN_NETWORK, append, git, log, now, sh};

mod explain;

pub(crate) use explain::running_explainer;

pub const DATA_REPO: &str = "scottrfrancis/agent-factory-data";
const PUZZLE_LABEL: &str = "puzzle";
/// The label intake gives a backfill day's issues (docs/plan.md#intake).
const BACKFILL_LABEL: &str = "backfill";
/// The label `aoc-intake rerun DD P` gives a rerun's issue (docs/plan.md#gate).
const RERUN_LABEL: &str = "rerun";
/// The verdict of a two-unit seat whose plan unit wrote no `PLAN.md` (B-71).
const NO_PLAN: &str = "no plan";
/// What the verdict of a solver seat stopped at its wall limit adds, since it was built and
/// checked all the same (B-74).
const AFTER_WALL: &str = "checked after the wall limit, WallClock";
/// The most a suite file may hold.
const SUITE_FILE_CAP: u64 = 1024 * 1024;

/// The built-in task contract, written to each solver workspace's `CLAUDE.md`
/// and `AGENTS.md` only when `prompts/recipe/` holds no recipe
/// (docs/plan.md#task-contract, #prompt-layers). It is the same plain contract for every rig:
/// `PLAN.md` as a design document before any code, then red-green
/// construction, then a self-test.
pub(crate) const CONTRACT: &str = "# Task contract

Work in three phases, in this order: design, then construction with red-green tests, then a self-test.

- Read `/puzzle/puzzle.md`. Your puzzle input is `/puzzle/input.txt`.
- Design first, before any code: write `PLAN.md` at the root of `/work` as a design document. It opens with YAML front matter holding two fields:
  - `principle`: the core computer-science, algorithm or mathematical idea the puzzle turns on, named in a few words (for example `bottom-k selection`);
  - `category`: exactly one of `parsing`, `simulation`, `grid`, `graph search`, `shortest path`, `dynamic programming`, `combinatorics`, `number theory`, `geometry`, `sorting and selection`, `data structures`, `string processing`, `bit manipulation`, `cycle detection`, `constraint solving` or `other`.
- After the front matter, `PLAN.md` gives the approach, how the input is parsed, the data structures, the algorithm and its cost at the input's size, the edge cases the text implies, and the tests to write, the puzzle's examples first.
- For part 2, add `principle_part2` and `category_part2` to the front matter and a `Part 2` section on what changes in the design, before touching the code.
- Then build test-first, red then green: for each test in the plan, write it, run `cargo test` and see it fail, then write the code that makes it pass.
- When an example uses a different parameter from the real puzzle, such as a smaller grid or fewer steps, test it through a function that takes the parameter, and have the binary use the real puzzle's value.
- Write the solution in Rust, as a binary that reads `input.txt` from its working directory and prints the answer, and nothing else, on standard output.
- Keep your work in a cargo workspace in `/work`; a shared library goes in its `common` crate. Build exactly one binary.
- Stay inside the workspace, using the pinned toolchain offline and only the crates already vendored in the image (`itertools`, `regex`, `rustc-hash`).
- Then self-test: run the whole `cargo test`, run `cargo run --release` on the input and check that it prints the answer alone, and add a `Self-test` section to `PLAN.md` with what ran, how long the run took and where the work departed from the design.
- Stop when the self-test passes.
";

/// The validator's contract: the suite holds only the puzzle's own examples,
/// the one source of truth outside the rigs (docs/plan.md#validator).
pub(crate) const VALIDATOR_CONTRACT: &str = "# Validator contract

- Read `/puzzle/puzzle.md`.
- Copy the part's examples into the acceptance suite in `suite/` in this workspace: each example whose text states the answer to the part's question, with its input and that answer.
- Write one pair of files per example: `NN.input` holding the example's input and `NN.expected` holding exactly the answer the text states, numbered `01`, `02` and on.
- Add nothing else: no case of your own, and no answer you work out yourself. The examples are the only source of truth outside the solvers.
- Leave out an example that uses a different parameter from the real puzzle, such as a smaller grid or fewer steps, and any value the text shows as an intermediate step. When no example is left, leave `suite/` empty.
- Write no solution code and no other files.
";

/// The validator's user template when `prompts/user/validator.md` is absent:
/// copy the part's examples into the suite, and nothing else.
const VALIDATOR_TEMPLATE: &str = "You are the validator for Advent of Code {year} day {day}, part {part}. Read CLAUDE.md first. Read /puzzle/puzzle.md and copy part {part}'s examples into suite/ in this workspace, as CLAUDE.md describes: only each example whose text states the answer to the part's question, with its input and that answer, and nothing you work out yourself. Write no solution code. {feedback}";

/// A solver's user template when `prompts/user/<harness>.md` is absent.
const SOLVER_TEMPLATE: &str = "Solve Advent of Code {year} day {day}, part {part}. Read CLAUDE.md first and follow it: the puzzle is /puzzle/puzzle.md and your input is /puzzle/input.txt. Write PLAN.md before any code. {feedback}";

/// The validator's prompt from the built-in template, with no feedback.
#[cfg(test)]
fn validator_prompt(day: u8, part: u8) -> String {
    controller::prompts::render_user(VALIDATOR_TEMPLATE, 2026, day, part, "")
}

/// The file in a run directory holding the four hashes of the seat's prompt
/// layers, for its record (docs/plan.md#prompt-layers).
const LAYERS_FILE: &str = "layers.json";

/// The marker the controller leaves in a part's suite directory once the
/// validator has finished, so a suite it left empty is not asked for again.
const VALIDATED_MARKER: &str = ".validated";

/// One open puzzle issue, as `gh issue list` prints it.
struct Listed {
    number: u64,
    author: String,
    body: String,
    labels: Vec<String>,
}

/// The data repo's `puzzle` issues in `state`, `open` or `closed`.
fn list_puzzle_issues(state: &str) -> Result<Vec<Listed>, String> {
    let want = state.to_uppercase();
    let text = sh(
        "gh",
        &["issue", "list", "--repo", DATA_REPO, "--label", PUZZLE_LABEL, "--state", state, "--limit", "100",
          "--json", "number,title,body,state,author,labels"],
        None,
    )?;
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("gh issue list: {e}"))?;
    let s = |x: &Value| x.as_str().unwrap_or_default().to_string();
    Ok(v.as_array()
        .into_iter()
        .flatten()
        .filter(|i| i["state"] == want.as_str())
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

/// The record's mode for a puzzle issue's rows: `dry-run` for a dry run on a
/// past year's puzzle, `rerun` when the issue carries the `rerun` label,
/// `backfill` when it carries the `backfill` label, else `live`
/// (docs/plan.md#record).
fn mode_of(labels: &[String], dry_run: bool) -> &'static str {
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

/// Whether a single line's answer that passes the suite inside the bounds goes to the gate on
/// its own on a part of `mode` (B-59): only on a rerun, which the gate answers from its ledger,
/// and there an empty suite counts as passed. On any other part an answer goes to the gate only
/// when two lines print it.
fn alone_to_the_gate(mode: &str) -> bool {
    mode == "rerun"
}

/// How a rerun's lone answer goes to the gate (B-59), as its row's `gate_path`, the verdict its
/// pushed row records and how the controller's own verdict for it opens. With a case in the suite,
/// which the answer passed, it goes by the `suite`. With none, nothing checked it, so it goes
/// `unchecked`: no scoreboard counts it as tested, and no look-back over the part's rounds counts
/// it as a suite pass (B-70).
fn lone_path(has_cases: bool) -> (&'static str, &'static str, &'static str) {
    if has_cases {
        ("suite", "suite-passed", "passed the suite")
    } else {
        ("unchecked", "unchecked", "no example in the suite, unchecked")
    }
}

/// The [`Quorum`] an agreement on a part of `mode` needs, with `has_cases` saying whether its
/// suite holds a case: lines on two different models in `rigs` on a live, backfill or dry-run part
/// whose suite is empty, where the vote is the only check before AoC (B-70), and any two lines
/// otherwise (B-59). A rerun never reaches AoC, and its lines go to the gate on their own.
fn quorum(mode: &str, has_cases: bool, rigs: &RigConfig) -> Quorum {
    if has_cases || alone_to_the_gate(mode) {
        return Quorum::AnyTwo;
    }
    Quorum::TwoModels(rigs.rigs.iter().map(|r| (r.name.clone(), r.model.clone())).collect())
}

/// The rigs a rerun's `rig:<name>` labels limit it to (B-56), in the labels'
/// order, or `None` for an issue that seats every rig: one without the
/// `rerun` label, or a rerun with no `rig:` label.
fn rerun_rigs(labels: &[String]) -> Result<Option<Vec<String>>, String> {
    if !labels.iter().any(|l| l == RERUN_LABEL) {
        return Ok(None);
    }
    let rigs = factory_core::thread::rig_labels(labels).map_err(|e| e.to_string())?;
    Ok((!rigs.is_empty()).then_some(rigs))
}

/// The suite of the part's newest earlier run (B-56): the written suite
/// directory in `suites` of the same day and part whose issue number is the
/// highest below `below`, the rerun's own.
fn newest_earlier_suite(suites: &Path, day: u8, part: u8, below: u64) -> Option<PathBuf> {
    let prefix = format!("day-{day:02}-part-{part}-i");
    fs::read_dir(suites)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            // Digits only: `u64::from_str` would also take a leading `+`.
            let digits = name.strip_prefix(&prefix).filter(|d| d.bytes().all(|b| b.is_ascii_digit()))?;
            let n: u64 = digits.parse().ok()?;
            (n < below && suite_written(&e.path())).then(|| (n, e.path()))
        })
        .max_by_key(|(n, _)| *n)
        .map(|(_, path)| path)
}

/// Makes the part's newest earlier suite in `suites` the suite in
/// `suite_dir`, once, in place of the validator's (B-56): its cases and its
/// written marker. Returns where it came from and how many cases it holds,
/// or `None` when `suite_dir` already holds a written suite. With no earlier
/// suite it is an error, so a rerun limited to named rigs starts nothing.
fn take_earlier_suite(suites: &Path, suite_dir: &Path, day: u8, part: u8, below: u64) -> Result<Option<(PathBuf, usize)>, String> {
    if suite_written(suite_dir) {
        return Ok(None);
    }
    let from = newest_earlier_suite(suites, day, part, below)
        .ok_or_else(|| format!("no earlier suite of day {day} part {part} for a rerun limited to named rigs"))?;
    let n = harvest_suite(&from, suite_dir)?;
    fs::write(suite_dir.join(VALIDATED_MARKER), "").map_err(|e| e.to_string())?;
    Ok(Some((from, n)))
}

/// The file in a run directory holding the run's times for its record:
/// `started_at` and `ended_at` in seconds since the Unix epoch, and the
/// `build_seconds` and `run_seconds` of checking its crate.
const TIMES_FILE: &str = "times.json";

fn epoch_seconds() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

/// The run's times so far, or an empty object.
fn read_times(run_dir: &Path) -> serde_json::Map<String, Value> {
    match fs::read_to_string(run_dir.join(TIMES_FILE)).ok().and_then(|t| serde_json::from_str(&t).ok()) {
        Some(Value::Object(m)) => m,
        _ => serde_json::Map::new(),
    }
}

/// Sets `key` among the run's times. The record still has its other fields
/// without it, so a failure is logged by the caller, not raised.
fn set_time(run_dir: &Path, key: &str, value: f64) -> Result<(), String> {
    let mut m = read_times(run_dir);
    m.insert(key.into(), json!(value));
    fs::write(run_dir.join(TIMES_FILE), Value::Object(m).to_string()).map_err(|e| e.to_string())
}

/// Where the configuration is looked for: `config/` in the working directory, then under
/// `$AF_HOME`.
fn config_dirs(cfg: &Config) -> [PathBuf; 2] {
    [PathBuf::from("config"), cfg.home.join("config")]
}

/// The first of `config/<name>` in the working directory and under
/// `$AF_HOME/config`, as `load_rigs` looks for `rigs.toml`.
fn config_text(cfg: &Config, name: &str) -> Option<String> {
    config_dirs(cfg).iter().find_map(|d| fs::read_to_string(d.join(name)).ok())
}

/// `config/rigs.toml` from the working directory, or from `$AF_HOME/config`.
pub(crate) fn load_rigs(cfg: &Config) -> Result<RigConfig, String> {
    let candidates = [PathBuf::from("config/rigs.toml"), cfg.home.join("config/rigs.toml")];
    let path = candidates.iter().find(|p| p.is_file()).ok_or("no config/rigs.toml")?;
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    RigConfig::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// The pass's lines and roles (B-78, B-88): each rig with its class, each graph rig's graph, read
/// and checked, each rig refused, with why, the validator's and the explainer's roles, and the
/// classes. A refused line is seated on no part, as an unknown rig is not; every other reader of
/// the rig list still finds it.
pub(crate) struct Lines {
    graphs: BTreeMap<String, LineGraph>,
    refused: BTreeMap<String, String>,
    /// Each rig a part may seat, with its class: a graph line's is the node its row is recorded as.
    equipped: BTreeMap<String, Equipped>,
    pub(crate) validator: Result<Equipped, String>,
    pub(crate) explainer: Result<Equipped, String>,
    pub(crate) classes: Classes,
}

/// Reads `config/classes.toml` and gives each rig in `rigs` its class, and reads and checks the
/// graph of each rig that names one, from `config/graphs/` in the working directory or under
/// `$AF_HOME`, as `config/rigs.toml` is found, against the prompt roots. Each graph rig takes the
/// harness, model and provider of the node its row is recorded as (ADR-0020), wherever the rest
/// of the controller reads them: the floor, the vote's models and the row. Classes that cannot be
/// read are an error.
pub(crate) fn lines(cfg: &Config, rigs: &mut RigConfig) -> Result<Lines, String> {
    let configs = config_dirs(cfg);
    let classes = equipment::load_classes(&configs)?;
    let roots = prompts::roots(&cfg.home);
    let mut out = Lines {
        graphs: BTreeMap::new(),
        refused: rigs.resolve(&classes),
        equipped: BTreeMap::new(),
        validator: equipment::role(rigs, &classes, VALIDATOR),
        explainer: equipment::explainer(rigs, &classes),
        classes: Classes::default(),
    };
    for (rig, name) in rigs.graphs.clone() {
        match LineGraph::load(&configs, &roots, &rig, &name, &classes) {
            Ok(line) => {
                let e = equipment::recorded_node(&rig, line.graph.record_as());
                if let Some(r) = rigs.rigs.iter_mut().find(|r| r.name == rig) {
                    *r = e.rig.clone();
                }
                out.equipped.insert(rig.clone(), e);
                out.graphs.insert(rig, line);
            }
            Err(e) => {
                out.refused.insert(rig, e);
            }
        }
    }
    let sessions: Vec<String> =
        rigs.rigs.iter().map(|r| r.name.clone()).filter(|n| rigs.graph(n).is_none() && !out.refused.contains_key(n)).collect();
    for name in sessions {
        match equipment::rig(rigs, &classes, &name) {
            Ok(e) => {
                out.equipped.insert(name, e);
            }
            Err(e) => {
                out.refused.insert(name, e);
            }
        }
    }
    out.classes = classes;
    Ok(out)
}

/// Where a rig is seated, from its `host` in the rig config: on dev by the Docker runner, on
/// BladeRunner14 by the remote runner (docs/plan.md#line-g-on-bladerunner14), or nowhere, for a
/// host no runner reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Placement {
    Dev,
    Remote,
    Unreachable,
}

fn placement(host: Option<&str>) -> Placement {
    match host {
        None => Placement::Dev,
        Some(remote::HOST) => Placement::Remote,
        Some(_) => Placement::Unreachable,
    }
}

/// A seat's cost. A rig on a host of its own calls its model there and never through the proxy,
/// so no key meters it and its model costs nothing (line G, ADR-0014): 0.0. Every other seat is
/// priced from the proxy config, `litellm`, where a model it does not list is an error.
fn seat_cost(hosted: bool, litellm: Option<&str>, model: &str, usage: &Usage) -> Result<f64, String> {
    if hosted {
        return Ok(0.0);
    }
    litellm
        .ok_or_else(|| "no config/litellm.yaml".to_string())
        .and_then(|t| Prices::from_litellm_yaml(t).map_err(|e| e.to_string()))
        .and_then(|p| p.cost(model, usage).map_err(|e| e.to_string()))
}

/// Asks BladeRunner14 to stop its model once the pass's last seat of line G has ended, and logs
/// how that went: a laptop that does not answer holds up nothing.
fn stop_remote(cfg: &Config) {
    let r = cfg.remote_target().and_then(|t| t.stop());
    log(cfg, &match r {
        Ok(()) => format!("{}: model stopped", remote::HOST),
        Err(e) => format!("{}: model not stopped: {e}", remote::HOST),
    });
}

/// The pass's harness versions (B-46): pi's, omp's and Codex's streams carry no version, so
/// the pass reads `<harness> --version` in the harness's image once per harness, on the
/// first row that needs it, and shares the answer with every seat's thread. pi prints
/// its version on standard error (B-48), so the read takes both streams, and one
/// that finds a version on neither is a failure.
type PassVersions = Mutex<HarnessVersions<Box<dyn FnMut(&str) -> Result<String, String> + Send>>>;

fn pass_versions(classes: &Classes) -> PassVersions {
    let classes = classes.clone();
    Mutex::new(HarnessVersions::new(Box::new(move |harness: &str| {
        // A harness's version is read in its image in `[images]` (B-88).
        let image = classes.image(harness).ok_or_else(|| format!("harness {harness} has no image in [images]"))?;
        let args = ["run", "--rm", "--network", "none", image, harness, "--version"];
        let out = std::process::Command::new("docker")
            .args(args)
            .stdin(std::process::Stdio::null())
            .output()
            .map_err(|e| format!("docker: {e}"))?;
        if !out.status.success() {
            return Err(format!("docker {} exited {}", args.join(" "), out.status));
        }
        version_line(&String::from_utf8_lossy(&out.stdout), &String::from_utf8_lossy(&out.stderr))
            .ok_or_else(|| format!("{harness} --version printed no version"))
    })))
}

pub fn pass(cfg: &Config) -> Result<(), String> {
    let issues = list_puzzle_issues("open")?;
    controller::tower::thread_pass(&cfg.home, issues.len() as u64, 0);
    let mut rigs = match load_rigs(cfg) {
        Ok(r) => r,
        // With no open puzzle, a missing rigs.toml only means no crates go to main.
        Err(e) if issues.is_empty() => {
            log(cfg, &format!("closed puzzle issues not checked: {e}"));
            return Ok(());
        }
        Err(e) => return Err(e),
    };
    let lines = lines(cfg, &mut rigs)?;
    for (rig, why) in &lines.refused {
        log(cfg, &format!("{rig} refused: {why}"));
    }
    let open = issues.len() as u64;
    let versions = pass_versions(&lines.classes);
    let remote_used = AtomicBool::new(false);
    let mut failed = Vec::new();
    let mut pending = 0;
    for listed in issues {
        if !may_start_run(&cfg.home) {
            break;
        }
        let Some(part) = Part::of(cfg, &listed, &rigs, &lines, &versions, &remote_used) else { continue };
        match part.go() {
            Ok(true) => pending += 1,
            Ok(false) => {}
            Err(e) => {
                log(cfg, &format!("{}: {e}", part.item()));
                failed.push(e);
                continue;
            }
        }
        // Every seat of this pass has ended, since a pass waits for its runs,
        // and its result comments are posted. The explainer runs detached
        // (B-51), so it delays neither them nor the next issue's seats.
        if let Err(e) = part.explain(true) {
            log(cfg, &format!("{}: explainer: {e}", part.item()));
            failed.push(e);
        }
        if let Err(e) = remote_solve_heads().and_then(|heads| part.to_main(&heads, true)) {
            log(cfg, &format!("{}: to main: {e}", part.item()));
            failed.push(e);
        }
    }
    // One stop after the pass's last seat of line G frees the laptop's GPU.
    if remote_used.load(Ordering::SeqCst) {
        stop_remote(cfg);
    }
    controller::tower::thread_pass(&cfg.home, open, pending);
    // The gate closes an issue once it accepts the part; its crates still go to main.
    if let Err(e) = closed_pass(cfg, &rigs, &lines, &versions) {
        log(cfg, &format!("closed puzzle issues: {e}"));
        failed.push(e);
    }
    if failed.is_empty() { Ok(()) } else { Err(failed.join("; ")) }
}

/// Puts every rig's crate of each closed, accepted part on `main`, and
/// advances the explainer of a part whose explainer started before the gate
/// closed its issue; a closed part starts none (B-51). A closed part already
/// handled, or never accepted, costs nothing after the first look.
fn closed_pass(cfg: &Config, rigs: &RigConfig, lines: &Lines, versions: &PassVersions) -> Result<(), String> {
    let closed = list_puzzle_issues("closed")?;
    let mut heads = None;
    let mut failed = Vec::new();
    // A closed part starts no seat.
    let no_remote = AtomicBool::new(false);
    for listed in closed {
        let Some(part) = Part::of(cfg, &listed, rigs, lines, versions, &no_remote) else { continue };
        if let Err(e) = part.explain(false) {
            log(cfg, &format!("{}: explainer: {e}", part.item()));
            failed.push(e);
        }
        let state = PartState::from_json(&fs::read_to_string(part.state_path()).unwrap_or_default());
        if state.closed_idle {
            continue;
        }
        if heads.is_none() {
            heads = Some(remote_solve_heads()?);
        }
        // A part that fails to reach main holds back no other part.
        if let Err(e) = part.to_main(heads.as_deref().unwrap_or_default(), false) {
            log(cfg, &format!("{}: to main: {e}", part.item()));
            failed.push(e);
        }
    }
    if failed.is_empty() { Ok(()) } else { Err(failed.join("; ")) }
}

/// The puzzle pass when no run may start, with `STOP` set: an explainer that
/// started on an earlier pass is still advanced, collected and published,
/// open or closed, and none starts (B-51). With no explainer pending it costs
/// nothing.
pub fn explainers_pass(cfg: &Config) -> Result<(), String> {
    if !explain::explainer_pending(&cfg.home) {
        return Ok(());
    }
    let mut rigs = load_rigs(cfg)?;
    let lines = lines(cfg, &mut rigs)?;
    let versions = pass_versions(&lines.classes);
    let mut failed = Vec::new();
    let no_remote = AtomicBool::new(false);
    for listed in list_puzzle_issues("open")?.into_iter().chain(list_puzzle_issues("closed")?) {
        let Some(part) = Part::of(cfg, &listed, &rigs, &lines, &versions, &no_remote) else { continue };
        if let Err(e) = part.explain(false) {
            log(cfg, &format!("{}: explainer: {e}", part.item()));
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
    /// The seat's limits, its rig's or its role's (B-88).
    limits: rigs::Limits,
    /// Its class's name, `""` for an unnamed class, and the image it runs in (B-88).
    class: String,
    image: String,
    /// The harness flags built from the seat's prompt layers.
    flags: Vec<String>,
    /// The directory mounted at `/layers` for a Claude Code seat's appended prompt.
    layers_dir: Option<PathBuf>,
    /// The SHA-256 of the seat's recipe.
    recipe: String,
    /// The commit the seat's solve branch starts from: `main` as the round
    /// found it, or for part 2 the head of the part 1 branch its crate came from.
    base: String,
    /// The laptop a seat of line G runs on, through the remote runner; `None` on dev.
    remote: Option<RemoteTarget>,
    /// The harness and model adapters, which the remote runner sends in the bundle.
    appended: Option<String>,
    /// The model's `thinking` setting for the harness, which the remote runner sends in `seat.json`.
    thinking: Option<String>,
    /// The model's `[server]` table and `[omp]` keys, which the remote runner sends in `seat.json`.
    server: Option<Value>,
    omp: Option<Value>,
    /// A two-unit seat's plan unit (B-71), which the remote runner sends in the bundle.
    plan: Option<PlanUnit>,
    /// A graph seat's line graph and where its walk starts (B-78); `None` for one session.
    graph: Option<GraphSeat>,
    /// Why the seat does not run, as its verdict: a rerun's part 2 with `no part 1` (B-78).
    not_run: Option<&'static str>,
}

/// What a graph seat walks (B-78): its line's graph, the node it starts at, the graph's first or
/// a rework's `rework_from`, and that node's `{feedback}`.
struct GraphSeat {
    line: LineGraph,
    start: String,
    feedback: String,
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

/// The rejected answers a solver's prompt names: hasami's, and on a part 2 each of the day's
/// accepted part 1 answers in `part1` as `wrong`, as if AoC had rejected it there (B-72).
fn solver_rejected(thread: &PartThread, part1: &[String]) -> Vec<String> {
    let mut out = rejected(thread);
    for a in part1 {
        let named = format!("{a} (wrong)");
        if !out.contains(&named) {
            out.push(named);
        }
    }
    out
}

/// What a solver's `{feedback}` opens with, on where its workspace starts: its own code from its
/// last run on the part (`prior`), or for a graph line the `rework_keep` paths copied from it, when
/// any was (`kept`, B-78); or its own part 1 crate (`earlier`); or nothing, for an empty one.
fn start_note(prior: bool, rework_keep: Option<&[String]>, kept: usize, earlier: bool) -> String {
    match (prior, rework_keep) {
        (true, Some(keep)) if kept > 0 => format!(" This workspace holds {} from your line's last run on this part.", keep.join(", ")),
        (true, Some(_)) => String::new(),
        (true, None) => " This workspace holds your code from your last run on this part.".into(),
        (false, _) if earlier => " This workspace holds your own code for the earlier part; add the part 2 front matter and section to PLAN.md, then extend the code for this part, and make the binary print this part's answer.".into(),
        (false, _) => String::new(),
    }
}

/// The sentence of a solver's prompt that names the answers rejected on the part, or nothing when
/// none is.
fn rejected_note(rejected: &[String]) -> String {
    if rejected.is_empty() {
        return String::new();
    }
    format!(" Answers rejected for this part so far: {}.", rejected.join(", "))
}

/// The line `puzzle.md` holds in place of intake's `Input:` line, a link into the private data
/// repo that no seat can reach (B-73).
const NO_DOWNLOAD: &str = "Your puzzle input is /puzzle/input.txt. It is complete and exact: there is nothing to download.";

/// The issue's text as a seat reads it in `puzzle.md`, for the validator and every solver
/// (B-73). Intake's `Input:` line is replaced in place by [`NO_DOWNLOAD`], and emphasised code
/// loses its `*` ([`plain_code`]). Lines between ``` fences are kept as they are, and every line
/// keeps its ending. The issue's own text is unchanged.
fn seat_puzzle_md(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut fenced = false;
    for line in text.split_inclusive('\n') {
        let body = line.strip_suffix('\n').unwrap_or(line);
        let body = body.strip_suffix('\r').unwrap_or(body);
        let fence = body.trim_start().starts_with("```");
        if fenced || fence {
            out.push_str(body);
        } else if is_input_line(body) {
            out.push_str(NO_DOWNLOAD);
        } else {
            out.push_str(&plain_code(body));
        }
        out.push_str(&line[body.len()..]);
        fenced ^= fence;
    }
    out
}

/// Whether `line` is intake's `Input:` line: `Input: ` and a link, with nothing after it.
fn is_input_line(line: &str) -> bool {
    line.strip_prefix("Input: ").is_some_and(|url| url.starts_with("https://") && !url.contains(char::is_whitespace))
}

/// `line` with the `*` taken off emphasised code (B-73): emphasis that wraps an inline code span,
/// `` *`x`* ``, and a span that holds only emphasised text, `` `*x*` ``, both become `` `x` ``
/// for any non-empty `x`. Emphasis on prose, and a span that holds a lone `*`, stay.
fn plain_code(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(open) = rest.find('`') {
        let Some(len) = rest[open + 1..].find('`') else { break };
        let close = open + 1 + len;
        let (before, span, after) = (&rest[..open], &rest[open + 1..close], &rest[close + 1..]);
        let wrapped = !span.is_empty() && before.ends_with('*') && after.starts_with('*');
        let inner = span.strip_prefix('*').and_then(|s| s.strip_suffix('*')).filter(|x| !x.is_empty()).unwrap_or(span);
        out.push_str(if wrapped { &before[..before.len() - 1] } else { before });
        out.push('`');
        out.push_str(inner);
        out.push('`');
        rest = if wrapped { &after[1..] } else { after };
    }
    out.push_str(rest);
    out
}

struct Part<'a> {
    cfg: &'a Config,
    number: u64,
    issue: PuzzleIssue,
    rigs: &'a RigConfig,
    /// The pass's graph lines and refused lines (B-78).
    lines: &'a Lines,
    /// The rigs a rerun's `rig:<name>` labels limit it to (B-56): only they
    /// are seated, the suite is the part's newest earlier one, and neither the
    /// validator nor the explainer starts. `None` seats every rig.
    named: Option<Vec<String>>,
    /// The record's mode for every row of the part: `live` or `backfill`.
    mode: &'static str,
    /// The part's Control Tower, shared by the seats' threads.
    tower: Mutex<PartTower>,
    /// The pass's harness versions, read once per harness for the pass.
    versions: &'a PassVersions,
    /// Set once a seat of line G has started in the pass, so the pass stops the laptop's model
    /// at its end.
    remote_used: &'a AtomicBool,
    /// On a part 2, the day's accepted part 1 answers (B-72), read when the part's next step runs.
    part1: OnceLock<Vec<String>>,
}

impl<'a> Part<'a> {
    /// The part a listed issue asks for, or `None` (logged) for an issue
    /// that is not a valid puzzle issue from hasami.
    fn of(
        cfg: &'a Config,
        listed: &Listed,
        rigs: &'a RigConfig,
        lines: &'a Lines,
        versions: &'a PassVersions,
        remote_used: &'a AtomicBool,
    ) -> Option<Self> {
        let issue = match PuzzleIssue::parse_marked(&listed.author, &listed.body) {
            Ok((issue, _)) => issue,
            Err(e) => {
                log(cfg, &format!("puzzle issue #{} ignored: {e}", listed.number));
                return None;
            }
        };
        let named = match rerun_rigs(&listed.labels) {
            Ok(named) => named,
            Err(e) => {
                log(cfg, &format!("puzzle issue #{} ignored: {e}", listed.number));
                return None;
            }
        };
        let mode = mode_of(&listed.labels, issue.dry_run_year().is_some());
        let tower = Mutex::new(PartTower::open(&cfg.home, issue.day, issue.part, issue.dry_run_year()));
        Some(Part { cfg, number: listed.number, issue, rigs, lines, named, mode, tower, versions, remote_used, part1: OnceLock::new() })
    }
}

impl Part<'_> {
    fn item(&self) -> String {
        format!("day-{:02}-part-{} (#{})", self.issue.day, self.issue.part, self.number)
    }

    /// Whether `rig` runs on BladeRunner14, through the remote runner.
    fn hosted(&self, rig: &str) -> bool {
        placement(self.rigs.host(rig)) == Placement::Remote
    }

    /// Whether a seat of line G ran as two units and its plan unit wrote no `PLAN.md` (B-71).
    fn no_plan(&self, seat: &Seat) -> bool {
        self.hosted(&seat.rig.name) && RemoteFacts::read(&seat.run_dir).is_some_and(|f| f.no_plan())
    }

    /// The dropout a seat of line G ended with, from its run directory.
    fn dropout_of(&self, seat: &Seat) -> Option<Dropout> {
        if !self.hosted(&seat.rig.name) {
            return None;
        }
        RemoteFacts::read(&seat.run_dir).and_then(|f| f.dropout)
    }

    fn slug(&self) -> String {
        format!("day-{:02}-part-{}-i{}", self.issue.day, self.issue.part, self.number)
    }

    fn suite_dir(&self) -> PathBuf {
        self.cfg.home.join("suites").join(self.slug())
    }

    /// On a part 2, the answers the gate accepted on the day's part 1 issues, open or closed, live
    /// or rerun, each once (B-72); on a part 1, none. A part 1 issue counts when hasami wrote it for
    /// the same day of the same year, and its answer only when the gate's `accepted` verdict names
    /// one of its results ([`PartThread::accepted_answers`]).
    fn day_part1_answers(&self, gh: &GhCli) -> Result<Vec<String>, String> {
        if self.issue.part != 2 {
            return Ok(Vec::new());
        }
        let mut answers = Vec::new();
        for listed in list_puzzle_issues("open")?.into_iter().chain(list_puzzle_issues("closed")?) {
            let Ok((issue, _)) = PuzzleIssue::parse_marked(&listed.author, &listed.body) else { continue };
            if (issue.day, issue.part, issue.dry_run_year()) != (self.issue.day, 1, self.issue.dry_run_year()) {
                continue;
            }
            let comments = gh.comments(listed.number).map_err(|e| e.to_string())?;
            for a in PartThread::read(1, &comments).accepted_answers() {
                if !answers.contains(&a) {
                    answers.push(a);
                }
            }
        }
        Ok(answers)
    }

    /// The day's accepted part 1 answers [`Part::go`] read, or none before it has.
    fn part1_answers(&self) -> &[String] {
        self.part1.get().map_or(&[], Vec::as_slice)
    }

    /// The [`Quorum`] an agreement on the part needs, from its mode, its suite as it stands and
    /// the lines' models (B-70).
    fn quorum(&self) -> Quorum {
        quorum(self.mode, suite_has_cases(&self.suite_dir()), self.rigs)
    }

    fn state_path(&self) -> PathBuf {
        self.cfg.home.join("state").join(format!("puzzle-{}.json", self.slug()))
    }

    /// Where the rig's crate lives: `2026/rigs/<rig>/day-NN`, or
    /// `dryrun/YYYY/rigs/<rig>/day-NN` for a dry run.
    fn crate_dir(&self, rig: &str) -> String {
        self.issue.crate_dir(rig)
    }

    fn save(&self, state: &PartState) -> Result<(), String> {
        let path = self.state_path();
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        write_atomic(&path, &state.to_json())
    }

    /// Runs the part's next step, and says whether an answer of the part is at the gate.
    fn go(&self) -> Result<bool, String> {
        let cfg = self.cfg;
        let gh = GhCli::new(DATA_REPO).with_log(cfg.home.join("logs/controller.log"));
        let comments = gh.comments(self.number).map_err(|e| e.to_string())?;
        let thread = PartThread::read(self.issue.part, &comments);
        let _ = self.part1.set(self.day_part1_answers(&gh)?);
        let bounds = thread.bounds_with(self.part1_answers());
        let suite_dir = self.suite_dir();
        fs::create_dir_all(&suite_dir).map_err(|e| e.to_string())?;
        write_atomic(&suite_dir.join("bounds.toml"), &bounds.render())?;
        if self.named.is_some() {
            let (day, part) = (self.issue.day, self.issue.part);
            if let Some((from, n)) = take_earlier_suite(&cfg.home.join("suites"), &suite_dir, day, part, self.number)? {
                log(cfg, &format!("{}: suite of {n} cases from {}", self.item(), from.display()));
            }
        }

        let mut state = PartState::from_json(&fs::read_to_string(self.state_path()).unwrap_or_default());
        let mut plan = self.plan(&thread, &state);
        self.skip_held(&mut plan);
        if self.skip_budget_out(&mut plan, &mut state) {
            self.save(&state)?;
        }
        if plan.is_empty() {
            // Every seat of the last pass has finished, since a pass waits
            // for its runs. With no answer at the gate, nothing passed the
            // suite, so the controller acts on the suite's own results.
            if thread.at_the_gate() {
                self.tower().state("gate");
                return Ok(true);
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
        let solvers_rejected = solver_rejected(&thread, self.part1_answers());
        let mut seats = Vec::new();
        if plan.validator {
            let mut feedback = String::new();
            if !rejected.is_empty() {
                feedback.push_str(&format!(
                    "AoC has rejected these answers on the real input: {}. Re-read the puzzle and check its examples again.",
                    rejected.join(", ")
                ));
            }
            seats.extend(self.validator_seat(&ctx, &state, &feedback)?);
        }
        for SolverPlan { rig: name, feedback, .. } in &plan.solvers {
            let mut extra = String::new();
            for (answer, word) in feedback {
                extra.push_str(&format!(" Your earlier answer {answer} was judged {word}."));
            }
            extra.push_str(&rejected_note(&solvers_rejected));
            // A graph line's round after a rejection is a rework (B-78): it starts at the graph's
            // rework_from, on its rework_keep paths from the line's last run.
            let rework = !feedback.is_empty() && self.lines.graphs.contains_key(name);
            let prior = if rework { self.last_workspace(name).map(|(ws, _)| ws) } else { None };
            seats.extend(self.solver_seat(&ctx, &state, name, &extra, &[], prior.as_deref(), rework)?);
        }
        self.round(&ctx, &seats, &gh, &mut state)
    }

    /// The rigs the part seats: every rig in `rigs.toml`, or only those a
    /// rerun's `rig:` labels name, but a line whose graph the pass refused (B-78).
    fn seated(&self) -> Vec<String> {
        self.rigs
            .rigs
            .iter()
            .map(|r| r.name.clone())
            .filter(|name| self.named.as_ref().is_none_or(|named| named.contains(name)))
            .filter(|name| !self.lines.refused.contains_key(name))
            .collect()
    }

    /// The runs to start on the part: [`plan_part_with`] over the seated rigs, each with its own
    /// runs (B-88). A
    /// rerun limited to named rigs checks them against the earlier suite, so
    /// it never starts the validator.
    fn plan(&self, thread: &PartThread, state: &PartState) -> PartPlan {
        let mut plan = plan_part_with(thread, &self.seated(), state, suite_written(&self.suite_dir()), &|seat| self.rigs.limits(seat).runs);
        if self.named.is_some() {
            plan.validator = false;
        }
        plan
    }

    /// Takes out of `plan` each line the hold file names (B-65), logging
    /// `<rig> held` for each, and logs and ignores a name the rig config does
    /// not hold. Nothing is recorded, so the line is seated again on a part
    /// planned once its name is gone. A rerun limited to named lines holds
    /// nothing: naming them is the choice to run them.
    fn skip_held(&self, plan: &mut PartPlan) {
        if self.named.is_some() {
            return;
        }
        let Ok(text) = fs::read_to_string(self.cfg.home.join(controller::HOLD_FILE)) else { return };
        let rigs: Vec<String> = self.rigs.rigs.iter().map(|r| r.name.clone()).collect();
        let (held, unknown) = controller::held_lines(&text, &rigs);
        for name in &unknown {
            log(self.cfg, &format!("{}: the hold file names {name:?}, which config/rigs.toml does not hold: ignored", self.item()));
        }
        plan.solvers.retain(|s| {
            let keep = !held.contains(&s.rig);
            if !keep {
                log(self.cfg, &format!("{}: {} held", self.item(), s.rig));
            }
            keep
        });
    }

    /// Takes out of `plan` each seat whose proxy key has less left than its
    /// `min_left_usd` (B-88), and records it `budget-out` on the part, so it is never started
    /// or rerun there (docs/plan.md#controller, B-41). The other seats start
    /// as planned. Says whether any seat was taken out.
    fn skip_budget_out(&self, plan: &mut PartPlan, state: &mut PartState) -> bool {
        let mut skipped = Vec::new();
        if plan.validator && !self.has_budget(VALIDATOR) {
            plan.validator = false;
            state.validator.budget_out = true;
            skipped.push(VALIDATOR.to_string());
        }
        plan.solvers.retain(|s| {
            if self.has_budget(&s.rig) {
                return true;
            }
            state.rigs.entry(s.rig.clone()).or_default().budget_out = true;
            skipped.push(s.rig.clone());
            false
        });
        for seat in &skipped {
            let min = self.rigs.limits(seat).min_left_usd;
            log(self.cfg, &format!("{}: {seat} skipped, {}: its key has less than ${min:.2} left", self.item(), controller::budget::BUDGET_OUT));
        }
        !skipped.is_empty()
    }

    /// Whether the key of the seat `name`, a rig or a role, has its `min_left_usd` left.
    fn has_budget(&self, name: &str) -> bool {
        crate::has_budget(self.cfg, &self.rigs.key(name), self.rigs.limits(name).min_left_usd)
    }

    /// Once the gate has accepted the part and every seat's run on it has
    /// ended, opens and merges a PR of each rig's last branch for the part
    /// that is not on `main` yet, so `main` holds every rig's crate side by
    /// side, the wrong and the failing ones included. `open` says the issue
    /// is open, so a seat may still have a run to start; a closed issue
    /// starts none. The tips already on `main` are kept in the state, so a
    /// part with nothing new costs one `git ls-remote`.
    fn to_main(&self, heads: &[(String, String)], open: bool) -> Result<(), String> {
        let mut state = PartState::from_json(&fs::read_to_string(self.state_path()).unwrap_or_default());
        if !open && state.closed_idle {
            return Ok(());
        }
        let (day, part) = (self.issue.day, self.issue.part);
        let names: Vec<&str> = heads.iter().map(|(b, _)| b.as_str()).collect();
        let tips: Vec<String> = self
            .rigs
            .rigs
            .iter()
            .filter_map(|r| controller::last_branch(&names, day, part, &r.name, Some(self.number)))
            .filter_map(|b| heads.iter().find(|(n, _)| *n == b).map(|(_, tip)| format!("{b}@{tip}")))
            .collect();
        if tips.iter().all(|t| state.merged.contains(t)) {
            // A closed issue starts no run, so no later branch can follow.
            if !open {
                state.closed_idle = true;
                self.save(&state)?;
            }
            return Ok(());
        }
        let gh = GhCli::new(DATA_REPO).with_log(self.cfg.home.join("logs/controller.log"));
        let comments = gh.comments(self.number).map_err(|e| e.to_string())?;
        let thread = PartThread::read(part, &comments);
        if !thread.accepted() {
            if !open {
                state.closed_idle = true;
                self.save(&state)?;
            }
            return Ok(());
        }
        if open {
            if !self.plan(&thread, &state).is_empty() {
                log(self.cfg, &format!("{}: accepted, but a seat has a run to start; nothing goes to main yet", self.item()));
                return Ok(());
            }
        }

        let work = self.cfg.home.join(format!("work/{}-main-{}", self.slug(), now()));
        let _ = fs::remove_dir_all(&work);
        fs::create_dir_all(&work).map_err(|e| e.to_string())?;
        let clone = work.join("data");
        let mut failed: Vec<String> = Vec::new();
        let merged = (|| {
            sh("git", &["clone", "-q", &format!("git@github.com:{DATA_REPO}.git"), &clone.display().to_string()], None)?;
            let all = origin_solve_branches(&clone)?;
            for rig in &self.rigs.rigs {
                let dir = self.crate_dir(&rig.name);
                let holding: Vec<&str> = all
                    .iter()
                    .map(String::as_str)
                    .filter(|b| controller::solve_branch_run(b, day, part, &rig.name).is_some_and(|(i, _)| i == self.number))
                    .filter(|b| holds(&clone, &format!("origin/{b}"), &dir))
                    .collect();
                let Some(branch) = controller::last_branch(&holding, day, part, &rig.name, Some(self.number)) else { continue };
                if git_ok(&clone, &["merge-base", "--is-ancestor", &format!("origin/{branch}"), "origin/main"]) {
                    continue;
                }
                // A merge that fails holds back no other branch: it is
                // logged and retried on the next pass.
                if let Err(e) = self.merge_pr(&branch) {
                    log(self.cfg, &format!("{}: {branch} not merged into main, retried on the next pass: {e}", self.item()));
                    failed.push(branch);
                }
            }
            Ok::<(), String>(())
        })();
        let _ = fs::remove_dir_all(&work);
        merged?;
        for t in tips {
            let branch = t.rsplit_once('@').map_or(t.as_str(), |(b, _)| b);
            if !state.merged.contains(&t) && !failed.iter().any(|f| f == branch) {
                state.merged.push(t);
            }
        }
        // A closed issue starts no run, so no later branch can follow; one
        // with a failed merge is looked at again on the next pass.
        state.closed_idle = !open && failed.is_empty();
        self.save(&state)
    }

    /// Opens a PR of `branch` into `main` and merges it, unless one is
    /// merged already; an open one is merged.
    fn merge_pr(&self, branch: &str) -> Result<(), String> {
        let (day, part) = (self.issue.day, self.issue.part);
        let title = format!("chore(day-{day:02}): part {part}, a rig's crate for comparison");
        let body = format!(
            "The gate accepted day {day} part {part} (issue #{}). This puts the rig's crate on `main` beside the others; the record and the gate's scores say which crates were right.",
            self.number
        );
        self.merge_pr_titled(branch, &title, &body)
    }

    /// [`Part::merge_pr`] with the PR's own title and body.
    fn merge_pr_titled(&self, branch: &str, title: &str, body: &str) -> Result<(), String> {
        let listed = sh(
            "gh",
            &["pr", "list", "--repo", DATA_REPO, "--head", branch, "--state", "all", "--json", "number,url,state"],
            None,
        )?;
        let prs: Value = serde_json::from_str(&listed).map_err(|e| format!("gh pr list: {e}"))?;
        let prs = prs.as_array().cloned().unwrap_or_default();
        if prs.iter().any(|p| p["state"] == "MERGED") {
            return Ok(());
        }
        let url = match prs.iter().find(|p| p["state"] == "OPEN").and_then(|p| p["url"].as_str()) {
            Some(url) => url.to_string(),
            None => {
                let out = sh(
                    "gh",
                    &["pr", "create", "--repo", DATA_REPO, "--base", "main", "--head", branch, "--title", title, "--body", body],
                    None,
                )?;
                out.lines().rev().find(|l| l.starts_with("https://")).ok_or("gh pr create printed no URL")?.to_string()
            }
        };
        sh("gh", &["pr", "merge", &url, "--repo", DATA_REPO, "--merge"], None)
            .map_err(|e| format!("merge of {branch} ({url}) failed: {e}"))?;
        log(self.cfg, &format!("{}: merged {branch} into main ({url})", self.item()));
        Ok(())
    }

    fn tower(&self) -> std::sync::MutexGuard<'_, PartTower> {
        self.tower.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The work and record directories of a round, the data repo cloned at
    /// main, and the puzzle as the rigs see it.
    fn prepare(&self) -> Result<Ctx, String> {
        let cfg = self.cfg;
        let slug = self.slug();
        // Two rounds of a part in the same second (a pass whose seats all end at
        // once) each get their own directories: the later takes the next second.
        let mut ts = now();
        while cfg.home.join(format!("work/{slug}-{ts}")).exists() || cfg.home.join(format!("records/{slug}-{ts}")).exists() {
            ts += 1;
        }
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
        // input as well, the validator only the text, each cleaned (B-73).
        let puzzle = work.join("puzzle");
        let puzzle_text = work.join("puzzle-text");
        let text = seat_puzzle_md(&self.issue.text);
        for d in [&puzzle, &puzzle_text] {
            fs::create_dir_all(d).map_err(|e| e.to_string())?;
            fs::write(d.join("puzzle.md"), &text).map_err(|e| e.to_string())?;
        }
        fs::write(puzzle.join("input.txt"), &input).map_err(|e| e.to_string())?;
        Ok(Ctx { work, records, data, base, input, puzzle, puzzle_text, ts })
    }

    /// Starts `seats` in parallel and checks each solver as soon as its run
    /// ends and the suite is in place: at once when the round has no
    /// validator, else once the validator's suite is taken, in the order the
    /// solvers finished. After each check every line whose answer another
    /// line printed is commented by consensus at once, while the other seats
    /// run on (B-59), so the result comments arrive in the order the lines
    /// agreed. Each solver's last answer and failed cases go into the part's
    /// state file.
    fn round(&self, ctx: &Ctx, seats: &[Seat], gh: &GhCli, state: &mut PartState) -> Result<bool, String> {
        let cfg = self.cfg;
        let suite_dir = self.suite_dir();
        let has_solvers = seats.iter().any(|s| !s.validator);
        // Every solver seat on a part runs with the same recipe; a mismatch is
        // recorded on the part (docs/plan.md#prompt-layers).
        for seat in seats.iter().filter(|s| !s.validator) {
            if state.ran_recipe(&seat.recipe) {
                log(cfg, &format!("{}: recipe mismatch: the solver seats ran with recipes {:?}", self.item(), state.recipes));
            }
        }
        self.save(state)?;
        {
            let mut t = self.tower();
            t.state(if seats.iter().any(|s| s.validator) { "suite" } else { "solving" });
            for seat in seats {
                t.run_started(&seat.rig.name, &seat.rig.harness, &seat.rig.model);
            }
        }
        let tower = &self.tower;
        let lock = move || tower.lock().unwrap_or_else(|e| e.into_inner());
        let round_started = Instant::now();
        // Each seat's result comes back as soon as its run ends, so a rig is
        // checked, and commented once another line agrees, without waiting
        // for the other seats, first past the post (docs/plan.md#controller).
        // A solver that ends before the round's validator waits in `waiting`,
        // in finishing order, until the suite is in place.
        let mut outcomes: Vec<Option<Result<RunResult, String>>> = seats.iter().map(|_| None).collect();
        let mut ended = Ended::default();
        let mut check_seconds = 0.0;
        thread::scope(|s| -> Result<(), String> {
            let (tx, rx) = mpsc::channel::<(usize, Result<RunResult, String>)>();
            for (i, seat) in seats.iter().enumerate() {
                let tx = tx.clone();
                s.spawn(move || {
                    let spec = RunSpec {
                        name: seat.name.clone(),
                        image: seat.image.clone(),
                        rig: seat.rig.clone(),
                        workspace: seat.ws.clone(),
                        puzzle_dir: Some(seat.puzzle.clone()),
                        network: NETWORK.into(),
                        proxy_key: seat.key.clone(),
                        proxy_base_url: PROXY_IN_NETWORK.into(),
                    };
                    let limits = Limits::of(&seat.limits);
                    let rig = seat.rig.name.as_str();
                    let started = Instant::now();
                    let started_at = epoch_seconds();
                    if seat.remote.is_some() {
                        self.remote_used.store(true, Ordering::SeqCst);
                        lock().seat_host(rig, remote::HOST);
                    }
                    lock().live_start(rig, now());
                    let r = match (&seat.remote, &seat.graph) {
                        // A seat that does not run, as a rerun's part 2 with no part 1 (B-78).
                        _ if seat.not_run.is_some() => Err(seat.not_run.unwrap_or_default().to_string()),
                        // Line G on BladeRunner14: the laptop shows up once its stream flows, and
                        // afterwards as its dropout left it.
                        (Some(target), _) => {
                            let mut first = true;
                            let r = RemoteRunner::for_run(&seat.run_dir, target.clone())
                                .with_layers(seat.appended.clone(), seat.thinking.clone())
                                .with_settings(seat.server.clone(), seat.omp.clone())
                                .with_plan(seat.plan.clone())
                                .run_observed(&spec, &limits, &mut |line| {
                                    let mut t = lock();
                                    if std::mem::take(&mut first) {
                                        t.host_state("up", true);
                                    }
                                    t.live_event(rig, line, now());
                                })
                                .map_err(|e| e.to_string());
                            let word = self.dropout_of(seat).map_or("up", Dropout::host_state);
                            lock().host_state(word, false);
                            r
                        }
                        // A graph line (B-78): its nodes, one container after another.
                        (None, Some(g)) => self.run_graph(seat, g, &spec, &limits, &mut |line| lock().live_event(rig, line, now())),
                        (None, None) => DockerRunner::for_run(&seat.run_dir)
                            .with_layers(seat.flags.clone(), seat.layers_dir.clone())
                            .run_observed(&spec, &limits, &mut |line| lock().live_event(rig, line, now()))
                            .map_err(|e| e.to_string()),
                    };
                    // The run's start and end, for its record's wall time.
                    let ended_at = epoch_seconds().max(started_at);
                    if let Err(e) = set_time(&seat.run_dir, "started_at", started_at)
                        .and_then(|()| set_time(&seat.run_dir, "ended_at", ended_at))
                    {
                        log(cfg, &format!("{}: {rig} times not kept: {e}", self.item()));
                    }
                    {
                        let mut t = lock();
                        t.live_end(rig);
                        let counters = r.as_ref().map(|x| x.counters.clone()).unwrap_or_default();
                        let stage = if seat.validator { "suite" } else { "solve" };
                        t.run_ended(rig, stage, started.elapsed().as_secs_f64(), &counters);
                        // The suite is in: the part is the solvers' now.
                        if seat.validator && t.live_seats() > 0 {
                            t.state("solving");
                        }
                    }
                    let _ = tx.send((i, r));
                });
            }
            drop(tx);

            let mut suite_ready = !seats.iter().any(|s| s.validator);
            let mut waiting: Vec<usize> = Vec::new();
            // A seat whose thread panicked never reports, so the channel
            // closes once every other seat has.
            for (i, r) in rx {
                let Some(seat) = seats.get(i) else { continue };
                outcomes[i] = Some(r);
                if seat.validator {
                    self.take_suite(seat, outcomes[i].as_ref().expect("just set"), &suite_dir, state)?;
                    suite_ready = true;
                    for j in std::mem::take(&mut waiting) {
                        let started = Instant::now();
                        self.seat_ended(j, seats, &outcomes, ctx, gh, state, &mut ended);
                        check_seconds += started.elapsed().as_secs_f64();
                    }
                } else if suite_ready {
                    let started = Instant::now();
                    self.seat_ended(i, seats, &outcomes, ctx, gh, state, &mut ended);
                    check_seconds += started.elapsed().as_secs_f64();
                } else {
                    waiting.push(i);
                }
            }
            // A validator that never reported leaves its waiting solvers to
            // be checked against the suite already in place.
            for j in waiting {
                let started = Instant::now();
                self.seat_ended(j, seats, &outcomes, ctx, gh, state, &mut ended);
                check_seconds += started.elapsed().as_secs_f64();
            }
            Ok(())
        })?;
        if has_solvers {
            let mut t = self.tower();
            t.stage("solve", round_started.elapsed().as_secs_f64());
            t.state("checking");
        }
        let check_started = Instant::now();
        let Ended { checks, earlier } = ended;
        let solved: Vec<(&Seat, Option<&RunResult>, Checked)> = checks
            .into_iter()
            .map(|(i, checked)| (&seats[i], outcomes[i].as_ref().and_then(|r| r.as_ref().ok()), checked))
            .collect();
        self.save(state)?;

        // Every other finished rig's crate goes to its branch too, a failing
        // one included, so it can reach `main` once the part is accepted.
        for (seat, run, checked) in &solved {
            if checked.gate_path.is_none() {
                self.push_unsent(seat, *run, ctx, checked);
            }
        }
        let at_gate = solved.iter().any(|(_, _, c)| c.gate_path.is_some()) || earlier.iter().any(|(_, c)| c.gate_path.is_some());
        if has_solvers {
            let mut t = self.tower();
            t.stage("check", check_seconds + check_started.elapsed().as_secs_f64());
            if at_gate {
                t.state("gate");
            }
        }
        for (seat, run, checked) in &solved {
            self.record(seat, *run, checked)?;
        }
        for (seat, checked) in &earlier {
            self.record(seat, None, checked)?;
        }
        self.save(state)?;
        Ok(at_gate)
    }

    /// Runs a graph seat (B-78): walks its line's graph on the seat's workspace from its start
    /// node, within the seat's `limits`, then keeps the seat's streams and its graph record in its
    /// run directory for the row. The seat's run reads as one session's would.
    fn run_graph(&self, seat: &Seat, g: &GraphSeat, spec: &RunSpec, limits: &Limits, on_line: &mut dyn FnMut(&str)) -> Result<RunResult, String> {
        let roots = prompts::roots(&self.cfg.home);
        let mut nodes = NodeSessions { part: self, seat, spec, roots: &roots, on_line };
        let walked = graph_run::walk(&g.line.graph, &g.start, g.feedback.clone(), &seat.ws, *limits, &mut nodes);
        let ran: Vec<&str> = walked.visits.iter().map(|v| v.node.as_str()).collect();
        log(self.cfg, &format!("{}: {} ran {} and ended at {}", self.item(), seat.rig.name, ran.join(", "), walked.end.word()));
        let prices = config_text(self.cfg, "litellm.yaml").and_then(|t| Prices::from_litellm_yaml(&t).ok());
        let dockerfile = fs::read_to_string("images/puzzle/Dockerfile").ok();
        let kept = graph_run::gather(&seat.run_dir, &walked).and_then(|()| {
            GraphRecord::of(&g.line, &walked, &seat.run_dir, prices.as_ref())
                .with_versions(&seat.run_dir, |harness, stream| node_version(self.versions, harness, stream, dockerfile.as_deref()))
                .write(&seat.run_dir)
        });
        if let Err(e) = kept {
            log(self.cfg, &format!("{}: {} graph record not kept: {e}", self.item(), seat.rig.name));
        }
        walked.result()
    }

    /// Whether a graph seat's last node had no edge to take (B-78).
    fn no_route(&self, seat: &Seat) -> bool {
        GraphRecord::read(&seat.run_dir).is_some_and(|g| g.no_route())
    }

    /// Takes the validator's suite into the part's suite directory once its
    /// run has finished, and records the run.
    fn take_suite(&self, seat: &Seat, r: &Result<RunResult, String>, suite_dir: &Path, state: &mut PartState) -> Result<(), String> {
        let cfg = self.cfg;
        log(cfg, &format!("{}: validator {}", self.item(), status_word(r)));
        let verdict = if crate::refused_for_budget(&seat.run_dir) {
            // With the validator out, answers reach the gate by consensus alone (B-41).
            state.validator.budget_out = true;
            log(cfg, &format!("{}: validator {}: the proxy refused its run for the budget", self.item(), controller::budget::BUDGET_OUT));
            controller::budget::BUDGET_OUT.to_string()
        } else if matches!(r, Ok(RunResult { status: RunStatus::Finished, .. })) {
            let n = harvest_suite(&seat.ws.join("suite"), suite_dir)?;
            fs::write(suite_dir.join(VALIDATED_MARKER), "").map_err(|e| e.to_string())?;
            log(cfg, &format!("{}: suite of {n} cases", self.item()));
            format!("suite of {n} cases")
        } else {
            status_word(r)
        };
        let checked = Checked { verdict, ..Checked::default() };
        self.record(seat, r.as_ref().ok(), &checked)
    }

    /// Checks one solver's finished run against the suite in place, which on
    /// a rerun pushes and comments an answer that passes, and keeps its
    /// answer and failed cases in the state.
    fn check_seat(&self, seat: &Seat, r: &Result<RunResult, String>, ctx: &Ctx, gh: &GhCli, state: &mut PartState) -> Checked {
        let cfg = self.cfg;
        log(cfg, &format!("{}: {} {}", self.item(), seat.rig.name, status_word(r)));
        if let Some(word) = seat.not_run {
            // A seat that did not run has no answer and nothing to check (B-78).
            let checked = Checked { verdict: word.into(), ..Checked::default() };
            self.remember(state, &seat.rig.name, &checked);
            return checked;
        }
        if let Some(d) = self.dropout_of(seat) {
            // A dropout ends G's seat and nothing else: no answer, never rerun on the part, and
            // the other seats go on as if it had not run (docs/plan.md#line-g-on-bladerunner14).
            log(cfg, &format!("{}: {} dropout, {}", self.item(), seat.rig.name, d.reason()));
            let checked = Checked { verdict: "dropout".into(), ..Checked::default() };
            self.remember(state, &seat.rig.name, &checked);
            state.rigs.entry(seat.rig.name.clone()).or_default().dropout = true;
            return checked;
        }
        if crate::refused_for_budget(&seat.run_dir) {
            // The proxy refused the run for its key's budget: the seat is
            // `budget-out` on the part, never rerun and no failure (B-41).
            let checked = Checked {
                verdict: controller::budget::BUDGET_OUT.into(),
                run: r.as_ref().ok().cloned(),
                ..Checked::default()
            };
            log(cfg, &format!("{}: {} {}: the proxy refused its run for the budget", self.item(), seat.rig.name, checked.verdict));
            self.remember(state, &seat.rig.name, &checked);
            state.rigs.entry(seat.rig.name.clone()).or_default().budget_out = true;
            return checked;
        }
        let outcome = match r {
            // A two-unit seat whose plan unit wrote no PLAN.md ran no build unit: no answer (B-71).
            Ok(run @ RunResult { status: RunStatus::Finished, .. }) if self.no_plan(seat) => {
                Ok(Checked { verdict: NO_PLAN.into(), run: Some(run.clone()), ..Checked::default() })
            }
            // A graph seat whose last node had no edge to take ended with no answer (B-78).
            Ok(run @ RunResult { status: RunStatus::Finished, .. }) if self.no_route(seat) => {
                Ok(Checked { verdict: NO_ROUTE.into(), run: Some(run.clone()), ..Checked::default() })
            }
            // A seat stopped at the wall clock may have left a correct crate, so it is checked as a
            // finished one is, and its row says so (B-74); one stopped by its tokens is not.
            Ok(run @ RunResult { status: RunStatus::Finished | RunStatus::WallClock, .. }) => self.check(seat, Some(run), ctx, gh),
            Ok(run) => Ok(Checked::stopped(run)),
            Err(e) => Ok(Checked { verdict: format!("run failed: {e}"), ..Checked::default() }),
        };
        let checked = outcome.unwrap_or_else(|e| Checked { verdict: format!("check failed: {e}"), ..Checked::default() });
        log(cfg, &format!("{}: {} {}", self.item(), seat.rig.name, checked.verdict));
        self.remember(state, &seat.rig.name, &checked);
        if let Some((n, m)) = checked.suite {
            let passed = checked.failed.is_empty();
            let mut t = self.tower();
            t.seat_outcome(&seat.rig.name, passed);
            t.suite_check(&seat.rig.name, passed.then_some((n, m)));
        }
        checked
    }

    /// Checks solver seat `j` of the round, whose run has ended, against the
    /// suite in place, then comments by consensus every line that now agrees
    /// with another (B-59), while the other seats run on.
    #[allow(clippy::too_many_arguments)]
    fn seat_ended(
        &self,
        j: usize,
        seats: &[Seat],
        outcomes: &[Option<Result<RunResult, String>>],
        ctx: &Ctx,
        gh: &GhCli,
        state: &mut PartState,
        ended: &mut Ended,
    ) {
        let checked = self.check_seat(&seats[j], outcomes[j].as_ref().expect("received"), ctx, gh, state);
        ended.checks.push((j, checked));
        self.vote(seats, outcomes, ctx, gh, state, ended);
    }

    /// Pushes and comments by consensus each line [`to_comment_under`] picks from
    /// the thread as it is now: a line of this round from its own seat, and a
    /// line whose answer came from an earlier round from its last workspace,
    /// kept in `ended` with what was done for its record. A seat of this
    /// round still running waits until it ends. An answer that a run of this
    /// round sent to the gate by the suite, on a rerun, takes no consensus
    /// comment. A push or comment that fails is logged for its line and holds
    /// back no other line, so the round still writes every seat's row (B-49),
    /// and the next seat to end tries it again.
    fn vote(
        &self,
        seats: &[Seat],
        outcomes: &[Option<Result<RunResult, String>>],
        ctx: &Ctx,
        gh: &GhCli,
        state: &PartState,
        ended: &mut Ended,
    ) {
        if controller::consensus(state).is_empty() {
            return;
        }
        let thread = match gh.comments(self.number) {
            Ok(comments) => PartThread::read(self.issue.part, &comments),
            Err(e) => {
                log(self.cfg, &format!("{}: agreement not checked: {e}", self.item()));
                return;
            }
        };
        let names: Vec<String> = seats.iter().map(|s| s.rig.name.clone()).collect();
        let checked: Vec<usize> = ended.checks.iter().map(|(i, _)| *i).collect();
        let running = running(&names, &checked);
        // First past the post: the lines are commented in the order their
        // seats ended, a line from an earlier round first.
        let mut picks = to_comment_under(state, &thread.bounds_with(self.part1_answers()), &thread, &running, &self.quorum());
        picks.sort_by_key(|(_, name)| ended.checks.iter().position(|(i, _)| &seats[*i].rig.name == name));
        for (answer, name) in picks {
            if passed_the_suite(ended.checks.iter().map(|(_, c)| c), &answer) {
                // On a rerun the answer is at the gate by the suite already; a
                // rig that failed an example adds nothing to it, and its record
                // keeps the examples it failed with no path to the gate.
                continue;
            }
            if let Some((i, checked)) = ended.checks.iter_mut().find(|(i, _)| seats[*i].rig.name == name) {
                if checked.gate_path.is_some() {
                    continue;
                }
                let run = outcomes[*i].as_ref().and_then(|r| r.as_ref().ok());
                match self.comment_consensus(&seats[*i], run, ctx, gh, &answer, &checked.examples_failed) {
                    Ok(verdict) => {
                        checked.verdict = verdict;
                        checked.gate_path = Some("consensus");
                        log(self.cfg, &format!("{}: {name} {}", self.item(), checked.verdict));
                    }
                    Err(e) => log(self.cfg, &format!("{}: {name} consensus on {answer} not sent: {e}", self.item())),
                }
                continue;
            }
            let Some(rig) = self.rigs.rigs.iter().find(|r| r.name == name) else { continue };
            let class = self.lines.equipped.get(&name).map(|e| e.class_name.clone()).unwrap_or_default();
            let Some((ws, run_dir)) = self.last_workspace(&name) else {
                log(self.cfg, &format!("{}: {name} agrees on {answer} but has no workspace to push", self.item()));
                continue;
            };
            let base = match self.branch_base(ctx, &name) {
                Ok((base, _)) => base,
                Err(e) => {
                    log(self.cfg, &format!("{}: {name} consensus on {answer} not sent: {e}", self.item()));
                    continue;
                }
            };
            let seat = Seat {
                rig: rig.clone(),
                validator: false,
                run: state.rigs.get(&name).map_or(1, |s| s.runs),
                name: String::new(),
                ws,
                puzzle: ctx.puzzle.clone(),
                run_dir,
                key: String::new(),
                limits: self.rigs.limits(&name),
                class,
                image: String::new(),
                flags: Vec::new(),
                layers_dir: None,
                recipe: String::new(),
                base,
                remote: None,
                appended: None,
                thinking: None,
                server: None,
                omp: None,
                plan: None,
                graph: None,
                not_run: None,
            };
            let failed = examples_failed(&state.rigs.get(&name).map(|s| s.failed.clone()).unwrap_or_default());
            let verdict = match self.comment_consensus(&seat, None, ctx, gh, &answer, &failed) {
                Ok(v) => v,
                Err(e) => {
                    log(self.cfg, &format!("{}: {name} consensus on {answer} not sent: {e}", self.item()));
                    continue;
                }
            };
            log(self.cfg, &format!("{}: {name} {verdict}", self.item()));
            let checked = Checked {
                verdict,
                answer: Some(answer.clone()),
                examples_failed: failed,
                gate_path: Some("consensus"),
                ..Checked::default()
            };
            ended.earlier.push((seat, checked));
        }
    }

    /// Pushes a rig's crate and its record on its solve branch, and comments
    /// its answer as a consensus result.
    fn comment_consensus(
        &self,
        seat: &Seat,
        run: Option<&RunResult>,
        ctx: &Ctx,
        gh: &GhCli,
        answer: &str,
        failed: &[String],
    ) -> Result<String, String> {
        let branch = solve_branch(self.issue.day, self.issue.part, &seat.rig.name, self.number, seat.run);
        if result_comment(&seat.rig.name, self.issue.part, &branch, &seat.base, &seat.base, answer).is_none() {
            return Ok("answer does not fit the result format".into());
        }
        let path = GatePath { name: "consensus", failed };
        let commit = self
            .push(seat, &ctx.data, &branch, Some(answer), run, "consensus", Some(path.name), path.failed)
            .map_err(|e| format!("push failed: {e}"))?;
        let comment = result_comment(&seat.rig.name, self.issue.part, &branch, &seat.base, &commit, answer)
            .ok_or("the result comment does not round-trip")?;
        let posted = post_result_with_retry(gh, self.number, &comment, &mut std::thread::sleep).map_err(|e| e.to_string())?;
        Ok(match posted {
            Posted::New => format!("consensus on {answer}; commented {commit} on {branch}"),
            Posted::AlreadyThere => format!("consensus on {answer}; {commit} already commented"),
        })
    }

    /// Pushes the crate and record of a rig whose answer did not reach the
    /// gate to the run's branch, uncommented. A workspace with no crate has
    /// nothing to push, and a failed push is logged, since it holds back no
    /// other rig.
    fn push_unsent(&self, seat: &Seat, run: Option<&RunResult>, ctx: &Ctx, checked: &Checked) {
        if !has_crate(&seat.ws) {
            log(self.cfg, &format!("{}: {} left no crate to push", self.item(), seat.rig.name));
            return;
        }
        let branch = solve_branch(self.issue.day, self.issue.part, &seat.rig.name, self.number, seat.run);
        let run = run.or(checked.run.as_ref());
        let pushed = self.push(seat, &ctx.data, &branch, checked.answer.as_deref(), run, &checked.verdict, None, &checked.examples_failed)
            .map(|commit| format!("pushed {commit} on {branch}, uncommented"));
        log(self.cfg, &format!("{}: {} {}", self.item(), seat.rig.name, pushed.unwrap_or_else(|e| format!("push failed: {e}"))));
    }

    /// Keeps a solver's last answer and failed cases in the state.
    fn remember(&self, state: &mut PartState, rig: &str, checked: &Checked) {
        let s = state.rigs.entry(rig.to_string()).or_default();
        s.answer = checked.answer.clone();
        s.failed = checked.failed.clone();
    }

    /// No answer is at the gate and every seat has finished: rerun the rigs
    /// with failing cases with their own, or say once that the part is stuck
    /// ([`plan_failure_limited`]).
    fn nothing_passed(&self, gh: &GhCli, thread: &PartThread, state: PartState) -> Result<bool, String> {
        let mut next = state;
        next.empty_suite = !suite_has_cases(&self.suite_dir());
        match plan_failure_limited(&mut next, alone_to_the_gate(self.mode), &self.quorum(), &|rig| self.rigs.limits(rig).runs) {
            FailureStep::Idle => Ok(false),
            FailureStep::Stuck(body) => self.stuck(gh, &next, &body).map(|()| false),
            FailureStep::Rerun(mut reruns) => {
                // A rig whose key is spent is not rerun: it is `budget-out` on the part.
                reruns.retain(|r| {
                    if self.has_budget(&r.rig) {
                        return true;
                    }
                    if let Some(s) = next.rigs.get_mut(&r.rig) {
                        s.budget_out = true;
                        s.runs = s.runs.saturating_sub(1);
                    }
                    log(self.cfg, &format!("{}: {} not rerun, {}", self.item(), r.rig, controller::budget::BUDGET_OUT));
                    false
                });
                // Recorded before the runs start, so a crash never repeats them.
                self.save(&next)?;
                if reruns.is_empty() {
                    return Ok(false);
                }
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

    /// Each rig reruns on its own code with its own failing cases in its
    /// prompt and in `feedback/` in its workspace.
    fn rerun(
        &self,
        ctx: &Ctx,
        gh: &GhCli,
        thread: &PartThread,
        state: &mut PartState,
        reruns: &[RigRerun],
    ) -> Result<bool, String> {
        log(self.cfg, &format!("{}: rerun with failing cases: {:?}", self.item(),
            reruns.iter().map(|r| r.rig.as_str()).collect::<Vec<_>>()));
        let rejected = solver_rejected(thread, self.part1_answers());
        let mut seats = Vec::new();
        for r in reruns {
            let mut extra = rejected_note(&rejected);
            extra.push_str(&rerun_feedback(&r.cases));
            let prior = self.last_workspace(&r.rig).map(|(ws, _)| ws);
            seats.extend(self.solver_seat(ctx, state, &r.rig, &extra, &r.cases, prior.as_deref(), true)?);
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

    /// The validator's seat, on its role's class and key (B-88), or `None` without its key or with
    /// its role refused.
    fn validator_seat(&self, ctx: &Ctx, state: &PartState, feedback: &str) -> Result<Option<Seat>, String> {
        let cfg = self.cfg;
        let started = self.lines.validator.clone().and_then(|v| cfg.key(&self.rigs.key(VALIDATOR)).map(|k| (v, k)));
        let (v, key) = match started {
            Ok(vk) => vk,
            Err(e) => {
                log(cfg, &format!("{}: validator not started: {e}", self.item()));
                return Ok(None);
            }
        };
        let layers = self.layers(Role::Validator, &v);
        let ws = ctx.work.join("validator");
        fs::create_dir_all(&ws).map_err(|e| e.to_string())?;
        for f in ["CLAUDE.md", "AGENTS.md"] {
            fs::write(ws.join(f), &layers.recipe).map_err(|e| e.to_string())?;
        }
        let prompt = layers.user_prompt(self.year(), self.issue.day, self.issue.part, feedback);
        let run = state.validator.runs;
        Ok(Some(self.seat(&v, true, run, ws, &ctx.puzzle_text, &ctx.records, key, &prompt, ctx.ts, &layers, &ctx.base)?))
    }

    /// A solver's seat, or `None` for a rig not in `rigs.toml` or without
    /// its key. `extra` follows the base prompt; `cases` go to `feedback/`;
    /// `prior` is the rig's own earlier workspace for this part, if any.
    /// `rework` says the seat reruns on failing cases or after a rejection,
    /// which a graph line starts at its `rework_from` (B-78).
    #[allow(clippy::too_many_arguments)]
    fn solver_seat(
        &self,
        ctx: &Ctx,
        state: &PartState,
        name: &str,
        extra: &str,
        cases: &[FailedCase],
        prior: Option<&Path>,
        rework: bool,
    ) -> Result<Option<Seat>, String> {
        let cfg = self.cfg;
        let (day, part) = (self.issue.day, self.issue.part);
        let Some(equipped) = self.lines.equipped.get(name) else { return Ok(None) };
        let rig = &equipped.rig;
        // A rig on BladeRunner14 needs the laptop's key and address, and no proxy key.
        let (key, remote) = match placement(self.rigs.host(name)) {
            Placement::Dev => match cfg.key(&self.rigs.key(name)) {
                Ok(k) => (k, None),
                Err(e) => {
                    log(cfg, &format!("{}: {name} not started: {e}", self.item()));
                    return Ok(None);
                }
            },
            Placement::Remote => match cfg.remote_target() {
                Ok(t) => (String::new(), Some(t)),
                Err(e) => {
                    log(cfg, &format!("{}: {name} not started: {e}", self.item()));
                    return Ok(None);
                }
            },
            Placement::Unreachable => {
                log(cfg, &format!("{}: {name} not started: no runner reaches its host", self.item()));
                return Ok(None);
            }
        };
        // A two-unit rig (B-71) needs each unit's user prompt and its model's [plan] settings.
        let units = match self.rigs.units(name) {
            None => None,
            Some(_) => match Units::load(&prompts::roots(&cfg.home), &rig.harness, &equipped.class.adapter)
                .and_then(|u| PlanFile::parse(&u.plan).map(|p| (u, p)).map_err(|e| format!("the model's [plan] settings: {e}")))
            {
                Ok(u) => Some(u),
                Err(e) => {
                    log(cfg, &format!("{}: {name} not started: {e}", self.item()));
                    return Ok(None);
                }
            },
        };
        let line = self.lines.graphs.get(name);
        let ws = ctx.work.join(name);
        fs::create_dir_all(&ws).map_err(|e| e.to_string())?;
        // A part 1 workspace starts empty. Part 2 is a change request against
        // the rig's own part 1 crate; a rerun on failing cases starts from
        // the rig's own last code, or a graph line's from its rework_keep paths.
        let (base, origin) = self.branch_base(ctx, name)?;
        let earlier = if prior.is_none() { self.part1_crate(ctx, name, &origin)? } else { None };
        let mut kept = 0;
        match (prior, line) {
            (Some(prior), Some(l)) => kept = graph_run::copy_kept(prior, &ws, &l.graph.rework_keep).map_err(|e| e.to_string())?,
            (Some(prior), None) => copy_crate(prior, &ws)?,
            (None, _) => {
                if let Some(earlier) = &earlier {
                    copy_crate(earlier, &ws)?;
                }
            }
        }
        // A graph seat's nodes each write their own op's recipe part; its layers are those its row
        // is recorded as (B-78).
        let roots = prompts::roots(&cfg.home);
        let layers = match line {
            Some(l) => match graph_run::record_layers(&roots, l, &self.layers(Role::Solver, equipped).hashes.recipe) {
                Ok(layers) => layers,
                Err(e) => {
                    log(cfg, &format!("{}: {name} not started: {e}", self.item()));
                    return Ok(None);
                }
            },
            None => self.layers(Role::Solver, equipped),
        };
        // A two-unit seat's units find their halves of the recipe in their layers.
        let layers = match (&units, line) {
            (Some((u, _)), _) => u.build_layers(&layers),
            (None, Some(_)) => layers,
            (None, None) => {
                for f in ["CLAUDE.md", "AGENTS.md"] {
                    fs::write(ws.join(f), &layers.recipe).map_err(|e| e.to_string())?;
                }
                layers
            }
        };
        if !cases.is_empty() {
            let dir = ws.join("feedback");
            fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            for c in cases.iter().filter(|c| c.case != REAL_CASE && suite_file(&format!("{}.input", c.case))) {
                fs::write(dir.join(format!("{}.input", c.case)), &c.input).map_err(|e| e.to_string())?;
            }
        }
        // `{feedback}`: where the workspace starts, a rejection's answers and
        // a rerun's failing cases; empty on a fresh part 1.
        let rework_keep = line.map(|l| l.graph.rework_keep.as_slice());
        let mut feedback = start_note(prior.is_some(), rework_keep, kept, earlier.is_some());
        feedback.push_str(extra);
        let graph = line.map(|l| GraphSeat {
            start: if rework { l.graph.rework_start() } else { l.graph.first() }.id.clone(),
            line: l.clone(),
            feedback: feedback.trim().to_string(),
        });
        let prompt = match &graph {
            Some(g) => match graph_run::node_prompt(&roots, &g.line.graph, &g.start, (self.year(), day, part), &g.feedback) {
                Ok(p) => p,
                Err(e) => {
                    log(cfg, &format!("{}: {name} not started: {e}", self.item()));
                    return Ok(None);
                }
            },
            None => layers.user_prompt(self.year(), day, part, feedback.trim()),
        };
        let run = state.rigs.get(name).map_or(1, |s| s.runs);
        let seat = self.seat(equipped, false, run, ws, &ctx.puzzle, &ctx.records, key, &prompt, ctx.ts, &layers, &base)?;
        let plan = units.map(|(u, settings)| PlanUnit {
            prompt: prompts::render_user(&u.plan_template, self.year(), day, part, feedback.trim()),
            plan_recipe: u.plan_recipe,
            build_recipe: u.build_recipe,
            settings,
        });
        // A rerun's part 2 never starts from main's solved crate (B-78).
        let not_run = (prior.is_none() && origin == Origin::NoPart1).then_some(NO_PART1);
        if not_run.is_some() {
            log(cfg, &format!("{}: {name} does not run: it left no part 1 crate on the same rerun's part 1", self.item()));
        }
        Ok(Some(Seat { remote, plan, graph, not_run, ..seat }))
    }



    /// The rig's own part 1 crate for this day, extracted into the round's
    /// work directory: from its part 1 branch for the day's newest part 1
    /// issue (see [`Part::part1_branch`]), merged or not, or else, on a live
    /// part, from `main` ([`controller::part2_origin`]). So a rerun's part 2
    /// starts from the part 1 rerun's branch (a fresh issue), not the first
    /// run's. A crate at another path (another year's dry run, or the event's
    /// for a dry run) is never taken.
    fn part1_crate(&self, ctx: &Ctx, rig: &str, origin: &Origin) -> Result<Option<PathBuf>, String> {
        let dir = self.crate_dir(rig);
        match origin {
            Origin::Part1(branch) => {
                let out = ctx.work.join(format!("part1-{rig}"));
                extract(&ctx.data, &format!("origin/{branch}"), &dir, &out)?;
                log(self.cfg, &format!("{}: {rig} starts from its part 1 crate on {branch}", self.item()));
                Ok(Some(out.join(&dir)))
            }
            Origin::Main => {
                let on_main = ctx.data.join(&dir);
                Ok(on_main.is_dir().then_some(on_main))
            }
            Origin::Empty | Origin::NoPart1 => Ok(None),
        }
    }

    /// The commit the rig's solve branch for this part starts from, and
    /// where its workspace starts: on part 2, the part 1 branch its crate
    /// comes from, `main`, nothing, or for a rerun whose line left nothing
    /// on the same rerun's part 1, no run (B-78). A part 2 branch descends
    /// from its part 1 branch's head, so its merge to `main` carries only
    /// part 2's changes; otherwise the branch starts from `main` as the round
    /// found it.
    fn branch_base(&self, ctx: &Ctx, rig: &str) -> Result<(String, Origin), String> {
        let origin = if self.issue.part == 2 {
            let (newest, branch) = self.part1_branch(ctx, rig)?;
            controller::part2_origin(self.mode == "rerun", newest.is_some(), branch)
        } else {
            Origin::Empty
        };
        let base = match &origin {
            Origin::Part1(b) => git(&ctx.data, &["rev-parse", &format!("origin/{b}")])?,
            _ => ctx.base.clone(),
        };
        Ok((base, origin))
    }

    /// The day's newest part 1 issue and the rig's part 1 branch for it,
    /// merged or not, or `None` when it is gone: the newest issue is the
    /// highest among every rig's part 1 branches that hold a crate at its
    /// crate path and their run records on `main`, so the submitted rig,
    /// whose branch the gate merged and deleted, starts from `main` and never
    /// from an older issue's branch (B-49).
    fn part1_branch(&self, ctx: &Ctx, rig: &str) -> Result<(Option<u64>, Option<String>), String> {
        let day = self.issue.day;
        let names = origin_solve_branches(&ctx.data)?;
        let holding: Vec<&str> = names
            .iter()
            .map(String::as_str)
            .filter(|b| {
                self.rigs.rigs.iter().any(|r| {
                    controller::solve_branch_run(b, day, 1, &r.name).is_some()
                        && holds(&ctx.data, &format!("origin/{b}"), &self.crate_dir(&r.name))
                })
            })
            .collect();
        let records = git(&ctx.data, &["ls-tree", "-r", "--name-only", &ctx.base, "--", controller::RECORDS_DIR])?;
        let records: Vec<&str> = records.lines().collect();
        let rigs: Vec<&str> = self.rigs.rigs.iter().map(|r| r.name.as_str()).collect();
        Ok((controller::part1_newest(&holding, &records, day, &rigs), controller::part1_base(&holding, &records, day, &rigs, rig)))
    }

    /// A seat of the rig or role `e`, within its limits, in its class's image.
    #[allow(clippy::too_many_arguments)]
    fn seat(
        &self,
        e: &Equipped,
        validator: bool,
        run: u32,
        ws: PathBuf,
        puzzle: &Path,
        records: &Path,
        key: String,
        prompt: &str,
        ts: u64,
        layers: &Layers,
        base: &str,
    ) -> Result<Seat, String> {
        let rig = e.rig.clone();
        let run_dir = records.join(&rig.name);
        fs::create_dir_all(&run_dir).map_err(|e| e.to_string())?;
        fs::write(run_dir.join(controller::runner::PROMPT_FILE), prompt).map_err(|e| e.to_string())?;
        fs::write(run_dir.join(LAYERS_FILE), layers.hashes.to_json().to_string()).map_err(|e| e.to_string())?;
        let (flags, layers_dir) = layer_files(&run_dir, layers)?;
        let name = format!("af-{}-{}-r{run}-{ts}", self.slug(), rig.name);
        Ok(Seat {
            limits: self.rigs.limits(&rig.name),
            rig,
            validator,
            run,
            name,
            ws,
            puzzle: puzzle.to_path_buf(),
            run_dir,
            key,
            class: e.class_name.clone(),
            image: e.class.image.clone(),
            flags,
            layers_dir,
            recipe: layers.hashes.recipe.clone(),
            base: base.to_string(),
            remote: None,
            appended: layers.appended(),
            thinking: layers
                .settings
                .iter()
                .find(|(k, _)| k == "thinking")
                .and_then(|(_, v)| v.as_str())
                .map(str::to_string),
            server: layers.server.clone(),
            omp: layers.omp.clone(),
            plan: None,
            graph: None,
            not_run: None,
        })
    }

    /// The seat's prompt layers for the harness and model adapter of its class `e`, from
    /// `prompts/` in the working directory or under `$AF_HOME`, with the built-in contract and
    /// template for a layer that is absent from both (docs/plan.md#prompt-layers).
    fn layers(&self, role: Role, e: &Equipped) -> Layers {
        let fallbacks = match role {
            Role::Solver => Fallbacks { recipe: CONTRACT, user_template: SOLVER_TEMPLATE },
            Role::Validator => Fallbacks { recipe: VALIDATOR_CONTRACT, user_template: VALIDATOR_TEMPLATE },
        };
        // The model adapter is the class's, by default the model's own (B-88).
        Layers::load(&prompts::roots(&self.cfg.home), role, &e.rig.harness, &e.class.adapter, fallbacks)
    }

    /// The puzzle's year: a dry run's own, else the event's.
    fn year(&self) -> u16 {
        self.issue.dry_run_year().unwrap_or(2026)
    }

    /// Builds a solver's crate, runs its binary on the suite and the real
    /// input in containers, and on a rerun pushes and comments an answer
    /// that passes (B-59).
    fn check(
        &self,
        seat: &Seat,
        run: Option<&RunResult>,
        ctx: &Ctx,
        gh: &GhCli,
    ) -> Result<Checked, String> {
        let (data, base, input) = (&ctx.data, seat.base.as_str(), ctx.input.as_str());
        let mut out = Checked { run: run.cloned(), ..Checked::default() };
        let cargo = DockerCargo {
            ws: &seat.ws,
            image: &self.cfg.puzzle_toolchain_image,
            log: seat.run_dir.join("cargo.log"),
        };
        let build_started = Instant::now();
        let (built, _) = cargo.cargo(&["build", "--release", "--offline"]).map_err(|e| e.to_string())?;
        if let Err(e) = set_time(&seat.run_dir, "build_seconds", build_started.elapsed().as_secs_f64()) {
            log(self.cfg, &format!("{}: {} build time not kept: {e}", self.item(), seat.rig.name));
        }
        if !built {
            out.verdict = "build-failed".into();
            return Ok(out);
        }
        let Some(binary) = release_binary(&seat.ws.join("target/release")) else {
            out.verdict = "no single binary in target/release".into();
            return Ok(out);
        };
        let suite = match Suite::load(&self.suite_dir()) {
            Ok(s) => s,
            Err(e) => {
                out.verdict = format!("suite unreadable: {e}");
                return Ok(out);
            }
        };
        // The binary runs on the real input even with an empty suite, since
        // two rigs that agree on it go to the gate by consensus.
        let limit = Duration::from_secs(seat.limits.solution_seconds);
        let started = Instant::now();
        let (report, answer, failed, took) =
            run_suite_timed(&self.cfg.puzzle_toolchain_image, &binary, &suite, limit, seat.limits.solution_memory_mb, Some(input))
                .map_err(|e| e.to_string())?;
        // The solution runtime is the binary's run on the real input.
        if let Some(took) = took
            && let Err(e) = set_time(&seat.run_dir, "run_seconds", took.as_secs_f64())
        {
            log(self.cfg, &format!("{}: {} run time not kept: {e}", self.item(), seat.rig.name));
        }
        log(self.cfg, &format!("{}: {} suite ran in {:.1}s", self.item(), seat.rig.name, started.elapsed().as_secs_f64()));
        out.answer = answer.clone();
        out.examples_failed = examples_failed(&failed);
        out.failed = failed;
        if !suite.cases.is_empty() {
            let passed = report.results.iter().filter(|c| c.outcome == acceptance::Outcome::Pass).count();
            out.suite = Some((passed as u64, report.results.len() as u64));
        }
        // Only on a rerun does an answer that passes the suite, an empty one
        // included, go to the gate on its own; on any other part it waits
        // for a second line to print it (B-59).
        let passed = report.passed();
        let Some(answer) = answer.clone().filter(|_| passed && alone_to_the_gate(self.mode)) else {
            out.verdict = if suite.cases.is_empty() {
                no_example_verdict(answer.as_deref(), &report)
            } else if passed {
                "passed the suite; waits for a second line".into()
            } else {
                failed_suite(&report)
            };
            return Ok(out);
        };
        // A placeholder commit only asks whether every other field fits its
        // pattern before anything is pushed.
        let branch = solve_branch(self.issue.day, self.issue.part, &seat.rig.name, self.number, seat.run);
        if puzzle_result(&report, &seat.rig.name, self.issue.part, &branch, base, base, &answer).is_none() {
            out.verdict = "answer does not fit the result format".into();
            return Ok(out);
        }
        let (name, pushed, said) = lone_path(!suite.cases.is_empty());
        let path = GatePath { name, failed: &[] };
        let commit = self.push(seat, data, &branch, Some(&answer), run, pushed, Some(path.name), path.failed)?;
        let comment = puzzle_result(&report, &seat.rig.name, self.issue.part, &branch, base, &commit, &answer)
            .ok_or("the result comment does not round-trip")?;
        let posted = post_result_with_retry(gh, self.number, &comment, &mut std::thread::sleep).map_err(|e| e.to_string())?;
        out.gate_path = Some(path.name);
        out.verdict = match posted {
            Posted::New => format!("{said}; commented {commit} on {branch}"),
            Posted::AlreadyThere => format!("{said}; {commit} already commented"),
        };
        Ok(out)
    }

    /// Commits the rig's crate, its record and its run directory on `branch`
    /// from the seat's base, pushes it, and returns the commit. The record says how
    /// the answer goes to the gate, or, for an answer that does not, what
    /// checking it found. The branch belongs to the one run, so a later push
    /// of the same run (an answer another rig comes to share) replaces it.
    #[allow(clippy::too_many_arguments)]
    fn push(
        &self,
        seat: &Seat,
        data: &Path,
        branch: &str,
        answer: Option<&str>,
        run: Option<&RunResult>,
        verdict: &str,
        gate_path: Option<&str>,
        failed: &[String],
    ) -> Result<String, String> {
        let rig = &seat.rig.name;
        git(data, &["checkout", "-q", "-f", "-B", branch, &seat.base])?;
        git(data, &["clean", "-fdq"])?;
        let dest_rel = self.crate_dir(rig);
        let dest = data.join(&dest_rel);
        // The explainer's files at the crate's path belong to the explainer:
        // the branch carries them unchanged from its base, whatever the
        // workspace held.
        let mut explainer = Vec::new();
        for f in EXPLAINER_FILES {
            if fs::symlink_metadata(dest.join(f)).is_ok_and(|m| m.file_type().is_file()) {
                explainer.push((f, fs::read(dest.join(f)).map_err(|e| e.to_string())?));
            }
        }
        if dest.exists() {
            fs::remove_dir_all(&dest).map_err(|e| e.to_string())?;
        }
        fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
        copy_crate(&seat.ws, &dest)?;
        for f in EXPLAINER_FILES {
            let _ = fs::remove_file(dest.join(f));
        }
        for (f, bytes) in &explainer {
            fs::write(dest.join(f), bytes).map_err(|e| e.to_string())?;
        }
        // The run's stream, rendered as the numbered transcript (docs/plan.md#record).
        let stream = fs::read_to_string(seat.run_dir.join(controller::runner::STREAM_FILE)).unwrap_or_default();
        fs::write(dest.join(controller::transcript::TRANSCRIPT_FILE), controller::transcript::render(&stream))
            .map_err(|e| e.to_string())?;

        let run_id = format!("{}-{rig}-r{}", self.slug(), seat.run);
        let runs_rel = format!("2026/runs/{run_id}");
        let runs = data.join(&runs_rel);
        fs::create_dir_all(&runs).map_err(|e| e.to_string())?;
        copy_run_dir(&seat.run_dir, &runs, &seat.rig.harness, PUSHED_FILE_LIMIT)?;
        let records_rel = "2026/records".to_string();
        fs::create_dir_all(data.join(&records_rel)).map_err(|e| e.to_string())?;
        let row = self.row(seat, run, answer, verdict, gate_path, failed);
        fs::write(data.join(&records_rel).join(format!("{run_id}.jsonl")), format!("{row}\n")).map_err(|e| e.to_string())?;

        git(data, &["add", "-A", "--", &dest_rel, &runs_rel, &records_rel])?;
        let msg = format!("feat(day-{:02}): part {} from {rig}", self.issue.day, self.issue.part);
        git(data, &["commit", "-q", "-m", &msg])?;
        let commit = git(data, &["rev-parse", "HEAD"])?;
        git(data, &["push", "-q", "origin", &format!("+{branch}:refs/heads/{branch}")])?;
        Ok(commit)
    }

    /// One record row. A solver's row says whether the run was red-first,
    /// read from its counters or, without them, from its recorded stream;
    /// `gate_path` says whether a result went by the suite, by consensus or,
    /// on an empty suite, unchecked, and `failed_examples` names the suite
    /// cases its binary failed.
    fn row(
        &self,
        seat: &Seat,
        run: Option<&RunResult>,
        answer: Option<&str>,
        verdict: &str,
        gate_path: Option<&str>,
        failed_examples: &[String],
    ) -> Value {
        let counters = run.map(|r| {
            json!({
                "status": format!("{:?}", r.status), "turns": r.counters.turns, "tool_calls": r.counters.tool_calls,
                "test_runs": r.counters.test_runs, "failed_builds": r.counters.failed_builds,
                "tokens": r.counters.tokens, "last_event": r.counters.last_event,
            })
        });
        // Read from the recorded stream under the part's rule, since on part 2 a passing
        // baseline settles nothing (B-46); the run's own counters, read under part 1's
        // rule, serve only when the stream file is missing.
        let (red_first, plan_first) = fs::read_to_string(seat.run_dir.join(controller::runner::STREAM_FILE))
            .ok()
            .map(|t| Counters::from_stream_part(&t, self.issue.part))
            .map(|c| (c.red_first, c.plan_first))
            .or_else(|| run.map(|r| (r.counters.red_first, r.counters.plan_first)))
            .unwrap_or((false, false));
        // A solver seat stopped at its wall limit was built and checked all the same (B-74).
        let after_wall = !seat.validator && run.is_some_and(|r| r.status == RunStatus::WallClock);
        let verdict = if after_wall { format!("{verdict} ({AFTER_WALL})") } else { verdict.to_string() };
        let mut row = self.run_record(seat, answer);
        let puzzle = json!({
            "kind": "puzzle", "issue": self.number, "day": self.issue.day, "part": self.issue.part,
            "run": seat.run, "ended": now(), "verdict": verdict, "counters": counters,
        });
        if let (Value::Object(m), Value::Object(p)) = (&mut row, puzzle) {
            m.extend(p);
        }
        if !seat.validator {
            row["after_wall"] = json!(after_wall);
            row["red_first"] = json!(red_first);
            row["gate_path"] = json!(gate_path);
            row["failed_examples"] = json!(failed_examples);
            row["plan_first"] = json!(plan_first);
            if let Value::Object(m) = &mut row {
                m.extend(PlanFacts::read(&seat.ws).row_fields(self.issue.part));
            }
        }
        row
    }

    /// Every `RunRecord` field of the seat's run (docs/plan.md#record):
    /// tokens by type and the tool calls from its own stream in its
    /// harness's format, the cost priced from `config/litellm.yaml` for its
    /// model, its start, end and wall time, the harness's model time, the
    /// build and solution times of checking its crate, and the crate's lines
    /// of Rust. `RunRecord` has no field for cache writes, so the row adds
    /// `tokens_cache_write`; `tokens_cached` is the cache reads. A run the
    /// config cannot price keeps every other field, with `cost_usd` null.
    /// `verdict` is left to the caller, which records what checking found.
    fn run_record(&self, seat: &Seat, answer: Option<&str>) -> Value {
        let cfg = self.cfg;
        let rig = &seat.rig;
        let stream = fs::read_to_string(seat.run_dir.join(controller::runner::STREAM_FILE)).unwrap_or_default();
        let times = read_times(&seat.run_dir);
        let time = |k: &str| times.get(k).and_then(Value::as_f64).filter(|v| v.is_finite() && *v >= 0.0);
        let started = time("started_at").unwrap_or_else(epoch_seconds);
        let ended = time("ended_at").unwrap_or(started).max(started);
        let dockerfile = fs::read_to_string("images/puzzle/Dockerfile").ok();
        let ctx = RunContext {
            harness_version: harness_version(&rig.harness, &stream, dockerfile.as_deref()),
            controller_version: controller::VERSION.into(),
            language: "rust".into(),
            issue_kind: "puzzle".into(),
            issue_id: format!("{DATA_REPO}#{}", self.number),
            role: if seat.validator { "validator" } else { "solver" }.into(),
            started_at: utc_rfc3339(started),
            ended_at: utc_rfc3339(ended),
            mode: self.mode.into(),
        };
        let (mut record, usage, priced) = match unpriced_row(rig, &ctx, &stream) {
            Ok(r) => r,
            Err(e) => {
                // A harness the controller cannot read: the row keeps what
                // the controller knows without the stream.
                log(cfg, &format!("{}: {} stream not counted: {e}", self.item(), rig.name));
                let empty = Rig { harness: "pi".into(), ..rig.clone() };
                let (mut r, u, p) = unpriced_row(&empty, &ctx, "").unwrap_or_default();
                r.harness = rig.harness.clone();
                (r, u, p)
            }
        };
        // A seat of line G reports its versions from the laptop, and its row says where it ran.
        let facts = self.hosted(&rig.name).then(|| RemoteFacts::read(&seat.run_dir).unwrap_or_default());
        let cost = seat_cost(facts.is_some(), config_text(cfg, "litellm.yaml").as_deref(), &rig.model, &priced);
        if let Err(e) = &cost {
            log(cfg, &format!("{}: {} run not priced: {e}", self.item(), rig.name));
        }
        record.cost_usd = *cost.as_ref().unwrap_or(&0.0);
        if let Some(f) = &facts {
            record.harness_version = remote_harness_version(f, &rig.harness);
        } else if matches!(rig.harness.as_str(), "pi" | "omp" | "codex") {
            // Their streams carry no version: the pass reads it once (B-46). A failed read
            // leaves it empty and is logged against every row it leaves empty, since the
            // seats finish in any order (B-48); the run is unaffected.
            let mut versions = self.versions.lock().unwrap_or_else(|e| e.into_inner());
            record.harness_version = versions.get(&rig.harness);
            if let Some(f) = versions.failure(&rig.harness) {
                log(cfg, &format!("{}: {} harness version not read: {f}", self.item(), rig.name));
            }
        }
        record.class = seat.class.clone();
        record.answer = answer.map(str::to_string);
        record.failed_attempts = u64::from(seat.run.saturating_sub(1));
        record.build_seconds = time("build_seconds").unwrap_or(0.0);
        record.run_seconds = time("run_seconds").unwrap_or(0.0);
        record.lines_of_code = if seat.validator { 0 } else { lines_of_rust(&seat.ws) };
        // The layers it ran with, from its run directory (docs/plan.md#prompt-layers).
        let hashes = fs::read_to_string(seat.run_dir.join(LAYERS_FILE))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .map(|v| Hashes::from_json(&v))
            .unwrap_or_default();
        record.recipe_sha256 = hashes.recipe;
        record.harness_adapter_sha256 = hashes.harness_adapter;
        record.model_adapter_sha256 = hashes.model_adapter;
        record.user_template_sha256 = hashes.user_template;
        let mut row = serde_json::to_value(&record).unwrap_or_else(|_| json!({}));
        row["tokens_cache_write"] = json!(usage.cache_write);
        if cost.is_err() {
            row["cost_usd"] = Value::Null;
        }
        if let Some(f) = &facts {
            remote_fields(&mut row, f);
        }
        if let Some(units) = self.rigs.units(&rig.name) {
            row["units"] = json!(units.join(","));
        }
        // A graph seat's row names its graph and holds its nodes, and its measures are their sums.
        if let Some(g) = GraphRecord::read(&seat.run_dir) {
            g.row_fields(&mut row);
        }
        row
    }

    fn record(&self, seat: &Seat, run: Option<&RunResult>, checked: &Checked) -> Result<(), String> {
        let row = self.row(
            seat,
            run.or(checked.run.as_ref()),
            checked.answer.as_deref(),
            &checked.verdict,
            checked.gate_path,
            &checked.examples_failed,
        );
        append(&self.cfg.home.join("records/puzzle.jsonl"), &row.to_string())
    }
}

/// The harness flags of a seat's `layers`, and the directory under `run_dir` that holds the file a
/// Claude Code seat appends to its system prompt, mounted read-only beside the workspace, never
/// inside it; `None` for another harness, or with nothing to append.
fn layer_files(run_dir: &Path, layers: &Layers) -> Result<(Vec<String>, Option<PathBuf>), String> {
    let layers_dir = match layers.appended() {
        Some(text) if layers.harness == "claude-code" => {
            let dir = run_dir.join("layers");
            fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            fs::write(dir.join(prompts::APPEND_FILE), text).map_err(|e| e.to_string())?;
            Some(dir)
        }
        _ => None,
    };
    let append_file = format!("{}/{}", prompts::RIG_LAYERS, prompts::APPEND_FILE);
    Ok((prompts::harness_flags(layers, &append_file), layers_dir))
}

/// The Docker runner as a graph seat's [`Session`] (B-78): each node a fresh container on the
/// seat's workspace, with the node's harness and model, its op's recipe part as `AGENTS.md` and
/// `CLAUDE.md`, its own adapters and user prompt, and the line's key, in its own run directory
/// under the seat's.
struct NodeSessions<'s, 'p> {
    part: &'s Part<'p>,
    seat: &'s Seat,
    spec: &'s RunSpec,
    roots: &'s [PathBuf],
    on_line: &'s mut dyn FnMut(&str),
}

impl Session for NodeSessions<'_, '_> {
    fn execute(&mut self, run: &NodeRun<'_>) -> Result<RunResult, String> {
        let node = run.node;
        let dir = graph_run::node_dir(&self.seat.run_dir, run.visit, &node.id);
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let layers = Layers::for_op(self.roots, &node.op, &node.harness, node.adapter())?;
        for f in ["CLAUDE.md", "AGENTS.md"] {
            fs::write(self.seat.ws.join(f), &layers.recipe).map_err(|e| e.to_string())?;
        }
        let (year, day, part) = (self.part.year(), self.part.issue.day, self.part.issue.part);
        fs::write(dir.join(controller::runner::PROMPT_FILE), layers.user_prompt(year, day, part, run.feedback.trim()))
            .map_err(|e| e.to_string())?;
        let (flags, layers_dir) = layer_files(&dir, &layers)?;
        DockerRunner::for_run(&dir)
            .with_layers(flags, layers_dir)
            .run_observed(&node_run_spec(self.spec, run), &run.limits, &mut *self.on_line)
            .map_err(|e| e.to_string())
    }
}

/// A graph node's harness version: the pass's read for a harness whose stream carries none
/// (B-46), or what its own `stream` or the puzzle image's `dockerfile` says, as a seat's row reads
/// its own.
fn node_version(versions: &PassVersions, harness: &str, stream: &str, dockerfile: Option<&str>) -> String {
    if matches!(harness, "pi" | "omp" | "codex") {
        versions.lock().unwrap_or_else(|e| e.into_inner()).get(harness)
    } else {
        harness_version(harness, stream, dockerfile)
    }
}

/// A graph node's container (B-78, B-79): the seat's, with the node's harness, model and name,
/// in the image of the node's own class (B-88). The seat's image is its `record_as` node's, which
/// in a line that mixes classes is the wrong one for some of its nodes.
fn node_run_spec(seat: &RunSpec, run: &NodeRun<'_>) -> RunSpec {
    RunSpec { image: run.node.image.clone(), ..graph_run::node_spec(seat, run) }
}

/// A seat of line G's harness version: the one `af-remote versions` read in the laptop's rig image
/// for the seat's harness (B-68), or empty when it read none.
fn remote_harness_version(f: &RemoteFacts, harness: &str) -> String {
    let harness = remote::Harness::parse(harness);
    f.versions.as_ref().zip(harness).and_then(|(v, h)| v.harness(h)).unwrap_or_default().to_string()
}

/// The fields of a seat of line G's row (docs/plan.md#line-g-on-bladerunner14): where it ran, the
/// llama.cpp image and the model file it ran on, and the container's own wall time beside dev's
/// `wall_seconds`. A dropout's row says why and holds no measures: no tokens, tool calls, model
/// time, answer or container time.
fn remote_fields(row: &mut Value, f: &RemoteFacts) {
    let v = f.versions.as_ref();
    row["host"] = json!(remote::HOST);
    row["llama_image"] = json!(v.map(|v| v.llama_image.as_str()));
    row["model_sha256"] = json!(v.map(|v| v.model_sha256.as_str()));
    row["container_wall_seconds"] = json!(f.container_wall_seconds);
    if !f.units.is_empty() {
        row["unit_times"] = json!(f.units.iter().map(UnitTime::to_json).collect::<Vec<_>>());
    }
    if let Some(d) = f.dropout {
        row["dropout"] = json!(d.reason());
        for k in [
            "tokens_input", "tokens_cached", "tokens_output", "tokens_reasoning", "tokens_cache_write", "tool_calls",
            "test_runs", "failed_builds",
        ] {
            row[k] = json!(0);
        }
        for k in ["model_seconds", "answer", "container_wall_seconds"] {
            row[k] = Value::Null;
        }
    }
}

/// How a result goes to the gate, for its committed record: `suite`,
/// `unchecked` or `consensus`, with the names of the suite cases its binary
/// failed.
struct GatePath<'a> {
    name: &'static str,
    failed: &'a [String],
}

/// What checking one solver run found: the verdict for the record, the
/// binary's answer on the real input, the cases it failed, and the way its
/// answer went to the gate, if it did.
#[derive(Default)]
struct Checked {
    verdict: String,
    answer: Option<String>,
    failed: Vec<FailedCase>,
    /// The names of the suite cases the binary failed, the real input aside.
    examples_failed: Vec<String>,
    /// `suite`, `unchecked` or `consensus` once the answer is commented.
    gate_path: Option<&'static str>,
    /// The suite cases the binary passed and the suite's size, when the suite has cases.
    suite: Option<(u64, u64)>,
    run: Option<RunResult>,
}

/// What a round has checked so far: each ended solver seat's check, by its
/// index in the round's seats, and the lines whose answer came from an
/// earlier round and went to the gate by consensus during it, with what was
/// done for their records.
#[derive(Default)]
struct Ended {
    checks: Vec<(usize, Checked)>,
    earlier: Vec<(Seat, Checked)>,
}

/// The lines of a round whose seats are not checked yet, in seat order:
/// `names` are the seats' rigs and `checked` the indices of those checked.
fn running(names: &[String], checked: &[usize]) -> Vec<String> {
    names.iter().enumerate().filter(|(i, _)| !checked.contains(i)).map(|(_, n)| n.clone()).collect()
}

/// The verdict of a binary that failed the suite: every case it did not
/// pass, the real input included, with how it ended.
fn failed_suite(report: &acceptance::Report) -> String {
    let failing: Vec<String> = report
        .results
        .iter()
        .chain(report.real.iter())
        .filter(|c| c.outcome != acceptance::Outcome::Pass)
        .map(|c| format!("{}: {:?}", c.name, c.outcome))
        .collect();
    format!("failed the suite ({})", failing.join(", "))
}

/// The verdict of a binary checked on a suite with no example: what it printed on the real input,
/// and how the real input failed when the bounds rule that answer out, as they do the day's
/// accepted part 1 answer on its part 2 (B-72).
fn no_example_verdict(answer: Option<&str>, report: &acceptance::Report) -> String {
    let Some(a) = answer else { return "no example in the suite; no answer inside the bounds".into() };
    match report.real.as_ref().filter(|c| c.outcome != acceptance::Outcome::Pass) {
        Some(c) => format!("no example in the suite; printed {a} ({}: {:?})", c.name, c.outcome),
        None => format!("no example in the suite; printed {a}"),
    }
}

/// Whether some run of the round sent `answer` to the gate by the suite. An
/// `unchecked` answer passed no example, so it is no suite pass (B-70).
fn passed_the_suite<'c>(checked: impl IntoIterator<Item = &'c Checked>, answer: &str) -> bool {
    checked.into_iter().any(|c| c.gate_path == Some("suite") && c.answer.as_deref() == Some(answer))
}

/// The names of the suite cases among `failed`, leaving out the real input.
fn examples_failed(failed: &[FailedCase]) -> Vec<String> {
    failed.iter().filter(|f| f.case != REAL_CASE).map(|f| f.case.clone()).collect()
}

/// A puzzle result comment for a consensus answer, or `None` unless it
/// round-trips through its parser, so every field fits its pattern.
fn result_comment(rig: &str, part: u8, branch: &str, base: &str, commit: &str, answer: &str) -> Option<ResultComment> {
    let comment = ResultComment {
        kind: "puzzle".into(),
        part: Some(part),
        rig: rig.into(),
        branch: branch.into(),
        base: base.into(),
        commit: commit.into(),
        answer: Some(answer.into()),
        tests: None,
    };
    let parsed = ResultComment::parse(factory_core::SCOTT_ACCOUNT, &comment.render()).ok()?;
    (parsed == comment).then_some(comment)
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

/// The explainer's files at a rig's crate path, never the rig's.
const EXPLAINER_FILES: [&str; 2] = ["DECISION.md", "README.md"];

/// Does the workspace hold a crate: the cargo manifest at its root, which
/// the task contract asks for?
fn has_crate(ws: &Path) -> bool {
    fs::symlink_metadata(ws.join("Cargo.toml")).is_ok_and(|m| m.file_type().is_file())
}

/// Runs git in `dir` and says whether it exited 0, for its yes-or-no questions.
fn git_ok(dir: &Path, args: &[&str]) -> bool {
    std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// The `solve/` branches of `origin` in a clone, without the remote's name.
fn origin_solve_branches(clone: &Path) -> Result<Vec<String>, String> {
    let out = git(clone, &["for-each-ref", "--format=%(refname:short)", "refs/remotes/origin/solve/"])?;
    Ok(out.lines().filter_map(|l| l.strip_prefix("origin/")).map(str::to_string).collect())
}

/// Does `rev` hold any file under `dir`?
fn holds(clone: &Path, rev: &str, dir: &str) -> bool {
    git(clone, &["ls-tree", "-r", "--name-only", rev, "--", &format!("{dir}/")]).is_ok_and(|t| !t.trim().is_empty())
}

/// Writes the files under `dir` at `rev` into `out`, keeping their paths.
fn extract(clone: &Path, rev: &str, dir: &str, out: &Path) -> Result<(), String> {
    fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let tar = out.with_extension("tar");
    git(clone, &["archive", "--format=tar", "-o", &tar.display().to_string(), rev, "--", dir])?;
    sh("tar", &["-xf", &tar.display().to_string(), "-C", &out.display().to_string()], None)?;
    let _ = fs::remove_file(&tar);
    Ok(())
}

/// The data repo's `solve/` branches and their tips, as `(branch, tip)`.
fn remote_solve_heads() -> Result<Vec<(String, String)>, String> {
    let out = sh("git", &["ls-remote", "--heads", &format!("git@github.com:{DATA_REPO}.git")], None)?;
    Ok(out
        .lines()
        .filter_map(|l| {
            let (tip, name) = l.split_once('\t')?;
            let branch = name.strip_prefix("refs/heads/")?;
            branch.starts_with("solve/").then(|| (branch.to_string(), tip.to_string()))
        })
        .collect())
}

fn suite_has_cases(dir: &Path) -> bool {
    fs::read_dir(dir).into_iter().flatten().flatten().any(|e| e.path().extension().is_some_and(|x| x == "input"))
}

/// A suite is written once it holds a case or the validator's marker.
fn suite_written(dir: &Path) -> bool {
    suite_has_cases(dir) || dir.join(VALIDATED_MARKER).is_file()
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
/// allows, and the rig's `PLAN.md` at the root (docs/plan.md#task-contract).
/// `target/`, `vendor/`, hidden directories and symlinks are skipped, so a
/// copy of the vendored dependency set never reaches the pushed crate.
fn copy_crate(from: &Path, to: &Path) -> Result<(), String> {
    fn walk(dir: &Path, rel: &Path, to: &Path, in_code: bool) -> Result<(), String> {
        let top = rel.as_os_str().is_empty();
        for e in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?.flatten() {
            let name = e.file_name();
            let name_s = name.to_string_lossy();
            let Ok(meta) = fs::symlink_metadata(e.path()) else { continue };
            let rel = rel.join(&name);
            if meta.is_dir() {
                if name_s == "target" || name_s == "vendor" || name_s.starts_with('.') {
                    continue;
                }
                walk(&e.path(), &rel, to, in_code || name_s == "src" || name_s == "tests")?;
            } else if meta.file_type().is_file()
                && (in_code || name_s == "Cargo.toml" || name_s == "Cargo.lock" || (top && name_s == PLAN_FILE))
            {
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

/// The size in bytes over which a pushed run file goes gzipped (B-48), well under
/// GitHub's limit of 100 MB for a file.
const PUSHED_FILE_LIMIT: u64 = 50_000_000;

/// Copies the files of a run directory into its pushed copy (B-48). A pi or omp stream
/// goes without its `message_update` events (see [`thin_pi_stream`]), and a file
/// still over `limit` bytes goes as `<name>.gz`. The run directory on the host keeps
/// every file whole, and the row is measured from it.
fn copy_run_dir(from: &Path, to: &Path, harness: &str, limit: u64) -> Result<(), String> {
    for f in fs::read_dir(from).map_err(|e| e.to_string())?.flatten() {
        if !f.file_type().is_ok_and(|t| t.is_file()) {
            continue;
        }
        let dest = to.join(f.file_name());
        if matches!(harness, "pi" | "omp") && f.file_name() == controller::runner::STREAM_FILE {
            let full = fs::read(f.path()).map_err(|e| format!("{}: {e}", f.path().display()))?;
            fs::write(&dest, thin_pi_stream(&full)).map_err(|e| format!("{}: {e}", dest.display()))?;
        } else {
            fs::copy(f.path(), &dest).map_err(|e| format!("{}: {e}", dest.display()))?;
        }
        if fs::metadata(&dest).map_err(|e| e.to_string())?.len() > limit {
            // `-n` leaves the name and time out of the header, so a file gives the same bytes on every push.
            sh("gzip", &["-n", "-f", "--", &dest.to_string_lossy()], None)?;
        }
    }
    Ok(())
}

/// A pi stream without its `message_update` events, every other line kept byte for
/// byte and in order. Each such event repeats the whole message so far, so a stream
/// grows with the square of a message's length, and the `message_end` event repeats
/// the final text. A line is left out only when it parses as an event of that type.
fn thin_pi_stream(stream: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(stream.len());
    for line in stream.split_inclusive(|b| *b == b'\n') {
        let update = serde_json::from_slice::<Value>(line.trim_ascii())
            .is_ok_and(|e| e.get("type").and_then(Value::as_str) == Some("message_update"));
        if !update {
            out.extend_from_slice(line);
        }
    }
    out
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
    fn a_graph_nodes_harness_version_is_the_passs_read_or_from_its_own_stream() {
        let versions: PassVersions = Mutex::new(HarnessVersions::new(Box::new(|h: &str| Ok(format!("{h}-9.9")))));
        for h in ["omp", "codex", "pi"] {
            assert_eq!(node_version(&versions, h, "", None), format!("{h}-9.9"), "{h} streams carry no version");
        }
        let stream = "{\"type\":\"system\",\"claude_code_version\":\"2.1.336\"}\n";
        assert_eq!(node_version(&versions, "claude-code", stream, None), "2.1.336");
        assert_eq!(node_version(&versions, "claude-code", "", Some("ARG CLAUDE_CODE_VERSION=2.1.300\n")), "2.1.300");
    }

    #[test]
    fn a_graph_node_runs_in_its_own_harness_image_whatever_the_seat_records() {
        let node = |harness: &str, image: &str| factory_core::graph::Node {
            id: "B2".into(),
            op: "build".into(),
            class: String::new(),
            harness: harness.into(),
            model: "m".into(),
            provider: "litellm".into(),
            adapter: "m".into(),
            image: image.into(),
        };
        let seat = |image: &str| RunSpec {
            name: "af-day-05-part-1-i12-rig-b-r1-7".into(),
            image: image.into(),
            rig: Rig { name: "rig-b".into(), harness: "omp".into(), model: "m".into(), provider: "litellm".into(), effort: None },
            workspace: "/w".into(),
            puzzle_dir: None,
            network: "af-rigs".into(),
            proxy_key: "key-rig-b".into(),
            proxy_base_url: "http://litellm:4000".into(),
        };
        let limits = Limits { wall: Duration::from_secs(60), token_budget: 1 };
        let (codex, omp) = (node("codex", "af-puzzle:stage0"), node("omp", remote::RIG_IMAGE));
        let run = |n| NodeRun { visit: 0, node: n, feedback: String::new(), limits };
        let reviewer = node_run_spec(&seat(remote::RIG_IMAGE), &run(&codex));
        assert_eq!(reviewer.image, "af-puzzle:stage0", "a codex node on a seat recorded as omp");
        assert_eq!(reviewer.rig.harness, "codex");
        let builder = node_run_spec(&seat("af-puzzle:stage0"), &run(&omp));
        assert_eq!(builder.image, remote::RIG_IMAGE, "an omp node on a seat recorded as another harness");
        assert_eq!(builder.name, "af-day-05-part-1-i12-rig-b-r1-7-1b2");
    }

    #[test]
    fn only_a_suite_path_with_the_same_answer_counts_as_passed() {
        let c = |path: Option<&'static str>, a: &str| Checked { gate_path: path, answer: Some(a.into()), ..Checked::default() };
        assert!(passed_the_suite(&[c(None, "42"), c(Some("suite"), "42")], "42"));
        assert!(!passed_the_suite(&[c(Some("consensus"), "42"), c(Some("suite"), "41")], "42"));
        assert!(!passed_the_suite(&[], "42"));
    }

    #[test]
    fn an_unchecked_answer_from_round_1_is_not_counted_as_a_suite_pass_in_round_2() {
        // Round 1 of a rerun with an empty suite sent rig-a's 42 to the gate on its own.
        let (gate_path, _, _) = lone_path(false);
        assert_eq!(gate_path, "unchecked");
        let round_1 = Checked { gate_path: Some(gate_path), answer: Some("42".into()), ..Checked::default() };
        // In round 2 rig-b prints 42 as well: looking back over both rounds finds no suite pass.
        let round_2 = Checked { answer: Some("42".into()), ..Checked::default() };
        assert!(!passed_the_suite([&round_1, &round_2], "42"));
        // With a case in the suite, round 1's answer passed it.
        let passed = Checked { gate_path: Some(lone_path(true).0), ..round_1 };
        assert!(passed_the_suite([&passed, &round_2], "42"));
    }

    #[test]
    fn a_lone_answer_goes_by_the_suite_with_a_case_and_unchecked_without_one() {
        assert_eq!(lone_path(true), ("suite", "suite-passed", "passed the suite"));
        assert_eq!(lone_path(false), ("unchecked", "unchecked", "no example in the suite, unchecked"));
    }

    #[test]
    fn only_a_part_that_votes_with_an_empty_suite_needs_two_models() {
        let rigs = RigConfig::parse(
            "{ rigs = { rig-a = { harness = \"claude-code\", model = \"claude-opus-5-5\", provider = \"anthropic\" }, \
             rig-b = { harness = \"pi\", model = \"claude-opus-5-5\", provider = \"anthropic\" }, \
             rig-e = { harness = \"pi\", model = \"kimi-k3\", provider = \"litellm\" } } }",
        )
        .unwrap();
        let models = [("rig-a", "claude-opus-5-5"), ("rig-b", "claude-opus-5-5"), ("rig-e", "kimi-k3")];
        let two = Quorum::TwoModels(models.iter().map(|(r, m)| (r.to_string(), m.to_string())).collect());
        for mode in ["live", "backfill", "dry-run"] {
            assert_eq!(quorum(mode, false, &rigs), two, "{mode}, empty suite");
            assert_eq!(quorum(mode, true, &rigs), Quorum::AnyTwo, "{mode}, a case in the suite");
        }
        assert_eq!(quorum("rerun", false, &rigs), Quorum::AnyTwo, "a rerun's lines go to the gate on their own");
        assert_eq!(quorum("rerun", true, &rigs), Quorum::AnyTwo);
    }

    #[test]
    fn a_backfill_label_makes_the_mode_backfill() {
        let l = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(mode_of(&l(&["puzzle", "day-03", "part-1", "backfill"]), false), "backfill");
        assert_eq!(mode_of(&l(&["puzzle", "day-03", "part-1"]), false), "live");
        assert_eq!(mode_of(&l(&["puzzle", "day-03", "part-1"]), true), "dry-run");
        assert_eq!(mode_of(&l(&["backfill-later"]), false), "live");
    }

    #[test]
    fn a_rerun_label_makes_the_mode_rerun() {
        let l = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(mode_of(&l(&["puzzle", "day-03", "part-2", "rerun"]), false), "rerun");
        assert_eq!(mode_of(&l(&["puzzle", "day-03", "part-1", "rerun-later"]), false), "live");
    }

    #[test]
    fn only_a_rerun_with_rig_labels_is_limited_to_the_rigs_they_name() {
        let l = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let limited = rerun_rigs(&l(&["puzzle", "rig:rig-g", "rerun", "rig:rig-a"])).unwrap();
        assert_eq!(limited, Some(vec!["rig-g".to_string(), "rig-a".to_string()]));
        assert_eq!(rerun_rigs(&l(&["puzzle", "day-03", "part-1", "rerun"])).unwrap(), None, "a plain rerun seats every rig");
        assert_eq!(rerun_rigs(&l(&["puzzle", "day-03", "part-1", "rig:rig-g"])).unwrap(), None, "only a rerun is limited");
        assert!(rerun_rigs(&l(&["puzzle", "rerun", "rig:RIG-G"])).is_err());
    }

    /// A suite directory of `$AF_HOME/suites`, written when it holds `.validated`.
    fn suite_at(suites: &Path, slug: &str, written: bool) -> PathBuf {
        let d = suites.join(slug);
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("bounds.toml"), "").unwrap();
        if written {
            fs::write(d.join(VALIDATED_MARKER), "").unwrap();
        }
        d
    }

    #[test]
    fn the_newest_earlier_suite_is_the_written_one_of_the_part_with_the_highest_issue_below() {
        let s = tmp("earlier");
        assert_eq!(newest_earlier_suite(&s, 5, 1, 12), None, "no suites at all");
        let want = suite_at(&s, "day-05-part-1-i9", true);
        suite_at(&s, "day-05-part-1-i3", true);
        suite_at(&s, "day-05-part-1-i10", false); // newer, but never written
        suite_at(&s, "day-05-part-1-i12", true); // the rerun's own
        suite_at(&s, "day-05-part-1-i15", true); // a later issue
        suite_at(&s, "day-05-part-2-i11", true); // another part
        suite_at(&s, "day-15-part-1-i11", true); // another day
        suite_at(&s, "day-05-part-1-i11x", true);
        suite_at(&s, "day-05-part-1-i+11", true);
        assert_eq!(newest_earlier_suite(&s, 5, 1, 12), Some(want));
        // A suite with cases and no marker is written too.
        let cased = suite_at(&s, "day-05-part-1-i11", false);
        fs::write(cased.join("01.input"), "4\n").unwrap();
        assert_eq!(newest_earlier_suite(&s, 5, 1, 12), Some(cased));
        assert_eq!(newest_earlier_suite(&s, 5, 1, 3), None, "nothing below the oldest");
    }

    fn case_names(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    }

    #[test]
    fn a_rerun_takes_the_newest_earlier_suite_once_and_keeps_a_suite_already_written() {
        let s = tmp("take");
        let old = suite_at(&s, "day-05-part-1-i9", true);
        fs::write(old.join("01.input"), "4\n").unwrap();
        fs::write(old.join("01.expected"), "8\n").unwrap();
        let own = suite_at(&s, "day-05-part-1-i12", false);
        assert_eq!(take_earlier_suite(&s, &own, 5, 1, 12).unwrap(), Some((old.clone(), 1)));
        assert_eq!(case_names(&own), [".validated", "01.expected", "01.input", "bounds.toml"]);
        // Taken: a later pass keeps it, even once the earlier suite changes.
        fs::write(old.join("02.input"), "5\n").unwrap();
        fs::write(old.join("02.expected"), "10\n").unwrap();
        assert_eq!(take_earlier_suite(&s, &own, 5, 1, 12).unwrap(), None);
        assert_eq!(case_names(&own), [".validated", "01.expected", "01.input", "bounds.toml"]);
    }

    #[test]
    fn an_earlier_suite_with_no_example_is_taken_as_written_and_no_earlier_suite_is_an_error() {
        let s = tmp("take-empty");
        let own = suite_at(&s, "day-05-part-2-i12", false);
        assert!(take_earlier_suite(&s, &own, 5, 2, 12).is_err());
        assert!(!suite_written(&own));
        let old = suite_at(&s, "day-05-part-2-i9", true);
        assert_eq!(take_earlier_suite(&s, &own, 5, 2, 12).unwrap(), Some((old, 0)));
        assert!(suite_written(&own), "the validator's marker comes with it");
    }

    #[test]
    fn the_failed_examples_leave_out_the_real_input() {
        let f = |case: &str| FailedCase { case: case.into(), ..FailedCase::default() };
        assert_eq!(examples_failed(&[f("01"), f(REAL_CASE), f("03")]), ["01", "03"]);
        assert!(examples_failed(&[f(REAL_CASE)]).is_empty());
    }

    #[test]
    fn a_consensus_comment_must_fit_the_result_format() {
        let h = "0123456789abcdef0123456789abcdef01234567";
        let c = result_comment("rig-a", 1, "solve/day-05-part-1-rig-a-i12-r1", h, h, "42").expect("fits");
        assert_eq!((c.kind.as_str(), c.part, c.answer.as_deref()), ("puzzle", Some(1), Some("42")));
        assert!(result_comment("rig-a", 1, "solve/day-05-part-1-rig-a-i12-r1", h, h, "4 2\n").is_none());
    }

    #[test]
    fn the_validator_is_asked_for_the_examples_only() {
        let text = format!("{VALIDATOR_CONTRACT}{}", validator_prompt(5, 1)).to_lowercase();
        assert!(text.contains("states the answer") && text.contains("intermediate"));
        assert!(!text.contains("infer"), "{text}");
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
            ("vendor/dep/Cargo.toml", "[package]"),
            ("vendor/dep/src/lib.rs", "pub fn a() {}"),
            ("DECISION.md", "the rig's own"),
        ] {
            let path = from.join(p);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, t).unwrap();
        }
        fs::write(from.join("PLAN.md"), "plan").unwrap();
        fs::write(from.join("day05/PLAN.md"), "not at the root").unwrap();
        copy_crate(&from, &to).unwrap();
        for p in ["Cargo.toml", "Cargo.lock", "PLAN.md", "day05/Cargo.toml", "day05/src/main.rs", "day05/tests/ex.rs"] {
            assert!(to.join(p).is_file(), "{p}");
        }
        for p in ["CLAUDE.md", "target", ".git", "day05/PLAN.md", "vendor", "DECISION.md"] {
            assert!(!to.join(p).exists(), "{p}");
        }
    }

    #[test]
    fn a_thinned_pi_stream_keeps_lines_that_are_not_json_and_a_last_line_without_a_newline() {
        let full = "{\"type\":\"message_update\",\"message\":{}}\nnot json\n\n{ \"type\" : \"message_update\" }\r\n{\"type\":\"agent_end\"}";
        assert_eq!(String::from_utf8(thin_pi_stream(full.as_bytes())).unwrap(), "not json\n\n{\"type\":\"agent_end\"}");
    }

    #[test]
    fn a_run_file_over_the_limit_goes_gzipped_and_one_at_the_limit_goes_as_it_is() {
        let (from, to) = (tmp("rd-from"), tmp("rd-to"));
        let stream = "{\"type\":\"message_update\"}\n{\"type\":\"agent_end\"}\n";
        fs::write(from.join(controller::runner::STREAM_FILE), stream).unwrap();
        fs::write(from.join("at.txt"), "0123456789").unwrap();
        fs::write(from.join("over.txt"), "0123456789a").unwrap();
        fs::create_dir(from.join("layers")).unwrap();
        copy_run_dir(&from, &to, "pi", 10).unwrap();
        let mut names: Vec<String> = fs::read_dir(&to).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        assert_eq!(names, ["at.txt", "over.txt.gz", "stream.jsonl.gz"], "the thinned stream is 21 bytes, still over 10");
        let gunzip = |p: &Path| {
            let out = std::process::Command::new("gzip").arg("-dc").arg(p).output().unwrap();
            assert!(out.status.success());
            String::from_utf8(out.stdout).unwrap()
        };
        assert_eq!(gunzip(&to.join("over.txt.gz")), "0123456789a");
        assert_eq!(gunzip(&to.join("stream.jsonl.gz")), "{\"type\":\"agent_end\"}\n");
        // Another harness's stream goes whole.
        let to2 = tmp("rd-to2");
        copy_run_dir(&from, &to2, "claude-code", 1000).unwrap();
        assert_eq!(fs::read_to_string(to2.join(controller::runner::STREAM_FILE)).unwrap(), stream);
    }

    #[test]
    fn a_rig_on_bladerunner_goes_to_the_remote_runner_and_another_host_to_none() {
        assert_eq!(placement(None), Placement::Dev);
        assert_eq!(placement(Some("bladerunner")), Placement::Remote);
        assert_eq!(placement(Some("other")), Placement::Unreachable);
        let cfg = RigConfig::parse("{ rigs = { rig-g = { harness = \"omp\", model = \"m\", provider = \"llama\", host = \"bladerunner\" } } }").unwrap();
        assert_eq!(placement(cfg.host("rig-g")), Placement::Remote);
    }

    const LITELLM: &str = "model_list:\n  - model_name: priced\n    litellm_params:\n      model: anthropic/priced\n    model_info:\n      input_cost_per_token: 0.5\n      output_cost_per_token: 1.0\n";

    #[test]
    fn a_hosted_seat_costs_nothing_even_on_a_model_the_proxy_does_not_list() {
        let u = Usage { input: 2, output: 3, ..Usage::default() };
        assert_eq!(seat_cost(true, Some(LITELLM), "qwen3.6-35b-a3b-mtp", &u), Ok(0.0));
        assert_eq!(seat_cost(true, None, "qwen3.6-35b-a3b-mtp", &u), Ok(0.0));
        assert_eq!(seat_cost(true, Some(LITELLM), "priced", &u), Ok(0.0), "its calls never reach the proxy");
    }

    #[test]
    fn a_seat_on_the_proxy_path_is_priced_and_an_unlisted_model_is_an_error() {
        let u = Usage { input: 2, output: 3, ..Usage::default() };
        assert_eq!(seat_cost(false, Some(LITELLM), "priced", &u), Ok(4.0));
        let e = seat_cost(false, Some(LITELLM), "qwen3.6-35b-a3b-mtp", &u).unwrap_err();
        assert!(e.contains("not in the proxy config"), "{e}");
        assert!(seat_cost(false, None, "priced", &u).is_err());
    }

    #[test]
    fn a_remote_rows_harness_version_is_the_laptops_for_the_seats_harness() {
        let v = remote::Versions {
            omp: "omp/19.1.1".into(),
            llama_image: remote::LLAMA_IMAGE.into(),
            model_sha256: "a".repeat(64),
            server: None,
            pi: Some("0.73.1".into()),
            claude_code: Some("2.1.336".into()),
        };
        let f = RemoteFacts { versions: Some(v.clone()), ..RemoteFacts::default() };
        assert_eq!(remote_harness_version(&f, "omp"), "omp/19.1.1");
        assert_eq!(remote_harness_version(&f, "pi"), "0.73.1");
        assert_eq!(remote_harness_version(&f, "claude-code"), "2.1.336");
        assert_eq!(remote_harness_version(&f, "codex"), "", "no harness of the laptop's");
        let unread = RemoteFacts { versions: Some(remote::Versions { pi: None, ..v }), ..RemoteFacts::default() };
        assert_eq!(remote_harness_version(&unread, "pi"), "", "never omp's in its place");
        assert_eq!(remote_harness_version(&RemoteFacts::default(), "omp"), "", "a dropout before versions");
    }

    #[test]
    fn a_dropout_row_says_why_and_holds_no_measures() {
        let versions = remote::Versions {
            omp: "omp/19.1.1".into(),
            llama_image: remote::LLAMA_IMAGE.into(),
            model_sha256: "a".repeat(64),
            server: None,
            pi: None,
            claude_code: None,
        };
        let mut row = json!({ "tokens_input": 9, "tool_calls": 2, "model_seconds": 1.5, "answer": "42", "wall_seconds": 3.0 });
        let ran = RemoteFacts { versions: Some(versions.clone()), container_wall_seconds: Some(42.5), dropout: None, units: Vec::new() };
        remote_fields(&mut row, &ran);
        assert_eq!(row["host"], "bladerunner");
        assert_eq!(row["llama_image"], remote::LLAMA_IMAGE);
        assert_eq!(row["model_sha256"], "a".repeat(64));
        assert_eq!(row["container_wall_seconds"], 42.5);
        assert_eq!((row["tokens_input"].clone(), row["answer"].clone()), (json!(9), json!("42")), "a run keeps its measures");
        assert!(row.get("dropout").is_none());
        let dropped = RemoteFacts { versions: Some(versions), container_wall_seconds: Some(1.0), dropout: Some(Dropout::CollectFailed), units: Vec::new() };
        remote_fields(&mut row, &dropped);
        assert_eq!(row["dropout"], "collect failed");
        for k in ["tokens_input", "tokens_cached", "tokens_output", "tokens_reasoning", "tokens_cache_write", "tool_calls", "test_runs", "failed_builds"] {
            assert_eq!(row[k], 0, "{k}");
        }
        for k in ["model_seconds", "answer", "container_wall_seconds"] {
            assert!(row[k].is_null(), "{k}");
        }
        assert_eq!(row["wall_seconds"], 3.0, "dev's own wall time stays");
        let mut bare = json!({});
        remote_fields(&mut bare, &RemoteFacts::default());
        assert!(bare["llama_image"].is_null() && bare["model_sha256"].is_null(), "{bare}");
    }

    #[test]
    fn a_two_unit_row_copies_each_units_times_with_its_wall_seconds() {
        let unit = |name: &str, started_at: f64, ended_at: f64| UnitTime { name: name.into(), started_at, ended_at };
        let f = RemoteFacts { units: vec![unit("plan", 10.0, 12.5), unit("build", 13.0, 20.0)], ..RemoteFacts::default() };
        let mut row = json!({});
        remote_fields(&mut row, &f);
        assert_eq!(
            row["unit_times"],
            json!([
                { "name": "plan", "started_at": 10.0, "ended_at": 12.5, "wall_seconds": 2.5 },
                { "name": "build", "started_at": 13.0, "ended_at": 20.0, "wall_seconds": 7.0 },
            ])
        );
        let mut one = json!({});
        remote_fields(&mut one, &RemoteFacts::default());
        assert!(one.get("unit_times").is_none(), "a one-unit row is as before: {one}");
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

#[cfg(test)]
mod vote_tests {
    use super::*;

    #[test]
    fn the_running_lines_are_the_seats_not_checked_yet_in_seat_order() {
        let names: Vec<String> = ["validator", "rig-a", "rig-b", "rig-c"].iter().map(|s| s.to_string()).collect();
        assert_eq!(running(&names, &[]), names);
        assert_eq!(running(&names, &[2, 0]), ["rig-a", "rig-c"]);
        assert!(running(&names, &[3, 1, 0, 2]).is_empty());
    }

    #[test]
    fn a_failed_suite_names_each_case_that_did_not_pass_the_real_input_included() {
        let case = |name: &str, outcome| acceptance::CaseResult { name: name.into(), outcome };
        let report = acceptance::Report {
            results: vec![case("01", acceptance::Outcome::Pass), case("02", acceptance::Outcome::Wrong)],
            real: Some(case("real", acceptance::Outcome::Crashed)),
        };
        assert_eq!(failed_suite(&report), "failed the suite (02: Wrong, real: Crashed)");
    }

    #[test]
    fn an_empty_suites_verdict_says_when_the_bounds_rule_the_printed_answer_out() {
        let real = |outcome| acceptance::Report {
            results: vec![],
            real: Some(acceptance::CaseResult { name: REAL_CASE.into(), outcome }),
        };
        assert_eq!(no_example_verdict(Some("42"), &real(acceptance::Outcome::Pass)), "no example in the suite; printed 42");
        assert_eq!(
            no_example_verdict(Some("42"), &real(acceptance::Outcome::OutOfBounds)),
            "no example in the suite; printed 42 (real: OutOfBounds)"
        );
        assert_eq!(
            no_example_verdict(None, &real(acceptance::Outcome::Crashed)),
            "no example in the suite; no answer inside the bounds"
        );
    }

    fn rejection(id: u64, answer: &str, word: &str) -> (u64, factory_core::Verdict) {
        let v = factory_core::Verdict { commit: "1".repeat(40), answer: Some(answer.into()), result: word.into(), wait_seconds: None };
        (id, v)
    }

    #[test]
    fn a_solver_is_told_the_days_part_1_answer_is_wrong_beside_hasamis_rejections() {
        let thread = PartThread { results: vec![], verdicts: vec![rejection(1, "50", "too-high")] };
        let p1 = |a: &str| vec![a.to_string()];
        assert_eq!(solver_rejected(&thread, &p1("42")), ["50 (too-high)", "42 (wrong)"]);
        assert_eq!(solver_rejected(&thread, &[]), ["50 (too-high)"], "a part 1 adds nothing");
        assert!(solver_rejected(&PartThread::default(), &[]).is_empty());
        // Already rejected as wrong on the part: named once.
        let again = PartThread { results: vec![], verdicts: vec![rejection(1, "42", "wrong")] };
        assert_eq!(solver_rejected(&again, &p1("42")), ["42 (wrong)"]);
        // The validator's own list is hasami's alone: AoC has rejected nothing it should recheck.
        assert_eq!(rejected(&thread), ["50 (too-high)"]);
    }

    #[test]
    fn only_a_claude_code_seat_with_adapters_gets_a_layers_directory() {
        let d = std::env::temp_dir().join(format!("pp-layer-files-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let layers = |harness: &str, adapter: &str| Layers { harness: harness.into(), harness_adapter: adapter.into(), ..Layers::default() };
        let (flags, dir) = layer_files(&d.join("claude"), &layers("claude-code", "H\n")).unwrap();
        let dir = dir.expect("Claude Code reads its adapters from a file");
        assert_eq!(fs::read_to_string(dir.join(prompts::APPEND_FILE)).unwrap(), "H\n");
        assert_eq!(flags, ["--append-system-prompt-file", "/layers/append-system-prompt.md"]);
        let (flags, dir) = layer_files(&d.join("pi"), &layers("pi", "H\n")).unwrap();
        assert_eq!((flags, dir), (vec!["--append-system-prompt".to_string(), "H\n".to_string()], None), "pi takes them as an argument");
        assert!(!d.join("pi").exists());
        assert_eq!(layer_files(&d.join("empty"), &layers("claude-code", "")).unwrap(), (vec![], None), "nothing to append");
    }

    #[test]
    fn a_solvers_feedback_opens_with_where_its_workspace_starts() {
        let keep = ["PLAN.md".to_string(), "TESTS.md".to_string()];
        assert_eq!(start_note(true, Some(&keep), 2, false), " This workspace holds PLAN.md, TESTS.md from your line's last run on this part.");
        assert_eq!(start_note(true, Some(&keep), 0, true), "", "a rework that found none of its paths says nothing");
        assert_eq!(start_note(true, Some(&[]), 0, false), "");
        assert_eq!(start_note(true, None, 0, true), " This workspace holds your code from your last run on this part.");
        assert!(start_note(false, None, 0, true).starts_with(" This workspace holds your own code for the earlier part;"));
        assert!(start_note(false, Some(&keep), 3, true).contains("earlier part"), "a graph line's part 2 starts from its part 1 crate");
        assert_eq!(start_note(false, None, 0, false), "");
        assert_eq!(start_note(false, Some(&keep), 2, false), "", "kept counts only on a rework");
    }

    #[test]
    fn a_solvers_prompt_names_the_rejected_answers_or_says_nothing() {
        let named = vec!["50 (too-high)".to_string(), "42 (wrong)".to_string()];
        assert_eq!(rejected_note(&named), " Answers rejected for this part so far: 50 (too-high), 42 (wrong).");
        assert_eq!(rejected_note(&[]), "");
    }

    const LINK: &str = "Input: https://github.com/scottrfrancis/agent-factory-data/blob/0123456789abcdef0123456789abcdef01234567/2026/day-05/input.txt";

    #[test]
    fn the_input_line_is_replaced_in_place_and_every_other_line_kept() {
        let text = format!("Double it.\n\n    an indented line\n\n{LINK}\n");
        assert_eq!(seat_puzzle_md(&text), format!("Double it.\n\n    an indented line\n\n{NO_DOWNLOAD}\n"));
        // Without a final newline, and with a CRLF ending, the line ends as it did.
        assert_eq!(seat_puzzle_md(&format!("Double it.\n{LINK}")), format!("Double it.\n{NO_DOWNLOAD}"));
        assert_eq!(seat_puzzle_md(&format!("Double it.\r\n{LINK}\r\n")), format!("Double it.\r\n{NO_DOWNLOAD}\r\n"));
        // Only `Input: ` and a link, alone on its line, is intake's line.
        for kept in ["Input: below", "Input: https://a.example/x and more", "The Input: https://a.example/x", "Input:https://a.example/x"] {
            assert_eq!(seat_puzzle_md(&format!("{kept}\n")), format!("{kept}\n"), "{kept:?}");
        }
        assert_eq!(seat_puzzle_md(""), "");
    }

    #[test]
    fn emphasised_code_loses_its_stars_in_both_forms_several_on_a_line() {
        assert_eq!(seat_puzzle_md("Print *`42`* or `*43*` here.\n"), "Print `42` or `43` here.\n");
        assert_eq!(seat_puzzle_md("*`a`* with `*b*` and *`c c`* and `*d d*`"), "`a` with `b` and `c c` and `d d`");
        assert_eq!(seat_puzzle_md("*`*x*`*"), "`x`", "both forms at once");
    }

    #[test]
    fn a_fence_a_lone_star_span_emphasised_prose_and_half_emphasis_stay() {
        for kept in [
            "A lone star `*` stays, and so does the *important* word.",
            "Two stars `**` hold no text.",
            "Half emphasis *`x` or `y`* stays.",
            "So does `x`* and *`y`.",
            "An empty pair *``* stays.",
            "An unclosed `*x* stays.",
            "No code at all.",
        ] {
            assert_eq!(seat_puzzle_md(kept), kept, "{kept:?}");
        }
        let fenced = format!("```\n*`x`* and `*y*`\n{LINK}\n```\nThen *`z`*.\n  ```text\n`*w*`\n  ```\n");
        assert_eq!(
            seat_puzzle_md(&fenced),
            format!("```\n*`x`* and `*y*`\n{LINK}\n```\nThen `z`.\n  ```text\n`*w*`\n  ```\n"),
            "lines between fences stay, and the text after one is cleaned"
        );
    }

    #[test]
    fn only_a_rerun_sends_a_lone_suite_passing_answer_to_the_gate() {
        let l = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(alone_to_the_gate(mode_of(&l(&["puzzle", "rerun", "rig:rig-a"]), false)));
        assert!(alone_to_the_gate(mode_of(&l(&["puzzle", "rerun"]), false)));
        for (labels, dry) in [(l(&["puzzle"]), false), (l(&["puzzle", "backfill"]), false), (l(&["puzzle"]), true)] {
            assert!(!alone_to_the_gate(mode_of(&labels, dry)), "{labels:?} dry run {dry}");
        }
    }
}
