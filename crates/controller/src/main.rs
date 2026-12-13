//! `controller`: one pass of the controller on dev.local, run by a timer a
//! minute after the last pass ends, like the seed's `factory.sh`.
//!
//! It wires the real `gh`, Docker and clock into the library. A pass takes
//! the next build issue, runs the validator and then rig A in containers on
//! the rigs' network, checks that the acceptance tests fail on the base
//! commit, that the solver left them alone and that the workspace passes,
//! pushes the branch and comments the result for hasami's gate, and then runs
//! the mutation report on the lines the build changed. As it goes
//! it rewrites `~/af/status/` for the Control Tower: the line, the build's
//! state, the run in progress, the time in each stage and the attempt's event.
//!
//! Then the puzzle pass (`puzzle_pass.rs`) takes the data repo's open puzzle
//! issues: the validator and every rig in `config/rigs.toml` run on each
//! part, and only an answer that passes the suite and the bounds is pushed
//! and commented.
//!
//! `controller check-graphs` runs the check the pass runs on each line's graph
//! (B-78, ADR-0020) on `config/` and `prompts/` in its working directory, with
//! no secret, so a pull request can run it. `controller check-config` checks the
//! whole configuration there the same way: the rig classes, the rigs, the roles,
//! the limits and every graph (B-88, ADR-0022).
//!
//! `controller delegate SPOOL` serves the orchestrator test's delegation requests in the spool
//! with line H's worker on the laptop, one at a time, and exits when none is left (B-103).
//!
//! The rigs, roles, limits and images are configuration (B-88): a pass started
//! with one of the variables that set them before B-88 stops, and says which.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

mod puzzle_pass;
mod weekly;

use controller::github::GhCli;
use controller::mutation::{MutationHost, MutationRun, container_command, diff_args, run_with_limit};
use controller::equipment::{EXPLAINER, Equipped, VALIDATOR};
use controller::runner::{NETWORK, PROXY_IN_NETWORK};
use controller::{
    BuildAction, BuildTower, DockerRunner, Error, GitRemote, IssueView, Limits, Posted, RunResult, RunSpec,
    TestExecutor, append_cargo_output, may_start_run, next_build_action, post_result_with_retry, post_then_mutate, tests_unchanged,
    push_branch, retry_allowed, verify_red,
};
use factory_core::thread::is_test_path;
use factory_core::{ResultComment, Rig, RigConfig};
use serde_json::{Value, json};

const REPO: &str = "scottrfrancis/agent-factory";
/// The build pass's solver: rig A, on its class (B-88).
const BUILD_SOLVER: &str = "rig-a";

struct Config {
    home: PathBuf,
    build_image: String,
    toolchain_image: String,
    puzzle_toolchain_image: String,
    /// `~/.config/agent-factory/env`: the proxy keys, `LITELLM_KEY_<NAME>`, and line G's
    /// `AF_REMOTE_KEY` and `AF_REMOTE_HOST`.
    env: HashMap<String, String>,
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

/// `$AF_HOME`, by default `~/af`.
fn af_home() -> Result<PathBuf, String> {
    let home_dir = std::env::var_os("HOME").map(PathBuf::from).ok_or("HOME is not set")?;
    Ok(std::env::var_os("AF_HOME").map(PathBuf::from).unwrap_or_else(|| home_dir.join("af")))
}

fn config() -> Result<Config, String> {
    let home_dir = std::env::var_os("HOME").map(PathBuf::from).ok_or("HOME is not set")?;
    let home = af_home()?;
    let env = env_file(&home_dir.join(".config/agent-factory/env"))?;
    let var = |k: &str, d: &str| std::env::var(k).unwrap_or_else(|_| d.to_string());
    Ok(Config {
        home,
        build_image: var("AF_BUILD_IMAGE", "af-build:stage0"),
        toolchain_image: var("AF_TOOLCHAIN_IMAGE", "af-toolchain:stage0"),
        puzzle_toolchain_image: var("AF_PUZZLE_TOOLCHAIN_IMAGE", "af-puzzle-toolchain:stage0"),
        env,
    })
}

impl Config {
    /// A proxy key from the env file; an empty value counts as missing.
    fn key(&self, name: &str) -> Result<String, String> {
        self.env.get(name).filter(|v| !v.is_empty()).cloned().ok_or(format!("{name} is not set"))
    }

