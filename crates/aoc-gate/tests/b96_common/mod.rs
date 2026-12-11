//! Shared fixture for the B-96 tests: a gate home with one pending puzzle result, fakes for
//! `gh`, `git`, `docker`, `curl` and the intake on the gate's PATH, and helpers to start the real
//! `aoc-gate puzzle` program. Copied and trimmed from the B-50 tests; the spec names no Rust items.
//!
//! * `gh` lists the issues from a file, logs every call, and sleeps while the file `gh-hangs`
//!   exists (a run stuck inside the gate, holding whatever the gate holds).
//! * `docker` prints 42, the pending result's answer.
//! * `curl` is the fake AoC: it logs every submission, takes a second to answer (so two unlocked
//!   runs overlap), and answers that the answer is right.
#![allow(dead_code)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use factory_core::{HASAMI_ACCOUNT, PuzzleIssue, ResultComment, SCOTT_ACCOUNT};
use serde_json::json;

pub const BASE: &str = "0123456789abcdef0123456789abcdef01234567";
pub const C1: &str = "89abcdef0123456789abcdef0123456789abcdef";

static N: AtomicUsize = AtomicUsize::new(0);

const FAKE_GH: &str = r##"#!/bin/sh
F=__F__
echo "$*" >> $F/gh.log
[ -f "$F/gh-hangs" ] && sleep 40
case "$1 $2" in
  "issue list")
    label=
    prev=
    for a in "$@"; do [ "$prev" = --label ] && label=$a; prev=$a; done
    if [ -f "$F/list-$label.json" ]; then cat "$F/list-$label.json"; else echo '[]'; fi;;
  "pr create") cat > /dev/null; echo https://github.com/scottrfrancis/agent-factory-data/pull/1;;
  *) cat > /dev/null 2>&1 || true;;
esac
exit 0
"##;

const FAKE_GIT: &str = r##"#!/bin/sh
F=__F__
echo "$*" >> $F/git.log
while [ "$1" = "-C" ]; do shift; shift; done
case "$1" in
  clone) mkdir -p 2026/rigs/rig-a/day-07;;
  rev-parse) echo __BASE__;;
esac
exit 0
"##;

const FAKE_DOCKER: &str = r##"#!/bin/sh
F=__F__
echo "$*" >> $F/docker.log
case " $* " in
  *" --name "*) echo 42; exit 0;;
  *" cargo metadata "*) cat $F/metadata.json; exit 0;;
esac
exit 0
"##;

const FAKE_CURL: &str = r##"#!/bin/sh
F=__F__
echo "$*" >> $F/curl.log
cat > /dev/null
sleep 1
printf '%s' "<!DOCTYPE html><html><body><main><article><p>That's the right answer!  You are one gold star closer to restoring the invented lighthouse.</p></article></main></body></html>"
printf '\n__aoc_client_status__:200'
exit 0
"##;

const FAKE_INTAKE: &str = r##"#!/bin/sh
echo "$*" >> __F__/intake.log
exit 0
"##;

const METADATA: &str = r##"{"packages":[{"name":"day07","version":"0.1.0","id":"day07 0.1.0 (path+file:///work/2026/rigs/rig-a/day-07)","manifest_path":"/work/2026/rigs/rig-a/day-07/Cargo.toml","targets":[{"kind":["bin"],"crate_types":["bin"],"name":"day07","src_path":"/work/2026/rigs/rig-a/day-07/src/main.rs"}]}],"workspace_members":["day07 0.1.0 (path+file:///work/2026/rigs/rig-a/day-07)"],"target_directory":"/work/2026/rigs/rig-a/day-07/target","workspace_root":"/work/2026/rigs/rig-a/day-07","version":1}"##;

fn script(dir: &Path, name: &str, body: &str, fixed: &Path) {
    let body = body.replace("__F__", &fixed.display().to_string()).replace("__BASE__", BASE);
    let p = dir.join(name);
    fs::write(&p, body).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
}

fn pending_issue() -> serde_json::Value {
    let body = PuzzleIssue {
        day: 7,
        part: 1,
        input: "2026/day-07/input.txt".into(),
        url: "https://adventofcode.com/2026/day/7".into(),
        text: "Double it.\n".into(),
    }
    .render();
    let result = ResultComment {
        kind: "puzzle".into(),
        part: Some(1),
        rig: "rig-a".into(),
        branch: "solve/day-07-rig-a".into(),
        base: BASE.into(),
        commit: C1.into(),
        answer: Some("42".into()),
        tests: None,
    };
    json!({
        "number": 12,
        "title": "t",
        "state": "OPEN",
        "author": { "login": HASAMI_ACCOUNT },
        "labels": [],
        "body": body,
        "comments": [{ "author": { "login": SCOTT_ACCOUNT }, "body": result.render() }],
    })
}

