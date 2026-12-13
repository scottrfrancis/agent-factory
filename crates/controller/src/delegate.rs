//! The delegate runner (B-103, docs/plan.md#line-g-on-bladerunner14): `controller delegate SPOOL`
//! serves the orchestrator test's one delegation command. An orchestrator's `delegate SPEC_FILE`
//! writes a request into the spool and waits; this runner, on dev, which holds the laptop's key,
//! runs line H's worker on the laptop through the remote runner and writes back only a diff, a
//! test report and a record.
//!
//! The spool holds `in/` and `out/`. A request is `in/<id>/` with `spec.md`, `work.tar` and,
//! written last, `READY`; its answer is `out/<id>/` with `diff.patch`, `tests.txt`, `record.json`,
//! `status` and, written last, `DONE`, or for a refused request `status` and `DONE` alone. The
//! request is checked as a data diode's input, against a white list: an id, a spec or a tar that
//! breaks its limit is refused before anything runs, and the tar is read by the crate's strict
//! reader ([`crate::tar`]), which takes only files and directories under plain relative paths.
//! The worker's workspace is the request's, with the factory's vendored crates and a cargo config
//! that points cargo at them added for the seat and taken out again when it comes back. What goes
//! back is git's diff of the returned workspace against the request's, made in a repository of
//! the runner's own, so the stream, `remote.json` and the workspaces stay under
//! `AF_HOME/delegate/runs/<id>/`.
//!
//! The seat is line H's, run by the remote runner Strategy as a puzzle seat of line H runs, with
//! no puzzle and no recipe: the repository's own `CLAUDE.md` holds its rules. Nothing from a
//! delegated run reaches the issue thread, the gate, the data repo or `records/puzzle.jsonl`.

use std::ffi::OsStr;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use factory_core::Rig;
use serde_json::{Value, json};

use crate::equipment::load_classes;
use crate::graph_run::copy_tree;
use crate::line_runner::{STOP_FILE, env_value};
use crate::prompts::{self, Fallbacks, Layers, Role};
use crate::remote::{self, Dropout, Harness, RemoteFacts, RemoteRunner, RemoteTarget, Versions};
use crate::runner::{Limits, PROMPT_FILE, RIG_WORKSPACE, RunSpec, RunStatus, Runner, STREAM_FILE};
use crate::stream::Counters;
use crate::tar;
use crate::usage::{harness_version, model_seconds_reported, summarize_stream};

/// Line H's rig class, whose worker serves every request.
pub const CLASS: &str = "claude-code-qwen-mtp";
/// The line every worker's prompt starts with, before a blank line and the spec.
pub const PROMPT_LINE: &str = "The repository is at /work. Its CLAUDE.md holds the project's rules.";
/// The spool's directories of requests and of answers.
pub const IN_DIR: &str = "in";
pub const OUT_DIR: &str = "out";
/// A request's files.
pub const SPEC_FILE: &str = "spec.md";
pub const WORK_TAR: &str = "work.tar";
pub const READY_FILE: &str = "READY";
/// An answer's files, `DONE` written last.
pub const DIFF_FILE: &str = "diff.patch";
pub const TESTS_FILE: &str = "tests.txt";
pub const RECORD_FILE: &str = "record.json";
pub const STATUS_FILE: &str = "status";
pub const DONE_FILE: &str = "DONE";
/// The longest id, in characters, and the largest spec and tar, in bytes.
pub const MAX_ID: usize = 40;
pub const MAX_SPEC: u64 = 64 * 1024;
pub const MAX_TAR: u64 = 512 * 1024 * 1024;
/// The vendored crates in the worker's workspace, and the cargo config that replaces crates-io
/// with them and sets cargo offline.
pub const VENDOR_DIR: &str = "vendor-delegate";
pub const CARGO_CONFIG: &str = ".cargo/config.toml";
pub const CARGO_CONFIG_TEXT: &str = "[source.crates-io]\nreplace-with = \"vendor-delegate\"\n\n[source.vendor-delegate]\ndirectory = \"vendor-delegate\"\n\n[net]\noffline = true\n";
/// The cargo config's older name, which cargo reads in place of [`CARGO_CONFIG`] when both exist.
const CARGO_CONFIG_OLD: &str = ".cargo/config";
/// What a request's workspace may not hold, since the runner adds them: each a path or a
/// directory's.
pub const RESERVED: [&str; 3] = [CARGO_CONFIG, CARGO_CONFIG_OLD, VENDOR_DIR];
/// The defaults of `AF_DELEGATE_WALL_SECONDS` and `AF_DELEGATE_TEST_SECONDS`.
pub const WALL_SECONDS: u64 = 3600;
pub const TEST_SECONDS: u64 = 1800;
/// The test step's container image and command.
pub const TOOLCHAIN_IMAGE: &str = "af-toolchain:stage0";
pub const TEST_COMMAND: [&str; 5] = ["cargo", "test", "--offline", "--workspace", "--no-fail-fast"];
/// The longest `tests.txt`, in bytes, and the lines of the test run's output it ends with.
pub const MAX_TESTS: usize = 64 * 1024;
pub const TAIL_LINES: usize = 200;
/// Under `AF_HOME`: the runner's directory, its lock, and each request's run directory.
pub const DELEGATE_DIR: &str = "delegate";
const LOCK_FILE: &str = "delegate.lock";
const RUNS_DIR: &str = "runs";
/// In a run directory: the request's workspace as it came, the worker's, the repository the diff
/// is made in, and the test step's output.
const BASE_DIR: &str = "base";
const WORK_DIR: &str = "work";
const GIT_DIR: &str = "diff.git";
const TESTS_LOG: &str = "tests.log";
/// Every `target` directory, which the round trip to the laptop leaves out, as a git pathspec.
const NOT_TARGET: &str = ":(exclude,glob)**/target/**";
/// The attributes that turn off every conversion a workspace's own `.gitattributes` could ask for
/// on the way into git's index, so the diff holds the files' bytes as they are.
const NO_CONVERSION: &str = "* -text -filter -ident -working-tree-encoding\n";

