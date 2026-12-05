//! Acceptance tests for B-30: the gate builds and scores a puzzle crate in the puzzle toolchain
//! image, as the controller does (docs/plan.md#gate). Standard library plus the workspace crate
//! `factory-core`, for the formats of the issue and its comments.
//!
//! The spec names no Rust items, so these tests run the real `aoc-gate` program, one pass per
//! run, against fakes on its PATH: a fake `gh` (it lists the issues in a file and logs the rest),
//! a fake `git` (a clone is an empty directory with the rig's crate directory in it) and a fake
//! `docker` (it logs every command line, answers `cargo metadata`, lets every other cargo
//! command succeed and prints a fixed answer for a solution binary run). Nothing touches the
//! network or a real Docker.
//!
//! What the tests fix:
//!
//! * `aoc-gate puzzle` runs every container it starts, the build, the metadata query and the
//!   run of the binary, from the image named by `AF_PUZZLE_TOOLCHAIN_IMAGE`, default
//!   `af-puzzle-toolchain:stage0`, and never from `AF_TOOLCHAIN_IMAGE`.
//! * `aoc-gate build` keeps using `AF_TOOLCHAIN_IMAGE`, default `af-toolchain:stage0`, and never
//!   starts the puzzle image.
//! * A dry-run puzzle issue is a puzzle too, so it takes the puzzle image as well.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use factory_core::{BuildIssue, HASAMI_ACCOUNT, PuzzleIssue, ResultComment, SCOTT_ACCOUNT};

const BASE: &str = "0123456789abcdef0123456789abcdef01234567";
const C1: &str = "89abcdef0123456789abcdef0123456789abcdef";
const PUZZLE_DEFAULT: &str = "af-puzzle-toolchain:stage0";
const BUILD_DEFAULT: &str = "af-toolchain:stage0";
const TEST_PATH: &str = "crates/aoc-gate/tests/b30_puzzle_image.rs";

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
  "pr create") cat > /dev/null; echo https://github.com/scottrfrancis/agent-factory/pull/1;;
  *) cat > /dev/null 2>&1 || true;;
esac
exit 0
"##;

const FAKE_GIT: &str = r##"#!/bin/sh
F=__F__
echo "$*" >> $F/git.log
while [ "$1" = "-C" ]; do shift; shift; done
case "$1" in
  clone) mkdir -p 2026/rigs/rig-a/day-07 crates/aoc-gate/tests;;
  rev-parse) echo __BASE__;;
  diff) printf 'A\t__TEST__\n';;
esac
exit 0
"##;

const FAKE_DOCKER: &str = r##"#!/bin/sh
F=__F__
echo "$*" >> $F/docker.log
case " $* " in
  *" --name "*) echo 41; exit 0;;
  *" cargo metadata "*) cat $F/metadata.json; exit 0;;
  *" cargo test "*"--test "*)
    # The first acceptance run is the red one on the base commit: it fails.
    if [ ! -f $F/red-done ]; then : > $F/red-done; exit 101; fi
    exit 0;;
esac
exit 0
"##;

const PUZZLE_METADATA: &str = r##"{"packages":[{"name":"day07","version":"0.1.0","id":"day07 0.1.0 (path+file:///work/2026/rigs/rig-a/day-07)","manifest_path":"/work/2026/rigs/rig-a/day-07/Cargo.toml","targets":[{"kind":["bin"],"crate_types":["bin"],"name":"day07","src_path":"/work/2026/rigs/rig-a/day-07/src/main.rs"}]}],"workspace_members":["day07 0.1.0 (path+file:///work/2026/rigs/rig-a/day-07)"],"target_directory":"/work/2026/rigs/rig-a/day-07/target","workspace_root":"/work/2026/rigs/rig-a/day-07","version":1}"##;

const BUILD_METADATA: &str = r##"{"packages":[{"name":"aoc-gate","version":"0.1.0","id":"aoc-gate 0.1.0 (path+file:///work/crates/aoc-gate)","manifest_path":"/work/crates/aoc-gate/Cargo.toml","targets":[]}],"workspace_members":["aoc-gate 0.1.0 (path+file:///work/crates/aoc-gate)"],"target_directory":"/work/target","workspace_root":"/work","version":1}"##;

