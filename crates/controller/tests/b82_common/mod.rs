//! Shared by the B-82 acceptance tests (docs/line-backlogs.md 2.4 to 2.6, 2.10 and 2.12, and
//! section 5's B-82): the fake laptop of b68_common (a fake `docker`, `systemctl` and
//! `systemd-inhibit` on `af-remote`'s PATH, and a fake `ssh` for the runner), a minimal tar writer,
//! and a [`World`] that holds one line of a factory home: a fake dev `docker`, a fake `gh` that
//! records a call, the fake `ssh`, the line's item bundles and the `af-line` process.
//!
//! # The item bundle (B-83 renders it, `af-line` reads it)
//!
//! `Item.bundle` names the item's directory: absolute, or relative to the line's directory
//! (`$AF_HOME/lines/<L>/`), where the controller renders it as `items/<id>/`. The runner reads
//! nothing else about the item: no issue, no `rigs.toml`, no graph file, no checkout.
//!
//! ```text
//! <bundle>/
//!   puzzle/                       puzzle.md and input.txt. On dev it is mounted read-only at /puzzle; on
//!                                 the laptop it is the `puzzle/` member of the seat's bundle.
//!   nodes/<node>/                 one directory per node, run in the order of their names. B-82 items
//!                                 have one node (graphs arrive with B-85). The node's id, such as `G1`,
//!                                 is the rig's position in the controls (`control.json`'s `rigs`).
//!     node.json                   the node's spec (below)
//!     prompt.md                   the user prompt; the harness reads it on its standard input (dev), and it
//!                                 is the build unit's `prompt.md` in the laptop's bundle
//!     layers/<file>...            the node's prompt layers, files directly in this directory. On dev the
//!                                 directory is mounted read-only at /layers when it exists; the harness's
//!                                 flags (`flags` in node.json) name files there. On the laptop,
//!                                 `layers/append-system-prompt.md` holds the adapters, and for a two-unit
//!                                 seat `layers/AGENTS.md` is the build unit's recipe.
//!     work/<file>...              optional starting files, copied into the item's crate before the node runs
//!     seat.json                   laptop nodes only: the seat's settings in B-55's format (`run`, `model`,
//!                                 `thinking`, `wall_seconds`, and `harness`, `server`, `omp` and `plan` when
//!                                 the seat has them). The runner sets `run` to the container's name, and
//!                                 uses the file's other fields as the seat's settings.
//!     plan/prompt.md              laptop two-unit seats only: the plan unit's prompt, and
//!     plan/layers/AGENTS.md       its recipe (the plan unit's `layers/` also holds its own adapters,
//!     plan/layers/append-system-prompt.md   the same bytes as the build unit's)
//! ```
//!
//! `node.json` is an object with the keys: `placement` (`dev` or `laptop`), `harness`, `model` and
//! `provider` for both, and for a dev node also `image`, `network`, `proxy_base_url`, `key_env` (the
//! name of the variable in dev's env file that holds the node's proxy key) and optionally `flags`
//! (an array of harness flags, passed as the Docker runner's layer flags). A laptop node needs no
//! more: the model, thinking and limits are in `seat.json`, and the key and host are
//! `AF_REMOTE_KEY` and `AF_REMOTE_HOST` in the env file. The item's `limits` (wall seconds and
//! tokens) are the node's limits. The container (dev) or the run (laptop) is named
//! `af-<line>-<id>-<node>` in lowercase, such as `af-g-g-0001-g1`, and a dev container carries the
//! labels `af.line=<L>` and `af.item=<id>`.
//!
//! A layer, for the item's `pin`, is any regular file under `nodes/<node>/` except `node.json` and
//! `seat.json`, named by its path relative to `nodes/`, such as `G1/prompt.md` or
//! `G1/layers/AGENTS.md`, and hashed as `controller::prompts::sha256_hex` of its bytes.
//!
//! # The run directory the runner writes
//!
//! `runs/<id>/<node>/` holds `prompt.md`, `stream.jsonl` and `stderr.log` (and `remote.json` for a
//! laptop node); `runs/<id>/crate/` holds the node's workspace after the run; `runs/<id>/layers.json`
//! is an object of the layers' hashes, by name.
#![allow(dead_code)]

use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

pub const FAKE_GH: &str = include_str!("fake-gh.sh");
pub const FAKE_DEV_DOCKER: &str = include_str!("fake-dev-docker.sh");
const FAKE_LAPTOP_DOCKER: &str = include_str!("fake-laptop-docker.sh");
const FAKE_SYSTEMCTL: &str = include_str!("fake-systemctl.sh");
const FAKE_INHIBIT: &str = include_str!("fake-inhibit.sh");
const FAKE_SSH: &str = include_str!("fake-ssh.sh");