/// The delegate runner's settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Delegate {
    pub spool: PathBuf,
    /// `AF_HOME`, which holds `STOP` and `delegate/runs/<id>/`.
    pub home: PathBuf,
    /// Dev's env file, read for `AF_REMOTE_KEY` and `AF_REMOTE_HOST` when a seat runs.
    pub env_file: PathBuf,
    /// The factory's vendored crates.
    pub vendor: PathBuf,
    /// The seat's wall limit.
    pub wall: Duration,
    /// The test step's limit.
    pub test_limit: Duration,
}

/// A request that passed its checks: the spec's text and the tar's members.
struct Request {
    spec: String,
    members: Vec<tar::Entry>,
}

/// Whether `s` is a request's id: 1 to [`MAX_ID`] lower-case letters, digits and `-`.
pub fn is_request_id(s: &str) -> bool {
    (1..=MAX_ID).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl Delegate {
    /// The runner on `spool`, with `AF_HOME` `home` and dev's env file `env_file`, and from the
    /// variables `var` gives: `AF_DELEGATE_VENDOR` (by default `home/delegate/vendor`),
    /// `AF_DELEGATE_WALL_SECONDS` (by default [`WALL_SECONDS`], at most a day) and
    /// `AF_DELEGATE_TEST_SECONDS` (by default [`TEST_SECONDS`]). A limit that is not a whole
    /// number of seconds in range is an error.
    pub fn from_env(spool: PathBuf, home: PathBuf, env_file: PathBuf, var: impl Fn(&str) -> Option<String>) -> Result<Delegate, String> {
        let seconds = |name: &str, default: u64| -> Result<Duration, String> {
            let Some(v) = var(name) else { return Ok(Duration::from_secs(default)) };
            let n = v.trim().parse::<u64>().ok().filter(|n| (1..=remote::MAX_WALL_SECONDS).contains(n));
            n.map(Duration::from_secs)
                .ok_or_else(|| format!("{name} {v:?} is not a whole number of seconds from 1 to {}", remote::MAX_WALL_SECONDS))
        };
        Ok(Delegate {
            vendor: var("AF_DELEGATE_VENDOR").map(PathBuf::from).unwrap_or_else(|| home.join(DELEGATE_DIR).join("vendor")),
            wall: seconds("AF_DELEGATE_WALL_SECONDS", WALL_SECONDS)?,
            test_limit: seconds("AF_DELEGATE_TEST_SECONDS", TEST_SECONDS)?,
            spool,
            home,
            env_file,
        })
    }

    /// Serves every request that has `READY` and no `out/<id>/`, oldest `READY` first and one at
    /// a time, until none is left or `STOP` exists. Gives each id served with its status word. A
    /// pass that finds another holding the lock serves nothing; an answer that cannot be written
    /// ends the pass with an error.
    pub fn serve(&self) -> Result<Vec<(String, String)>, String> {
        let dir = self.home.join(DELEGATE_DIR);
        fs::create_dir_all(&dir).map_err(|e| at(&dir, e))?;
        let lock_path = dir.join(LOCK_FILE);
        let lock = fs::File::create(&lock_path).map_err(|e| at(&lock_path, e))?;
        if lock.try_lock().is_err() {
            return Ok(Vec::new());
        }
        let out = self.spool.join(OUT_DIR);
        fs::create_dir_all(&out).map_err(|e| at(&out, e))?;
        let mut served = Vec::new();
        while !self.home.join(STOP_FILE).exists() {
            let Some(id) = self.next()? else { break };
            let word = self.take(&id)?;
            served.push((id, word));
        }
        Ok(served)
    }

    fn out(&self, id: &str) -> PathBuf {
        self.spool.join(OUT_DIR).join(id)
    }

    /// The waiting request whose `READY` is oldest, ties going to the lesser id: a name under
    /// `in/` with `READY` in it and no `out/<id>/`.
    fn next(&self) -> Result<Option<String>, String> {
        let inbox = self.spool.join(IN_DIR);
        let mut waiting = Vec::new();
        for entry in fs::read_dir(&inbox).map_err(|e| at(&inbox, e))?.flatten() {
            let Ok(id) = entry.file_name().into_string() else { continue };
            let Ok(ready) = fs::symlink_metadata(entry.path().join(READY_FILE)) else { continue };
            if fs::symlink_metadata(self.out(&id)).is_ok() {
                continue;
            }
            waiting.push((ready.modified().unwrap_or(SystemTime::UNIX_EPOCH), id));
        }
        waiting.sort();
        Ok(waiting.into_iter().next().map(|(_, id)| id))
    }

    /// Answers request `id`: claims `out/<id>/`, refuses a request that breaks its checks, else
    /// runs the worker and writes the answer's files, then `status` and `DONE`. Gives the status
    /// word.
    fn take(&self, id: &str) -> Result<String, String> {
        let out = self.out(id);
        fs::create_dir(&out).map_err(|e| at(&out, e))?;
        let status = match self.check(id) {
            Err(why) => format!("refused\n{why}\n"),
            Ok(request) => match self.run(id, request, &out) {
                Ok(()) => "done\n".to_string(),
                Err(why) => format!("failed\n{why}\n"),
            },
        };
        write(&out.join(STATUS_FILE), status.as_bytes())?;
        write(&out.join(DONE_FILE), b"")?;
        Ok(status.lines().next().unwrap_or_default().to_string())
    }

    /// Checks request `id` against its limits: its id, a directory holding `spec.md`, UTF-8 of at
    /// most [`MAX_SPEC`] bytes, and `work.tar` of at most [`MAX_TAR`] bytes, each a regular file,
    /// whose members the strict reader takes and none of which is [`RESERVED`]. Gives the reason
    /// for a refusal.
    fn check(&self, id: &str) -> Result<Request, String> {
        if !is_request_id(id) {
            return Err(format!("the id {id:?} is not 1 to {MAX_ID} lower-case letters, digits and '-'"));
        }
        let dir = self.spool.join(IN_DIR).join(id);
        if !fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir()) {
            return Err(format!("{IN_DIR}/{id} is not a directory"));
        }
        let spec = read_capped(&dir.join(SPEC_FILE), MAX_SPEC)?;
        let spec = String::from_utf8(spec).map_err(|_| format!("{SPEC_FILE} is not UTF-8"))?;
        let members = tar::read(&read_capped(&dir.join(WORK_TAR), MAX_TAR)?).map_err(|e| format!("{WORK_TAR}: {e}"))?;
        if let Some(path) = reserved(&members) {
            return Err(format!("{WORK_TAR} already holds {path}, which the runner adds"));
        }
        Ok(Request { spec, members })
    }

    /// Runs the worker on a request that passed its checks and writes `diff.patch`, `tests.txt`
    /// and `record.json` to `out`. An error is the reason the request failed.
    fn run(&self, id: &str, request: Request, out: &Path) -> Result<(), String> {
        let run_dir = self.home.join(DELEGATE_DIR).join(RUNS_DIR).join(id);
        remove_any(&run_dir)?;
        let (base, work) = (run_dir.join(BASE_DIR), run_dir.join(WORK_DIR));
        for ws in [&base, &work] {
            fs::create_dir_all(ws).map_err(|e| at(ws, e))?;
            tar::extract(&request.members, ws).map_err(|e| format!("{WORK_TAR}: {e}"))?;
        }
        self.equip(&work)?;
        write(&run_dir.join(PROMPT_FILE), format!("{PROMPT_LINE}\n\n{}", request.spec).as_bytes())?;
        drop(request);

        let classes = load_classes(&[PathBuf::from("config"), self.home.join("config")])?;
        let class = classes.get(CLASS).ok_or_else(|| format!("config/classes.toml has no class {CLASS}"))?;
        let layers = Layers::load(&prompts::roots(&self.home), Role::Solver, &class.harness, &class.adapter, Fallbacks::default());
        let target = self.target()?;
        let rig = Rig {
            name: DELEGATE_DIR.into(),
            harness: class.harness.clone(),
            model: class.model.clone(),
            provider: remote::PROVIDER.into(),
            effort: None,
        };
        let spec = RunSpec {
            name: format!("af-delegate-{id}"),
            image: remote::RIG_IMAGE.into(),
            rig,
            workspace: work.clone(),
            puzzle_dir: None,
            network: remote::NETWORK.into(),
            proxy_key: String::new(),
            proxy_base_url: String::new(),
        };
        // The wall limit bounds the seat; the local model costs nothing, so no token budget does.
        let limits = Limits { wall: self.wall, token_budget: u64::MAX };
        let started = Instant::now();
        let ran = RemoteRunner::for_run(&run_dir, target)
            .with_layers(layers.appended(), layers.thinking())
            .with_settings(layers.server.clone(), layers.omp.clone())
            .run(&spec, &limits);
        let wall_seconds = started.elapsed().as_secs_f64();
        let ended = match ran {
            Ok(r) => Ok(r.status),
            Err(crate::Error::Dropout(d)) => Err(d),
            Err(e) => return Err(format!("the seat did not run: {e}")),
        };

        // A dropout brings no workspace back, so nothing changed and nothing is tested.
        let (patch, tests) = match ended {
            Ok(_) => {
                unequip(&work)?;
                (diff(&base, &work, &run_dir.join(GIT_DIR))?, self.test(&spec.name, &work, &run_dir))
            }
            Err(d) => (Vec::new(), format!("passed 0 failed 0\n\nThe tests did not run: no workspace came back ({}).\n", d.reason())),
        };
        write(&out.join(DIFF_FILE), &patch)?;
        write(&out.join(TESTS_FILE), tests.as_bytes())?;
        let stream = fs::read_to_string(run_dir.join(STREAM_FILE)).unwrap_or_default();
        let facts = RemoteFacts::read(&run_dir);
        let versions = facts.as_ref().and_then(|f| f.versions.as_ref());
        let row = record(&class.harness, &class.model, &stream, versions, ended.as_ref().map_err(|d| *d), wall_seconds);
        write(&out.join(RECORD_FILE), format!("{row:#}\n").as_bytes())
    }

    /// Adds the factory's vendored crates to the workspace as [`VENDOR_DIR`], and the cargo config
    /// [`CARGO_CONFIG_TEXT`] as [`CARGO_CONFIG`].
    fn equip(&self, work: &Path) -> Result<(), String> {
        if !self.vendor.is_dir() {
            return Err(format!("the vendored crates, {}, are not a directory", self.vendor.display()));
        }
        copy_tree(&self.vendor, &work.join(VENDOR_DIR)).map_err(|e| at(&self.vendor, e))?;
        let config = work.join(CARGO_CONFIG);
        if let Some(dir) = config.parent() {
            fs::create_dir_all(dir).map_err(|e| at(dir, e))?;
        }
        write(&config, CARGO_CONFIG_TEXT.as_bytes())
    }

    /// The laptop, from `AF_REMOTE_KEY` and `AF_REMOTE_HOST` in dev's env file, as the line runner
    /// reads them; an empty value counts as missing.
    fn target(&self) -> Result<RemoteTarget, String> {
        let value = |name: &str| -> Result<String, String> {
            env_value(&self.env_file, name)?.filter(|v| !v.is_empty()).ok_or_else(|| format!("{name} is not set"))
        };
        RemoteTarget::new(&value("AF_REMOTE_KEY")?, &value("AF_REMOTE_HOST")?)
    }

    /// The test step: `tests.txt` from [`TEST_COMMAND`] on the returned workspace in the toolchain
    /// container, with no network, 8 GB and 4 CPUs, for at most the test limit. A test run that
    /// could not start says why after a first line of zeros.
    fn test(&self, run: &str, work: &Path, run_dir: &Path) -> String {
        match run_tests(&format!("{run}-test"), work, &run_dir.join(TESTS_LOG), self.test_limit) {
            Ok((output, stopped)) => tests_report(&output, stopped.then_some(self.test_limit)),
            Err(e) => format!("passed 0 failed 0\n\nThe tests did not run: {e}\n"),
        }
    }
}

