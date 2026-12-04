//! `controller`: one pass of the controller on dev.local, run by a timer a
//! minute after the last pass ends, like the seed's `factory.sh`.
//!
//! It wires the real `gh`, Docker and clock into the library. A pass takes
//! the next build issue, runs the validator and then rig A in containers on
//! the rigs' network, checks that the acceptance tests fail on the base
//! commit, that the solver left them alone and that the workspace passes,
//! pushes the branch and comments the result for hasami's gate. A pass that
//! acts rewrites `~/af/status/` for the Control Tower as it goes: the line,
//! the build's state, the run in progress, the time in each stage and the
//! attempt's event.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use control_tower::Tower;
use controller::github::GhCli;
use controller::{
    BuildAction, DockerRunner, Error, IssueView, Limits, Posted, RunResult, RunSpec, Runner,
    TestExecutor, may_start_run, next_build_action, post_result, tests_unchanged, verify_red,
};
use factory_core::thread::is_test_path;
use factory_core::{ResultComment, Rig};
use serde_json::{Value, json};

const REPO: &str = "scottrfrancis/agent-factory";
const NETWORK: &str = "af-rigs";
const PROXY_IN_NETWORK: &str = "http://litellm:4000";
const VALIDATOR_MODEL: &str = "claude-sonnet-5-5";
const SOLVER_MODEL: &str = "claude-opus-5-5";
const RIG_WALL: Duration = Duration::from_secs(2700);

struct Config {
    home: PathBuf,
    build_image: String,
    toolchain_image: String,
    validator_key: String,
    solver_key: String,
    validator_tokens: u64,
    solver_tokens: u64,
}

fn env_file(path: &Path) -> Result<HashMap<String, String>, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.strip_prefix("export ").unwrap_or(l).split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().trim_matches('"').trim_matches('\'').to_string()))
        .collect())
}

