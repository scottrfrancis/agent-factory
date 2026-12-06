//! Acceptance tests for B-56, the gate's side (docs/plan.md#line-g-on-bladerunner14): once the
//! gate accepts part 1 of a rerun, it runs `aoc-intake rerun DD 2` with the same rigs the rerun
//! issue's `rig:<name>` labels name, in the order the issue lists them. Standard library plus
//! `factory-core` and `serde_json`.
//!
//! The spec names no Rust items, so these tests run the real `aoc-gate puzzle` program, one pass
//! per run, against fakes on its PATH, as B-50's tests do, with the fake intake
//! (`AOC_INTAKE_BIN`) logging its arguments. The ledger is seeded with an accepted answer, 42,
//! and every step of it done, so only the rerun is handled.
//!
//! Behavior fixed:
//! * A rerun of part 1 labelled `rig:rig-a` and `rig:rig-c` that prints the accepted answer is
//!   accepted, its issue closed, and the intake run once as `rerun 07 2 rig-a rig-c`.
//! * Without `rig:` labels the intake runs as `rerun 07 2`, as B-42 left it.
//! * A rerun answered `too-low`, or an accepted rerun of part 2, runs no intake, with or without
//!   `rig:` labels.
//! * None of this sends a request to AoC.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use factory_core::{HASAMI_ACCOUNT, PuzzleIssue, ResultComment, SCOTT_ACCOUNT, Verdict};
use serde_json::json;

const BASE: &str = "0123456789abcdef0123456789abcdef01234567";
const C1: &str = "89abcdef0123456789abcdef0123456789abcdef";
const C2: &str = "1111111111111111111111111111111111111111";

static N: AtomicUsize = AtomicUsize::new(0);

const FAKE_GH: &str = r##"#!/bin/sh
F=__F__
echo "$*" >> $F/gh.log
case "$1 $2" in
  "issue list")
    label=
    prev=
    for a in "$@"; do [ "$prev" = --label ] && label=$a; prev=$a; done
    if [ -f "$F/list-$label.json" ]; then cat "$F/list-$label.json"; else echo '[]'; fi;;
  "pr create") cat > /dev/null; echo https://github.com/scottrfrancis/agent-factory-data/pull/1;;
  "pr merge")
    if [ -f "$F/merge-fails" ]; then echo "Pull request is not mergeable: the merge commit cannot be cleanly created" >&2; exit 1; fi;;
  *) cat > /dev/null 2>&1 || true;;
esac
exit 0
"##;

const FAKE_GIT: &str = r##"#!/bin/sh
F=__F__
echo "$*" >> $F/git.log
while [ "$1" = "-C" ]; do shift; shift; done
case "$1" in
  clone) mkdir -p 2026/rigs/rig-a/day-07 2026/rigs/rig-a/day-08;;
  rev-parse) echo __BASE__;;
esac
exit 0
"##;

const FAKE_DOCKER: &str = r##"#!/bin/sh
F=__F__
echo "$*" >> $F/docker.log
case " $* " in
  *" --name "*) if [ -f "$F/print" ]; then cat "$F/print"; else echo 41; fi; exit 0;;
  *" cargo metadata "*) cat $F/metadata.json; exit 0;;
esac
exit 0
"##;

const FAKE_CURL: &str = r##"#!/bin/sh
F=__F__
echo "$*" >> $F/curl.log
cat > /dev/null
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

/// One puzzle issue of the data repo: its result comment and, when `verdict` is given, the
/// gate's verdict on that commit.
struct Part {
    issue: u64,
    day: u8,
    part: u8,
    commit: &'static str,
    verdict: Option<&'static str>,
    labels: Vec<&'static str>,
}

impl Part {
    fn branch(&self) -> String {
        format!("solve/day-{:02}-rig-a", self.day)
    }

