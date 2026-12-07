//! Acceptance tests for B-66, the gate's side (docs/plan.md#controller, "B-66 holds a part after a
//! rejection"): the gate reads the single result comment that names the lines that printed an
//! agreed answer, and submits no result comment posted before a rejection.
//!
//! The tests run the real `aoc-gate puzzle` program, one pass per run, against fakes on its PATH
//! as B-56's do, with the fake `gh` keeping each comment the gate posts in `$F/comments/<n>`.
//! Every result is a raw `factory-result v1` text, so the tests depend on no Rust type that B-66
//! may change. The fake docker prints the answer in `$F/print`, 42 here; the fake curl answers
//! every submission with the right-answer page.
//!
//! Interfaces fixed here (the controller's tests state the same ones):
//!
//! * `rigs:` is a new optional field of `factory-result v1` for a puzzle result. It follows `rig:`
//!   and lists the lines that printed the answer, as rig names separated by `, `, each once, with
//!   `rig:` among them. `rig:` is the line whose `branch:` and `commit:` the comment names, the
//!   one whose build the gate rebuilds, runs and merges. A result without `rigs:` parses as
//!   before. A result whose `rigs:` fails these rules (empty or odd names, a repeated name,
//!   names joined by `,` or a space alone, or no `rig:` among them) is not a result: the gate
//!   ignores it as it ignores any comment it cannot parse.
//! * The gate scores the other lines `rigs:` names without building them: each is correct, since
//!   it printed the answer the gate checked. The accepted row on `gate.jsonl` lists them in
//!   `scores` as `{"rig": <name>, "correct": true}`. A result without `rigs:` scores the other
//!   rigs by their own results, as before.
//! * A rejection is a verdict of `too-high`, `too-low` or `wrong`. A puzzle result posted before
//!   a rejection on the thread is never pending, whether or not it has a verdict of its own. A
//!   result after the newest rejection is pending as before, oldest first. `factory-feedback v1`
//!   comments are ignored.
//!
//! A note for the solver on the type: about thirty existing tests build `ResultComment` with a
//! struct literal, and none may change, so the struct keeps its fields as they are. Carry `rigs`
//! in a new type or parse path, not as a new field of `ResultComment`. These tests read and write
//! raw comment text and fit either way.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use factory_core::{HASAMI_ACCOUNT, PuzzleIssue, SCOTT_ACCOUNT, Verdict};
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
  "issue comment")
    mkdir -p $F/comments
    k=$(( $(ls $F/comments | wc -l) + 1 ))
    cat > $F/comments/$k;;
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
    fn new(_parts: &[()], ledger: &[&str]) -> World {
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
        let issues: Vec<serde_json::Value> = Vec::new();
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



const C3: &str = "3333333333333333333333333333333333333333";
const CG: &str = "4444444444444444444444444444444444444444";

fn result_raw(rig: &str, run: u32, commit: &str, answer: &str, rigs: Option<&str>) -> String {
    let rigs = rigs.map_or(String::new(), |r| format!("rigs: {r}\n"));
    format!(
        "factory-result v1\nkind: puzzle\npart: 1\nrig: {rig}\n{rigs}branch: solve/day-07-part-1-{rig}-i12-r{run}\nbase: {BASE}\ncommit: {commit}\nanswer: {answer}"
    )
}

fn verdict_raw(commit: &str, answer: &str, word: &str) -> String {
    Verdict { commit: commit.into(), answer: Some(answer.into()), result: word.into(), wait_seconds: None }.render()
}

const FEEDBACK: &str = "factory-feedback v1\nround: 1\nrejected: 42\nresult: too-high\nlow: none\nhigh: 42\nwrong: none\nlines: rig-a\ntime: 2026-12-07T05:00:00Z";

/// A live part 1 of day 7, issue 12, with `comments` as (author, body).
fn thread_world(comments: &[(&str, String)]) -> World {
    let body = PuzzleIssue {
        day: 7,
        part: 1,
        input: "2026/day-07/input.txt".into(),
        url: "https://adventofcode.com/2026/day/7".into(),
        text: "Double it.\n".into(),
    }
    .render();
    let comments: Vec<_> = comments.iter().map(|(a, b)| json!({ "author": { "login": a }, "body": b })).collect();
    let issue = json!({
        "number": 12, "title": "t", "state": "OPEN", "author": { "login": HASAMI_ACCOUNT },
        "labels": [{ "name": "puzzle" }], "body": body, "comments": comments,
    });
    let w = World::new(&[], &[]);
    fs::write(w.fakes.join("list-puzzle.json"), serde_json::to_string(&vec![issue]).unwrap()).unwrap();
    fs::write(w.fakes.join("print"), "42\n").unwrap();
    w
}

fn posted(w: &World) -> Vec<String> {
    let dir = w.fakes.join("comments");
    let n = fs::read_dir(&dir).map_or(0, |d| d.count());
    (1..=n).map(|i| fs::read_to_string(dir.join(i.to_string())).unwrap_or_default()).collect()
}

fn submissions(w: &World) -> usize {
    w.log("curl.log").len()
}

fn field<'a>(raw: &'a str, key: &str) -> Option<&'a str> {
    let prefix = format!("{key}: ");
    raw.lines().find_map(|l| l.strip_prefix(prefix.as_str()))
}

