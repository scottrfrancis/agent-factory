//! Acceptance tests for B-65, the model server's and omp's settings in a seat
//! (docs/plan.md#line-g-on-bladerunner14): the `[server]` and `[omp]` tables of
//! `prompts/model/<model>.toml` travel to `af-remote` in the seat's `seat.json`, and `af-remote`
//! starts the model server and omp from them. The real `af-remote` runs against the fake laptop
//! of tests/b65_common (a copy of b63_common whose fake `docker` also keeps the model
//! container's labels, `seat.json` and the overlay), and the real `controller` runs a G seat as
//! in b63_rig_not_started.rs.
//!
//! Interfaces fixed by these tests (B-55's and B-63's stand):
//!
//! * `seat.json` keeps its four fields and gains two optional ones, absent when a model sets
//!   nothing for them:
//!     - `"server"`: `{"kind":"llama","args":["--ctx-size","32768",...],"env":{"LLAMA_ARG_X":"v"}}`
//!       or `{"kind":"relay","upstream":"http://host:port/v1"}`. `args` and `env` may be absent
//!       for `llama`. `args` is the model's `[server] args` list and `env` its table, as TOML
//!       gives them; nothing else is sent.
//!     - `"omp"`: an object that holds only the keys the model's `[omp]` table sets among
//!       `context_window` (a whole number), `max_tokens` (a whole number), `tools` (a list of
//!       strings) and `overlay` (a table, sent as the nested JSON object). `thinking` stays the
//!       top-level field; it is never inside `omp`.
//!   The controller sends these from the TOML tables unchanged, and `af-remote` checks them.
//! * `llama`: the model container's argv after `docker` keeps `run -d --name af-llama` and the
//!   image, then `--model`, `--host`, `--port` as now, and ends with the seat's `args`, which
//!   replace the fixed runbook flags (no `--n-cpu-moe`, no `--ctx-size 131072`). Each `env`
//!   entry is `-e NAME=value` before the image. Without `server` the fixed argv of B-55 stands.
//! * `relay`: the container is `docker run -d --name af-llama --network af-g --env-file
//!   $HOME/.config/llm/vllm.env -e UPSTREAM=<upstream>` on the image `af-puzzle:omp` running
//!   `node` with the relay script built into `af-remote`; the run has no `--gpus` and no llama.cpp
//!   image. Once started, `docker network connect bridge af-llama` joins it to the bridge
//!   network. It listens on port 8080 as the llama.cpp container does. The key file's content
//!   is never in an argv.
//! * The model container carries `--label af.settings=<hash of the server settings>` and
//!   `--label af.kind=<llama|relay>`. A running model container whose `af.settings` differs from
//!   the seat's hash is stopped or removed and started again with the seat's settings; one
//!   whose label matches is left alone. A seat without `server` has its own hash too, so it
//!   restarts a container started with other settings. `docker inspect af-llama` shows the
//!   labels, as `Config.Labels`.
//! * `versions` prints a fourth line, `server=<kind>`, after the three of B-55, while a model
//!   container runs: the kind is that container's `af.kind` label (`llama` when it has none).
//!   With no model container it prints the three lines of B-55, as b55_af_remote.rs expects.
//!   The controller's `Versions::parse` accepts the fourth line (it reads `versions` again for
//!   each seat while the model runs).
//! * Refusals (`REFUSED`, exit 2, nothing on standard output, no `docker run`, a note on
//!   standard error naming the offender): `args` holding `--model`, `--host`, `--port` or
//!   `--api-key`; an `env` name that does not start with `LLAMA_ARG_`; a `kind` that is neither
//!   `llama` nor `relay`; a relay `upstream` that is not an `http://` URL; a `tools` entry
//!   outside `read,edit,write,bash,grep,glob,todo,eval`; an `overlay` section other than `edit`
//!   and `compaction`.
//! * `omp.tools` replaces the default after `--tools` on omp's command line, joined by commas.
//!   `omp.overlay` is merged into the overlay file omp reads with `--config`, section by section
//!   with the seat's keys winning inside `edit` and `compaction`, and `tools.approvalMode` stays
//!   `yolo`. `omp.context_window` and `omp.max_tokens` are written into `agent/models.yml` as
//!   `contextWindow` and `maxTokens` on the model's entry; without them the file is what it is
//!   now.
//!
//! Each refusal test first runs the same seat made valid, and expects it accepted: a seat
//! with an unknown field is refused today, so a refusal alone would pass for the wrong reason.