fn config() -> Result<Config, String> {
    let home_dir = std::env::var_os("HOME").map(PathBuf::from).ok_or("HOME is not set")?;
    let home = std::env::var_os("AF_HOME").map(PathBuf::from).unwrap_or_else(|| home_dir.join("af"));
    let env = env_file(&home_dir.join(".config/agent-factory/env"))?;
    let get = |k: &str| env.get(k).cloned().filter(|v| !v.is_empty()).ok_or(format!("{k} is not set"));
    let var = |k: &str, d: &str| std::env::var(k).unwrap_or_else(|_| d.to_string());
    let num = |k: &str, d: u64| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    Ok(Config {
        home,
        build_image: var("AF_BUILD_IMAGE", "af-build:stage0"),
        toolchain_image: var("AF_TOOLCHAIN_IMAGE", "af-toolchain:stage0"),
        validator_key: get("LITELLM_KEY_VALIDATOR")?,
        solver_key: get("LITELLM_KEY_RIG_A")?,
        validator_tokens: num("AF_VALIDATOR_TOKENS", 20_000_000),
        solver_tokens: num("AF_SOLVER_TOKENS", 50_000_000),
    })
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn log(cfg: &Config, msg: &str) {
    let line = format!("{} {msg}\n", now());
    let path = cfg.home.join("logs/controller.log");
    let _ = fs::OpenOptions::new().create(true).append(true).open(path).and_then(|mut f| {
        use std::io::Write;
        f.write_all(line.as_bytes())
    });
}

/// Runs a host command with a clean environment apart from what git, gh and
/// docker need to find their own configuration.
fn sh(program: &str, args: &[&str], dir: Option<&Path>) -> Result<String, String> {
    let mut cmd = Command::new(program);
    cmd.args(args).stdin(Stdio::null()).stderr(Stdio::inherit());
    if let Some(d) = dir {
        cmd.current_dir(d);
    }
    let out = cmd.output().map_err(|e| format!("{program}: {e}"))?;
    if !out.status.success() {
        return Err(format!("{program} {} exited {}", args.join(" "), out.status));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn git(ws: &Path, args: &[&str]) -> Result<String, String> {
    sh("git", args, Some(ws))
}

/// Runs `cargo` in the toolchain image with no network, on a workspace.
struct DockerCargo<'a> {
    ws: &'a Path,
    image: &'a str,
    log: PathBuf,
}

impl DockerCargo<'_> {
    fn cargo(&self, args: &[&str]) -> Result<(bool, String), Error> {
        let mount = format!("type=bind,src={},dst=/work", self.ws.display());
        let mut argv = vec![
            "run", "--rm", "--network", "none", "--memory", "8g", "--mount", &mount, "--workdir", "/work",
            self.image, "cargo",
        ];
        argv.extend_from_slice(args);
        let out = Command::new("docker")
            .args(&argv)
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .stdin(Stdio::null())
            .output()
            .map_err(|e| Error::Executor(format!("docker: {e}")))?;
        if out.status.code() == Some(125) {
            return Err(Error::Executor(format!("docker run exited {}", out.status)));
        }
        let mut f = fs::OpenOptions::new().create(true).append(true).open(&self.log).map_err(|e| Error::Executor(e.to_string()))?;
        use std::io::Write;
        let _ = f.write_all(&out.stderr);
        Ok((out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned()))
    }

    /// Is the crate holding every test a member of the workspace? A test whose
    /// crate is not a member cannot pass.
    fn members_hold(&self, tests: &[String]) -> Result<bool, Error> {
        let (ok, out) = self.cargo(&["metadata", "--offline", "--no-deps", "--format-version", "1"])?;
        if !ok {
            return Ok(false);
        }
        let v: Value = serde_json::from_str(&out).map_err(|e| Error::Executor(format!("cargo metadata: {e}")))?;
        let root = v["workspace_root"].as_str().unwrap_or_default();
        let members: Vec<String> = v["packages"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| p["manifest_path"].as_str())
            .filter_map(|m| Path::new(m).parent()?.strip_prefix(root).ok().map(|p| p.display().to_string()))
            .collect();
        Ok(tests.iter().all(|t| {
            let krate = Path::new(t).parent().and_then(Path::parent).map(|p| p.display().to_string());
            krate.is_some_and(|k| members.contains(&k))
        }))
    }

    fn workspace_passes(&self, tests: &[String]) -> Result<bool, Error> {
        Ok(self.members_hold(tests)? && self.cargo(&["test", "--offline", "--workspace", "-q"])?.0)
    }
}

impl TestExecutor for DockerCargo<'_> {
    fn passes(&self, commit: &str, tests: &[String]) -> Result<bool, Error> {
        git(self.ws, &["checkout", "-q", commit]).map_err(Error::Executor)?;
        let result = self.workspace_passes(tests);
        git(self.ws, &["checkout", "-q", "-"]).map_err(Error::Executor)?;
        result
    }
}

#[allow(clippy::too_many_arguments)]
fn run_rig(
    cfg: &Config,
    run_dir: &Path,
    ws: &Path,
    name: &str,
    rig: &str,
    model: &str,
    key: &str,
    tokens: u64,
    prompt: &str,
) -> Result<RunResult, String> {
    let dir = run_dir.join(rig);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    fs::write(dir.join(controller::runner::PROMPT_FILE), prompt).map_err(|e| e.to_string())?;
    let spec = RunSpec {
        name: name.into(),
        image: cfg.build_image.clone(),
        rig: Rig {
            name: rig.into(),
            harness: "claude-code".into(),
            model: model.into(),
            provider: "anthropic".into(),
            effort: None,
        },
        workspace: ws.to_path_buf(),
        puzzle_dir: None,
        network: NETWORK.into(),
        proxy_key: key.into(),
        proxy_base_url: PROXY_IN_NETWORK.into(),
    };
    let limits = Limits { wall: RIG_WALL, token_budget: tokens };
    DockerRunner::for_run(&dir).run(&spec, &limits).map_err(|e| e.to_string())
}

