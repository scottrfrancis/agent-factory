//! Acceptance tests for B-31's gate half (docs/plan.md#controller, #dry-run): a dry-run part's
//! crate lives under `dryrun/YYYY/rigs/<rig>/day-NN`, and the gate builds it from that path,
//! while a live crate is still built from `2026/rigs/<rig>/day-NN`. Standard library plus
//! `factory-core`, with the fakes of B-30: the real `aoc-gate puzzle` runs one pass against a
//! fake `gh`, `git` and `docker` on its PATH. The fake `docker` logs every command line; the
//! build's `--workdir /work/<crate path>` names the directory the gate builds in.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use factory_core::{HASAMI_ACCOUNT, PuzzleIssue, ResultComment, SCOTT_ACCOUNT};

const BASE: &str = "0123456789abcdef0123456789abcdef01234567";
const C1: &str = "89abcdef0123456789abcdef0123456789abcdef";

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
  *) cat > /dev/null 2>&1 || true;;
esac
exit 0
"##;

const FAKE_GIT: &str = r##"#!/bin/sh
F=__F__
echo "$*" >> $F/git.log
while [ "$1" = "-C" ]; do shift; shift; done
case "$1" in
  clone)
    mkdir -p dryrun/2025/day-07 dryrun/2025/rigs/rig-a/day-07 2026/rigs/rig-a/day-07
    echo 21 > dryrun/2025/day-07/input.txt
    echo '{"part1":"42","part2":"43"}' > dryrun/2025/day-07/answers.json;;
  rev-parse) echo __BASE__;;
esac
exit 0
"##;

const FAKE_DOCKER: &str = r##"#!/bin/sh
F=__F__
echo "$*" >> $F/docker.log
case " $* " in
  *" --name "*) echo 41; exit 0;;
  *" cargo metadata "*) cat $F/metadata.json; exit 0;;
esac
exit 0
"##;

fn metadata(root: &str) -> String {
    let dir = format!("/work/{root}/rigs/rig-a/day-07");
    format!(
        r##"{{"packages":[{{"name":"day07","version":"0.1.0","id":"day07 0.1.0 (path+file://{dir})","manifest_path":"{dir}/Cargo.toml","targets":[{{"kind":["bin"],"crate_types":["bin"],"name":"day07","src_path":"{dir}/src/main.rs"}}]}}],"workspace_members":["day07 0.1.0 (path+file://{dir})"],"target_directory":"{dir}/target","workspace_root":"{dir}","version":1}}"##
    )
}

fn tmp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("b31g-{}-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst), name));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

fn script(dir: &Path, name: &str, body: &str, fixed: &Path) {
    let body = body.replace("__F__", &fixed.display().to_string()).replace("__BASE__", BASE);
    let p = dir.join(name);
    fs::write(&p, body).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
}

fn json_str(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n"))
}

/// The docker command lines of one gate pass over a part 1 issue of day 7.
fn docker_lines(dry: bool) -> Vec<String> {
    let root = tmp(if dry { "dry" } else { "live" });
    let (fakes, bin, home, af) = (root.join("fakes"), root.join("bin"), root.join("home"), root.join("af"));
    for d in [&fakes, &bin, &home, &af] {
        fs::create_dir_all(d).unwrap();
    }
    script(&bin, "gh", FAKE_GH, &fakes);
    script(&bin, "git", FAKE_GIT, &fakes);
    script(&bin, "docker", FAKE_DOCKER, &fakes);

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
        branch: "solve/day-07-part-1-rig-a-i12-r1".into(),
        base: BASE.into(),
        commit: C1.into(),
        answer: Some("42".into()),
        tests: None,
    };
    let list = format!(
        "[{{\"number\":12,\"title\":\"t\",\"state\":\"OPEN\",\"author\":{{\"login\":\"{HASAMI_ACCOUNT}\"}},\"body\":{},\"comments\":[{{\"author\":{{\"login\":\"{SCOTT_ACCOUNT}\"}},\"body\":{}}}]}}]",
        json_str(&body),
        json_str(&result.render())
    );
    fs::write(fakes.join("list-puzzle.json"), list).unwrap();
    fs::write(fakes.join("metadata.json"), metadata(if dry { "dryrun/2025" } else { "2026" })).unwrap();
    let cache = af.join("cache/aoc/2026/day-07");
    fs::create_dir_all(&cache).unwrap();
    fs::write(cache.join("input.txt"), "21\n").unwrap();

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
    let lines: Vec<String> =
        fs::read_to_string(fakes.join("docker.log")).unwrap_or_default().lines().map(String::from).collect();
    assert!(
        lines.iter().any(|l| l.contains("cargo build --release --offline")),
        "no build ran; stdout {:?}, stderr {:?}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    lines
}

fn builds_in(lines: &[String], dir: &str) -> bool {
    lines
        .iter()
        .filter(|l| l.contains("cargo build"))
        .all(|l| l.split_whitespace().skip_while(|t| *t != "--workdir").nth(1) == Some(dir))
}

#[test]
fn a_dry_run_crate_is_built_from_its_dryrun_path() {
    let lines = docker_lines(true);
    assert!(builds_in(&lines, "/work/dryrun/2025/rigs/rig-a/day-07"), "{lines:#?}");
    assert!(
        lines.iter().all(|l| !l.contains("/work/2026/rigs")),
        "a dry-run crate is never taken from the event's path: {lines:#?}"
    );
}

#[test]
fn a_live_crate_is_still_built_from_2026_rigs() {
    let lines = docker_lines(false);
    assert!(builds_in(&lines, "/work/2026/rigs/rig-a/day-07"), "{lines:#?}");
}