fn tmp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("b30-{}-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst), name));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

fn script(dir: &Path, name: &str, body: &str, fixed: &Path) {
    let body = body
        .replace("__F__", &fixed.display().to_string())
        .replace("__BASE__", BASE)
        .replace("__TEST__", TEST_PATH);
    let p = dir.join(name);
    fs::write(&p, body).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
}

fn json_str(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n"))
}

fn issue_json(number: u64, author: &str, body: &str, comment: &str) -> String {
    format!(
        "[{{\"number\":{number},\"title\":\"t\",\"state\":\"OPEN\",\"author\":{{\"login\":\"{author}\"}},\"body\":{},\"comments\":[{{\"author\":{{\"login\":\"{SCOTT_ACCOUNT}\"}},\"body\":{}}}]}}]",
        json_str(body),
        json_str(comment)
    )
}

struct Run {
    out: Output,
    fakes: PathBuf,
}

impl Run {
    fn docker_lines(&self) -> Vec<String> {
        fs::read_to_string(self.fakes.join("docker.log")).unwrap_or_default().lines().map(String::from).collect()
    }
    fn stdout(&self) -> String {
        String::from_utf8_lossy(&self.out.stdout).trim().to_string()
    }
}

fn run(mode: &str, issues: (&str, String), metadata: &str, envs: &[(&str, &str)]) -> Run {
    let root = tmp(mode);
    let fakes = root.join("fakes");
    let bin = root.join("bin");
    let home = root.join("home");
    let af = root.join("af");
    for d in [&fakes, &bin, &home, &af] {
        fs::create_dir_all(d).unwrap();
    }
    script(&bin, "gh", FAKE_GH, &fakes);
    script(&bin, "git", FAKE_GIT, &fakes);
    script(&bin, "docker", FAKE_DOCKER, &fakes);
    fs::write(fakes.join(format!("list-{}.json", issues.0)), issues.1).unwrap();
    fs::write(fakes.join("metadata.json"), metadata).unwrap();
    let input = af.join("cache/aoc/2026/day-07");
    fs::create_dir_all(&input).unwrap();
    fs::write(input.join("input.txt"), "21\n").unwrap();

    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_aoc-gate"));
    cmd.arg(mode)
        .env_remove("AF_TOOLCHAIN_IMAGE")
        .env_remove("AF_PUZZLE_TOOLCHAIN_IMAGE")
        .env("PATH", path)
        .env("HOME", &home)
        .env("AF_HOME", &af)
        .env("GH_TOKEN", "x")
        .env("AOC_SESSION", "tok-0123456789")
        .env("AOC_USER_AGENT", "agent-factory-gate/0.1 (contact: author@example.invalid)")
        .env("AOC_INTAKE_BIN", "true");
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let out = cmd.output().expect("aoc-gate runs");
    Run { out, fakes }
}

fn puzzle_issue(dry: bool) -> (&'static str, String) {
    let (input, url) = if dry {
        ("dryrun/2025/day-07/input.txt", "https://adventofcode.com/2025/day/7")
    } else {
        ("2026/day-07/input.txt", "https://adventofcode.com/2026/day/7")
    };
    let issue = PuzzleIssue { day: 7, part: 1, input: input.into(), url: url.into(), text: "Double it.\n".into() };
    let body = if dry { issue.render_dry_run() } else { issue.render() };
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
    ("puzzle", issue_json(12, HASAMI_ACCOUNT, &body, &result.render()))
}

fn puzzle(envs: &[(&str, &str)]) -> Run {
    // The binary prints 41, not dev's 42: the gate answers `mismatch` and sends nothing to AoC.
    run("puzzle", puzzle_issue(false), PUZZLE_METADATA, envs)
}

fn build(envs: &[(&str, &str)]) -> Run {
    let issue = BuildIssue { id: "B-30".into(), spec: "docs/plan.md#gate".into(), depends_on: vec![] };
    let result = ResultComment {
        kind: "build".into(),
        part: None,
        rig: "rig-a".into(),
        branch: "build/b-30".into(),
        base: BASE.into(),
        commit: C1.into(),
        answer: None,
        tests: Some(TEST_PATH.into()),
    };
    run("build", ("build", issue_json(40, SCOTT_ACCOUNT, &issue.render(), &result.render())), BUILD_METADATA, envs)
}

/// The image of a `docker run` line: the argument before `cargo`, or the one the program's
/// container command puts before the solution's path. The fakes check by token, so a line
/// that names an image anywhere counts as using it.
fn uses(line: &str, image: &str) -> bool {
    line.split_whitespace().any(|t| t == image)
}

fn assert_all_in(r: &Run, image: &str, never: &[&str]) {
    let lines = r.docker_lines();
    assert!(!lines.is_empty(), "no container started; stdout {:?}", r.stdout());
    for l in &lines {
        assert!(uses(l, image), "not in {image}: {l}");
        for n in never {
            assert!(!uses(l, n), "started {n}: {l}");
        }
    }
}

#[test]
fn a_puzzle_is_built_and_run_in_the_puzzle_toolchain_image_by_default() {
    let r = puzzle(&[]);
    assert_eq!(r.stdout(), "mismatch", "{:?}", String::from_utf8_lossy(&r.out.stderr));
    assert_all_in(&r, PUZZLE_DEFAULT, &[BUILD_DEFAULT]);
    let lines = r.docker_lines();
    assert!(lines.iter().any(|l| l.contains("cargo build --release --offline")), "{lines:?}");
    assert!(lines.iter().any(|l| l.contains("--network none")), "{lines:?}");
}

#[test]
fn the_puzzle_image_comes_from_af_puzzle_toolchain_image() {
    let r = puzzle(&[("AF_PUZZLE_TOOLCHAIN_IMAGE", "my-puzzle:7")]);
    assert_eq!(r.stdout(), "mismatch");
    assert_all_in(&r, "my-puzzle:7", &[PUZZLE_DEFAULT, BUILD_DEFAULT]);
}

#[test]
fn af_toolchain_image_does_not_reach_a_puzzle() {
    let r = puzzle(&[("AF_TOOLCHAIN_IMAGE", "my-factory:3")]);
    assert_eq!(r.stdout(), "mismatch");
    assert_all_in(&r, PUZZLE_DEFAULT, &["my-factory:3", BUILD_DEFAULT]);

    let r = puzzle(&[("AF_TOOLCHAIN_IMAGE", "my-factory:3"), ("AF_PUZZLE_TOOLCHAIN_IMAGE", "my-puzzle:7")]);
    assert_all_in(&r, "my-puzzle:7", &["my-factory:3"]);
}

#[test]
fn a_dry_run_puzzle_takes_the_puzzle_image_too() {
    let issues = puzzle_issue(true);
    let r = run_dry(issues);
    assert_all_in(&r, PUZZLE_DEFAULT, &[BUILD_DEFAULT]);
}

fn run_dry(issues: (&'static str, String)) -> Run {
    // Same as `run`, with a `git` whose clone also holds the dry-run input and answers.
    let root = tmp("dry");
    let fakes = root.join("fakes");
    let bin = root.join("bin");
    let home = root.join("home");
    let af = root.join("af");
    for d in [&fakes, &bin, &home, &af] {
        fs::create_dir_all(d).unwrap();
    }
    let git = FAKE_GIT.replace(
        "clone) mkdir -p",
        "clone) mkdir -p dryrun/2025/day-07; echo 21 > dryrun/2025/day-07/input.txt; echo '{\"part1\":\"42\",\"part2\":\"43\"}' > dryrun/2025/day-07/answers.json; mkdir -p",
    );
    script(&bin, "gh", FAKE_GH, &fakes);
    script(&bin, "git", &git, &fakes);
    script(&bin, "docker", FAKE_DOCKER, &fakes);
    fs::write(fakes.join(format!("list-{}.json", issues.0)), issues.1).unwrap();
    fs::write(fakes.join("metadata.json"), PUZZLE_METADATA).unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
    let out = Command::new(env!("CARGO_BIN_EXE_aoc-gate"))
        .arg("puzzle")
        .env_remove("AF_TOOLCHAIN_IMAGE")
        .env_remove("AF_PUZZLE_TOOLCHAIN_IMAGE")
        .env("PATH", path)
        .env("HOME", &home)
        .env("AF_HOME", &af)
        .env("GH_TOKEN", "x")
        .env("AOC_SESSION", "tok-0123456789")
        .env("AOC_USER_AGENT", "agent-factory-gate/0.1 (contact: author@example.invalid)")
        .env("AOC_INTAKE_BIN", "true")
        .output()
        .expect("aoc-gate runs");
    Run { out, fakes }
}

#[test]
fn a_build_issue_is_still_built_in_the_factory_toolchain_image() {
    let r = build(&[]);
    assert_eq!(r.stdout(), "accepted", "{:?}", String::from_utf8_lossy(&r.out.stderr));
    assert_all_in(&r, BUILD_DEFAULT, &[PUZZLE_DEFAULT]);
}

#[test]
fn the_factory_image_comes_from_af_toolchain_image_and_the_puzzle_image_never_reaches_a_build() {
    let r = build(&[("AF_TOOLCHAIN_IMAGE", "my-factory:3"), ("AF_PUZZLE_TOOLCHAIN_IMAGE", "my-puzzle:7")]);
    assert_eq!(r.stdout(), "accepted");
    assert_all_in(&r, "my-factory:3", &["my-puzzle:7", PUZZLE_DEFAULT]);
}
