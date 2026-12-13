//! The world of B-100's and B-101's acceptance tests: b68_remote_streams.rs's world, copied so
//! that a pass of the real `controller` binary seats one rig on BladeRunner14 through a fake
//! `ssh` that runs the real `af-remote` against the fake laptop of tests/b68_common. The rig's
//! harness and its model adapter's TOML are the test's. Each test file that uses this module
//! declares `mod b68_common;` and `mod b100_common;`.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::b68_common::*;
use factory_core::{PuzzleIssue, ResultComment};
use serde_json::Value;

pub const HASAMI: &str = "hasami-scootersoft";
pub const DATA: &str = "agent-factory-data";
pub const FACTORY: &str = "agent-factory";
pub const HOST: &str = "bladerunner14.test";
pub const WALL: u64 = 900;

pub fn rigs_toml(harness: &str) -> String {
    format!(
        r#"{{
  limits = {{ wall_seconds = {WALL} }},
  rigs = {{
    rig-a = {{ harness = "claude-code", model = "claude-opus-5-5", provider = "anthropic" }},
    rig-g = {{ harness = "{harness}", model = "qwen3.6-35b-a3b-mtp", provider = "llama", host = "bladerunner" }},
  }},
}}"#
    )
}

pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

pub fn git(dir: &Path, args: &[&str]) -> String {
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

pub fn jstr(s: &str) -> String {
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

pub fn copy_dir(from: &Path, to: &Path) {
    let st = Command::new("cp").arg("-R").arg(from).arg(to).status().expect("cp runs");
    assert!(st.success(), "cp -R {} {}", from.display(), to.display());
}

pub struct World {
    pub root: PathBuf,
    pub fake: PathBuf,
    pub home: PathBuf,
    pub af: PathBuf,
    pub cwd: PathBuf,
    pub remotes: PathBuf,
    pub lap: Laptop,
    pub key: PathBuf,
}

impl World {
    pub fn new(name: &str, harness: &str, model_toml: &str) -> World {
        let rigs = rigs_toml(harness);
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
        fs::write(cwd.join("config/rigs.toml"), &rigs).unwrap();
        fs::write(cwd.join("prompts/model/qwen3.6-35b-a3b-mtp.md"), ADAPTER).unwrap();
        fs::write(cwd.join("prompts/model/qwen3.6-35b-a3b-mtp.toml"), model_toml).unwrap();
        fs::write(af.join("config/rigs.toml"), &rigs).unwrap();

        for (repo, files) in [
            (DATA, vec![("2026/day-05/input.txt", "21\n"), ("2026/day-06/input.txt", "21\n")]),
            (FACTORY, vec![("config/rigs.toml", rigs.as_str())]),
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

    pub fn issue_dir(&self, n: u64) -> PathBuf {
        self.fake.join("gh").join(DATA).join(n.to_string())
    }

    /// An open puzzle issue from hasami for part 1 of `day`.
    pub fn puzzle_issue(&self, day: u8, n: u64) {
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

    pub fn results(&self, n: u64) -> Vec<ResultComment> {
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

    pub fn run(&self, extra: &[(&str, &str)]) -> std::process::Output {
        let orig = std::env::var("PATH").unwrap_or_default();
        let (out, err) = (self.root.join("controller.out"), self.root.join("controller.err"));
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_controller"));
        cmd.current_dir(&self.cwd)
            .env_clear()
            .env("PATH", format!("{}:{orig}", self.fake.join("bin").display()))
            .env("HOME", &self.home)
            .env("AF_HOME", &self.af)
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

    pub fn run_ok(&self, extra: &[(&str, &str)]) {
        let out = self.run(extra);
        assert!(
            out.status.success(),
            "the pass failed: {:?}\nstderr: {}\nlog: {}",
            out.status,
            String::from_utf8_lossy(&out.stderr),
            fs::read_to_string(self.af.join("logs/controller.log")).unwrap_or_default()
        );
    }

    pub fn rows(&self) -> Vec<Value> {
        fs::read_to_string(self.af.join("records/puzzle.jsonl"))
            .unwrap_or_default()
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect()
    }

    /// The solver row of `rig` on the part of issue `n`.
    pub fn row(&self, rig: &str, n: u64) -> Value {
        self.rows()
            .into_iter()
            .find(|r| r["rig"] == rig && r["issue"] == n && r["role"] == "solver")
            .unwrap_or_else(|| panic!("no row for {rig} on #{n}: {:#?}", self.rows()))
    }

    pub fn data_bare(&self) -> PathBuf {
        self.remotes.join(format!("{DATA}.git"))
    }

    /// The directory of rig G's run on issue `n`, under `records/`.
    pub fn g_run_dir(&self, n: u64) -> PathBuf {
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
    pub fn ssh_calls(&self) -> Vec<Vec<String>> {
        fs::read_to_string(self.fake.join("ssh.log"))
            .unwrap_or_default()
            .lines()
            .map(|l| l.split('\u{1f}').filter(|s| !s.is_empty()).map(String::from).collect())
            .collect()
    }

    /// The request of each call of `ssh`, in order.
    pub fn requests(&self) -> Vec<String> {
        fs::read_to_string(self.fake.join("ssh-cmds.log")).unwrap_or_default().lines().map(String::from).collect()
    }

    /// The bundles `ssh ... run` received, in order.
    pub fn bundles(&self) -> Vec<Vec<(String, u8, Vec<u8>)>> {
        let n: usize = fs::read_to_string(self.fake.join("ssh.n")).ok().and_then(|t| t.trim().parse().ok()).unwrap_or(0);
        (1..=n).map(|i| untar(&fs::read(self.fake.join(format!("bundle.{i}.tar"))).unwrap_or_default())).collect()
    }

    pub fn set_ssh_mode(&self, mode: &str) {
        fs::write(self.fake.join("ssh.mode"), mode).unwrap();
    }
}

pub const CLAUDE: [&str; 5] = [
    r#"{"type":"system","subtype":"init","session_id":"c-1","model":"qwen3.6-35b-a3b-mtp"}"#,
    r#"{"type":"assistant","message":{"id":"m1","role":"assistant","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls"}}],"usage":{"input_tokens":11,"output_tokens":7}}}"#,
    r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":"puzzle"}]}}"#,
    r#"{"type":"assistant","message":{"id":"m2","role":"assistant","content":[{"type":"text","text":"Done."}],"usage":{"input_tokens":12,"output_tokens":3}}}"#,
    r#"{"type":"result","subtype":"success","usage":{"input_tokens":23,"output_tokens":10,"cache_read_input_tokens":4,"cache_creation_input_tokens":2}}"#,
];

pub fn record(w: &World, lines: &[&str]) {
    fs::write(w.lap.f.join("stream.jsonl"), lines.join("\n") + "\n").unwrap();
}

/// The command after the image of the one rig container the laptop started.
pub fn laptop_command(w: &World) -> Vec<String> {
    let name = seat_of(w)["run"].as_str().unwrap().to_string();
    let runs = w.lap.runs_named(&name);
    assert_eq!(runs.len(), 1, "one rig container on the laptop: {:?}", w.lap.calls());
    let at = runs[0].iter().position(|a| a == RIG_IMAGE).expect("the rig image");
    runs[0][at + 1..].to_vec()
}

pub fn seat_of(w: &World) -> Value {
    let bundles = w.bundles();
    assert_eq!(bundles.len(), 1, "one bundle, for rig G: rig A runs on dev ({})", w.requests().join(", "));
    serde_json::from_str(&member(&bundles[0], "seat.json").expect("seat.json")).unwrap()
}


// ---- helpers shared by b100_claude_code_system_prompt.rs and b101_omp_lsp.rs -----------------

use std::sync::atomic::{AtomicU32, Ordering};

use controller::af_remote::{Seat, harness_command};
use controller::prompts::{Fallbacks, Layers, Role, seat_channel};
use controller::remote::SeatFile;
use controller::{DockerRunner, RunSpec};
use factory_core::Rig;
use serde_json::json;

static COUNT: AtomicU32 = AtomicU32::new(0);

pub const SEAT: &str = "seat-b100";
pub const DEV_MODEL: &str = "qwen3.6-35b-a3b-mtp";
pub const LAYERS_FILE: &str = "/layers/append-system-prompt.md";

fn scratch() -> PathBuf {
    let d = std::env::temp_dir().join(format!("b100-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::SeqCst)));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

/// A prompts tree with a harness adapter, a model adapter and the model's TOML, for `harness`.
pub fn prompts_tree(harness: &str, harness_md: &str, model_md: &str, model_toml: &str) -> PathBuf {
    let root = scratch().join("prompts");
    for d in ["harness", "model", "recipe", "user"] {
        fs::create_dir_all(root.join(d)).unwrap();
    }
    fs::write(root.join(format!("harness/{harness}.md")), harness_md).unwrap();
    fs::write(root.join(format!("model/{DEV_MODEL}.md")), model_md).unwrap();
    fs::write(root.join(format!("model/{DEV_MODEL}.toml")), model_toml).unwrap();
    fs::write(root.join("recipe/plan.md"), "PLAN\n").unwrap();
    fs::write(root.join("recipe/build.md"), "BUILD\n").unwrap();
    fs::write(root.join(format!("user/{harness}.md")), "Solve {year} day {day} part {part}.\n").unwrap();
    root
}

/// What dev's Docker runner passes after the image for a seat on `harness` whose model adapter
/// is `model_md` and `model_toml`: the layer flags of `seat_channel`, placed by
/// `DockerRunner::with_layers` and `DockerRunner::command`, as `puzzle_pass` places them.
pub fn dev_command(harness: &str, harness_md: &str, model_md: &str, model_toml: &str) -> Vec<String> {
    let root = prompts_tree(harness, harness_md, model_md, model_toml);
    let layers = Layers::load(&[root], Role::Solver, harness, DEV_MODEL, Fallbacks::default());
    let (flags, _) = seat_channel(&layers);
    let (image, provider) = if harness == "omp" { ("af-puzzle:omp", "llama") } else { ("af-puzzle:stage0", "anthropic") };
    let spec = RunSpec {
        name: "af-rig-b100".into(),
        image: image.into(),
        rig: Rig { name: "rig-b100".into(), harness: harness.into(), model: DEV_MODEL.into(), provider: provider.into(), effort: None },
        workspace: "/tmp/ws".into(),
        puzzle_dir: Some("/tmp/puzzle".into()),
        network: "af-rigs".into(),
        proxy_key: "sk-rig-b100-secret".into(),
        proxy_base_url: "http://litellm:4000".into(),
    };
    let argv = DockerRunner::new().with_layers(flags, None).command(&spec);
    let at = argv.iter().position(|a| a == image).unwrap_or_else(|| panic!("no {image} in {argv:?}"));
    argv[at + 1..].to_vec()
}

/// A `seat.json` of the seat `SEAT`, on `harness` (`None` leaves the key out), with the optional
/// objects of `extra` (a JSON object) added.
pub fn seat_json_of(harness: Option<&str>, extra: Value) -> String {
    let mut v = json!({ "run": SEAT, "model": DEV_MODEL, "thinking": "default", "wall_seconds": 600 });
    if let Some(h) = harness {
        v["harness"] = json!(h);
    }
    for (k, x) in extra.as_object().expect("extra is an object") {
        v[k] = x.clone();
    }
    v.to_string()
}

/// The command the remote runner's helper builds for a seat.json, as `af_remote::harness_command`
/// gives it, with the layers file present when `appended`.
pub fn remote_command(seat_json: &str, appended: bool) -> Vec<String> {
    let file = SeatFile::parse(seat_json).unwrap_or_else(|e| panic!("seat.json is read: {e}\n{seat_json}"));
    let seat = Seat::from_file(file).unwrap_or_else(|e| panic!("the seat is accepted: {e}\n{seat_json}"));
    harness_command(&seat, appended)
}

pub fn laptop(name: &str) -> Laptop {
    Laptop::new(&tmp(name))
}

pub fn text(o: &std::process::Output) -> String {
    format!("status {:?}, stdout {:?}, stderr {}", o.status.code(), String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
}

pub fn docker_runs(lap: &Laptop) -> Vec<Vec<String>> {
    lap.calls().into_iter().filter(|c| c.first().is_some_and(|w| w == "run")).collect()
}

/// Runs the seat through the real `af-remote` and returns the laptop, asserting it was accepted
/// (exit 0, the rig container started), and the command after the image.
pub fn accepted(name: &str, seat_json: &str) -> (Laptop, Vec<String>) {
    let lap = laptop(name);
    let o = lap.run("run", &bundle_with(seat_json));
    assert_eq!(o.status.code(), Some(0), "{name}: the seat is accepted: {}\n{seat_json}", text(&o));
    let runs = lap.runs_named(SEAT);
    assert_eq!(runs.len(), 1, "{name}: one rig container: {:?}", lap.calls());
    let at = runs[0].iter().position(|a| a == RIG_IMAGE).expect("the rig image");
    let cmd = runs[0][at + 1..].to_vec();
    (lap, cmd)
}

/// Asserts the seat is refused: exit 2, nothing on standard output, no `docker run`, and a note
/// on standard error that names `offender`.
pub fn refused(name: &str, seat_json: &str, offender: &str) {
    let lap = laptop(name);
    let o = lap.run("run", &bundle_with(seat_json));
    assert_eq!(o.status.code(), Some(2), "{name}: refused: {}\n{seat_json}", text(&o));
    assert!(o.stdout.is_empty(), "{name}: nothing on standard output: {}", text(&o));
    assert!(docker_runs(&lap).is_empty(), "{name}: refused before any docker run: {:?}", lap.calls());
    assert!(String::from_utf8_lossy(&o.stderr).contains(offender), "{name}: the note names {offender:?}: {}", text(&o));
}

/// `cmd` without every occurrence of the word `word`.
pub fn without(cmd: &[String], word: &str) -> Vec<String> {
    cmd.iter().filter(|a| a.as_str() != word).cloned().collect()
}

/// `cmd` with each word `from` replaced by `to`.
pub fn renamed(cmd: &[String], from: &str, to: &str) -> Vec<String> {
    cmd.iter().map(|a| if a == from { to.to_string() } else { a.clone() }).collect()
}

pub fn has(cmd: &[String], word: &str) -> bool {
    cmd.iter().any(|a| a == word)
}