#![allow(dead_code)]

mod b65_common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use b65_common::*;
use factory_core::{PuzzleIssue, ResultComment};
use serde_json::{Value, json};

const HASAMI: &str = "hasami-scootersoft";
const DATA: &str = "agent-factory-data";
const FACTORY: &str = "agent-factory";
const HOST: &str = "bladerunner14.test";
const WALL: u64 = 900;
const DEFAULT_MODEL_TOML: &str = "[omp]\nthinking = \"high\"\n";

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
        World::with_model_toml(name, DEFAULT_MODEL_TOML)
    }

    fn with_model_toml(name: &str, model_toml: &str) -> World {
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
        fs::write(cwd.join("prompts/model/qwen3.6-35b-a3b-mtp.toml"), model_toml).unwrap();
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

const NAME: &str = "seat-b65";
const UPSTREAM: &str = "http://upstream.test:8000/v1";
const KEY_TEXT: &str = "VLLM_API_KEY=made-up-key-do-not-leak\n";

fn laptop(name: &str) -> Laptop {
    let lap = Laptop::new(&tmp(name));
    let key = lap.root.join("home/.config/llm");
    fs::create_dir_all(&key).unwrap();
    fs::write(key.join("vllm.env"), KEY_TEXT).unwrap();
    lap
}

fn text(o: &std::process::Output) -> String {
    format!("status {:?}, stdout {:?}, stderr {}", o.status.code(), String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
}

fn run_seat(lap: &Laptop, run: &str, server: Option<Value>, omp: Option<Value>) -> std::process::Output {
    lap.run("run", &bundle_with(&seat_with(run, server, omp)))
}

fn llama(args: &[&str], env: &[(&str, &str)]) -> Value {
    let env: serde_json::Map<String, Value> = env.iter().map(|(k, v)| (k.to_string(), json!(v))).collect();
    json!({ "kind": "llama", "args": args, "env": env })
}

fn relay() -> Value {
    json!({ "kind": "relay", "upstream": UPSTREAM })
}

/// Every `docker run` of the laptop.
fn docker_runs(lap: &Laptop) -> Vec<Vec<String>> {
    lap.calls().into_iter().filter(|c| c.first().is_some_and(|w| w == "run")).collect()
}

/// A seat's text with whitespace and quotes taken out, so a YAML or JSON spelling of a setting
/// reads the same: `contextWindow: 65536` and `"contextWindow":65536` are `contextWindow:65536`.
fn squash(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace() && *c != '"' && *c != '\'').collect()
}

fn position(argv: &[String], word: &str) -> usize {
    argv.iter().position(|w| w == word).unwrap_or_else(|| panic!("no {word:?} in {argv:?}"))
}

fn label_of(argv: &[String], key: &str) -> Option<String> {
    all_after(argv, "--label").into_iter().find_map(|l| l.strip_prefix(&format!("{key}=")).map(String::from))
}

/// Asserts `seat` is refused with exit 2, nothing on standard output and no `docker run`, and
/// that standard error names `offender`.
fn refused(name: &str, server: Option<Value>, omp: Option<Value>, offender: &str) {
    let lap = laptop(name);
    let o = run_seat(&lap, NAME, server, omp);
    assert_eq!(o.status.code(), Some(2), "{name}: refused: {}", text(&o));
    assert!(o.stdout.is_empty(), "{name}: nothing on standard output: {}", text(&o));
    assert!(docker_runs(&lap).is_empty(), "{name}: refused before any docker run: {:?}", lap.calls());
    assert!(
        String::from_utf8_lossy(&o.stderr).contains(offender),
        "{name}: the note names {offender:?}: {}",
        text(&o)
    );
}

/// Asserts `seat` is accepted: the control of a refusal.
fn accepted(name: &str, server: Option<Value>, omp: Option<Value>) -> Laptop {
    let lap = laptop(name);
    let o = run_seat(&lap, NAME, server, omp);
    assert_eq!(o.status.code(), Some(0), "{name}: the valid seat is accepted: {}", text(&o));
    lap
}

#[test]
fn a_llama_seat_starts_the_server_with_its_args_after_afremotes_own_and_each_env_as_dash_e() {
    let args = ["--ctx-size", "32768", "--n-cpu-moe", "20", "--jinja"];
    let lap = laptop("llama-args");
    let o = run_seat(&lap, NAME, Some(llama(&args, &[("LLAMA_ARG_FLASH_ATTN", "on"), ("LLAMA_ARG_N_PARALLEL", "2")])), None);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    let runs = lap.runs_named("af-llama");
    assert_eq!(runs.len(), 1, "one model container: {:?}", lap.calls());
    let argv = &runs[0];
    let image = position(argv, LLAMA_IMAGE);
    for own in ["--model", "--host", "--port"] {
        assert!(position(argv, own) > image, "{own} follows the image: {argv:?}");
    }
    let tail = &argv[argv.len() - args.len()..];
    assert_eq!(tail, args, "the seat's args come last, after --model, --host and --port: {argv:?}");
    assert!(position(argv, "--port") < argv.len() - args.len(), "the helper's own flags come before the seat's: {argv:?}");
    assert!(!argv.iter().any(|w| w == "--n-cpu-moe") || tail.contains(&"--n-cpu-moe".to_string()), "no fixed runbook flag besides the seat's");
    assert!(!argv.iter().any(|w| w == "131072" || w == "41"), "the fixed settings are replaced, not kept: {argv:?}");
    for pair in ["LLAMA_ARG_FLASH_ATTN=on", "LLAMA_ARG_N_PARALLEL=2"] {
        assert!(has_pair(argv, "-e", pair), "-e {pair}: {argv:?}");
        let at = argv.windows(2).position(|w| w[0] == "-e" && w[1] == pair).unwrap();
        assert!(at < image, "docker options come before the image: {argv:?}");
    }
}

#[test]
fn a_relay_seat_starts_the_relay_on_af_g_with_the_key_file_and_no_llama_container() {
    let lap = accepted("relay", Some(relay()), None);
    let model: Vec<Vec<String>> = lap.runs_named("af-llama");
    assert_eq!(model.len(), 1, "one model-side container: {:?}", lap.calls());
    let argv = &model[0];
    assert!(has_pair(argv, "--network", "af-g"), "on af-g: {argv:?}");
    let key = lap.root.join("home/.config/llm/vllm.env").display().to_string();
    assert!(has_pair(argv, "--env-file", &key), "--env-file names the laptop's key file {key}: {argv:?}");
    assert!(has_pair(argv, "-e", &format!("UPSTREAM={UPSTREAM}")), "UPSTREAM is set: {argv:?}");
    let image = position(argv, RIG_IMAGE);
    assert_eq!(argv.get(image + 1).map(String::as_str), Some("node"), "the relay runs node on the rig image: {argv:?}");
    assert!(!argv.iter().any(|w| w == LLAMA_IMAGE || w == "--gpus"), "no llama.cpp image and no GPU: {argv:?}");
    assert!(
        lap.calls().iter().any(|c| c.len() >= 4
            && c[0] == "network"
            && c[1] == "connect"
            && c.iter().any(|w| w == "bridge")
            && c.iter().any(|w| w == "af-llama")),
        "the relay joins the bridge network: {:?}",
        lap.calls()
    );
    for c in docker_runs(&lap) {
        let llama_server = c.iter().any(|w| w == LLAMA_IMAGE) && has_pair(&c, "--name", "af-llama");
        assert!(!llama_server, "no llama.cpp container for a relay: {c:?}");
        assert!(!c.iter().any(|w| w.contains("made-up-key")), "the key is never in an argv: {c:?}");
    }
    // The rig still reaches only af-llama on af-g, and holds no key.
    let rig = lap.runs_named(NAME);
    assert_eq!(rig.len(), 1, "{:?}", lap.calls());
    assert!(has_pair(&rig[0], "--network", "af-g"), "{:?}", rig[0]);
    assert!(!rig[0].iter().any(|w| w == "--env-file" || w.contains("UPSTREAM")), "{:?}", rig[0]);
    assert!(lap.file(&format!("models.{NAME}.yml")).contains("http://af-llama:8080/v1"), "the rig's base URL is af-llama on 8080");
}

#[test]
fn a_seat_without_server_gets_the_fixed_settings_and_the_settings_label() {
    let lap = laptop("fixed");
    let o = lap.run("run", &bundle(NAME));
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    let runs = lap.runs_named("af-llama");
    assert_eq!(runs.len(), 1, "{:?}", lap.calls());
    let argv = &runs[0];
    for (flag, value) in [("--n-cpu-moe", "41"), ("--ctx-size", "131072"), ("--flash-attn", "on"), ("--parallel", "1"), ("--alias", "qwen3.6-35b-a3b-mtp")] {
        assert!(has_pair(argv, flag, value), "{flag} {value} as today: {argv:?}");
    }
    assert!(label_of(argv, "af.settings").is_some_and(|h| !h.is_empty()), "the container is labelled with its settings: {argv:?}");
    assert_eq!(label_of(argv, "af.kind").as_deref(), Some("llama"), "{argv:?}");
}

#[test]
fn a_running_model_container_with_other_settings_is_restarted_and_one_with_the_same_is_not() {
    let lap = laptop("restart");
    let a = llama(&["--ctx-size", "32768", "--jinja"], &[("LLAMA_ARG_FLASH_ATTN", "on")]);
    let b = llama(&["--ctx-size", "65536", "--jinja"], &[("LLAMA_ARG_FLASH_ATTN", "on")]);
    let run = |n: u32, s: Value| {
        let o = run_seat(&lap, &format!("{NAME}-{n}"), Some(s), None);
        assert_eq!(o.status.code(), Some(0), "seat {n}: {}", text(&o));
    };
    run(1, a.clone());
    assert_eq!(lap.runs_named("af-llama").len(), 1);
    run(2, a);
    assert_eq!(lap.runs_named("af-llama").len(), 1, "the same settings leave the running container alone: {:?}", lap.calls());
    assert!(lap.stops_of("af-llama").is_empty(), "{}", lap.file("laptop-stop.log"));

    run(3, b);
    let runs = lap.runs_named("af-llama");
    assert_eq!(runs.len(), 2, "other settings start it again: {:?}", lap.calls());
    assert!(!lap.stops_of("af-llama").is_empty(), "the old container is stopped or removed first: {:?}", lap.calls());
    assert_eq!(runs[1][runs[1].len() - 3..], ["--ctx-size", "65536", "--jinja"], "the second start has the seat's args: {:?}", runs[1]);
    let (h1, h2) = (label_of(&runs[0], "af.settings"), label_of(&runs[1], "af.settings"));
    assert!(h1.is_some() && h2.is_some() && h1 != h2, "the settings label differs: {h1:?} {h2:?}");

    // Another kind, and no server at all, are other settings too.
    let o = run_seat(&lap, &format!("{NAME}-4"), Some(relay()), None);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    let runs = lap.runs_named("af-llama");
    assert_eq!(runs.len(), 3, "a relay replaces a llama container: {:?}", lap.calls());
    assert!(has_pair(&runs[2], "--env-file", &lap.root.join("home/.config/llm/vllm.env").display().to_string()));
    let o = lap.run("run", &bundle(&format!("{NAME}-5")));
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    let runs = lap.runs_named("af-llama");
    assert_eq!(runs.len(), 4, "fixed settings replace a relay: {:?}", lap.calls());
    assert!(has_pair(&runs[3], "--n-cpu-moe", "41"), "{:?}", runs[3]);
}

#[test]
fn versions_reports_the_servers_kind() {
    for (server, kind) in [(llama(&["--jinja"], &[]), "llama"), (relay(), "relay")] {
        let lap = laptop(&format!("versions-{kind}"));
        let o = run_seat(&lap, NAME, Some(server), None);
        assert_eq!(o.status.code(), Some(0), "{}", text(&o));
        let v = lap.run("versions", b"");
        assert_eq!(v.status.code(), Some(0), "{}", text(&v));
        let out = String::from_utf8_lossy(&v.stdout).into_owned();
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 4, "the three lines of B-55 and the server's: {out:?}");
        assert!(lines[0].starts_with("omp=") && lines[1].starts_with("llama.cpp=") && lines[2].starts_with("model_sha256="), "{out:?}");
        assert_eq!(lines[3], format!("server={kind}"), "{out:?}");
        // The model stopped: the three lines of B-55.
        assert_eq!(lap.run("stop", b"").status.code(), Some(0));
        let v = lap.run("versions", b"");
        assert_eq!(String::from_utf8_lossy(&v.stdout).lines().count(), 3, "{}", text(&v));
    }
}