/// A made-up omp stream: what the rig's container prints.
pub const STREAM: [&str; 6] = [
    r#"{"type":"session","version":3,"id":"s-1","cwd":"/work"}"#,
    r#"{"type":"agent_start"}"#,
    r#"{"type":"turn_start"}"#,
    r#"{"type":"message_end","message":{"role":"assistant","content":[{"type":"text","text":"Writing the plan."}],"usage":{"input":10,"output":5,"cacheRead":0,"cacheWrite":0,"totalTokens":15}}}"#,
    r#"{"type":"turn_end"}"#,
    r#"{"type":"agent_end"}"#,
];

/// The model file's bytes, and their SHA-256.
pub const MODEL_BYTES: &str = "made-up model weights\n";
pub const MODEL_SHA256: &str = "1d02b164c09159c6edea3f9b18fe23c9d15a655dc9e9383df4c7aa39ed20591b";
/// The pinned llama.cpp image (docs/plan.md, line G).
pub const LLAMA_IMAGE: &str = "ghcr.io/ggml-org/llama.cpp@sha256:7f8c400f41fee1d7599f54a3a1a81d5b52043de14b4809ae6c10dac1e75ffd41";
pub const RIG_IMAGE: &str = "af-puzzle:omp";
pub const MODEL_ALIAS: &str = "qwen3.6-35b-a3b-mtp";
/// The fake rig container's own start and end, as `docker inspect` gives them
/// (2026-12-08T03:00:00.250Z and 03:00:42.750Z), in seconds since the epoch.
pub const CONTAINER_START: f64 = 1796698800.25;
pub const CONTAINER_END: f64 = 1796698842.75;

static N: AtomicUsize = AtomicUsize::new(0);