fn list_build_issues() -> Result<Vec<IssueView>, String> {
    let text = sh(
        "gh",
        &["issue", "list", "--repo", REPO, "--label", "build", "--state", "all", "--limit", "200",
          "--json", "number,title,body,state,author,comments"],
        None,
    )?;
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("gh issue list: {e}"))?;
    let s = |x: &Value| x.as_str().unwrap_or_default().to_string();
    Ok(v.as_array()
        .into_iter()
        .flatten()
        .map(|i| IssueView {
            number: i["number"].as_u64().unwrap_or(0),
            title: s(&i["title"]),
            open: i["state"] == "OPEN",
            author: s(&i["author"]["login"]),
            body: s(&i["body"]),
            comments: i["comments"]
                .as_array()
                .into_iter()
                .flatten()
                .enumerate()
                .map(|(n, c)| poller::Comment { id: n as u64 + 1, author: s(&c["author"]["login"]), body: s(&c["body"]) })
                .collect(),
        })
        .collect())
}

struct Run<'a> {
    cfg: &'a Config,
    issue: u64,
    id: String,
    title: String,
    spec: String,
    attempt: u32,
    verdict: Option<String>,
    tower: RefCell<Option<Tower>>,
}

impl Run<'_> {
    /// Updates the Control Tower, best effort: a status write never fails a run.
    fn show(&self, f: impl FnOnce(&mut Tower)) {
        if let Some(t) = self.tower.borrow_mut().as_mut() {
            t.set_now(now());
            f(t);
        }
    }

    /// Marks a rig's run as the one in progress.
    fn show_run(&self, state: &str, rig: &str, model: &str) {
        self.show(|t| {
            let _ = t.set_item_state("build", &self.id, state);
            let _ = t.set_run_active(&self.id, rig, "claude-code", model);
        });
    }

    /// Ends the run in progress and records how long its stage took.
    fn show_done(&self, stage: &str, started: Instant) {
        self.show(|t| {
            let _ = t.clear_run();
            let _ = t.set_stage_seconds(&self.id, stage, started.elapsed().as_secs_f64());
        });
    }

    fn go(&self, run_dir: &Path, ws: &Path) -> Result<(), String> {
        let cfg = self.cfg;
        let ws_s = ws.display().to_string();
        sh("git", &["clone", "-q", &format!("git@github.com:{REPO}.git"), &ws_s], None)?;
        let base = git(ws, &["rev-parse", "HEAD"])?;
        let branch = format!("build/{}-{}", self.id, self.attempt);
        git(ws, &["switch", "-q", "-c", &branch])?;

        let spec_text = match self.spec.strip_prefix("docs/plan.md") {
            Some(anchor) => format!("the section of docs/plan.md under the heading that the anchor {anchor} names"),
            None => format!("what the issue title describes: {}", self.title),
        };
        let feedback = self.verdict.as_ref().map_or(String::new(), |v| format!(
            "hasami's gate rejected the previous attempt at this issue with the verdict '{v}'. Re-read the spec and the acceptance tests before you start."
        ));
        let (id, title, attempt) = (&self.id, &self.title, self.attempt);

        let started = Instant::now();
        self.show_run("suite", "validator", VALIDATOR_MODEL);
        let prompt = format!("You are the validator for build issue {id} ({title}) in this repository. Read CLAUDE.md first. The spec is {spec_text}. Write the acceptance tests for it and nothing else: Rust integration tests under crates/<crate>/tests/ for the crate this issue builds, even when that crate does not exist yet. Do not write implementation code, Cargo.toml files or any other file. The tests must fail now and pass once the spec is implemented, and they may use only the standard library and the crates CLAUDE.md allows. {feedback}");
        let v = run_rig(cfg, run_dir, ws, &format!("af-{id}-{attempt}-validator"), "validator", VALIDATOR_MODEL, &cfg.validator_key, cfg.validator_tokens, &prompt)?;
        log(cfg, &format!("{id} attempt {attempt}: validator {:?}", v.status));
        self.show_done("suite", started);

        // Keep the acceptance tests and discard anything else the validator wrote.
        git(ws, &["add", "-A"])?;
        let changed = git(ws, &["diff", "--cached", "--name-only", "--diff-filter=AM"])?;
        git(ws, &["reset", "-q"])?;
        let tests: Vec<String> = changed.lines().filter(|t| is_test_path(t)).map(String::from).collect();
        if tests.is_empty() {
            return Err("the validator wrote no acceptance tests".into());
        }
        let mut add = vec!["add", "--"];
        add.extend(tests.iter().map(String::as_str));
        git(ws, &add)?;
        git(ws, &["commit", "-q", "-m", &format!("test({id}): acceptance tests")])?;
        git(ws, &["clean", "-fdq"])?;
        git(ws, &["checkout", "-q", "--", "."])?;
        let tests_commit = git(ws, &["rev-parse", "HEAD"])?;

        let exec = DockerCargo { ws, image: &cfg.toolchain_image, log: run_dir.join("cargo.log") };
        verify_red(&exec, &tests_commit, &tests).map_err(|e| e.to_string())?;
        log(cfg, &format!("{id} attempt {attempt}: red on the base commit"));

        let started = Instant::now();
        self.show_run("solving", "rig-a", SOLVER_MODEL);
        let prompt = format!("You are rig A, the solver for build issue {id} ({title}) in this repository. Read CLAUDE.md first. Build {spec_text}. The acceptance tests are {} and you must not change them. If a test sits in a crate that does not exist yet, create that crate and add it to the workspace members. Write the code until cargo test --offline --workspace passes for the whole workspace, then stop. Leave your changes uncommitted in the working tree. {feedback}", tests.join(" "));
        let s = run_rig(cfg, run_dir, ws, &format!("af-{id}-{attempt}-solver"), "rig-a", SOLVER_MODEL, &cfg.solver_key, cfg.solver_tokens, &prompt)?;
        log(cfg, &format!("{id} attempt {attempt}: solver {:?}", s.status));
        self.show_done("solve", started);
        let started = Instant::now();
        self.show(|t| {
            let _ = t.set_item_state("build", id, "checking");
        });

        let base_tree = run_dir.join("tests-tree");
        git(ws, &["worktree", "add", "-q", "--detach", &base_tree.display().to_string(), &tests_commit])?;
        let same = tests_unchanged(&base_tree, ws, &tests);
        let _ = git(ws, &["worktree", "remove", "--force", &base_tree.display().to_string()]);
        if !same.map_err(|e| e.to_string())? {
            return Err("the solver changed the acceptance tests".into());
        }
        git(ws, &["add", "-A"])?;
        if git(ws, &["diff", "--cached", "--quiet"]).is_ok() {
            return Err("the solver changed nothing".into());
        }
        let subject = title.strip_prefix(&format!("{id}: ")).unwrap_or(title);
        git(ws, &["commit", "-q", "-m", &format!("feat({id}): {subject}")])?;
        let commit = git(ws, &["rev-parse", "HEAD"])?;
        if !exec.workspace_passes(&tests).map_err(|e| e.to_string())? {
            return Err(format!("not green: cargo test fails on {commit}"));
        }
        log(cfg, &format!("{id} attempt {attempt}: green on {commit}"));
        self.show(|t| {
            let _ = t.set_stage_seconds(id, "check", started.elapsed().as_secs_f64());
            let _ = t.event_attempt(id, attempt, "green");
        });

        git(ws, &["push", "-q", "origin", &branch])?;
        let comment = ResultComment {
            kind: "build".into(),
            part: None,
            rig: "rig-a".into(),
            branch: branch.clone(),
            base: base.clone(),
            commit: commit.clone(),
            answer: None,
            tests: Some(tests.join(", ")),
        };
        let gh = GhCli { repo: REPO.into() };
        let posted = post_result(&gh, self.issue, &comment).map_err(|e| e.to_string())?;
        if posted == Posted::New {
            log(cfg, &format!("{id} attempt {attempt}: result commented on #{}", self.issue));
        }
        self.show(|t| {
            let _ = t.set_item_state("build", id, "gate");
        });
        let counters = |r: &RunResult| json!({
            "status": format!("{:?}", r.status), "turns": r.counters.turns, "tool_calls": r.counters.tool_calls,
            "test_runs": r.counters.test_runs, "failed_builds": r.counters.failed_builds,
            "tokens": r.counters.tokens, "last_event": r.counters.last_event,
        });
        let row = json!({
            "id": id, "attempt": attempt, "base": base, "commit": commit, "branch": branch,
            "controller": controller::VERSION, "validator": counters(&v), "solver": counters(&s),
        });
        append(&cfg.home.join("records/bootstrap.jsonl"), &row.to_string())
    }
}