#[test]
fn a_server_table_that_names_a_flag_af_remote_owns_is_refused() {
    accepted("own-flags-ok", Some(llama(&["--ctx-size", "32768"], &[])), None);
    for flag in ["--model", "--host", "--port", "--api-key"] {
        refused(&format!("own{flag}"), Some(llama(&["--jinja", flag, "x"], &[])), None, flag);
    }
}

#[test]
fn an_env_name_outside_llama_arg_is_refused() {
    accepted("env-ok", Some(llama(&[], &[("LLAMA_ARG_CTX_SIZE", "4096")])), None);
    for name in ["PATH", "CUDA_VISIBLE_DEVICES", "LLAMA_ARGS", "llama_arg_x"] {
        refused(&format!("env-{name}"), Some(llama(&[], &[("LLAMA_ARG_CTX_SIZE", "4096"), (name, "x")])), None, name);
    }
}

#[test]
fn an_unknown_server_kind_is_refused() {
    accepted("kind-ok", Some(json!({ "kind": "llama" })), None);
    for kind in ["vllm", "Llama", "", "relay llama"] {
        refused(&format!("kind-{}", kind.len()), Some(json!({ "kind": kind, "upstream": UPSTREAM })), None, "kind");
    }
}

#[test]
fn a_relay_upstream_that_is_not_http_is_refused() {
    accepted("up-ok", Some(relay()), None);
    for url in ["ftp://upstream.test/v1", "upstream.test:8000", "file:///etc/passwd", "", "javascript:alert(1)"] {
        refused(&format!("up-{}", url.len()), Some(json!({ "kind": "relay", "upstream": url })), None, "upstream");
    }
    refused("up-missing", Some(json!({ "kind": "relay" })), None, "upstream");
}