pub fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("b82-{}-{}-{name}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

pub fn install(path: &Path, text: &str, subs: &[(&str, &str)]) {
    let mut text = text.to_string();
    for (from, to) in subs {
        text = text.replace(from, to);
    }
    fs::write(path, text).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

// ---- the laptop ------------------------------------------------------------------------------

/// The laptop's side: the fakes and `af-remote`'s home, under `root`.
///
/// Layout: `root/fake` holds the controls and logs, `root/fake/laptop-bin` the fake `docker`,
/// `systemctl` and `systemd-inhibit`, `root/af-remote` is `af-remote`'s home
/// (`AF_REMOTE_HOME`) and `root/model.gguf` is the model file (`AF_REMOTE_MODEL_FILE`).
pub struct Laptop {
    pub root: PathBuf,
    pub f: PathBuf,
    pub bin: PathBuf,
    pub af_home: PathBuf,
    pub model_file: PathBuf,
}

impl Laptop {
    pub fn new(root: &Path) -> Laptop {
        let f = root.join("fake");
        let bin = f.join("laptop-bin");
        let af_home = root.join("af-remote");
        let model_file = root.join("model.gguf");
        for d in [&f, &bin, &af_home, &root.join("home")] {
            fs::create_dir_all(d).unwrap();
        }
        let fs_ = f.display().to_string();
        let subs = [("__F__", fs_.as_str())];
        install(&bin.join("docker"), FAKE_LAPTOP_DOCKER, &subs);
        install(&bin.join("systemctl"), FAKE_SYSTEMCTL, &subs);
        install(&bin.join("systemd-inhibit"), FAKE_INHIBIT, &subs);
        fs::write(f.join("stream.jsonl"), STREAM.join("\n") + "\n").unwrap();
        fs::write(&model_file, MODEL_BYTES).unwrap();
        Laptop { root: root.to_path_buf(), f, bin, af_home, model_file }
    }

    /// The fake `ssh` for the controller's PATH: runs `af-remote` here.
    pub fn install_ssh(&self, dir: &Path) {
        let (f, h) = (self.f.display().to_string(), self.root.display().to_string());
        install(
            &dir.join("ssh"),
            FAKE_SSH,
            &[("__F__", f.as_str()), ("__H__", h.as_str()), ("__AFREMOTE__", env!("CARGO_BIN_EXE_af-remote"))],
        );
    }

    /// `af-remote` with only the environment sshd gives a forced command, plus the variables
    /// that point it at this laptop: `SSH_ORIGINAL_COMMAND` is `request`.
    pub fn command(&self, request: &str) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_af-remote"));
        c.env_clear()
            .env("HOME", self.root.join("home"))
            .env("PATH", format!("{}:/usr/bin:/bin", self.bin.display()))
            .env("AF_REMOTE_HOME", &self.af_home)
            .env("AF_REMOTE_MODEL_FILE", &self.model_file)
            .env("AF_REMOTE_MODEL_WAIT_SECONDS", "3")
            .env("SSH_ORIGINAL_COMMAND", request);
        c
    }

    /// Runs `request` with `stdin` and waits for it, for at most 60 seconds.
    pub fn run(&self, request: &str, stdin: &[u8]) -> Output {
        let mut cmd = self.command(request);
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = cmd.spawn().expect("af-remote starts");
        let mut input = child.stdin.take().unwrap();
        let data = stdin.to_vec();
        std::thread::spawn(move || {
            let _ = input.write_all(&data);
        });
        let mut out = child.stdout.take().unwrap();
        let mut err = child.stderr.take().unwrap();
        let o = std::thread::spawn(move || {
            let mut b = Vec::new();
            let _ = out.read_to_end(&mut b);
            b
        });
        let e = std::thread::spawn(move || {
            let mut b = Vec::new();
            let _ = err.read_to_end(&mut b);
            b
        });
        let deadline = Instant::now() + Duration::from_secs(60);
        let status = loop {
            if let Some(s) = child.try_wait().unwrap() {
                break s;
            }
            if Instant::now() > deadline {
                let _ = child.kill();
                panic!("af-remote {request:?} did not finish in 60 s");
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        Output { status, stdout: o.join().unwrap(), stderr: e.join().unwrap() }
    }

    pub fn control(&self, name: &str) {
        fs::write(self.f.join(name), "").unwrap();
    }

    pub fn file(&self, name: &str) -> String {
        fs::read_to_string(self.f.join(name)).unwrap_or_default()
    }

    /// Every call of the laptop's `docker`, each as its argument list (`run`, `--rm`, ...).
    pub fn calls(&self) -> Vec<Vec<String>> {
        self.file("laptop-docker.log")
            .lines()
            .map(|l| l.split('\u{1f}').filter(|s| !s.is_empty()).map(String::from).collect())
            .collect()
    }

    /// The calls of `docker run` that name the container `name`.
    pub fn runs_named(&self, name: &str) -> Vec<Vec<String>> {
        self.calls().into_iter().filter(|c| c.first().is_some_and(|w| w == "run") && has_pair(c, "--name", name)).collect()
    }

    /// Calls of `docker kill`, `stop` and `rm` that name `name`, as the fake logged them.
    pub fn stops_of(&self, name: &str) -> Vec<String> {
        self.file("laptop-stop.log").lines().filter(|l| l.split_whitespace().any(|w| w == name)).map(String::from).collect()
    }

    pub fn run_dir(&self, name: &str) -> PathBuf {
        self.af_home.join("runs").join(name)
    }
}

/// Whether `argv` holds `flag` immediately followed by `value`.
pub fn has_pair(argv: &[String], flag: &str, value: &str) -> bool {
    argv.windows(2).any(|w| w[0] == flag && w[1] == value)
}

/// The value after the first `flag`.
pub fn after<'a>(argv: &'a [String], flag: &str) -> Option<&'a str> {
    argv.windows(2).find(|w| w[0] == flag).map(|w| w[1].as_str())
}

/// Every value after a `flag`, such as the `--mount` specs.
pub fn all_after<'a>(argv: &'a [String], flag: &str) -> Vec<&'a str> {
    argv.windows(2).filter(|w| w[0] == flag).map(|w| w[1].as_str()).collect()
}

// ---- tar -----------------------------------------------------------------------------------

pub enum Kind {
    File(Vec<u8>),
    Dir,
    /// A symbolic link to this target.
    Link(String),
}

pub struct Entry {
    pub path: String,
    pub kind: Kind,
}

pub fn file(path: &str, text: &str) -> Entry {
    Entry { path: path.into(), kind: Kind::File(text.as_bytes().to_vec()) }
}

pub fn dir(path: &str) -> Entry {
    Entry { path: path.into(), kind: Kind::Dir }
}

pub fn link(path: &str, target: &str) -> Entry {
    Entry { path: path.into(), kind: Kind::Link(target.into()) }
}

fn octal(n: u64, width: usize) -> Vec<u8> {
    let mut s = format!("{n:0w$o}", w = width - 1).into_bytes();
    s.push(0);
    s
}