    /// BladeRunner14 for line G's seats: `AF_REMOTE_KEY`, the private key file, and
    /// `AF_REMOTE_HOST`, the laptop's address, from the env file (ADR-0014).
    fn remote_target(&self) -> Result<controller::remote::RemoteTarget, String> {
        controller::remote::RemoteTarget::new(&self.key("AF_REMOTE_KEY")?, &self.key("AF_REMOTE_HOST")?)
    }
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
        append_cargo_output(&self.log, &out.stdout, &out.stderr)?;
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

/// The mutation pass's host: git in the workspace, `cargo mutants` in the
/// toolchain image with no network, and `gh` with Scott's login for the
/// hardening issue.
struct DockerMutation<'a> {
    ws: &'a Path,
    image: &'a str,
    /// The container's name, so a run past its limit can be killed whole.
    name: String,
}

/// Extra time the host gives the container past the limit `timeout` enforces
/// inside it, to write its partial report.
const MUTATION_GRACE: Duration = Duration::from_secs(60);

impl MutationHost for DockerMutation<'_> {
    fn diff(&self, base: &str, commit: &str) -> Result<String, Error> {
        let args = diff_args(base, commit);
        let out = Command::new("git")
            .args(&args)
            .current_dir(self.ws)
            .stdin(Stdio::null())
            .stderr(Stdio::inherit())
            .output()
            .map_err(|e| Error::Executor(format!("git diff: {e}")))?;
        if !out.status.success() {
            return Err(Error::Executor(format!("git diff exited {}", out.status)));
        }
        String::from_utf8(out.stdout).map_err(|_| Error::Executor("git diff printed invalid UTF-8".into()))
    }

    fn run_mutants(&self, commit: &str, diff: &str, limit: Duration) -> Result<MutationRun, Error> {
        git(self.ws, &["checkout", "-q", commit]).map_err(Error::Executor)?;
        let target = self.ws.join("target");
        fs::create_dir_all(&target).map_err(|e| Error::Executor(format!("{}: {e}", target.display())))?;
        let _ = fs::remove_dir_all(target.join("mutants.out"));
        let diff_file = target.join("build.diff");
        fs::write(&diff_file, diff).map_err(|e| Error::Executor(format!("{}: {e}", diff_file.display())))?;
        let argv = container_command(self.image, &self.name, self.ws, &diff_file, limit);
        let args: Vec<&str> = argv[1..].iter().map(String::as_str).collect();
        let started = Instant::now();
        let out = run_with_limit(&argv[0], &args, limit + MUTATION_GRACE)?;
        if out.timed_out {
            let _ = sh("docker", &["kill", &self.name], None);
        }
        let missed = fs::read_to_string(target.join("mutants.out/missed.txt")).unwrap_or_default();
        Ok(MutationRun { missed, timed_out: out.timed_out || started.elapsed() >= limit })
    }

    fn open_issue(&self, title: &str, body: &str) -> Result<(), Error> {
        gh_issue_create(title, body)
    }
}

