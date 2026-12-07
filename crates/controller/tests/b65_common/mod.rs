//! Shared by the B-65 acceptance tests (docs/plan.md#line-g-on-bladerunner14): a copy of
//! b55_common (the fake laptop: a fake `docker`, `systemctl` and `systemd-inhibit` on
//! `af-remote`'s PATH, and a fake `ssh` for the controller; a minimal tar writer and reader; the
//! bundle of one seat) with these controls added: `wrapper-fails` (the fake `systemd-inhibit`
//! exits 1 instead of running `docker run`), `rig-run-exit` (the rig's `docker run` exits with
//! the status in the file and creates no container), `rig-exit` (the rig's `docker run` exits
//! with that status after its stream) and the ssh mode `vanish` (the container is gone before
//! `collect`).
//!
//! B-65 adds to the fake laptop `docker`: the model container's `--label` pairs are kept and
//! shown by `docker inspect af-llama` (`Config.Labels`), and a rig container's `seat.json` and
//! overlay are kept in the fake's directory as `seat.NAME.json` and `overlay.NAME.yml`.
//!
//! The fakes are shell scripts beside this file. Each call to the laptop's `docker` is logged
//! on one line with its arguments joined by the unit separator; [`Laptop::calls`] splits them.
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
    let d = std::env::temp_dir().join(format!("b65-{}-{}-{name}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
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