    fn json(&self) -> serde_json::Value {
        let body = PuzzleIssue {
            day: self.day,
            part: self.part,
            input: format!("2026/day-{:02}/input.txt", self.day),
            url: format!("https://adventofcode.com/2026/day/{}", self.day),
            text: "Double it.\n".into(),
        }
        .render();
        let result = ResultComment {
            kind: "puzzle".into(),
            part: Some(self.part),
            rig: "rig-a".into(),
            branch: self.branch(),
            base: BASE.into(),
            commit: self.commit.into(),
            answer: Some("42".into()),
            tests: None,
        };
        let mut comments = vec![json!({ "author": { "login": SCOTT_ACCOUNT }, "body": result.render() })];
        if let Some(word) = self.verdict {
            let v = Verdict { commit: self.commit.into(), answer: Some("42".into()), result: word.into(), wait_seconds: None };
            comments.push(json!({ "author": { "login": HASAMI_ACCOUNT }, "body": v.render() }));
        }
        json!({
            "number": self.issue,
            "title": "t",
            "state": "OPEN",
            "author": { "login": HASAMI_ACCOUNT },
            "labels": self.labels.iter().map(|l| json!({ "name": l })).collect::<Vec<_>>(),
            "body": body,
            "comments": comments,
        })
    }
}

struct Pass {
    out: Output,
}

impl Pass {
    fn stdout(&self) -> String {
        String::from_utf8_lossy(&self.out.stdout).trim().to_string()
    }
    fn stderr(&self) -> String {
        String::from_utf8_lossy(&self.out.stderr).to_string()
    }
}

/// A gate's state directory and fakes, kept across passes.
struct World {
    fakes: PathBuf,
    bin: PathBuf,
    home: PathBuf,
    af: PathBuf,
}