#[test]
fn context_window_and_max_tokens_are_written_into_models_yml_and_absent_ones_leave_it_as_it_is() {
    let lap = accepted("window", None, Some(json!({ "context_window": 65536, "max_tokens": 8192 })));
    let yml = squash(&lap.file(&format!("models.{NAME}.yml")));
    assert!(yml.contains("contextWindow:65536"), "{yml}");
    assert!(yml.contains("maxTokens:8192"), "{yml}");
    assert!(yml.contains(MODEL_ALIAS), "the model's entry holds them: {yml}");

    // A table with neither, or none: the file is today's.
    let plain = laptop("window-none");
    assert_eq!(plain.run("run", &bundle(NAME)).status.code(), Some(0));
    let today = plain.file(&format!("models.{NAME}.yml"));
    assert!(!today.is_empty() && !today.contains("contextWindow") && !today.contains("maxTokens"), "{today}");
    for (i, omp) in [json!({ "tools": ["read", "bash"] }), json!({})].into_iter().enumerate() {
        let lap = accepted(&format!("window-neither-{i}"), None, Some(omp));
        assert_eq!(lap.file(&format!("models.{NAME}.yml")), today, "a models.yml without them is unchanged");
    }
    // Only one of the two.
    let lap = accepted("window-one", None, Some(json!({ "max_tokens": 4096 })));
    let yml = squash(&lap.file(&format!("models.{NAME}.yml")));
    assert!(yml.contains("maxTokens:4096") && !yml.contains("contextWindow"), "{yml}");
}