/// Opens an issue in the factory repo with Scott's gh login, the body on stdin.
fn gh_issue_create(title: &str, body: &str) -> Result<(), Error> {
    use std::io::Write;
    let mut child = Command::new("gh")
        .args(["issue", "create", "--repo", REPO, "--title", title, "--body-file", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|e| Error::Github(format!("gh: {e}")))?;
    child
        .stdin
        .take()
        .expect("stdin is piped")
        .write_all(body.as_bytes())
        .map_err(|e| Error::Github(format!("gh stdin: {e}")))?;
    let status = child.wait().map_err(|e| Error::Github(format!("gh: {e}")))?;
    if !status.success() {
        return Err(Error::Github(format!("gh issue create exited {status}")));
    }
    Ok(())
}

/// A build run of `rig` in the build image, on its key and within its limits from `rigs`.
#[allow(clippy::too_many_arguments)]
fn run_rig(
    cfg: &Config,
    rigs: &RigConfig,
    run_dir: &Path,
    ws: &Path,
    name: &str,
    rig: &Rig,
    prompt: &str,
    tower: &RefCell<BuildTower>,
) -> Result<RunResult, String> {
    let dir = run_dir.join(&rig.name);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    fs::write(dir.join(controller::runner::PROMPT_FILE), prompt).map_err(|e| e.to_string())?;
    let spec = RunSpec {
        name: name.into(),
        image: cfg.build_image.clone(),
        rig: rig.clone(),
        workspace: ws.to_path_buf(),
        puzzle_dir: None,
        network: NETWORK.into(),
        proxy_key: cfg.key(&rigs.key(&rig.name))?,
        proxy_base_url: PROXY_IN_NETWORK.into(),
    };
    let limits = Limits::of(&rigs.limits(&rig.name));
    let rig = rig.name.as_str();
    tower.borrow_mut().live_start(rig, now());
    let result = DockerRunner::for_run(&dir)
        .run_observed(&spec, &limits, &mut |line| tower.borrow_mut().live_event(rig, line, now()))
        .map_err(|e| e.to_string());
    tower.borrow_mut().live_end(rig);
    if refused_for_budget(&dir) {
        return Err(format!("{BUDGET_OUT_ERROR} the proxy refused {rig}'s run for its key's budget"));
    }
    result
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
    /// The rig config, the validator's role and rig A's class, which the build runs (B-88).
    rigs: RigConfig,
    validator: Equipped,
    solver: Equipped,
    issue: u64,
    id: String,
    title: String,
    spec: String,
    attempt: u32,
    verdict: Option<String>,
    tower: RefCell<BuildTower>,
}

impl Run<'_> {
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

        let lead = Instant::now();
        let started = Instant::now();
        self.tower.borrow_mut().run_started("suite", VALIDATOR, &self.validator.rig.model);
        let prompt = format!("You are the validator for build issue {id} ({title}) in this repository. Read CLAUDE.md first. The spec is {spec_text}. Write the acceptance tests for it and nothing else: Rust integration tests under crates/<crate>/tests/ for the crate this issue builds, even when that crate does not exist yet. Do not write implementation code, Cargo.toml files or any other file. The tests must fail now and pass once the spec is implemented, and they may use only the standard library and the crates CLAUDE.md allows. {feedback}");
        let v = run_rig(cfg, &self.rigs, run_dir, ws, &format!("af-{id}-{attempt}-validator"), &self.validator.rig, &prompt, &self.tower)?;
        log(cfg, &format!("{id} attempt {attempt}: validator {:?}", v.status));
        let suite_s = started.elapsed().as_secs_f64();
        self.tower.borrow_mut().run_ended("suite", suite_s, &v.counters);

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
        self.tower.borrow_mut().run_started("solving", BUILD_SOLVER, &self.solver.rig.model);
        let prompt = format!("You are rig A, the solver for build issue {id} ({title}) in this repository. Read CLAUDE.md first. Build {spec_text}. The acceptance tests are {} and you must not change them. If a test sits in a crate that does not exist yet, create that crate and add it to the workspace members. Write the code until cargo test --offline --workspace passes for the whole workspace, then stop. Leave your changes uncommitted in the working tree. {feedback}", tests.join(" "));
        let s = run_rig(cfg, &self.rigs, run_dir, ws, &format!("af-{id}-{attempt}-solver"), &self.solver.rig, &prompt, &self.tower)?;
        log(cfg, &format!("{id} attempt {attempt}: solver {:?}", s.status));
        let solve_s = started.elapsed().as_secs_f64();
        self.tower.borrow_mut().run_ended("solve", solve_s, &s.counters);
        self.tower.borrow_mut().state("checking");
        let started = Instant::now();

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
        let check_s = started.elapsed().as_secs_f64();
        {
            let mut t = self.tower.borrow_mut();
            t.stage("check", check_s);
            t.attempt("green");
        }

        // A retry owns its branch: an earlier try's commit is replaced under a
        // lease naming the head read just before, and a failed lease is a
        // local failure.
        let pushed = push_branch(&GitRemote::new(ws), &branch, &commit).map_err(|e| format!("push {branch}: {e}"))?;
        log(cfg, &format!("{id} attempt {attempt}: pushed {branch} ({pushed:?})"));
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
        let gh = GhCli::new(REPO).with_log(cfg.home.join("logs/controller.log"));
        let posted = post_result_with_retry(&gh, self.issue, &comment, &mut std::thread::sleep).map_err(|e| e.to_string())?;
        if posted == Posted::New {
            log(cfg, &format!("{id} attempt {attempt}: result commented on #{}", self.issue));
        }
        self.tower.borrow_mut().state("gate");

        // The gate has its comment; now the mutation report on the lines the
        // build changed. It decides nothing, so its failure is recorded, not
        // raised: the result already stands.
        let host = DockerMutation { ws, image: &cfg.toolchain_image, name: format!("af-{id}-{attempt}-mutants") };
        let mutation = match post_then_mutate(&gh, &host, self.issue, id, &comment) {
            Ok(report) => {
                log(cfg, &format!(
                    "{id} attempt {attempt}: mutation report, {} survivors{}",
                    report.survivors.len(),
                    if report.timed_out { ", stopped at the limit" } else { "" }
                ));
                report.to_json()
            }
            Err(e) => {
                log(cfg, &format!("{id} attempt {attempt}: mutation report failed: {e}"));
                json!({ "error": e.to_string() })
            }
        };
        let counters = |r: &RunResult| json!({
            "status": format!("{:?}", r.status), "turns": r.counters.turns, "tool_calls": r.counters.tool_calls,
            "test_runs": r.counters.test_runs, "failed_builds": r.counters.failed_builds,
            "tokens": r.counters.tokens, "last_event": r.counters.last_event,
        });
        let row = json!({
            "id": id, "attempt": attempt, "base": base, "commit": commit, "branch": branch,
            "controller": controller::VERSION, "validator": counters(&v), "solver": counters(&s),
            "mutation": mutation,
            "stages": { "suite": suite_s, "solve": solve_s, "check": check_s },
            "lead_seconds": lead.elapsed().as_secs_f64(),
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

fn stop_line(cfg: &Config, why: &str) {
    log(cfg, &format!("line stop: {why}"));
    let _ = fs::write(cfg.home.join("STOP"), format!("{why}\n"));
    let mut w = factory_core::status::StatusWriter::new(&cfg.home.join(controller::tower::STATUS_DIR), "dev");
    let _ = w.set_line_stopped(true);
}

/// The build pass: the next build issue in the factory repo.
fn build_pass(cfg: &Config) -> Result<(), String> {
    let issues = list_build_issues()?;
    match next_build_action(&issues) {
        BuildAction::Run { issue, ref id, attempt, .. }
            if !issues.iter().filter(|i| i.number == issue).all(|i| retry_allowed(&i.comments, &format!("build/{id}-{attempt}"))) =>
        {
            // The attempt's result is on the issue: wait for its verdict.
            log(cfg, &format!("{id} attempt {attempt}: result already posted, waiting for the verdict"));
            Ok(())
        }
        BuildAction::Idle | BuildAction::Wait { .. } => Ok(()),
        BuildAction::Stop { id, reason } => {
            stop_line(cfg, &format!("{id}: {reason}"));
            Ok(())
        }
        BuildAction::Run { issue, id, title, spec, attempt, verdict } => {
            let (rigs, validator, solver) = build_rigs(cfg)?;
            // A build whose solver or validator key is spent waits, with no local failure
            // counted, while the puzzle pass goes on (B-41).
            let out: Vec<&str> = [VALIDATOR, BUILD_SOLVER]
                .into_iter()
                .filter(|seat| !has_budget(cfg, &rigs.key(seat), rigs.limits(seat).min_left_usd))
                .collect();
            if !out.is_empty() {
                log(cfg, &format!("{id} attempt {attempt}: waiting, {} for {}", controller::budget::BUDGET_OUT, out.join(" and ")));
                return Ok(());
            }
            let ts = now();
            let run_dir = cfg.home.join(format!("records/{id}-{attempt}-{ts}"));
            let ws = cfg.home.join(format!("work/{id}-{attempt}-{ts}"));
            fs::create_dir_all(&run_dir).map_err(|e| e.to_string())?;
            log(cfg, &format!("{id} attempt {attempt}: start (issue #{issue})"));
            let tower = RefCell::new(BuildTower::open(&cfg.home, &id, attempt));
            let run = Run { cfg, rigs, validator, solver, issue, id: id.clone(), title, spec, attempt, verdict, tower };
            if let Err(why) = run.go(&run_dir, &ws) {
                log(cfg, &format!("{id} attempt {attempt}: {why}"));
                if why.starts_with(BUDGET_OUT_ERROR) {
                    // A spent budget is no local failure and never stops the line: the build
                    // waits for its key.
                    let _ = fs::write(run_dir.join(controller::budget::BUDGET_OUT), format!("{why}\n"));
                    return Ok(());
                }
                let _ = fs::write(run_dir.join("failed"), format!("{why}\n"));
                // Local failures count like failed reruns: the third stops the line.
                let n_file = cfg.home.join(format!("records/{id}.local-failures"));
                let n: u32 = fs::read_to_string(&n_file).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0) + 1;
                let _ = fs::write(&n_file, format!("{n}\n"));
                if controller::rerun_decision(n) == controller::Rerun::StopLine {
                    stop_line(cfg, &format!("three local failures on {id}"));
                }
                let mut t = run.tower.borrow_mut();
                t.attempt("red");
                t.line(cfg.home.join("STOP").exists());
                return Err(why);
            }
            Ok(())
        }
    }
}

/// The build pass's rigs (B-88): the rig config, the validator's role, and rig A's class as the
/// solver.
fn build_rigs(cfg: &Config) -> Result<(RigConfig, Equipped, Equipped), String> {
    let mut rigs = puzzle_pass::load_rigs(cfg)?;
    let lines = puzzle_pass::lines(cfg, &mut rigs)?;
    let validator = lines.validator.clone()?;
    let solver = controller::equipment::rig(&rigs, &lines.classes, BUILD_SOLVER)?;
    Ok((rigs, validator, solver))
}

/// The proxy's address on dev's host, where `/key/info` answers.
const PROXY_ON_HOST: &str = "http://127.0.0.1:4400";

/// A key's `(spend, max_budget)` from the proxy's `/key/info`, or `None` when the proxy gave no
/// answer.
fn key_info(key: &str) -> Option<(f64, f64)> {
    use controller::probe::{bearer, parse_key_info, probe};
    probe(&format!("{PROXY_ON_HOST}/key/info"), &[bearer(key)]).filter(|r| r.up()).and_then(|r| parse_key_info(&r.body))
}

/// Whether the seat whose proxy key is `env_name` in the env file may start: its key has at
/// least `min_left` dollars left, the seat's `min_left_usd` (docs/plan.md#controller, B-41,
/// B-88). A key that is not set, or that the proxy gave no answer for, counts as having budget;
/// a missing key is reported where it is used.
pub(crate) fn has_budget(cfg: &Config, env_name: &str, min_left: f64) -> bool {
    cfg.key(env_name).map_or(true, |k| controller::budget::has_left(key_info(&k), min_left))
}

/// Whether the run whose files are in `run_dir` was refused by the proxy for its key's budget,
/// as its stream or standard error says.
pub(crate) fn refused_for_budget(run_dir: &Path) -> bool {
    let read = |f: &str| fs::read_to_string(run_dir.join(f)).unwrap_or_default();
    controller::budget::refused_for_budget(&read(controller::runner::STREAM_FILE), &read(controller::runner::STDERR_FILE))
}

/// The start of the error a build run returns when the proxy refused it for its budget: the
/// build waits, with no local failure counted.
const BUDGET_OUT_ERROR: &str = "budget-out:";

/// The Control Tower's part of every pass, an idle one included: every component idle (or
/// stopped), the floor, the backend probes and each key's spend. Best effort: a failed probe
/// shows as a backend that is down, or as a key left out.
fn tower_pass(cfg: &Config) {
    use controller::probe::{bearer, models_url, ollama_version_url, parse_vllm_metrics, probe, vllm_metrics_url};
    // A graph line shows as the node its row is recorded as (B-78); the validator and the
    // explainer as their roles' classes (B-88).
    let config = puzzle_pass::load_rigs(cfg).and_then(|mut c| puzzle_pass::lines(cfg, &mut c).map(|l| (c, l)));
    let seats: Vec<(String, String, String)> = config
        .as_ref()
        .map(|(c, _)| c.rigs.iter().map(|r| (r.name.clone(), r.harness.clone(), r.model.clone())).collect())
        .unwrap_or_default();
    let names: Vec<&str> = seats.iter().map(|(r, _, _)| r.as_str()).collect();
    let rigs = config.as_ref().ok().map(|(c, _)| c);
    let key_of = |name: &str| rigs.map_or_else(|| factory_core::rigs::default_key(name), |c| c.key(name));
    let min_left = |name: &str| rigs.map_or(factory_core::rigs::DEFAULT_LIMITS, |c| c.limits(name)).min_left_usd;
    let role = |name: &str| {
        let lines = config.as_ref().ok().map(|(_, l)| l);
        let e = lines.and_then(|l| if name == VALIDATOR { l.validator.as_ref().ok() } else { l.explainer.as_ref().ok() });
        e.map(|e| (e.rig.harness.clone(), e.rig.model.clone()))
    };

    // Each key's spend, for the proxy's station and for the seats whose key is spent.
    let mut p = controller::tower::Probed::default();
    for name in controller::tower::key_seats(&names) {
        let Ok(key) = cfg.key(&key_of(name)) else { continue };
        if let Some((spend, budget)) = key_info(&key) {
            p.keys.push((name.to_string(), spend, budget));
        }
    }

    controller::tower::idle_pass(&cfg.home, &names);
    // After the idle pass, which clears every run: the explainer runs detached across passes, and
    // the alarms helper excuses its key's spend by it (B-53).
    let explaining = puzzle_pass::running_explainer(&cfg.home);
    let explainer_class = role(EXPLAINER);
    let explainer = explaining.as_deref().zip(explainer_class.as_ref()).map(|(item, (h, m))| (item, h.as_str(), m.as_str()));
    controller::tower::explainer_pass(&cfg.home, explainer);
    controller::tower::rig_wall_pass(&cfg.home);
    let floor: Vec<(&str, &str, &str)> = seats.iter().map(|(r, h, m)| (r.as_str(), h.as_str(), m.as_str())).collect();
    controller::tower::floor_pass(&cfg.home, &floor);
    // A seat whose key is spent shows as stopped, labelled `budget-out` (B-41).
    let spent = |name: &str| {
        p.keys.iter().any(|(k, spend, budget)| k == name && !controller::budget::has_left(Some((*spend, *budget)), min_left(name)))
    };
    let validator = role(VALIDATOR);
    let out: Vec<(&str, &str, &str)> = validator
        .iter()
        .map(|(h, m)| (VALIDATOR, h.as_str(), m.as_str()))
        .chain(floor.iter().copied())
        .filter(|(name, _, _)| spent(name))
        .collect();
    controller::tower::budget_out_pass(&cfg.home, &out);

    if let Some(base) = cfg.env.get("OMLX_BASE_URL").filter(|v| !v.is_empty()) {
        let headers: Vec<String> = cfg.env.get("OMLX_API_KEY").filter(|v| !v.is_empty()).map(|k| bearer(k)).into_iter().collect();
        p.omlx_up = Some(probe(&models_url(base), &headers).is_some_and(|r| r.up()));
    }
    if let Some(base) = cfg.env.get("VLLM_BASE_URL").filter(|v| !v.is_empty()) {
        let r = probe(&vllm_metrics_url(base), &[]);
        p.vllm_up = Some(r.as_ref().is_some_and(|r| r.up()));
        p.vllm = r.filter(|r| r.up()).and_then(|r| parse_vllm_metrics(&r.body));
    }
    if let Some(base) = cfg.env.get("OLLAMA_BASE_URL").filter(|v| !v.is_empty()) {
        p.ollama_up = Some(probe(&ollama_version_url(base), &[]).is_some_and(|r| r.up()));
    }
    controller::tower::backends_pass(&cfg.home, &p);
    controller::tower::items_pass(&cfg.home);
}

/// One tick: the build pass over the factory repo's `build` issues, then the
/// puzzle pass over the data repo's open `puzzle` issues. A failed build
/// attempt does not hold back the puzzles, and a `STOP` written by the build
/// pass does.
fn pass(cfg: &Config) -> Result<(), String> {
    let build = build_pass(cfg);
    let puzzles = if may_start_run(&cfg.home) { puzzle_pass::pass(cfg) } else { Ok(()) };
    tower_pass(cfg);
    build.and(puzzles)
}

/// `controller check-graphs`: checks the graph of every line in `config/rigs.toml` that names
/// one, in the working directory, and exits 0 only when every graph passes. It reads no secret.
fn check_graphs() -> ExitCode {
    report("check-graphs", controller::graph_run::check_config(Path::new(".")))
}

/// `controller check-config`: checks `config/classes.toml`, `config/rigs.toml` and every graph in
/// the working directory (B-88), and exits 0 only when all of it passes. It reads no secret.
fn check_config() -> ExitCode {
    report("check-config", controller::equipment::check(Path::new(".")))
}

/// `controller delegate SPOOL` (B-103): serves the requests in the spool on `$AF_HOME`, with the
/// laptop's key and address from the env file, and prints each id served with its status word on
/// standard error, which reaches the journal under systemd.
fn delegate(spool: &str) -> ExitCode {
    let made = std::env::var_os("HOME").map(PathBuf::from).ok_or_else(|| "HOME is not set".to_string()).and_then(|home_dir| {
        let env_file = home_dir.join(".config/agent-factory/env");
        controller::delegate::Delegate::from_env(PathBuf::from(spool), af_home()?, env_file, |k| std::env::var(k).ok())
    });
    match made.and_then(|d| d.serve()) {
        Ok(served) => {
            for (id, word) in served {
                eprintln!("controller delegate: {id} {word}");
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("controller delegate: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Prints a check's lines, each passing one on standard output and each failing one on standard
/// error, and exits 0 only when the check could run and every line passed.
fn report(command: &str, lines: Result<Vec<Result<String, String>>, String>) -> ExitCode {
    match lines {
        Err(e) => {
            eprintln!("controller {command}: {e}");
            ExitCode::FAILURE
        }
        Ok(lines) => {
            let mut ok = true;
            for line in lines {
                match line {
                    Ok(said) => println!("{said}"),
                    Err(e) => {
                        eprintln!("{e}");
                        ok = false;
                    }
                }
            }
            if ok { ExitCode::SUCCESS } else { ExitCode::FAILURE }
        }
    }
}

/// A control or backlog subcommand (B-83, docs/line-backlogs.md 2.5), run in the factory checkout
/// in the working directory on `$AF_HOME`: exit 2 for a command line that does not parse, and 1,
/// with a message on standard error, for one that fails.
fn controls(args: &[String]) -> ExitCode {
    use controller::controls::{Command, USAGE};
    let command = match Command::parse(args) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("controller: {e}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match af_home().and_then(|home| std::env::current_dir().map_err(|e| e.to_string()).and_then(|cwd| command.run(&home, &cwd))) {
        Ok(out) => {
            print!("{out}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("controller: {e}");
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let weekly = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => false,
        ["mutants-weekly"] => true,
        ["check-graphs"] => return check_graphs(),
        ["check-config"] => return check_config(),
        ["delegate", spool] => return delegate(spool),
        [first, ..] if controller::controls::COMMANDS.contains(&first) => return controls(&args),
        _ => {
            eprintln!("usage: controller [mutants-weekly | check-graphs | check-config | delegate SPOOL]\n{}", controller::controls::USAGE);
            return ExitCode::from(2);
        }
    };
    let cfg = match config() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("controller: {e}");
            return ExitCode::FAILURE;
        }
    };
    // A stale override of a limit or an image must not quietly differ from the files (B-88).
    if let Some(why) = controller::equipment::retired(|k| std::env::var_os(k).is_some()) {
        let _ = fs::create_dir_all(cfg.home.join("logs"));
        log(&cfg, &format!("pass not started: {why}"));
        eprintln!("controller: {why}");
        return ExitCode::FAILURE;
    }
    for d in ["logs", "work", "records", "state", "suites"] {
        let _ = fs::create_dir_all(cfg.home.join(d));
    }
    if weekly {
        return weekly::main(&cfg);
    }
    // One pass at a time.
    let Ok(lock) = fs::File::create(cfg.home.join("controller.lock")) else { return ExitCode::FAILURE };
    if lock.try_lock().is_err() {
        return ExitCode::SUCCESS;
    }
    if !may_start_run(&cfg.home) {
        // The line is stopped: no run starts, but a running explainer is still advanced (B-51),
        // and the Control Tower still shows the line, every component `stopped`.
        if let Err(e) = puzzle_pass::explainers_pass(&cfg) {
            log(&cfg, &format!("explainers: {e}"));
        }
        tower_pass(&cfg);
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