impl World {
    fn new(parts: &[Part], ledger: &[&str]) -> World {
        let root = std::env::temp_dir().join(format!("b56-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        let _ = fs::remove_dir_all(&root);
        let w = World { fakes: root.join("fakes"), bin: root.join("bin"), home: root.join("home"), af: root.join("af") };
        for d in [&w.fakes, &w.bin, &w.home, &w.af] {
            fs::create_dir_all(d).unwrap();
        }
        script(&w.bin, "gh", FAKE_GH, &w.fakes);
        script(&w.bin, "git", FAKE_GIT, &w.fakes);
        script(&w.bin, "docker", FAKE_DOCKER, &w.fakes);
        script(&w.bin, "curl", FAKE_CURL, &w.fakes);
        script(&w.bin, "fake-intake", FAKE_INTAKE, &w.fakes);
        let issues: Vec<_> = parts.iter().map(Part::json).collect();
        fs::write(w.fakes.join("list-puzzle.json"), serde_json::to_string(&issues).unwrap()).unwrap();
        fs::write(w.fakes.join("metadata.json"), METADATA).unwrap();
        for day in [7, 8] {
            let dir = w.af.join(format!("cache/aoc/2026/day-{day:02}"));
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("input.txt"), "21\n").unwrap();
        }
        let text: String = ledger.iter().map(|l| format!("{l}\n")).collect();
        fs::write(w.af.join("ledger.txt"), text).unwrap();
        w
    }

    fn set(&self, file: &str, on: bool) {
        let p = self.fakes.join(file);
        if on {
            fs::write(p, "").unwrap();
        } else {
            let _ = fs::remove_file(p);
        }
    }

    fn pass(&self) -> Pass {
        let path = format!("{}:{}", self.bin.display(), std::env::var("PATH").unwrap_or_default());
        let out = Command::new(env!("CARGO_BIN_EXE_aoc-gate"))
            .arg("puzzle")
            .env("PATH", path)
            .env("HOME", &self.home)
            .env("AF_HOME", &self.af)
            .env("GH_TOKEN", "x")
            .env("AOC_SESSION", "tok-0123456789")
            .env("AOC_USER_AGENT", "agent-factory-gate/0.1 (contact: author@example.invalid)")
            .env("AOC_INTAKE_BIN", self.bin.join("fake-intake"))
            .output()
            .expect("aoc-gate runs");
        Pass { out }
    }

    fn log(&self, name: &str) -> Vec<String> {
        fs::read_to_string(self.fakes.join(name)).unwrap_or_default().lines().map(String::from).collect()
    }
    fn gh(&self) -> Vec<String> {
        self.log("gh.log")
    }
    fn ledger(&self) -> Vec<String> {
        fs::read_to_string(self.af.join("ledger.txt")).unwrap_or_default().lines().map(String::from).collect()
    }
    fn done(&self, day: u8, part: u8, step: &str) -> bool {
        self.ledger().iter().any(|l| l == &format!("done {day} {part} {step}"))
    }
    fn position(&self, prefix: &str) -> Option<usize> {
        self.gh().iter().position(|l| l.starts_with(prefix))
    }
    fn count(&self, prefix: &str) -> usize {
        self.gh().iter().filter(|l| l.starts_with(prefix)).count()
    }
}


fn accepted_line(day: u8, part: u8, commit: &str) -> String {
    format!("accepted {day} {part} {commit} 42")
}

/// The ledger of a part accepted live whose every step is done.
fn done_ledger(day: u8, part: u8) -> Vec<String> {
    let mut v = vec![accepted_line(day, part, C1)];
    for step in ["verdict", "merged", "closed", "part2"] {
        v.push(format!("done {day} {part} {step}"));
    }
    v
}

fn rerun(issue: u64, part: u8, labels: &[&'static str]) -> Part {
    let mut l = vec!["puzzle", "rerun"];
    l.extend_from_slice(labels);
    Part { issue, day: 7, part, commit: C2, verdict: None, labels: l }
}

fn world(rerun: Part, part: u8, printed: &str) -> World {
    let ledger = done_ledger(7, part);
    let refs: Vec<&str> = ledger.iter().map(String::as_str).collect();
    let w = World::new(&[rerun], &refs);
    fs::write(w.fakes.join("print"), format!("{printed}\n")).unwrap();
    w
}

#[test]
fn an_accepted_part_1_rerun_opens_part_2s_rerun_with_the_same_rigs() {
    let w = world(rerun(20, 1, &["rig:rig-a", "rig:rig-c"]), 1, "42");
    let p = w.pass();
    assert_ne!(p.stdout(), "failed", "{}", p.stderr());
    assert_eq!(w.count("issue close 20 "), 1, "the rerun's issue is closed: {:?}", w.gh());
    assert_eq!(w.log("intake.log"), vec!["rerun 07 2 rig-a rig-c".to_string()]);
    assert!(w.log("curl.log").is_empty(), "requests to AoC: {:?}", w.log("curl.log"));
}

#[test]
fn one_named_rig_is_passed_alone() {
    let w = world(rerun(20, 1, &["rig:rig-b"]), 1, "42");
    let p = w.pass();
    assert_ne!(p.stdout(), "failed", "{}", p.stderr());
    assert_eq!(w.log("intake.log"), vec!["rerun 07 2 rig-b".to_string()]);
}

#[test]
fn a_rerun_without_rig_labels_opens_part_2s_rerun_for_every_rig_as_before() {
    let w = world(rerun(20, 1, &[]), 1, "42");
    let p = w.pass();
    assert_ne!(p.stdout(), "failed", "{}", p.stderr());
    assert_eq!(w.count("issue close 20 "), 1, "{:?}", w.gh());
    assert_eq!(w.log("intake.log"), vec!["rerun 07 2".to_string()]);
}

#[test]
fn a_rerun_that_is_not_accepted_opens_no_part_2_rerun_and_stays_open() {
    let w = world(rerun(20, 1, &["rig:rig-a", "rig:rig-c"]), 1, "41");
    let p = w.pass();
    assert_ne!(p.stdout(), "failed", "{}", p.stderr());
    assert_eq!(w.count("issue comment 20 "), 1, "the verdict is posted: {:?}", w.gh());
    assert_eq!(w.count("issue close"), 0, "{:?}", w.gh());
    assert!(w.log("intake.log").is_empty(), "{:?}", w.log("intake.log"));
    assert!(w.log("curl.log").is_empty());
}

#[test]
fn an_accepted_part_2_rerun_with_rigs_closes_its_issue_and_opens_nothing_more() {
    let w = world(rerun(21, 2, &["rig:rig-a", "rig:rig-c"]), 2, "42");
    let p = w.pass();
    assert_ne!(p.stdout(), "failed", "{}", p.stderr());
    assert_eq!(w.count("issue close 21 "), 1, "{:?}", w.gh());
    assert!(w.log("intake.log").is_empty(), "{:?}", w.log("intake.log"));
    assert!(w.log("curl.log").is_empty());
}