pub fn tar(entries: &[Entry]) -> Vec<u8> {
    let mut out = Vec::new();
    for e in entries {
        assert!(e.path.len() < 100, "a short path: {}", e.path);
        let mut h = [0u8; 512];
        h[..e.path.len()].copy_from_slice(e.path.as_bytes());
        let (flag, size, linkname, data): (u8, u64, &str, &[u8]) = match &e.kind {
            Kind::File(d) => (b'0', d.len() as u64, "", d),
            Kind::Dir => (b'5', 0, "", &[]),
            Kind::Link(t) => (b'2', 0, t, &[]),
        };
        h[100..108].copy_from_slice(&octal(if flag == b'5' { 0o755 } else { 0o644 }, 8));
        h[108..116].copy_from_slice(&octal(0, 8));
        h[116..124].copy_from_slice(&octal(0, 8));
        h[124..136].copy_from_slice(&octal(size, 12));
        h[136..148].copy_from_slice(&octal(1_796_000_000, 12));
        h[148..156].copy_from_slice(b"        ");
        h[156] = flag;
        h[157..157 + linkname.len()].copy_from_slice(linkname.as_bytes());
        h[257..263].copy_from_slice(b"ustar\0");
        h[263..265].copy_from_slice(b"00");
        let sum: u32 = h.iter().map(|b| u32::from(*b)).sum();
        h[148..154].copy_from_slice(format!("{sum:06o}").as_bytes());
        h[154] = 0;
        h[155] = b' ';
        out.extend_from_slice(&h);
        out.extend_from_slice(data);
        out.resize(out.len().div_ceil(512) * 512, 0);
    }
    out.extend_from_slice(&[0u8; 1024]);
    out
}

/// A tar's members as (path without a leading `./`, type flag, content), in order.
pub fn untar(bytes: &[u8]) -> Vec<(String, u8, Vec<u8>)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 512 <= bytes.len() {
        let h = &bytes[i..i + 512];
        if h.iter().all(|b| *b == 0) {
            break;
        }
        let text = |r: std::ops::Range<usize>| {
            let s = &h[r];
            let end = s.iter().position(|b| *b == 0).unwrap_or(s.len());
            String::from_utf8_lossy(&s[..end]).trim().to_string()
        };
        let name = text(0..100);
        let size = u64::from_str_radix(&text(124..136), 8).unwrap_or(0) as usize;
        let flag = if h[156] == 0 { b'0' } else { h[156] };
        let start = i + 512;
        let data = bytes.get(start..start + size).unwrap_or_default().to_vec();
        out.push((name.trim_start_matches("./").to_string(), flag, data));
        i = start + size.div_ceil(512) * 512;
    }
    out
}

/// A member's text, or `None` when the tar has no regular file of that path.
pub fn member(members: &[(String, u8, Vec<u8>)], path: &str) -> Option<String> {
    members.iter().find(|(p, f, _)| p == path && *f == b'0').map(|(_, _, d)| String::from_utf8_lossy(d).into_owned())
}

// ---- a seat's bundle -----------------------------------------------------------------------

pub const PROMPT: &str = "Solve day 5 part 1 of the puzzle.\n";
pub const RECIPE: &str = "The recipe.\n";
pub const ADAPTER: &str = "ADAPTER-G\n";
pub const PUZZLE_TEXT: &str = "Double the number you are given.\n";