/// The value after `--tools` in the rig container's argv.
fn tools_of(lap: &Laptop) -> String {
    let rig = lap.runs_named(NAME);
    assert_eq!(rig.len(), 1, "{:?}", lap.calls());
    after(&rig[0], "--tools").unwrap_or_else(|| panic!("no --tools in {:?}", rig[0])).to_string()
}

#[test]
fn a_tools_list_replaces_the_default_on_omps_command_line() {
    let lap = accepted("tools", None, Some(json!({ "tools": ["read", "edit", "bash"] })));
    assert_eq!(tools_of(&lap), "read,edit,bash");
    let lap = accepted("tools-eval", None, Some(json!({ "tools": ["read", "grep", "glob", "todo", "write", "eval"] })));
    assert_eq!(tools_of(&lap), "read,grep,glob,todo,write,eval");
    // The default is what it was.
    let lap = laptop("tools-default");
    assert_eq!(lap.run("run", &bundle(NAME)).status.code(), Some(0));
    assert_eq!(tools_of(&lap), "read,edit,write,bash,grep,glob,todo");
}

#[test]
fn a_tools_list_naming_web_search_or_task_or_any_other_tool_is_refused() {
    accepted("tools-ok", None, Some(json!({ "tools": ["read", "edit"] })));
    for (i, (tool, extra)) in [("web_search", "read"), ("task", "read"), ("bogus", "bash"), ("fetch", "edit")].into_iter().enumerate() {
        refused(&format!("tool-{i}"), None, Some(json!({ "tools": [extra, tool] })), tool);
    }
}

