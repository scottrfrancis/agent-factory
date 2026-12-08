//! Acceptance tests for B-68, controller side (docs/plan.md#line-g-on-bladerunner14): a rig of
//! `config/rigs.toml` with `host = "bladerunner"` and the harness `pi` or `claude-code` is seated
//! through the remote runner, its `seat.json` names its harness, and its recorded stream is
//! counted as a local run's is. The real `controller` and `af-remote` binaries run as in
//! b65_server_config.rs: a fake `ssh` runs `af-remote` locally against the fake laptop of
//! tests/b68_common, whose fake `docker` prints the stream the test records in `stream.jsonl`.
//! The streams are made up, in each harness's event shape (pi's `turn_start`, `message_end` and
//! `tool_execution_*` events; Claude Code's `assistant`, `user` and `result` events), as the
//! recorded streams of b33_transcript.rs and b54_omp_harness.rs are. Rig A (Claude Code on dev)
//! stands beside rig G; the tests assert on rig G's row and on the laptop's calls, not on a
//! comment (B-59 posts a result only when two lines agree).
//!
//! Interfaces fixed by these tests (b68_remote_harnesses.rs fixes `af-remote`'s side):
//!
//! * The controller sends `"harness": "<rig's harness>"` in `seat.json` for a seat on
//!   BladeRunner14 whose harness is `pi` or `claude-code`. (Whether an omp seat names `omp` or
//!   leaves the key out is not pinned: `af-remote` reads a missing key as `omp`.)
//! * The seat reaches the laptop as a pi or Claude Code command, whatever the harness of the
//!   rig, and nothing runs on dev for it: one bundle is sent, for rig G.
//! * The model's `[pi]` table's `thinking` still travels as the seat's `thinking`, and pi gets it
//!   as `--thinking`.
//! * The row holds the harness's tokens by type and tool calls, read from the recorded stream by
//!   the rig's harness, and `counters` holds turns, tool calls and tokens, as for a local run.

#![allow(dead_code)]

mod b68_common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use b68_common::*;
use factory_core::{PuzzleIssue, ResultComment};
use serde_json::{Value, json};

const HASAMI: &str = "hasami-scootersoft";
const DATA: &str = "agent-factory-data";
const FACTORY: &str = "agent-factory";
const HOST: &str = "bladerunner14.test";
const WALL: u64 = 900;