pub struct World {
    pub root: PathBuf,
    pub fakes: PathBuf,
    pub bin: PathBuf,
    pub home: PathBuf,
    pub af: PathBuf,
}

impl World {
    /// A gate home with one pending result for day 7 part 1, an empty ledger, and an empty
    /// `state/` directory (no lock file in it).
    pub fn new() -> World {
        let root = std::env::temp_dir().join(format!("b96-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        let _ = fs::remove_dir_all(&root);
        let w = World { fakes: root.join("fakes"), bin: root.join("bin"), home: root.join("home"), af: root.join("af"), root };
        for d in [&w.fakes, &w.bin, &w.home, &w.af, &w.state()] {
            fs::create_dir_all(d).unwrap();
        }
        script(&w.bin, "gh", FAKE_GH, &w.fakes);
        script(&w.bin, "git", FAKE_GIT, &w.fakes);
        script(&w.bin, "docker", FAKE_DOCKER, &w.fakes);
        script(&w.bin, "curl", FAKE_CURL, &w.fakes);
        script(&w.bin, "fake-intake", FAKE_INTAKE, &w.fakes);
        fs::write(w.fakes.join("list-puzzle.json"), serde_json::to_string(&[pending_issue()]).unwrap()).unwrap();
        fs::write(w.fakes.join("metadata.json"), METADATA).unwrap();
        let dir = w.af.join("cache/aoc/2026/day-07");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("input.txt"), "21\n").unwrap();
        fs::write(w.af.join("ledger.txt"), "").unwrap();
        w
    }

    pub fn state(&self) -> PathBuf {
        self.af.join("state")
    }

    /// The gate's own lock file, as the spec names it.
    pub fn lock_path(&self) -> PathBuf {
        self.state().join("gate-puzzle.lock")
    }

    pub fn set(&self, file: &str, on: bool) {
        let p = self.fakes.join(file);
        if on {
            fs::write(p, "").unwrap();
        } else {
            let _ = fs::remove_file(p);
        }
    }

    /// `aoc-gate puzzle` as a command, not yet started.
    pub fn command(&self) -> Command {
        self.wrap(Command::new(env!("CARGO_BIN_EXE_aoc-gate")))
    }

    /// Adds the gate's environment to `c`. The gate's argument `puzzle` is added here too, so
    /// `c` may be a wrapper (`flock`) that is given the gate's path as its last argument.
    pub fn wrap(&self, mut c: Command) -> Command {
        let path = format!("{}:{}", self.bin.display(), std::env::var("PATH").unwrap_or_default());
        c.arg("puzzle")
            .env("PATH", path)
            .env("HOME", &self.home)
            .env("AF_HOME", &self.af)
            .env("GH_TOKEN", "x")
            .env("AOC_SESSION", "tok-0123456789")
            .env("AOC_USER_AGENT", "agent-factory-gate/0.1 (contact: author@example.invalid)")
            .env("AOC_INTAKE_BIN", self.bin.join("fake-intake"))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        c
    }

    pub fn spawn(&self) -> Child {
        self.command().spawn().expect("aoc-gate runs")
    }

    pub fn log(&self, name: &str) -> Vec<String> {
        fs::read_to_string(self.fakes.join(name)).unwrap_or_default().lines().map(String::from).collect()
    }

    pub fn ledger(&self) -> Vec<String> {
        fs::read_to_string(self.af.join("ledger.txt")).unwrap_or_default().lines().map(String::from).collect()
    }

    pub fn stopped(&self) -> bool {
        self.af.join("STOP").exists()
    }

    /// Polls `what` every 50 ms until it holds or `secs` pass.
    pub fn wait_until(&self, secs: u64, what: impl Fn() -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs(secs);
        while Instant::now() < end {
            if what() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        what()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// Waits for `child` for up to `secs`; `None` when it is still running (and it is killed).
pub fn finish_within(mut child: Child, secs: u64) -> Option<Output> {
    let end = Instant::now() + Duration::from_secs(secs);
    loop {
        if child.try_wait().unwrap().is_some() {
            return Some(child.wait_with_output().unwrap());
        }
        if Instant::now() > end {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

pub fn out_word(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

pub fn err_text(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).to_string()
}