#[test]
fn an_overlay_is_merged_with_approval_mode_kept_at_yolo() {
    let omp = json!({ "overlay": { "edit": { "mode": "apply_patch" }, "compaction": { "enabled": true, "threshold": 0.5 } } });
    let lap = accepted("overlay", None, Some(omp));
    let overlay = squash(&lap.file(&format!("overlay.{NAME}.yml")));
    assert!(overlay.contains("approvalMode:yolo"), "approvalMode stays yolo: {overlay}");
    assert!(overlay.contains("mode:apply_patch") && !overlay.contains("mode:replace"), "the seat's edit.mode wins: {overlay}");
    assert!(overlay.contains("compaction") && overlay.contains("threshold:0.5") && overlay.contains("enabled:true"), "{overlay}");

    // An overlay of compaction alone keeps today's edit mode.
    let lap = accepted("overlay-compaction", None, Some(json!({ "overlay": { "compaction": { "threshold": 0.7 } } })));
    let overlay = squash(&lap.file(&format!("overlay.{NAME}.yml")));
    assert!(overlay.contains("mode:replace") && overlay.contains("approvalMode:yolo") && overlay.contains("threshold:0.7"), "{overlay}");
}

#[test]
fn an_overlay_section_other_than_edit_and_compaction_is_refused() {
    accepted("overlay-ok", None, Some(json!({ "overlay": { "edit": { "mode": "replace" } } })));
    for (i, (section, body)) in [("tools", json!({ "approvalMode": "ask" })), ("model", json!({ "x": 1 })), ("web", json!({}))].into_iter().enumerate() {
        let mut overlay = json!({ "edit": { "mode": "replace" } });
        overlay[section] = body;
        refused(&format!("overlay-{i}"), None, Some(json!({ "overlay": overlay })), section);
    }
}