fn rigs_toml(harness: &str) -> String {
    format!(
        r#"{{
  rigs = {{
    rig-a = {{ harness = "claude-code", model = "claude-opus-5-5", provider = "anthropic" }},
    rig-g = {{ harness = "{harness}", model = "qwen3.6-35b-a3b-mtp", provider = "llama", host = "bladerunner" }},
  }},
}}"#
    )
}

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
    fn new(name: &str, harness: &str, model_toml: &str) -> World {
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




// ---- the recorded streams ------------------------------------------------------------------

/// pi's events for two turns and one tool call: `bash` in the first. Tokens by type: input
/// 100 + 120, cache reads 50 + 150, output 20 + 10.
const PI: [&str; 13] = [
    r#"{"type":"session","version":3,"id":"p-1","cwd":"/work"}"#,
    r#"{"type":"agent_start"}"#,
    r#"{"type":"turn_start"}"#,
    r#"{"type":"message_end","message":{"role":"assistant","content":[{"type":"toolCall","id":"c1","name":"bash","arguments":{"command":"ls"}}],"usage":{"input":100,"output":20,"cacheRead":50,"cacheWrite":0,"totalTokens":170}}}"#,
    r#"{"type":"tool_execution_start","toolCallId":"c1","toolName":"bash","args":{"command":"ls"}}"#,
    r#"{"type":"tool_execution_end","toolCallId":"c1","toolName":"bash","result":{"content":[{"type":"text","text":"puzzle"}]},"isError":false}"#,
    r#"{"type":"turn_end"}"#,
    r#"{"type":"turn_start"}"#,
    r#"{"type":"message_end","message":{"role":"assistant","content":[{"type":"text","text":"Done."}],"usage":{"input":120,"output":10,"cacheRead":150,"cacheWrite":0,"totalTokens":280}}}"#,
    r#"{"type":"turn_end"}"#,
    r#"{"type":"agent_end"}"#,
    r#"{"type":"message_start","message":{"role":"user","content":[{"type":"text","text":"prompt"}]}}"#,
    r#"{"type":"message_end","message":{"role":"user","content":[{"type":"text","text":"prompt"}]}}"#,
];

/// Claude Code's events for two assistant messages and one tool call: `Bash` in the first.
/// The `result` event sums the usage: input 23, output 10, cache reads 4, cache writes 2.
const CLAUDE: [&str; 5] = [
    r#"{"type":"system","subtype":"init","session_id":"c-1","model":"qwen3.6-35b-a3b-mtp"}"#,
    r#"{"type":"assistant","message":{"id":"m1","role":"assistant","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls"}}],"usage":{"input_tokens":11,"output_tokens":7}}}"#,
    r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":"puzzle"}]}}"#,
    r#"{"type":"assistant","message":{"id":"m2","role":"assistant","content":[{"type":"text","text":"Done."}],"usage":{"input_tokens":12,"output_tokens":3}}}"#,
    r#"{"type":"result","subtype":"success","usage":{"input_tokens":23,"output_tokens":10,"cache_read_input_tokens":4,"cache_creation_input_tokens":2}}"#,
];

fn record(w: &World, lines: &[&str]) {
    fs::write(w.lap.f.join("stream.jsonl"), lines.join("\n") + "\n").unwrap();
}

/// The command after the image of the one rig container the laptop started.
fn laptop_command(w: &World) -> Vec<String> {
    let name = seat_of(w)["run"].as_str().unwrap().to_string();
    let runs = w.lap.runs_named(&name);
    assert_eq!(runs.len(), 1, "one rig container on the laptop: {:?}", w.lap.calls());
    let at = runs[0].iter().position(|a| a == RIG_IMAGE).expect("the rig image");
    runs[0][at + 1..].to_vec()
}

fn seat_of(w: &World) -> Value {
    let bundles = w.bundles();
    assert_eq!(bundles.len(), 1, "one bundle, for rig G: rig A runs on dev ({})", w.requests().join(", "));
    serde_json::from_str(&member(&bundles[0], "seat.json").expect("seat.json")).unwrap()
}

#[test]
fn a_pi_rig_on_bladerunner_is_seated_through_the_remote_runner_and_its_stream_is_counted() {
    let w = World::new("pi-pass", "pi", "[pi]\nthinking = \"low\"\n");
    record(&w, &PI);
    w.puzzle_issue(5, 12);
    w.run_ok(&[]);
    let seat = seat_of(&w);
    assert_eq!(seat["harness"], "pi", "the seat names its harness: {seat}");
    assert_eq!(seat["thinking"], "low", "the model's [pi] thinking travels as the seat's: {seat}");
    let cmd = laptop_command(&w);
    assert_eq!(cmd[..8], ["pi", "-p", "--mode", "json", "--provider", "llama", "--model", "qwen3.6-35b-a3b-mtp"], "{cmd:?}");
    assert!(has_pair(&cmd, "--thinking", "low"), "{cmd:?}");

    let stream = fs::read_to_string(w.g_run_dir(12).join("stream.jsonl")).expect("the stream is kept");
    assert_eq!(stream, PI.join("\n") + "\n", "the recorded stream, as the laptop printed it");

    let row = w.row("rig-g", 12);
    assert_eq!(row["harness"], "pi");
    assert_eq!(row["host"], "bladerunner", "{row}");
    assert!(row.get("dropout").is_none_or(Value::is_null), "{row}");
    assert_eq!((&row["tokens_input"], &row["tokens_cached"], &row["tokens_output"]), (&json!(220), &json!(200), &json!(30)), "{row}");
    assert_eq!(row["tool_calls"], 1, "{row}");
    assert_eq!(row["counters"]["turns"], 2, "a turn at each turn_start: {row}");
    assert_eq!(row["counters"]["tool_calls"], 1, "{row}");
    assert_eq!(row["counters"]["tokens"], 450, "input, output and cache of the assistant messages: {row}");
}

#[test]
fn a_claude_code_rig_on_bladerunner_is_seated_through_the_remote_runner_and_its_stream_is_counted() {
    let w = World::new("claude-pass", "claude-code", "");
    record(&w, &CLAUDE);
    w.puzzle_issue(5, 12);
    w.run_ok(&[]);
    let seat = seat_of(&w);
    assert_eq!(seat["harness"], "claude-code", "the seat names its harness: {seat}");
    let cmd = laptop_command(&w);
    assert_eq!(cmd[0], "claude", "{cmd:?}");
    assert!(has_pair(&cmd, "--model", "qwen3.6-35b-a3b-mtp") && cmd.iter().any(|a| a == "--bare"), "{cmd:?}");
    assert!(!cmd.iter().any(|a| a == "omp" || a == "pi"), "{cmd:?}");

    let stream = fs::read_to_string(w.g_run_dir(12).join("stream.jsonl")).expect("the stream is kept");
    assert_eq!(stream, CLAUDE.join("\n") + "\n", "the recorded stream, as the laptop printed it");

    let row = w.row("rig-g", 12);
    assert_eq!(row["harness"], "claude-code");
    assert_eq!(row["host"], "bladerunner", "{row}");
    assert!(row.get("dropout").is_none_or(Value::is_null), "{row}");
    assert_eq!(
        (&row["tokens_input"], &row["tokens_cached"], &row["tokens_cache_write"], &row["tokens_output"]),
        (&json!(23), &json!(4), &json!(2), &json!(10)),
        "the result event's usage: {row}"
    );
    assert_eq!(row["tool_calls"], 1, "{row}");
    assert_eq!(row["counters"]["turns"], 2, "a turn at each assistant message: {row}");
    assert_eq!(row["counters"]["tool_calls"], 1, "{row}");
    assert_eq!(row["counters"]["tokens"], 33, "the two messages' input and output: {row}");
}
