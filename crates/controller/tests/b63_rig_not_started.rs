//! Acceptance tests for B-63 (docs/plan.md#line-g-on-bladerunner14): a G seat whose rig never
//! ran is the dropout `rig not started`, and `collect` of a container that does not exist fails.
//! On 2026-12-06 `systemd-inhibit`, which wraps the rig's `docker run` on the laptop, exited 1
//! before docker started anything; `run` then exited 0, `collect` returned an empty workspace
//! and the seat was a `build-failed`. The real `controller` and `af-remote` binaries run as in
//! b55_remote_runner.rs (a fake `ssh` runs `af-remote` locally against a fake laptop `docker`,
//! `systemctl` and `systemd-inhibit`; tests/b63_common is a copy of b55_common with controls for
//! a wrapper that never starts docker, a `docker run` that exits with a given status, a rig that
//! exits 1 and a container that has vanished). The line-G world has rig-a beside rig-g. The tests
//! assert on rig-g's row and dropout and on rig-a's row and result, not on rig-a being commented
//! (B-59 may ask two agreeing lines for a comment on a live part).
//!
//! Interfaces fixed by these tests (B-55's are in b55_af_remote.rs and b55_remote_runner.rs):
//!
//! * `af-remote run`, once the command wrapping the rig has ended, checks that the seat's
//!   container exists with `docker inspect` (`docker inspect ... NAME` or `docker container
//!   inspect ... NAME`, NAME being the seat's run name), and when it does not, or when the rig's
//!   `docker run` exited 125, 126 or 127, exits 5 (`NOT_STARTED`) with nothing more on standard
//!   output than the harness printed. A rig that ran and exited by itself, with any other
//!   status, is a normal finish: exit 0.
//! * `af-remote collect NAME` exits 1 and prints nothing on standard output when the container
//!   NAME does not exist (`docker inspect NAME` fails); the run directory is left alone.
//! * The controller maps the status 5 of `ssh ... run` to the dropout whose word is
//!   `rig not started`, on the row's `dropout` and in the log, with `verdict` `dropout`, no
//!   measures and no `build-failed`. No `collect` is requested for it. A failed `collect` is
//!   `collect failed`, as before.

mod b63_common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use b63_common::*;
use factory_core::{PuzzleIssue, ResultComment};
use serde_json::{Value, json};

const HASAMI: &str = "hasami-scootersoft";
const DATA: &str = "agent-factory-data";
const FACTORY: &str = "agent-factory";
const HOST: &str = "bladerunner14.test";
const WALL: u64 = 900;