/// The first of `members` that is [`RESERVED`] or under a reserved path.
fn reserved(members: &[tar::Entry]) -> Option<&str> {
    members
        .iter()
        .map(|m| m.path.as_str())
        .find(|p| RESERVED.iter().any(|r| p == r || p.strip_prefix(r).is_some_and(|rest| rest.starts_with('/'))))
}

/// Takes the vendored crates and the cargo config back out of a returned workspace, and `.cargo/`
/// too when nothing else is left in it.
fn unequip(work: &Path) -> Result<(), String> {
    remove_any(&work.join(VENDOR_DIR))?;
    remove_any(&work.join(CARGO_CONFIG))?;
    let _ = fs::remove_dir(work.join(".cargo"));
    Ok(())
}

/// The worker's changes as a patch that `git apply` applies at the root of the request's
/// workspace: git's binary diff from `base` to `work`, each read whole, ignored files and all,
/// into an index of the repository `git_dir`, made fresh, with every conversion off. Every
/// `target` directory is left out, as the round trip leaves it out, and `.git`, which git never
/// reads into an index.
pub fn diff(base: &Path, work: &Path, git_dir: &Path) -> Result<Vec<u8>, String> {
    remove_any(git_dir)?;
    let init_in = git_dir.parent().unwrap_or(Path::new("."));
    git(init_in, &[], &[OsStr::new("init"), OsStr::new("-q"), OsStr::new("--bare"), git_dir.as_os_str()])?;
    let info = git_dir.join("info");
    fs::create_dir_all(&info).map_err(|e| at(&info, e))?;
    write(&info.join("attributes"), NO_CONVERSION.as_bytes())?;
    let index = |name: &str| git_dir.join(name);
    let tree = |ws: &Path, index: &Path| -> Result<String, String> {
        let env = [("GIT_DIR", git_dir.as_os_str()), ("GIT_WORK_TREE", ws.as_os_str()), ("GIT_INDEX_FILE", index.as_os_str())];
        git(ws, &env, &["add", "-A", "--force", "--", ".", NOT_TARGET].map(OsStr::new))?;
        Ok(String::from_utf8_lossy(&git(ws, &env, &[OsStr::new("write-tree")])?).trim().to_string())
    };
    let (from, to) = (tree(base, &index("index-base"))?, tree(work, &index("index-work"))?);
    let env = [("GIT_DIR", git_dir.as_os_str())];
    let args = ["diff", "--binary", "--no-renames", "--no-color", "--no-ext-diff", "--no-textconv", from.as_str(), to.as_str()];
    git(work, &env, &args.map(OsStr::new))
}