fn append(path: &Path, line: &str) -> Result<(), String> {
    use std::io::Write;
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .and_then(|mut f| writeln!(f, "{line}"))
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// Opens the Control Tower in `~/af/status/`, or `None` when the directory cannot be
/// written; status writes never stop a pass. An idle pass opens none, so the last state
/// shown stays until something changes.
fn tower(cfg: &Config) -> Option<Tower> {
    let mut t = Tower::new(&cfg.home.join("status"), "dev").ok()?;
    t.set_now(now());
    let _ = t.set_line_stopped(cfg.home.join("STOP").exists());
    Some(t)
}

fn stop_line(cfg: &Config, why: &str, tower: Option<&mut Tower>) {
    log(cfg, &format!("line stop: {why}"));
    let _ = fs::write(cfg.home.join("STOP"), format!("{why}\n"));
    if let Some(t) = tower {
        t.set_now(now());
        let _ = t.set_line_stopped(true);
    }
}

fn pass(cfg: &Config) -> Result<(), String> {
    match next_build_action(&list_build_issues()?) {
        BuildAction::Idle | BuildAction::Wait { .. } => Ok(()),
        BuildAction::Stop { id, reason } => {
            stop_line(cfg, &format!("{id}: {reason}"), tower(cfg).as_mut());
            Ok(())
        }
        BuildAction::Run { issue, id, title, spec, attempt, verdict } => {
            let ts = now();
            let run_dir = cfg.home.join(format!("records/{id}-{attempt}-{ts}"));
            let ws = cfg.home.join(format!("work/{id}-{attempt}-{ts}"));
            fs::create_dir_all(&run_dir).map_err(|e| e.to_string())?;
            log(cfg, &format!("{id} attempt {attempt}: start (issue #{issue})"));
            let run = Run { cfg, issue, id: id.clone(), title, spec, attempt, verdict, tower: RefCell::new(tower(cfg)) };
            if let Err(why) = run.go(&run_dir, &ws) {
                log(cfg, &format!("{id} attempt {attempt}: {why}"));
                let _ = fs::write(run_dir.join("failed"), format!("{why}\n"));
                // Local failures count like failed reruns: the third stops the line.
                let n_file = cfg.home.join(format!("records/{id}.local-failures"));
                let n: u32 = fs::read_to_string(&n_file).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0) + 1;
                let _ = fs::write(&n_file, format!("{n}\n"));
                run.show(|t| {
                    let _ = t.clear_run();
                    let _ = t.event_attempt(&id, attempt, "red");
                    let _ = t.set_item_state("build", &id, "waiting");
                });
                if controller::rerun_decision(n) == controller::Rerun::StopLine {
                    stop_line(cfg, &format!("three local failures on {id}"), run.tower.borrow_mut().as_mut());
                }
                return Err(why);
            }
            Ok(())
        }
    }
}

fn main() -> ExitCode {
    let cfg = match config() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("controller: {e}");
            return ExitCode::FAILURE;
        }
    };
    for d in ["logs", "work", "records"] {
        let _ = fs::create_dir_all(cfg.home.join(d));
    }
    // One pass at a time.
    let Ok(lock) = fs::File::create(cfg.home.join("controller.lock")) else { return ExitCode::FAILURE };
    if lock.try_lock().is_err() || !may_start_run(&cfg.home) {
        return ExitCode::SUCCESS;
    }
    match pass(&cfg) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("controller: {e}");
            ExitCode::FAILURE
        }
    }
}