const RIGS_TOML: &str = r#"{
  rigs = {
    rig-a = { harness = "claude-code", model = "claude-opus-5-5", provider = "anthropic" },
    rig-g = { harness = "omp", model = "qwen3.6-35b-a3b-mtp", provider = "llama", host = "bladerunner" },
  },
}"#;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@t.invalid"])
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .expect("git runs");
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn jstr(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\t' => o.push_str("\\t"),
            '\r' => o.push_str("\\r"),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn copy_dir(from: &Path, to: &Path) {
    let st = Command::new("cp").arg("-R").arg(from).arg(to).status().expect("cp runs");
    assert!(st.success(), "cp -R {} {}", from.display(), to.display());
}

struct World {
    root: PathBuf,
    fake: PathBuf,
    home: PathBuf,
    af: PathBuf,
    cwd: PathBuf,
    remotes: PathBuf,
    lap: Laptop,
    key: PathBuf,
}

impl World {
    fn new(name: &str) -> World {
        let root = tmp(name);
        let lap = Laptop::new(&root);
        let fake = lap.f.clone();
        let (home, af, cwd, remotes) = (root.join("devhome"), root.join("af"), root.join("cwd"), root.join("remotes"));
        for d in [&home, &af, &remotes, &fake.join("bin"), &fake.join("gh"), &home.join(".config/agent-factory"), &af.join("config")] {
            fs::create_dir_all(d).unwrap();
        }
        let (f, r) = (fake.display().to_string(), remotes.display().to_string());
        let subs = [("__F__", f.as_str()), ("__REMOTES__", r.as_str())];
        install(&fake.join("bin/gh"), FAKE_GH, &subs);
        install(&fake.join("bin/docker"), FAKE_DEV_DOCKER, &subs);
        lap.install_ssh(&fake.join("bin"));

        // The working directory: the repo's config, prompts, images and docs, with this test's rigs
        // and a model adapter for rig G's model.
        fs::create_dir_all(&cwd).unwrap();
        for d in ["config", "prompts", "images", "docs"] {
            if repo_root().join(d).exists() {
                copy_dir(&repo_root().join(d), &cwd.join(d));
            }
        }
        fs::create_dir_all(cwd.join("config")).unwrap();
        fs::create_dir_all(cwd.join("prompts/model")).unwrap();
        fs::write(cwd.join("config/rigs.toml"), RIGS_TOML).unwrap();
        fs::write(cwd.join("prompts/model/qwen3.6-35b-a3b-mtp.md"), ADAPTER).unwrap();
        fs::write(cwd.join("prompts/model/qwen3.6-35b-a3b-mtp.toml"), "[omp]\nthinking = \"high\"\n").unwrap();
        fs::write(af.join("config/rigs.toml"), RIGS_TOML).unwrap();

        for (repo, files) in [
            (DATA, vec![("2026/day-05/input.txt", "21\n"), ("2026/day-06/input.txt", "21\n")]),
            (FACTORY, vec![("config/rigs.toml", RIGS_TOML)]),
        ] {
            let seed = root.join(format!("seed-{repo}"));
            fs::create_dir_all(&seed).unwrap();
            git(&seed, &["init", "-q", "-b", "main"]);
            for (file, text) in files {
                let p = seed.join(file);
                fs::create_dir_all(p.parent().unwrap()).unwrap();
                fs::write(&p, text).unwrap();
            }
            git(&seed, &["add", "-A"]);
            git(&seed, &["commit", "-q", "-m", "seed"]);
            let bare = remotes.join(format!("{repo}.git"));
            git(&root, &["init", "-q", "--bare", "-b", "main", &bare.display().to_string()]);
            git(&seed, &["push", "-q", &bare.display().to_string(), "main"]);
            fs::create_dir_all(fake.join("gh").join(repo)).unwrap();
        }

        fs::write(
            home.join(".gitconfig"),
            format!(
                "[user]\n\tname = Controller Test\n\temail = controller@test.invalid\n[init]\n\tdefaultBranch = main\n[safe]\n\tdirectory = *\n[url \"{r}/\"]\n\tinsteadOf = git@github.com:scottrfrancis/\n\tinsteadOf = https://github.com/scottrfrancis/\n\tinsteadOf = ssh://git@github.com/scottrfrancis/\n",
                r = remotes.display()
            ),
        )
        .unwrap();
        // Rig G needs no proxy key: its model is local to the laptop.
        let key = root.join("id_dev");
        fs::write(&key, "made-up private key\n").unwrap();
        fs::write(
            home.join(".config/agent-factory/env"),
            format!(
                "LITELLM_KEY_VALIDATOR=key-validator\nLITELLM_KEY_RIG_A=key-rig-a\nAF_REMOTE_KEY={}\nAF_REMOTE_HOST={HOST}\n",
                key.display()
            ),
        )
        .unwrap();
        World { root, fake, home, af, cwd, remotes, lap, key }
    }

    fn issue_dir(&self, n: u64) -> PathBuf {
        self.fake.join("gh").join(DATA).join(n.to_string())
    }

    /// An open puzzle issue from hasami for part 1 of `day`.
    fn puzzle_issue(&self, day: u8, n: u64) {
        let body = PuzzleIssue {
            day,
            part: 1,
            input: format!("2026/day-{day:02}/input.txt"),
            url: format!("https://adventofcode.com/2026/day/{day}"),
            text: PUZZLE_TEXT.into(),
        }
        .render();
        let d = self.issue_dir(n);
        fs::create_dir_all(&d).unwrap();
        let head = format!(
            "{{\"number\":{n},\"title\":{},\"body\":{},\"state\":\"OPEN\",\"author\":{{\"login\":\"{HASAMI}\"}},\"user\":{{\"login\":\"{HASAMI}\"}},\"labels\":[{{\"name\":\"puzzle\"}}],\"url\":\"https://github.com/scottrfrancis/{DATA}/issues/{n}\",\"createdAt\":\"2026-12-08T05:02:30Z\",\"updatedAt\":\"2026-12-08T05:02:30Z\"",
            jstr(&format!("Day {day}, part 1")),
            jstr(&body)
        );
        fs::write(d.join("head"), head).unwrap();
        fs::write(d.join("state"), "OPEN").unwrap();
        fs::write(d.join("labels"), "puzzle").unwrap();
        fs::write(d.join("flat"), "").unwrap();
        fs::write(d.join("nest"), "").unwrap();
    }

    /// The result comments on issue `n` with their `rigs:` (B-66: an agreed answer is one comment
    /// naming its lines).
    fn agreed(&self, n: u64) -> Vec<factory_core::AgreedResult> {
        let d = self.issue_dir(n);
        let count = fs::read_to_string(d.join("flat")).unwrap_or_default().lines().count();
        (1..=count)
            .filter_map(|i| {
                let author = fs::read_to_string(d.join(format!("author.{i}"))).ok()?;
                let body = fs::read_to_string(d.join(format!("raw.{i}"))).ok()?;
                factory_core::AgreedResult::parse(author.trim(), &body).ok()
            })
            .collect()
    }

    fn results(&self, n: u64) -> Vec<ResultComment> {
        let d = self.issue_dir(n);
        let count = fs::read_to_string(d.join("flat")).unwrap_or_default().lines().count();
        (1..=count)
            .filter_map(|i| {
                let author = fs::read_to_string(d.join(format!("author.{i}"))).ok()?;
                let body = fs::read_to_string(d.join(format!("raw.{i}"))).ok()?;
                ResultComment::parse(author.trim(), &body).ok()
            })
            .collect()
    }

    fn run(&self, extra: &[(&str, &str)]) -> std::process::Output {
        let orig = std::env::var("PATH").unwrap_or_default();
        let (out, err) = (self.root.join("controller.out"), self.root.join("controller.err"));
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_controller"));
        cmd.current_dir(&self.cwd)
            .env_clear()
            .env("PATH", format!("{}:{orig}", self.fake.join("bin").display()))
            .env("HOME", &self.home)
            .env("AF_HOME", &self.af)
            .env("AF_PART_SECONDS", WALL.to_string())
            .env("GH_TOKEN", "leak-gh-token")
            .stdin(Stdio::null())
            .stdout(fs::File::create(&out).unwrap())
            .stderr(fs::File::create(&err).unwrap());
        for (k, v) in extra {
            cmd.env(k, v);
        }
        let mut child = cmd.spawn().expect("the controller binary starts");
        let deadline = Instant::now() + Duration::from_secs(240);
        let status = loop {
            if let Some(s) = child.try_wait().unwrap() {
                break s;
            }
            if Instant::now() > deadline {
                let _ = child.kill();
                panic!("the controller pass did not finish in 240 s");
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        std::process::Output { status, stdout: fs::read(&out).unwrap_or_default(), stderr: fs::read(&err).unwrap_or_default() }
    }

    fn run_ok(&self, extra: &[(&str, &str)]) {
        let out = self.run(extra);
        assert!(
            out.status.success(),
            "the pass failed: {:?}\nstderr: {}\nlog: {}",
            out.status,
            String::from_utf8_lossy(&out.stderr),
            fs::read_to_string(self.af.join("logs/controller.log")).unwrap_or_default()
        );
    }

    fn rows(&self) -> Vec<Value> {
        fs::read_to_string(self.af.join("records/puzzle.jsonl"))
            .unwrap_or_default()
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect()
    }

    /// The solver row of `rig` on the part of issue `n`.
    fn row(&self, rig: &str, n: u64) -> Value {
        self.rows()
            .into_iter()
            .find(|r| r["rig"] == rig && r["issue"] == n && r["role"] == "solver")
            .unwrap_or_else(|| panic!("no row for {rig} on #{n}: {:#?}", self.rows()))
    }

    fn data_bare(&self) -> PathBuf {
        self.remotes.join(format!("{DATA}.git"))
    }

    /// The directory of rig G's run on issue `n`, under `records/`.
    fn g_run_dir(&self, n: u64) -> PathBuf {
        let mut found: Vec<PathBuf> = fs::read_dir(self.af.join("records"))
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(&format!("-i{n}-")))
            .map(|e| e.path().join("rig-g"))
            .filter(|p| p.is_dir())
            .collect();
        found.sort();
        found.pop().unwrap_or_else(|| panic!("no run directory of rig-g on #{n}"))
    }

    /// Each call of the fake `ssh`, its arguments.
    fn ssh_calls(&self) -> Vec<Vec<String>> {
        fs::read_to_string(self.fake.join("ssh.log"))
            .unwrap_or_default()
            .lines()
            .map(|l| l.split('\u{1f}').filter(|s| !s.is_empty()).map(String::from).collect())
            .collect()
    }

    /// The request of each call of `ssh`, in order.
    fn requests(&self) -> Vec<String> {
        fs::read_to_string(self.fake.join("ssh-cmds.log")).unwrap_or_default().lines().map(String::from).collect()
    }

    /// The bundles `ssh ... run` received, in order.
    fn bundles(&self) -> Vec<Vec<(String, u8, Vec<u8>)>> {
        let n: usize = fs::read_to_string(self.fake.join("ssh.n")).ok().and_then(|t| t.trim().parse().ok()).unwrap_or(0);
        (1..=n).map(|i| untar(&fs::read(self.fake.join(format!("bundle.{i}.tar"))).unwrap_or_default())).collect()
    }

    fn set_ssh_mode(&self, mode: &str) {
        fs::write(self.fake.join("ssh.mode"), mode).unwrap();
    }
}

/// The option's value in `ssh`'s arguments, whether passed as `-o K=V` or `-oK=V`.
fn ssh_option(args: &[String], key: &str) -> Option<String> {
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        let spec = if a == "-o" { args.get(i + 1).map(String::as_str) } else { a.strip_prefix("-o") };
        if let Some(v) = spec.and_then(|s| s.strip_prefix(key)).and_then(|s| s.strip_prefix('=')) {
            return Some(v.to_string());
        }
        i += 1;
    }
    None
}

fn run_name(w: &World, n: u64) -> String {
    let b = &w.bundles()[0];
    let _ = n;
    let seat: Value = serde_json::from_str(&member(b, "seat.json").expect("seat.json")).unwrap();
    seat["run"].as_str().unwrap().to_string()
}


// ---- af-remote -------------------------------------------------------------------------------------

const NAME: &str = "seat-b63";

fn laptop(name: &str) -> Laptop {
    Laptop::new(&tmp(name))
}

fn text(o: &std::process::Output) -> String {
    format!("status {:?}, stdout {:?}, stderr {}", o.status.code(), String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
}

/// The calls of the laptop's `docker inspect` (or `container inspect`) of `name`.
fn inspects_of(lap: &Laptop, name: &str) -> Vec<Vec<String>> {
    lap.calls()
        .into_iter()
        .filter(|c| {
            let w = c.first().map(String::as_str);
            (w == Some("inspect") || (w == Some("container") && c.get(1).map(String::as_str) == Some("inspect")))
                && c.last().is_some_and(|l| l == name)
        })
        .collect()
}

#[test]
fn a_wrapper_that_exits_1_without_starting_docker_is_exit_5_and_the_container_is_looked_for() {
    let lap = laptop("wrapper-run");
    lap.control("wrapper-fails");
    let o = lap.run("run", &bundle(NAME));
    assert_eq!(o.status.code(), Some(5), "the rig never started: {}", text(&o));
    assert!(lap.runs_named(NAME).is_empty(), "the wrapper never ran docker: {:?}", lap.calls());
    assert!(!inspects_of(&lap, NAME).is_empty(), "`run` asks docker whether the seat's container exists: {:?}", lap.calls());
}

#[test]
fn a_rig_whose_docker_run_exits_125_is_exit_5() {
    for code in ["125", "126", "127"] {
        let lap = laptop(&format!("run-{code}"));
        std::fs::write(lap.f.join("rig-run-exit"), code).unwrap();
        let o = lap.run("run", &bundle(NAME));
        assert_eq!(o.status.code(), Some(5), "`docker run` exited {code}: {}", text(&o));
        assert!(!lap.runs_named(NAME).is_empty(), "docker run was called: {:?}", lap.calls());
    }
}

#[test]
fn a_rig_that_ran_and_exited_1_is_a_normal_finish_and_a_missing_one_is_not() {
    // The rig ran: its container exists afterwards, and its own exit 1 is the harness's, not a
    // failure to start.
    let lap = laptop("ran-exit-1");
    std::fs::write(lap.f.join("rig-exit"), "1").unwrap();
    let o = lap.run("run", &bundle(NAME));
    assert_eq!(o.status.code(), Some(0), "a rig that ran and exited 1: {}", text(&o));
    assert_eq!(String::from_utf8_lossy(&o.stdout), STREAM.join("\n") + "\n", "its events, line for line");
    assert!(!inspects_of(&lap, NAME).is_empty(), "the container was looked for and found: {:?}", lap.calls());
    // The same exit status of 1 from a wrapper that never started the container is not a finish.
    let lap = laptop("never-ran-exit-1");
    lap.control("wrapper-fails");
    let o = lap.run("run", &bundle(NAME));
    assert_eq!(o.status.code(), Some(5), "exit 1 and no container: {}", text(&o));
}

#[test]
fn collect_of_a_container_that_does_not_exist_fails_and_leaves_the_run_directory() {
    let lap = laptop("collect-missing");
    let o = lap.run("run", &bundle(NAME));
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    std::fs::remove_file(lap.f.join("laptop/ctr").join(format!("{NAME}.state"))).unwrap();
    let o = lap.run(&format!("collect {NAME}"), b"");
    assert_eq!(o.status.code(), Some(1), "no container {NAME}: {}", text(&o));
    assert!(o.stdout.is_empty(), "no tar for a container that is not there: {}", text(&o));
    assert!(lap.run_dir(NAME).join("work").is_dir(), "the run directory is left alone");
}

// ---- the controller ----------------------------------------------------------------------------------

/// A pass in which rig G's seat is a dropout with `reason` and costs nothing: no measures, no
/// `build-failed`, no `collect`, and rig-a's row and result are what they are without G.
fn never_started(name: &str, setup: impl Fn(&World)) {
    let w = World::new(name);
    w.puzzle_issue(5, 12);
    setup(&w);
    w.run_ok(&[]);

    let row = w.row("rig-g", 12);
    assert_eq!(row["dropout"], "rig not started", "{row}");
    assert_eq!(row["verdict"], "dropout", "{row}");
    assert_ne!(row["verdict"], "build-failed", "{row}");
    assert_eq!(row["host"], "bladerunner");
    for k in ["tokens_input", "tokens_output", "tokens_cached", "tokens_reasoning", "tool_calls", "test_runs", "failed_builds"] {
        assert_eq!(row[k], 0, "a row without measures: {k} in {row}");
    }
    assert!(row["answer"].is_null() && row["container_wall_seconds"].is_null() && row["model_seconds"].is_null(), "{row}");
    assert!(!row.to_string().contains("build-failed"), "no build-failed anywhere in the row: {row}");

    let requests = w.requests();
    assert!(requests.iter().any(|r| r == "run"), "{requests:?}");
    assert!(!requests.iter().any(|r| r.starts_with("collect")), "nothing to collect for a rig that never ran: {requests:?}");
    assert!(!w.af.join("STOP").exists(), "a dropout never writes STOP");
    let results = w.results(12);
    assert!(results.iter().all(|r| r.rig != "rig-g"), "G sent no result: {results:?}");
    let a = w.row("rig-a", 12);
    assert!(a.get("dropout").is_none_or(Value::is_null), "{a}");
    assert_ne!(a["verdict"], "dropout", "{a}");
    assert!(
        w.rows().iter().filter(|r| r["rig"] == "rig-a" && r["issue"] == 12 && r["role"] == "solver").count() == 1,
        "rig-a has its one row"
    );
    assert!(w.rows().iter().any(|r| r["role"] == "validator"), "the validator's row is written");
    let log = fs::read_to_string(w.af.join("logs/controller.log")).unwrap_or_default();
    assert!(log.contains("rig not started"), "the reason is logged: {log}");
}

#[test]
fn a_wrapper_that_never_starts_docker_is_the_dropout_rig_not_started() {
    never_started("wrapper", |w| w.lap.control("wrapper-fails"));
}

#[test]
fn a_docker_run_that_exits_125_is_the_dropout_rig_not_started() {
    never_started("run-125", |w| fs::write(w.fake.join("rig-run-exit"), "125").unwrap());
}

#[test]
fn a_rig_that_ran_and_exited_1_is_a_finish_beside_a_seat_that_never_started() {
    // Pass 1: the rig ran and exited 1. Its answer is commented and its row has no dropout.
    let w = World::new("ran-exit-1");
    w.puzzle_issue(5, 12);
    fs::write(w.fake.join("rig-exit"), "1").unwrap();
    w.run_ok(&[]);
    let row = w.row("rig-g", 12);
    assert!(row.get("dropout").is_none_or(Value::is_null), "a normal finish: {row}");
    assert_ne!(row["verdict"], "dropout", "{row}");
    // B-66: rig-a and rig-g agree on 42, so one comment names both lines.
    assert!(
        w.agreed(12).iter().any(|a| a.lines().iter().any(|l| l == "rig-g") && a.result.answer.as_deref() == Some("42")),
        "its answer is commented, naming it"
    );
    // Pass 2, a wrapper that never started the rig, with the same exit status of 1 and the same
    // `run`: a dropout, which pass 1's rig is not.
    never_started("wrapper-beside", |w| w.lap.control("wrapper-fails"));
}

#[test]
fn a_collect_of_a_missing_container_is_the_dropout_collect_failed() {
    let w = World::new("collect-missing");
    w.puzzle_issue(5, 12);
    w.set_ssh_mode("vanish");
    w.run_ok(&[]);

    let row = w.row("rig-g", 12);
    assert_eq!(row["dropout"], "collect failed", "{row}");
    assert_eq!(row["verdict"], "dropout", "{row}");
    for k in ["tokens_input", "tokens_output", "tool_calls", "failed_builds"] {
        assert_eq!(row[k], 0, "{k} in {row}");
    }
    assert!(row["answer"].is_null(), "{row}");
    assert!(w.requests().iter().any(|r| r.starts_with("collect ")), "collect was asked: {:?}", w.requests());
    assert!(w.results(12).iter().all(|r| r.rig != "rig-g"), "G sent no result");
    let a = w.row("rig-a", 12);
    assert!(a.get("dropout").is_none_or(Value::is_null), "{a}");
    assert!(!w.af.join("STOP").exists());
    let log = fs::read_to_string(w.af.join("logs/controller.log")).unwrap_or_default();
    assert!(log.contains("collect failed"), "{log}");
}