/// Runs git in `dir` with `env` and no configuration but the repository's own: its standard
/// output, or an error with what it said.
fn git(dir: &Path, env: &[(&str, &OsStr)], args: &[&OsStr]) -> Result<Vec<u8>, String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("LC_ALL", "C")
        .envs(env.iter().copied())
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("git: {e}"))?;
    if !out.status.success() {
        let word = args.first().map(|a| a.to_string_lossy()).unwrap_or_default();
        return Err(format!("git {word} exited {}: {}", out.status, String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(out.stdout)
}

/// The test step's `docker` arguments for the container `name` on the workspace `work`.
pub fn test_argv(name: &str, work: &Path) -> Vec<String> {
    let mount = format!("type=bind,src={},dst={RIG_WORKSPACE}", work.display());
    let mut argv: Vec<String> = [
        "run", "--rm", "--name", name, "--network", "none", "--memory", "8g", "--cpus", "4", "--mount", &mount, "--workdir",
        RIG_WORKSPACE, TOOLCHAIN_IMAGE,
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    argv.extend(TEST_COMMAND.map(String::from));
    argv
}

/// Runs the test step's container, its standard output and error both into `log`, and kills it
/// once `limit` has passed. Gives the output, and whether it was stopped at the limit.
fn run_tests(name: &str, work: &Path, log: &Path, limit: Duration) -> Result<(String, bool), String> {
    let file = fs::File::create(log).map_err(|e| at(log, e))?;
    let err = file.try_clone().map_err(|e| at(log, e))?;
    let docker = |args: &[String]| {
        let mut c = Command::new("docker");
        c.args(args).env_clear().env("PATH", std::env::var_os("PATH").unwrap_or_default()).stdin(Stdio::null());
        c
    };
    let mut child = docker(&test_argv(name, work)).stdout(file).stderr(err).spawn().map_err(|e| format!("docker: {e}"))?;
    let deadline = Instant::now() + limit;
    let stopped = loop {
        if child.try_wait().map_err(|e| format!("docker: {e}"))?.is_some() {
            break false;
        }
        if Instant::now() >= deadline {
            let _ = docker(&["kill".into(), name.into()]).stdout(Stdio::null()).stderr(Stdio::null()).status();
            let _ = child.kill();
            let _ = child.wait();
            break true;
        }
        thread::sleep(Duration::from_millis(200));
    };
    let output = fs::read(log).map_err(|e| at(log, e))?;
    Ok((String::from_utf8_lossy(&output).into_owned(), stopped))
}

/// The passed and failed counts of a `test result:` line.
fn result_counts(line: &str) -> Option<(u64, u64)> {
    let rest = line.trim().strip_prefix("test result:")?;
    let words: Vec<&str> = rest.split([' ', ';', '.']).filter(|w| !w.is_empty()).collect();
    let count = |label: &str| words.windows(2).find(|w| w[1] == label).and_then(|w| w[0].parse::<u64>().ok());
    Some((count("passed")?, count("failed")?))
}

/// `tests.txt` from a test run's output: a first line `passed N failed M`, summed over the
/// `test result:` lines, then the name of each failing test, a blank line, and the output's last
/// [`TAIL_LINES`] lines, with a note of the limit when the run was `stopped` at it. The whole is at
/// most [`MAX_TESTS`] bytes: the names stop at half of it, and the tail is cut from its front.
pub fn tests_report(output: &str, stopped: Option<Duration>) -> String {
    let (mut passed, mut failed) = (0, 0);
    let mut names: Vec<&str> = Vec::new();
    for line in output.lines() {
        if let Some((p, f)) = result_counts(line) {
            passed += p;
            failed += f;
        }
        if let Some(name) = line.trim().strip_prefix("test ").and_then(|l| l.strip_suffix(" ... FAILED"))
            && !names.contains(&name)
        {
            names.push(name);
        }
    }
    let mut report = format!("passed {passed} failed {failed}\n");
    for name in names {
        if report.len() + name.len() + 1 > MAX_TESTS / 2 {
            break;
        }
        report.push_str(name);
        report.push('\n');
    }
    report.push('\n');
    let lines: Vec<&str> = output.lines().collect();
    let mut tail: String = lines[lines.len().saturating_sub(TAIL_LINES)..].iter().map(|l| format!("{l}\n")).collect();
    if let Some(limit) = stopped {
        tail.push_str(&format!("The test run was stopped at its limit of {} s.\n", limit.as_secs()));
    }
    let room = MAX_TESTS - report.len();
    let mut cut = tail.len().saturating_sub(room);
    while !tail.is_char_boundary(cut) {
        cut += 1;
    }
    report.push_str(&tail[cut..]);
    report
}

/// `record.json` from the worker's stream, as the run record reads it: the harness version (the
/// stream's, else the one the laptop's `versions` read), the model, the wall and model seconds,
/// tokens uncached, cached, cache written and out, turns, tool calls, test runs and failed
/// builds, and how the seat `ended`: its status, or its dropout. A dropout's record says why and
/// holds no measures, as a row of line G's does.
pub fn record(harness: &str, model: &str, stream: &str, versions: Option<&Versions>, ended: Result<&RunStatus, Dropout>, wall_seconds: f64) -> Value {
    let usage = summarize_stream(harness, stream).unwrap_or_default();
    let c = Counters::from_stream(stream);
    let mut version = harness_version(harness, stream, None);
    if version.is_empty() {
        version = versions.zip(Harness::parse(harness)).and_then(|(v, h)| v.harness(h)).unwrap_or_default().to_string();
    }
    let mut row = json!({
        "harness_version": version,
        "model": model,
        "wall_seconds": wall_seconds,
        "model_seconds": model_seconds_reported(harness, stream),
        "tokens_input": usage.input,
        "tokens_cached": usage.cache_read,
        "tokens_cache_write": usage.cache_write,
        "tokens_output": usage.output,
        "turns": c.turns,
        "tool_calls": c.tool_calls,
        "test_runs": c.test_runs,
        "failed_builds": c.failed_builds,
        "status": ended.ok().map(|s| format!("{s:?}")),
        "dropout": ended.err().map(Dropout::reason),
    });
    if ended.is_err() {
        for k in ["tokens_input", "tokens_cached", "tokens_cache_write", "tokens_output", "turns", "tool_calls", "test_runs", "failed_builds"] {
            row[k] = json!(0);
        }
        row["model_seconds"] = Value::Null;
    }
    row
}

/// A request's file: a regular file, not a link, of at most `max` bytes.
fn read_capped(path: &Path, max: u64) -> Result<Vec<u8>, String> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let meta = fs::symlink_metadata(path).map_err(|e| format!("{name}: {e}"))?;
    if !meta.is_file() {
        return Err(format!("{name} is not a regular file"));
    }
    let too_big = |n: u64| format!("{name} holds {n} bytes, over its limit of {max}");
    if meta.len() > max {
        return Err(too_big(meta.len()));
    }
    let mut data = Vec::new();
    fs::File::open(path).and_then(|f| f.take(max + 1).read_to_end(&mut data)).map_err(|e| format!("{name}: {e}"))?;
    if data.len() as u64 > max {
        return Err(too_big(data.len() as u64));
    }
    Ok(data)
}

/// Removes `path`, a directory with everything in it or anything else; a missing one is fine.
fn remove_any(path: &Path) -> Result<(), String> {
    let removed = match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => Err(e),
        Ok(m) if m.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
    };
    removed.map_err(|e| at(path, e))
}

fn write(path: &Path, data: &[u8]) -> Result<(), String> {
    fs::write(path, data).map_err(|e| at(path, e))
}

fn at(path: &Path, e: io::Error) -> String {
    format!("{}: {e}", path.display())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("delegate-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn an_id_is_1_to_40_lower_case_letters_digits_and_dashes() {
        for ok in ["a", "job-1", "-", "0", &"a".repeat(40)] {
            assert!(is_request_id(ok), "{ok}");
        }
        for bad in ["", "Job", "a_b", "a.b", "a/b", "..", "a b", &"a".repeat(41)] {
            assert!(!is_request_id(bad), "{bad}");
        }
    }

    #[test]
    fn the_runners_own_paths_are_reserved_in_a_request() {
        let entry = |p: &str| tar::Entry { path: p.into(), kind: tar::Kind::Dir };
        for held in [".cargo/config.toml", ".cargo/config", "vendor-delegate", "vendor-delegate/x/Cargo.toml", ".cargo/config.toml/x"] {
            assert_eq!(reserved(&[entry("src"), entry(held)]), Some(held), "{held}");
        }
        for free in [".cargo", ".cargo/mutants.toml", ".cargo/config.toml.bak", "vendor", "vendor-delegated", "src/.cargo/config.toml"] {
            assert_eq!(reserved(&[entry(free)]), None, "{free}");
        }
    }

    fn settings(pairs: &[(&str, &str)]) -> Result<Delegate, String> {
        let var = |k: &str| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string());
        Delegate::from_env("/spool".into(), "/af".into(), "/env".into(), var)
    }

    #[test]
    fn the_limits_are_read_from_the_environment_and_checked() {
        let d = settings(&[]).unwrap();
        assert_eq!((d.wall, d.test_limit), (Duration::from_secs(3600), Duration::from_secs(1800)));
        assert_eq!(d.vendor, PathBuf::from("/af/delegate/vendor"));
        let d = settings(&[("AF_DELEGATE_WALL_SECONDS", "60"), ("AF_DELEGATE_TEST_SECONDS", "30"), ("AF_DELEGATE_VENDOR", "/v")]).unwrap();
        assert_eq!((d.wall, d.test_limit, d.vendor), (Duration::from_secs(60), Duration::from_secs(30), PathBuf::from("/v")));
        for bad in ["0", "-1", "x", "", "86401"] {
            assert!(settings(&[("AF_DELEGATE_WALL_SECONDS", bad)]).is_err(), "{bad:?}");
            assert!(settings(&[("AF_DELEGATE_TEST_SECONDS", bad)]).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_test_report_sums_the_results_names_the_failures_once_and_ends_with_the_tail() {
        let output = "test a::x ... ok\ntest a::y ... FAILED\n\nfailures:\n    a::y\n\
                      test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s\n\
                      test b::z ... FAILED\ntest a::y ... FAILED\n\
                      test result: FAILED. 0 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.50s\n";
        let r = tests_report(output, None);
        let lines: Vec<&str> = r.lines().collect();
        assert_eq!(lines[..4], ["passed 1 failed 3", "a::y", "b::z", ""]);
        assert!(r.ends_with(output), "{r}");
        let stopped = tests_report("test result: ok. 2 passed; 0 failed; 0 ignored\n", Some(Duration::from_secs(9)));
        assert!(stopped.starts_with("passed 2 failed 0\n\n") && stopped.ends_with("its limit of 9 s.\n"), "{stopped}");
        assert!(tests_report("", None).starts_with("passed 0 failed 0\n"));
    }

    #[test]
    fn a_test_report_keeps_200_lines_and_at_most_64_kib_cut_from_the_front_of_the_tail() {
        let short: String = (1..=300).map(|i| format!("line-{i:03}\n")).collect();
        let r = tests_report(&short, None);
        assert!(r.contains("line-101\n") && !r.contains("line-100\n") && r.ends_with("line-300\n"), "{r}");
        // Long lines of a multi-byte character, so the cut must find a character's boundary.
        let long: String = (0..200).map(|i| format!("{i}{}\n", "é".repeat(400))).collect();
        let r = tests_report(&long, None);
        assert!(r.len() <= MAX_TESTS && r.len() > MAX_TESTS - 4, "{}", r.len());
        assert!(r.starts_with("passed 0 failed 0\n\n") && r.ends_with(&format!("199{}\n", "é".repeat(400))));
        // A flood of failing names stops at half the limit.
        let names: String = (0..20_000).map(|i| format!("test t::n{i} ... FAILED\n")).collect();
        let r = tests_report(&names, None);
        assert!(r.len() <= MAX_TESTS && r.contains("\nt::n0\n") && !r.contains("\nt::n19999\nt::"), "{}", r.len());
    }

    #[test]
    fn a_dropouts_record_says_why_and_holds_no_measures() {
        let stream = r#"{"type":"assistant","message":{"id":"m","content":[],"usage":{"input_tokens":5,"output_tokens":2}}}"#;
        let r = record("claude-code", "m", stream, None, Err(Dropout::SessionLost), 1.5);
        assert_eq!(r["dropout"], "session lost");
        assert!(r["status"].is_null() && r["model_seconds"].is_null());
        assert_eq!((r["tokens_input"].as_u64(), r["turns"].as_u64(), r["wall_seconds"].as_f64()), (Some(0), Some(0), Some(1.5)));
        let r = record("claude-code", "m", stream, None, Ok(&RunStatus::WallClock), 2.0);
        assert_eq!((r["status"].as_str(), r["tokens_input"].as_u64(), r["turns"].as_u64()), (Some("WallClock"), Some(5), Some(1)));
        assert!(r["dropout"].is_null());
    }

    #[test]
    fn the_version_comes_from_the_stream_else_from_the_laptop() {
        let v = Versions {
            omp: "1".into(),
            llama_image: "i".into(),
            model_sha256: "0".repeat(64),
            server: None,
            pi: None,
            claude_code: Some("2.0.1".into()),
        };
        assert_eq!(record("claude-code", "m", "", Some(&v), Ok(&RunStatus::Finished), 0.0)["harness_version"], "2.0.1");
        let stream = r#"{"type":"system","subtype":"init","claude_code_version":"2.1.99"}"#;
        assert_eq!(record("claude-code", "m", stream, Some(&v), Ok(&RunStatus::Finished), 0.0)["harness_version"], "2.1.99");
    }

    #[test]
    fn the_diff_reproduces_the_bytes_and_leaves_out_target_and_git() {
        let d = tmp("diff");
        let (base, work, applied) = (d.join("base"), d.join("work"), d.join("applied"));
        for ws in [&base, &work, &applied] {
            fs::create_dir_all(ws.join("src/target")).unwrap();
            fs::write(ws.join("crlf.txt"), "a\r\nb\r\n").unwrap();
            fs::write(ws.join("src/target/kept.rs"), "x\n").unwrap();
        }
        // The workspace's own attributes would turn CRLF into LF, and its ignores would hide a file.
        for ws in [&base, &work] {
            fs::write(ws.join(".gitattributes"), "* text=auto\n").unwrap();
            fs::write(ws.join(".gitignore"), "*.log\n").unwrap();
        }
        fs::write(work.join("crlf.txt"), "a\r\nc\r\n").unwrap();
        fs::write(work.join("new.log"), "ignored but new\n").unwrap();
        fs::remove_dir_all(work.join("src/target")).unwrap();
        fs::create_dir_all(work.join(".git")).unwrap();
        fs::write(work.join(".git/junk"), "j\n").unwrap();
        let patch = diff(&base, &work, &d.join("g.git")).unwrap();
        let text = String::from_utf8_lossy(&patch);
        assert!(!text.contains("target") && !text.contains(".git/"), "{text}");
        fs::write(d.join("p"), &patch).unwrap();
        let o = Command::new("git").current_dir(&applied).env("GIT_CONFIG_GLOBAL", "/dev/null").args(["apply"]).arg(d.join("p")).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        assert_eq!(fs::read(applied.join("crlf.txt")).unwrap(), b"a\r\nc\r\n", "the bytes, line ends and all");
        assert_eq!(fs::read_to_string(applied.join("new.log")).unwrap(), "ignored but new\n", "ignored files count");
        assert!(applied.join("src/target/kept.rs").exists(), "a target directory the round trip dropped is not deleted");
        assert!(diff(&base, &base, &d.join("g.git")).unwrap().is_empty(), "no change, no diff");
    }

    #[test]
    fn the_test_step_runs_cargo_test_offline_in_the_toolchain_container() {
        let argv = test_argv("af-delegate-x-test", Path::new("/af/delegate/runs/x/work"));
        let at = argv.iter().position(|a| a == TOOLCHAIN_IMAGE).unwrap();
        assert_eq!(argv[at + 1..], TEST_COMMAND);
        for pair in [["--network", "none"], ["--memory", "8g"], ["--cpus", "4"], ["--name", "af-delegate-x-test"]] {
            assert!(argv.windows(2).any(|w| w == pair), "{pair:?} in {argv:?}");
        }
        assert!(argv.contains(&"type=bind,src=/af/delegate/runs/x/work,dst=/work".to_string()), "{argv:?}");
    }
}