// ---- the controller ----------------------------------------------------------------------------------

const MODEL_TOML: &str = r#"
[omp]
thinking = "high"
context_window = 65536
max_tokens = 8192
tools = ["read", "edit", "bash"]

[omp.overlay.compaction]
threshold = 0.5

[server]
kind = "llama"
args = ["--ctx-size", "65536", "--jinja"]

[server.env]
LLAMA_ARG_FLASH_ATTN = "on"
"#;

fn seat_of(w: &World) -> Value {
    let b = &w.bundles()[0];
    serde_json::from_str(&member(b, "seat.json").expect("seat.json")).unwrap()
}

#[test]
fn the_models_server_and_omp_tables_travel_in_the_seats_seat_json_and_the_seat_runs() {
    let w = World::with_model_toml("tables", MODEL_TOML);
    w.puzzle_issue(5, 12);
    w.run_ok(&[]);
    let seat = seat_of(&w);
    assert_eq!(seat["thinking"], "high", "thinking stays top-level: {seat}");
    assert_eq!(
        seat["server"],
        json!({ "kind": "llama", "args": ["--ctx-size", "65536", "--jinja"], "env": { "LLAMA_ARG_FLASH_ATTN": "on" } }),
        "{seat}"
    );
    assert_eq!(
        seat["omp"],
        json!({ "context_window": 65536, "max_tokens": 8192, "tools": ["read", "edit", "bash"], "overlay": { "compaction": { "threshold": 0.5 } } }),
        "{seat}"
    );
    // The laptop took it: the model started with the seat's args and omp with its tools.
    let name = seat["run"].as_str().unwrap();
    let model = w.lap.runs_named("af-llama");
    assert_eq!(model.len(), 1, "{:?}", w.lap.calls());
    assert_eq!(model[0][model[0].len() - 3..], ["--ctx-size", "65536", "--jinja"], "{:?}", model[0]);
    let rig = w.lap.runs_named(name);
    assert_eq!(after(&rig[0], "--tools"), Some("read,edit,bash"), "{:?}", rig[0]);
    let row = w.row("rig-g", 12);
    assert!(row.get("dropout").is_none_or(Value::is_null), "the seat ran, so the controller took af-remote's versions: {row}");
}

#[test]
fn a_relay_model_runs_through_the_controller() {
    let w = World::with_model_toml("relay", &format!("[omp]\nthinking = \"high\"\n\n[server]\nkind = \"relay\"\nupstream = \"{UPSTREAM}\"\n"));
    let key = w.lap.root.join("home/.config/llm");
    fs::create_dir_all(&key).unwrap();
    fs::write(key.join("vllm.env"), KEY_TEXT).unwrap();
    w.puzzle_issue(5, 12);
    w.run_ok(&[]);
    assert_eq!(seat_of(&w)["server"], json!({ "kind": "relay", "upstream": UPSTREAM }));
    assert!(has_pair(&w.lap.runs_named("af-llama")[0], "-e", &format!("UPSTREAM={UPSTREAM}")));
    let row = w.row("rig-g", 12);
    assert!(row.get("dropout").is_none_or(Value::is_null), "the relay seat ran: {row}");
}

#[test]
fn a_model_with_neither_table_sends_a_seat_json_without_server_or_omp() {
    let w = World::new("no-tables");
    w.puzzle_issue(5, 12);
    w.run_ok(&[]);
    let seat = seat_of(&w);
    // Today's seat.json passes this; the control that the tables are not invented. The second
    // world, with the tables, is what fails on today's code.
    assert!(seat.get("server").is_none() && seat.get("omp").is_none(), "{seat}");
    let t = World::with_model_toml("no-tables-control", MODEL_TOML);
    t.puzzle_issue(5, 12);
    t.run_ok(&[]);
    assert!(seat_of(&t).get("server").is_some(), "a model with a [server] table sends it");
}