pub fn seat_json(run: &str) -> String {
    format!(r#"{{"run":"{run}","model":"{MODEL_ALIAS}","thinking":"high","wall_seconds":600}}"#)
}

/// The bundle of a seat: `seat.json`, `prompt.md`, `work/` (the workspace), `puzzle/` and `layers/`.
pub fn bundle_with(seat: &str) -> Vec<u8> {
    tar(&[
        file("seat.json", seat),
        file("prompt.md", PROMPT),
        dir("work/"),
        file("work/CLAUDE.md", RECIPE),
        file("work/AGENTS.md", RECIPE),
        dir("puzzle/"),
        file("puzzle/puzzle.md", PUZZLE_TEXT),
        file("puzzle/input.txt", "21\n"),
        dir("layers/"),
        file("layers/append-system-prompt.md", ADAPTER),
    ])
}

pub fn bundle(run: &str) -> Vec<u8> {
    bundle_with(&seat_json(run))
}

/// A `seat.json` with the optional `server` and `omp` tables (B-65).
pub fn seat_with(run: &str, server: Option<serde_json::Value>, omp: Option<serde_json::Value>) -> String {
    let mut v = serde_json::json!({ "run": run, "model": MODEL_ALIAS, "thinking": "high", "wall_seconds": 600 });
    if let Some(s) = server {
        v["server"] = s;
    }
    if let Some(o) = omp {
        v["omp"] = o;
    }
    v.to_string()
}

// ---- a line of a factory home ------------------------------------------------------------------

use std::process::{Child, ExitStatus};

use factory_core::line::{Control, Controller, Item, Limits, LineReader, LineResult, Op, Pin, Position};

/// The line these tests run, and its own proxy key's variable and value.
pub const LINE: &str = "G";
pub const OWN_VAR: &str = "LITELLM_KEY_RIG_G";
pub const OWN_KEY: &str = "sk-own-key-7f3a";
/// Keys that are not the line's own, planted in the env file. None may reach a container, the
/// `ssh` of the laptop, or a file of the line's directory.
pub const PLANTED: [(&str, &str); 5] = [
    ("GH_TOKEN", "ghp_planted_gh_token_91c"),
    ("LITELLM_KEY_RIG_OTHER", "sk-planted-other-line-55d"),
    ("ANTHROPIC_API_KEY", "sk-planted-anthropic-2be"),
    ("AF_BUILD_SECRET", "planted-build-secret-8aa"),
    ("OPENAI_API_KEY", "sk-planted-openai-0c4"),
];
pub const REMOTE_KEY_FILE: &str = "/keys/af-remote-ed25519";
pub const REMOTE_HOST: &str = "bladerunner14.test";

pub const DEV_STREAM: [&str; 3] = [
    r#"{"type":"system","subtype":"init"}"#,
    r#"{"type":"assistant","message":{"id":"m1","content":[{"type":"text","text":"done"}],"usage":{"input_tokens":5,"output_tokens":5}}}"#,
    r#"{"type":"result","subtype":"success"}"#,
];
pub const USER_PROMPT: &str = "Solve the day's part.\n";
pub const PUZZLE_MD: &str = "Double the number you are given.\n";

/// Where an item's one node runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Dev,
    /// A laptop seat; `two_unit` gives it a plan unit (B-71).
    Laptop { two_unit: bool },
}

/// The container's, or the laptop run's, name: `af-<line>-<id>-<node>` in lowercase.
pub fn cname(line: &str, id: &str, node: &str) -> String {
    format!("af-{line}-{id}-{node}").to_lowercase()
}

pub fn dev_name(id: &str) -> String {
    cname(LINE, id, "G1")
}

/// The pin of the bundle at `bundle`: its layers' hashes, by name.
pub fn pin_of(bundle: &Path) -> Pin {
    let mut layers = std::collections::BTreeMap::new();
    let nodes = bundle.join("nodes");
    fn walk(root: &Path, dir: &Path, out: &mut std::collections::BTreeMap<String, String>) {
        let mut es: Vec<_> = fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
        es.sort();
        for p in es {
            if p.is_dir() {
                walk(root, &p, out);
                continue;
            }
            let rel = p.strip_prefix(root).unwrap().to_string_lossy().into_owned();
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            let top = rel.matches('/').count() == 1;
            if top && (name == "node.json" || name == "seat.json") {
                continue;
            }
            out.insert(rel, controller::prompts::sha256_hex(&fs::read(&p).unwrap()));
        }
    }
    walk(&nodes, &nodes, &mut layers);
    Pin { commit: "c0ffee1".into(), layers }
}

/// A spawned `af-line`, killed when dropped.
pub struct Proc {
    pub child: Child,
}

impl Proc {
    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    /// Whether it is still running.
    pub fn alive(&mut self) -> bool {
        self.child.try_wait().unwrap().is_none()
    }