fn gate_rows(w: &World) -> Vec<serde_json::Value> {
    fs::read_to_string(w.af.join("gate.jsonl"))
        .unwrap_or_default()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

// ---- the single result comment ------------------------------------------------------------------

#[test]
fn an_agreed_answers_one_comment_is_submitted_once_and_scores_the_other_named_lines() {
    let w = thread_world(&[(SCOTT_ACCOUNT, result_raw("rig-a", 1, C1, "42", Some("rig-a, rig-b")))]);
    let p = w.pass();
    assert_eq!(p.stdout(), "accepted", "{}", p.stderr());
    assert!(submissions(&w) > 0, "the answer was sent to AoC once: {:?}", w.log("curl.log"));
    let sent = submissions(&w);
    assert!(w.ledger().contains(&format!("accepted 7 1 {C1} 42")), "{:?}", w.ledger());
    let v = posted(&w);
    assert_eq!(v.len(), 1, "one verdict, for the one comment: {v:?}");
    assert_eq!(field(&v[0], "commit"), Some(C1), "{}", v[0]);
    assert_eq!(field(&v[0], "result"), Some("accepted"), "{}", v[0]);
    assert_eq!(w.count("pr merge"), 1, "the first line's branch is merged: {:?}", w.gh());
    assert!(w.gh().iter().any(|l| l.contains("solve/day-07-part-1-rig-a-i12-r1")), "{:?}", w.gh());
    assert_eq!(w.log("intake.log").len(), 1, "part 2 opens once: {:?}", w.log("intake.log"));

    let accepted: Vec<_> = gate_rows(&w).into_iter().filter(|r| r["result"] == "accepted").collect();
    assert_eq!(accepted.len(), 1, "{:?}", gate_rows(&w));
    let scores = accepted[0]["scores"].as_array().expect("scores");
    assert!(scores.iter().any(|s| s["rig"] == "rig-b" && s["correct"] == true), "rig-b printed the answer: {scores:?}");
    assert!(scores.iter().all(|s| s["rig"] != "rig-a"), "the submitted line is not scored: {scores:?}");

    // A second pass finds nothing to send.
    let again = w.pass();
    assert_ne!(again.stdout(), "failed", "{}", again.stderr());
    assert_eq!(submissions(&w), sent, "never submitted twice: {:?}", w.log("curl.log"));
    assert_eq!(w.ledger().iter().filter(|l| l.starts_with("accepted ")).count(), 1, "{:?}", w.ledger());
}

#[test]
fn a_result_whose_rigs_field_breaks_the_rules_is_not_pending_and_the_next_valid_one_is() {
    let bad = |c: &str, rigs: &str| (SCOTT_ACCOUNT, result_raw("rig-a", 1, c, "42", Some(rigs)));
    let w = thread_world(&[
        bad(C1, "rig-b, rig-c"),    // rig: is not among them
        bad(C2, "rig-a, rig-a"),    // a repeated name
        bad(C3, "rig-a,rig-b"),     // no space after the comma
        bad(BAD4, "-x, rig-a"),     // a name that fails the pattern
        bad(BAD5, "rig-a rig-b"),   // spaces without commas
        (SCOTT_ACCOUNT, result_raw("rig-a", 1, CG, "42", Some("rig-a, rig-b"))),
    ]);
    let p = w.pass();
    assert_eq!(p.stdout(), "accepted", "{}", p.stderr());
    let v = posted(&w);
    assert_eq!(v.len(), 1, "{v:?}");
    assert_eq!(field(&v[0], "commit"), Some(CG), "the first result that parses is the one checked: {}", v[0]);
    assert!(w.ledger().contains(&format!("accepted 7 1 {CG} 42")), "{:?}", w.ledger());
}

const BAD4: &str = "5555555555555555555555555555555555555555";
const BAD5: &str = "6666666666666666666666666666666666666666";

// ---- the hold -------------------------------------------------------------------------------------

#[test]
fn a_result_posted_before_a_rejection_is_left_unsubmitted_whatever_the_word() {
    for word in ["too-high", "too-low", "wrong"] {
        let w = thread_world(&[
            (SCOTT_ACCOUNT, result_raw("rig-a", 1, C1, "42", Some("rig-a, rig-b"))),
            (SCOTT_ACCOUNT, result_raw("rig-a", 2, C2, "42", None)),
            (HASAMI_ACCOUNT, verdict_raw(C1, "42", word)),
        ]);
        let p = w.pass();
        assert_eq!(p.stdout(), "idle", "{word}: {}", p.stderr());
        assert_eq!(submissions(&w), 0, "{word}: the older result is not sent to AoC: {:?}", w.log("curl.log"));
        assert!(posted(&w).is_empty(), "{word}: and no verdict is posted for it: {:?}", posted(&w));
        assert!(w.ledger().is_empty(), "{word}: {:?}", w.ledger());
        assert!(!w.af.join("STOP").exists(), "a hold writes no STOP");
    }
}

#[test]
fn a_result_posted_after_the_rejection_is_submitted_ahead_of_older_unanswered_ones() {
    let w = thread_world(&[
        (SCOTT_ACCOUNT, result_raw("rig-a", 1, C1, "42", Some("rig-a, rig-b"))),
        (SCOTT_ACCOUNT, result_raw("rig-a", 2, C2, "42", None)),
        (HASAMI_ACCOUNT, verdict_raw(C1, "42", "too-low")),
        (SCOTT_ACCOUNT, FEEDBACK.to_string()),
        (SCOTT_ACCOUNT, result_raw("rig-a", 3, C3, "42", Some("rig-a, rig-c"))),
    ]);
    let p = w.pass();
    assert_eq!(p.stdout(), "accepted", "{}", p.stderr());
    let v = posted(&w);
    assert_eq!(v.len(), 1, "{v:?}");
    assert_eq!(field(&v[0], "commit"), Some(C3), "the result after the rejection is the one checked, not the older C2: {}", v[0]);
    assert!(w.ledger().contains(&format!("accepted 7 1 {C3} 42")), "{:?}", w.ledger());
}

#[test]
fn a_second_rejection_holds_every_result_posted_before_it() {
    // C2 was rejected in round 1, so C3, posted before that second rejection, stays unsent although
    // it has no verdict of its own, and the result after it is the one checked.
    let w = thread_world(&[
        (SCOTT_ACCOUNT, result_raw("rig-a", 1, C1, "42", None)),
        (HASAMI_ACCOUNT, verdict_raw(C1, "42", "too-high")),
        (SCOTT_ACCOUNT, FEEDBACK.to_string()),
        (SCOTT_ACCOUNT, result_raw("rig-a", 2, C2, "42", None)),
        (SCOTT_ACCOUNT, result_raw("rig-a", 3, C3, "42", None)),
        (HASAMI_ACCOUNT, verdict_raw(C2, "42", "too-low")),
        (SCOTT_ACCOUNT, result_raw("rig-a", 4, CG, "42", None)),
    ]);
    let p = w.pass();
    assert_eq!(p.stdout(), "accepted", "{}", p.stderr());
    let v = posted(&w);
    assert_eq!(v.len(), 1, "{v:?}");
    assert_eq!(field(&v[0], "commit"), Some(CG), "{}", v[0]);
}
