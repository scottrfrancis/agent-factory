//! Acceptance tests for B-50 (docs/plan.md#gate): the gate finishes an accepted part whose steps
//! after the verdict did not all run, and a failed merge no longer holds back closing the issue or
//! opening part 2. Standard library plus the workspace crates `factory-core` and `serde_json`.
//!
//! The spec names no Rust items, so these tests run the real `aoc-gate puzzle` program, one pass
//! per run, against fakes on its PATH, as B-30's tests do:
//!
//! * a fake `gh` that lists the issues from a file and logs every call; `gh pr merge` fails with
//!   a conflict while the file `merge-fails` exists;
//! * a fake `git`, a fake `docker` that prints what the file `print` holds (default 41), a fake
//!   `curl` that logs each request and answers that the answer is right, and a fake intake
//!   (`AOC_INTAKE_BIN`) that logs its arguments.
//!
//! The ledger is seeded with the lines an interrupted pass leaves: `accepted D P COMMIT ANSWER`
//! and `done D P STEP`. The program's own state directory is read back after each pass.
//!
//! Behavior fixed:
//! * A pass first finishes each accepted part whose ledger lacks a `done D P STEP` for one of
//!   `verdict`, `merged`, `closed`, `part2`: it runs the missing steps only, sends no request to
//!   AoC (no `curl`) and starts no container.
//! * A merge that fails does not stop the steps after it: the issue is closed, on part 1 part 2
//!   is opened, the ledger leaves `merged` undone and the pass prints `merge-failed`.
//! * Later passes retry the merge, and a success marks `merged` done.
//! * A part with every step done is left alone.
//! * The unfinished part is finished before a pending result is handled.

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
            "labels": [],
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
        let root = std::env::temp_dir().join(format!("b50-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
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

fn part1(verdict: Option<&'static str>) -> Part {
    Part { issue: 12, day: 7, part: 1, commit: C1, verdict }
}

fn part2(verdict: Option<&'static str>) -> Part {
    Part { issue: 14, day: 7, part: 2, commit: C1, verdict }
}

#[test]
fn an_accepted_part_with_only_its_verdict_done_is_merged_closed_and_part_two_opened_on_the_next_pass() {
    let acc = accepted_line(7, 1, C1);
    let w = World::new(&[part1(Some("accepted"))], &[&acc, "done 7 1 verdict"]);
    let p = w.pass();
    assert_ne!(p.stdout(), "failed", "{}", p.stderr());
    assert_ne!(p.stdout(), "merge-failed", "{}", p.stderr());

    let create = w.position("pr create").unwrap_or_else(|| panic!("no PR created; gh log {:?}; stdout {:?}", w.gh(), p.stdout()));
    assert!(w.gh()[create].contains("--head solve/day-07-rig-a"), "{:?}", w.gh());
    assert_eq!(w.count("pr merge"), 1, "{:?}", w.gh());
    assert_eq!(w.count("issue close 12 "), 1, "the issue is closed once: {:?}", w.gh());
    assert_eq!(w.log("intake.log"), vec!["part2 07".to_string()]);
    for step in ["merged", "closed", "part2"] {
        assert!(w.done(7, 1, step), "{step} not marked done: {:?}", w.ledger());
    }
    assert_eq!(w.count("issue comment"), 0, "the verdict was posted already: {:?}", w.gh());
}

#[test]
fn finishing_an_accepted_part_sends_no_request_to_aoc_and_starts_no_container() {
    let acc = accepted_line(7, 1, C1);
    let w = World::new(&[part1(Some("accepted"))], &[&acc, "done 7 1 verdict"]);
    let p = w.pass();
    assert_eq!(w.count("pr merge"), 1, "the part is finished: {:?}; stdout {:?}", w.gh(), p.stdout());
    assert!(w.log("curl.log").is_empty(), "requests to AoC: {:?}", w.log("curl.log"));
    assert!(w.log("docker.log").is_empty(), "containers: {:?}", w.log("docker.log"));
}

#[test]
fn a_merge_that_fails_on_part_one_still_closes_the_issue_and_opens_part_two_and_prints_merge_failed() {
    let acc = accepted_line(7, 1, C1);
    let w = World::new(&[part1(Some("accepted"))], &[&acc, "done 7 1 verdict"]);
    w.set("merge-fails", true);
    let p = w.pass();
    assert_eq!(p.stdout(), "merge-failed", "{}", p.stderr());
    assert_eq!(w.count("pr merge"), 1, "the merge was tried: {:?}", w.gh());
    assert_eq!(w.count("issue close 12 "), 1, "the issue is closed: {:?}", w.gh());
    assert_eq!(w.log("intake.log"), vec!["part2 07".to_string()], "part 2 is opened");
    assert!(w.done(7, 1, "closed"), "{:?}", w.ledger());
    assert!(w.done(7, 1, "part2"), "{:?}", w.ledger());
    assert!(!w.done(7, 1, "merged"), "merged must stay undone: {:?}", w.ledger());
    assert!(w.log("curl.log").is_empty(), "requests to AoC: {:?}", w.log("curl.log"));
}

#[test]
fn a_merge_that_fails_on_part_two_still_closes_the_issue_and_prints_merge_failed() {
    let acc = accepted_line(7, 2, C1);
    let w = World::new(&[part2(Some("accepted"))], &[&acc, "done 7 2 verdict"]);
    w.set("merge-fails", true);
    let p = w.pass();
    assert_eq!(p.stdout(), "merge-failed", "{}", p.stderr());
    assert_eq!(w.count("issue close 14 "), 1, "the issue is closed: {:?}", w.gh());
    assert!(w.done(7, 2, "closed"), "{:?}", w.ledger());
    assert!(!w.done(7, 2, "merged"), "{:?}", w.ledger());
    assert!(w.log("intake.log").is_empty(), "part 2 opens no part 3: {:?}", w.log("intake.log"));
}

#[test]
fn the_merge_is_retried_on_later_passes_until_it_succeeds_and_nothing_else_is_repeated() {
    let acc = accepted_line(7, 1, C1);
    let w = World::new(&[part1(Some("accepted"))], &[&acc, "done 7 1 verdict"]);
    w.set("merge-fails", true);
    assert_eq!(w.pass().stdout(), "merge-failed");
    assert_eq!(w.pass().stdout(), "merge-failed", "a second pass retries and fails again");
    assert_eq!(w.count("pr merge"), 2, "one merge try per pass: {:?}", w.gh());
    assert!(!w.done(7, 1, "merged"), "{:?}", w.ledger());

    w.set("merge-fails", false);
    let p = w.pass();
    assert_ne!(p.stdout(), "merge-failed", "{}", p.stderr());
    assert_ne!(p.stdout(), "failed", "{}", p.stderr());
    assert_eq!(w.count("pr merge"), 3, "{:?}", w.gh());
    assert!(w.done(7, 1, "merged"), "a successful retry marks merged done: {:?}", w.ledger());

    assert_eq!(w.count("issue close 12 "), 1, "closed once over all passes: {:?}", w.gh());
    assert_eq!(w.log("intake.log"), vec!["part2 07".to_string()], "part 2 opened once");
    assert_eq!(w.ledger().iter().filter(|l| l.starts_with("done 7 1 ")).count(), 4, "{:?}", w.ledger());
    assert!(w.log("curl.log").is_empty(), "requests to AoC: {:?}", w.log("curl.log"));

    // The part is finished now: another pass touches nothing.
    let before = w.gh().len();
    w.pass();
    assert_eq!(w.gh().len(), before + 1, "only the issue list: {:?}", w.gh());
}

#[test]
fn a_part_with_every_step_done_is_left_alone() {
    let acc = accepted_line(7, 1, C1);
    let w = World::new(
        &[part1(Some("accepted"))],
        &[&acc, "done 7 1 verdict", "done 7 1 merged", "done 7 1 closed", "done 7 1 part2"],
    );
    let ledger_before = w.ledger();
    let p = w.pass();
    assert_eq!(p.stdout(), "idle", "{}", p.stderr());
    for call in ["pr ", "issue close", "issue comment", "issue create"] {
        assert_eq!(w.count(call), 0, "{call}: {:?}", w.gh());
    }
    assert!(w.log("intake.log").is_empty(), "{:?}", w.log("intake.log"));
    assert!(w.log("curl.log").is_empty(), "{:?}", w.log("curl.log"));
    assert!(w.log("docker.log").is_empty(), "{:?}", w.log("docker.log"));
    assert_eq!(w.ledger(), ledger_before);
}

#[test]
fn a_submission_whose_merge_fails_closes_the_issue_opens_part_two_and_prints_merge_failed() {
    // The day 4 part 2 case: the gate submits, AoC accepts, then the merge fails on a conflict.
    let w = World::new(&[Part { issue: 12, day: 7, part: 1, commit: C1, verdict: None }], &[]);
    fs::write(w.fakes.join("print"), "42\n").unwrap();
    w.set("merge-fails", true);
    let p = w.pass();
    assert_eq!(p.stdout(), "merge-failed", "{}", p.stderr());
    assert_eq!(w.log("curl.log").len(), 1, "one submission to AoC: {:?}", w.log("curl.log"));
    assert!(w.ledger().contains(&accepted_line(7, 1, C1)), "{:?}", w.ledger());
    assert!(w.done(7, 1, "verdict"), "{:?}", w.ledger());
    assert_eq!(w.count("issue close 12 "), 1, "the issue is closed: {:?}", w.gh());
    assert_eq!(w.log("intake.log"), vec!["part2 07".to_string()], "part 2 is opened");
    assert!(w.done(7, 1, "closed") && w.done(7, 1, "part2"), "{:?}", w.ledger());
    assert!(!w.done(7, 1, "merged"), "{:?}", w.ledger());

    // The next pass retries the merge with no new submission.
    w.set("merge-fails", false);
    let p = w.pass();
    assert_ne!(p.stdout(), "failed", "{}", p.stderr());
    assert!(w.done(7, 1, "merged"), "{:?}", w.ledger());
    assert_eq!(w.log("curl.log").len(), 1, "no second submission: {:?}", w.log("curl.log"));
}

#[test]
fn an_unfinished_accepted_part_is_finished_before_a_pending_result_is_handled() {
    let acc = accepted_line(7, 1, C1);
    let w = World::new(
        &[part1(Some("accepted")), Part { issue: 13, day: 8, part: 1, commit: C2, verdict: None }],
        &[&acc, "done 7 1 verdict"],
    );
    let p = w.pass();
    assert_eq!(p.stdout(), "mismatch", "the pending result is answered after: {}", p.stderr());
    assert!(w.done(7, 1, "merged") && w.done(7, 1, "closed") && w.done(7, 1, "part2"), "{:?}", w.ledger());
    let closed = w.position("issue close 12 ").unwrap_or_else(|| panic!("{:?}", w.gh()));
    let answered = w.position("issue comment 13 ").unwrap_or_else(|| panic!("{:?}", w.gh()));
    assert!(closed < answered, "day 7 is finished first: {:?}", w.gh());
    assert!(w.log("curl.log").is_empty(), "the mismatch sends nothing to AoC: {:?}", w.log("curl.log"));
}