    /// Waits for it to exit by itself, for at most `secs`; kills it and panics after that.
    pub fn wait(&mut self, secs: u64) -> ExitStatus {
        let end = Instant::now() + Duration::from_secs(secs);
        loop {
            if let Some(s) = self.child.try_wait().unwrap() {
                return s;
            }
            if Instant::now() > end {
                let _ = self.child.kill();
                let _ = self.child.wait();
                panic!("af-line did not exit within {secs} s");
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// SIGKILL.
    pub fn kill9(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    /// SIGTERM, as systemd stops a unit.
    pub fn term(&self) {
        // The toolchain image has no kill program, so the shell's builtin sends it.
        let ok = Command::new("sh").args(["-c", &format!("kill -TERM {}", self.child.id())]).status().unwrap();
        assert!(ok.success(), "kill -TERM");
    }
}

impl Drop for Proc {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// One factory home with one line in it, the fakes and the fake laptop.
///
/// `root/home` is `HOME` (the env file is `root/home/.config/agent-factory/env`), `root/home/af`
/// is `AF_HOME`, `root/fake` holds the dev fakes' controls and logs and `root/fake/bin` their
/// scripts (`docker`, `gh` and `ssh`, first on the runner's `PATH`), and `root/laptop` is the
/// fake laptop of [`Laptop`].
pub struct World {
    pub root: PathBuf,
    pub home: PathBuf,
    pub af: PathBuf,
    pub dir: PathBuf,
    pub f: PathBuf,
    pub bin: PathBuf,
    pub lap: Laptop,
    pub ctl: Controller,
}

impl World {
    pub fn new(name: &str) -> World {
        let root = tmp(name);
        let home = root.join("home");
        let af = home.join("af");
        let dir = af.join(factory_core::line::LINES_DIR).join(LINE);
        let f = root.join("fake");
        let bin = f.join("bin");
        for d in [&af.join("logs"), &home.join(".config/agent-factory"), &bin] {
            fs::create_dir_all(d).unwrap();
        }
        let fs_ = f.display().to_string();
        install(&bin.join("docker"), FAKE_DEV_DOCKER, &[("__F__", fs_.as_str())]);
        install(&bin.join("gh"), FAKE_GH, &[("__F__", fs_.as_str())]);
        fs::write(f.join("stream.jsonl"), DEV_STREAM.join("\n") + "\n").unwrap();
        let lap = Laptop::new(&root.join("laptop"));
        lap.install_ssh(&bin);
        let ctl = Controller::open(&dir).unwrap();
        let w = World { root, home, af, dir, f, bin, lap, ctl };
        w.write_env(&w.dev_env());
        w
    }

    /// The env file of a dev line: its own key and keys that are not its own.
    pub fn dev_env(&self) -> Vec<(String, String)> {
        let mut v = vec![(OWN_VAR.to_string(), OWN_KEY.to_string())];
        v.extend(PLANTED.iter().map(|(k, x)| (k.to_string(), x.to_string())));
        v.push(("AF_REMOTE_KEY".into(), "/planted/remote-key".into()));
        v.push(("AF_REMOTE_HOST".into(), "planted-remote-host.test".into()));
        v
    }

    /// The env file of a laptop line: `AF_REMOTE_KEY` and `AF_REMOTE_HOST`, and keys that are not its own.
    pub fn laptop_env(&self) -> Vec<(String, String)> {
        let mut v = vec![("AF_REMOTE_KEY".to_string(), REMOTE_KEY_FILE.to_string()), ("AF_REMOTE_HOST".into(), REMOTE_HOST.into())];
        v.push(("LITELLM_KEY_RIG_OTHER".into(), "sk-planted-other-line-55d".into()));
        v.extend(PLANTED.iter().filter(|(k, _)| *k != "LITELLM_KEY_RIG_OTHER").map(|(k, x)| (k.to_string(), x.to_string())));
        v
    }

    /// Writes the env file, the way dev's is written: `KEY=value` lines, one with `export` and one quoted.
    pub fn write_env(&self, pairs: &[(String, String)]) {
        let mut text = String::from("# the factory's env file\n\n");
        for (i, (k, v)) in pairs.iter().enumerate() {
            match i % 3 {
                0 => text.push_str(&format!("export {k}={v}\n")),
                1 => text.push_str(&format!("{k}=\"{v}\"\n")),
                _ => text.push_str(&format!("{k}={v}\n")),
            }
        }
        fs::write(self.home.join(".config/agent-factory/env"), text).unwrap();
    }

    pub fn reader(&self) -> LineReader {
        LineReader::open(&self.dir).unwrap()
    }

    pub fn write_control(&self, c: &Control) {
        self.ctl.write_control(c).unwrap();
    }

    // ---- items ----

    /// Writes the item's bundle under `items/<id>/` and returns the item, not yet in the backlog.
    pub fn make(&self, id: &str, kind: Place) -> Item {
        let bundle = self.dir.join("items").join(id);
        let _ = fs::remove_dir_all(&bundle);
        let node = bundle.join("nodes/G1");
        for d in [bundle.join("puzzle"), node.join("layers")] {
            fs::create_dir_all(d).unwrap();
        }
        let w = |p: PathBuf, t: &str| {
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, t).unwrap();
        };
        w(bundle.join("puzzle/puzzle.md"), PUZZLE_MD);
        w(bundle.join("puzzle/input.txt"), "21\n");
        w(node.join("prompt.md"), USER_PROMPT);
        w(node.join("layers/append-system-prompt.md"), ADAPTER);
        match kind {
            Place::Dev => {
                w(node.join("layers/CLAUDE.md"), RECIPE);
                let spec = serde_json::json!({
                    "placement": "dev", "harness": "claude-code", "model": "claude-test", "provider": "anthropic",
                    "image": "af-puzzle:stage0", "network": "af-rigs", "proxy_base_url": "http://litellm:4000",
                    "key_env": OWN_VAR, "flags": ["--append-system-prompt-file", "/layers/append-system-prompt.md"],
                });
                w(node.join("node.json"), &spec.to_string());
            }
            Place::Laptop { two_unit } => {
                let spec = serde_json::json!({ "placement": "laptop", "harness": "omp", "model": MODEL_ALIAS, "provider": "llama" });
                w(node.join("node.json"), &spec.to_string());
                let mut seat = serde_json::json!({
                    "run": dev_name(id), "model": MODEL_ALIAS, "thinking": "off", "wall_seconds": 600,
                });
                if two_unit {
                    seat["plan"] = serde_json::json!({ "thinking": "high", "wall_seconds": 300 });
                    w(node.join("layers/AGENTS.md"), "BUILD RECIPE\n");
                    w(node.join("plan/prompt.md"), "Plan the day's part.\n");
                    w(node.join("plan/layers/AGENTS.md"), "PLAN RECIPE\n");
                    w(node.join("plan/layers/append-system-prompt.md"), ADAPTER);
                }
                w(node.join("seat.json"), &seat.to_string());
            }
        }
        let mut item = Item::new(id, 12, 2026, 5, 1);
        item.bundle = PathBuf::from("items").join(id);
        item.limits = Limits { wall_seconds: 600, tokens: 1_000_000 };
        item.pin = pin_of(&bundle);
        item
    }

    /// Appends the item to the backlog, at the back.
    pub fn push(&self, item: &Item) {
        self.ctl.append(&Op::Add { item: item.clone(), position: Position::Back }).unwrap();
    }

    /// Makes a dev item and adds it.
    pub fn add_dev(&self, id: &str) -> Item {
        let item = self.make(id, Place::Dev);
        self.push(&item);
        item
    }

    pub fn add_laptop(&self, id: &str, two_unit: bool) -> Item {
        let item = self.make(id, Place::Laptop { two_unit });
        self.push(&item);
        item
    }

    // ---- the process ----

    /// `af-line G --once` with this world's `HOME`, `AF_HOME` and `PATH`.
    pub fn once(&self) -> Proc {
        self.spawn(&[LINE, "--once"], &[])
    }

    /// `af-line` with `args` and extra environment variables. Its standard output and error go to
    /// `root/af-line.out` and `root/af-line.err`.
    pub fn spawn(&self, args: &[&str], env: &[(&str, &str)]) -> Proc {
        let mut c = Command::new(env!("CARGO_BIN_EXE_af-line"));
        c.args(args)
            .env_clear()
            .env("HOME", &self.home)
            .env("AF_HOME", &self.af)
            .env("PATH", format!("{}:/usr/bin:/bin", self.bin.display()))
            .stdin(Stdio::null())
            .stdout(fs::File::create(self.root.join("af-line.out")).unwrap())
            .stderr(fs::File::create(self.root.join("af-line.err")).unwrap());
        for (k, v) in env {
            c.env(k, v);
        }
        Proc { child: c.spawn().expect("af-line starts") }
    }

    /// What the runner said, for a failing assertion's message.
    pub fn said(&self) -> String {
        format!(
            "af-line stdout {:?}, stderr {:?}",
            fs::read_to_string(self.root.join("af-line.out")).unwrap_or_default(),
            fs::read_to_string(self.root.join("af-line.err")).unwrap_or_default()
        )
    }

    /// Polls `cond` every 20 ms for at most 60 seconds and panics, saying what the runner said.
    pub fn wait_for(&self, what: &str, cond: impl Fn() -> bool) {
        let end = Instant::now() + Duration::from_secs(60);
        while !cond() {
            if Instant::now() > end {
                panic!("timed out waiting for {what}; {}", self.said());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    // ---- the dev fakes ----

    pub fn started(&self, name: &str) -> bool {
        self.f.join(format!("started.{name}")).exists()
    }

    pub fn wait_started(&self, name: &str) {
        self.wait_for(&format!("container {name} to start"), || self.started(name));
    }

    /// Makes the container `name` wait after its first stream line, until [`World::release`].
    pub fn hold(&self, name: &str) {
        fs::write(self.f.join(format!("hold.{name}")), "").unwrap();
    }

    pub fn release(&self, name: &str) {
        fs::write(self.f.join(format!("release.{name}")), "").unwrap();
    }

    /// Every call of the dev `docker`, as its arguments.
    pub fn docker_calls(&self) -> Vec<Vec<String>> {
        fs::read_to_string(self.f.join("docker.log"))
            .unwrap_or_default()
            .lines()
            .map(|l| l.split('\u{1f}').filter(|s| !s.is_empty()).map(String::from).collect())
            .collect()
    }

    /// The calls of `docker run`.
    pub fn docker_runs(&self) -> Vec<Vec<String>> {
        self.docker_calls().into_iter().filter(|c| c.first().is_some_and(|w| w == "run")).collect()
    }

    /// The calls of `docker run` that name the container `name`.
    pub fn docker_runs_of(&self, name: &str) -> Vec<Vec<String>> {
        self.docker_runs().into_iter().filter(|c| has_pair(c, "--name", name)).collect()
    }

    /// The containers `docker kill` was sent, in order.
    pub fn kills(&self) -> Vec<String> {
        fs::read_to_string(self.f.join("docker-stop.log"))
            .unwrap_or_default()
            .lines()
            .filter_map(|l| l.strip_prefix("kill ").map(String::from))
            .collect()
    }

    /// A file the container `name` kept of what it saw (`prompt`, `puzzle`, `puzzle.md`, `layers`, `work`, `args`).
    pub fn seen(&self, name: &str, file: &str) -> String {
        fs::read_to_string(self.f.join(format!("seen.{name}")).join(file)).unwrap_or_default()
    }

    /// Whether the fake `gh` was run.
    pub fn gh_called(&self) -> bool {
        self.f.join("gh-called").exists()
    }

    // ---- the fake laptop ----

    /// The requests the fake `ssh` was asked for, each as the whole line (`collect NAME`, `run`, ...).
    pub fn ssh_cmds(&self) -> Vec<String> {
        self.lap.file("ssh-cmds.log").lines().map(String::from).collect()
    }

    /// The first word of each request, in order.
    pub fn ssh_words(&self) -> Vec<String> {
        self.ssh_cmds().iter().map(|l| l.split_whitespace().next().unwrap_or("").to_string()).collect()
    }

    // ---- results ----

    pub fn result(&self, id: &str) -> Option<LineResult> {
        self.reader().result(id).unwrap()
    }

    /// The result's `end` text, or `None` when the item has no result.
    pub fn end(&self, id: &str) -> Option<String> {
        self.result(id).map(|r| r.end.as_str().to_string())
    }

    pub fn wait_result(&self, id: &str) -> LineResult {
        self.wait_for(&format!("the result of {id}"), || self.result(id).is_some());
        self.result(id).unwrap()
    }

    /// The text of every file under `dir`, with its path.
    fn texts(dir: &Path, out: &mut Vec<(PathBuf, String)>) {
        let Ok(rd) = fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                Self::texts(&p, out);
            } else if let Ok(b) = fs::read(&p) {
                out.push((p, String::from_utf8_lossy(&b).into_owned()));
            }
        }
    }

    /// Asserts that no key that is not the line's own appears in a log of either fake `docker`,
    /// the fake `ssh`'s log or environment, or any file of the line's directory, and that no key,
    /// the line's own included, is in a file of the line's directory. `own` are the line's own values.
    pub fn assert_keys_stay_put(&self, own: &[&str]) {
        let mut anywhere = Vec::new();
        for d in [&self.f, &self.lap.root, &self.dir] {
            Self::texts(d, &mut anywhere);
        }
        for (k, v) in PLANTED.iter().chain([("AF_REMOTE_KEY", "/planted/remote-key"), ("AF_REMOTE_HOST", "planted-remote-host.test")].iter()) {
            if own.contains(v) {
                continue;
            }
            for (p, t) in &anywhere {
                assert!(!t.contains(v), "{k}'s value is in {}", p.display());
            }
        }
        let mut in_line = Vec::new();
        Self::texts(&self.dir, &mut in_line);
        for v in own {
            for (p, t) in &in_line {
                assert!(!t.contains(v), "the key {v} is written to {}", p.display());
            }
        }
    }
}

impl Drop for World {
    /// Ends the fake containers a killed runner left, so a test leaves no process behind.
    fn drop(&mut self) {
        for d in [self.f.join("ctr"), self.lap.f.join("laptop/ctr")] {
            let Ok(rd) = fs::read_dir(d) else { continue };
            for e in rd.flatten() {
                if e.path().extension().is_some_and(|x| x == "pid")
                    && let Ok(pid) = fs::read_to_string(e.path())
                {
                    let _ = Command::new("sh").args(["-c", &format!("kill {}", pid.trim())]).stderr(Stdio::null()).status();
                }
            }
        }
    }
}

/// The text of `results/<id>.json`, for a message.
pub fn run_dir_listing(w: &World, id: &str) -> String {
    let mut out = Vec::new();
    World::texts(&w.dir.join("runs").join(id), &mut out);
    out.iter().map(|(p, _)| p.display().to_string()).collect::<Vec<_>>().join("\n")
}
