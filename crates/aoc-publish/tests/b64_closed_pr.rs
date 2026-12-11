//! Acceptance tests for B-64: a day whose earlier PR was closed without merging is published
//! again (docs/plan.md#publish). Every page, input line and source below is made up. The
//! harness is that of `b62_no_examples.rs`, copied here, with a fake `gh` that answers
//! `pr list` from a per-test file, `states` in the fake's call directory: each line is
//! `HEAD STATE` (for example `publish/day-05-full CLOSED`), and the fake prints the second field of
//! every line whose first field is the `--head` argument asked for, one per line. No line, or
//! no file, prints nothing.
//!
//! Interfaces these tests fix:
//!
//! * The existence check runs `gh pr list --repo scottrfrancis/agent-factory --state all
//!   --head publish/day-DD-full --json state --jq .[].state`, argument for argument (`.[].state` is
//!   one argument).
//! * Its output is one state per line. Blank output means no PR. A line that reads `OPEN` or
//!   `MERGED` makes the day `already-exists` (exit 0, no `pr create`). A day whose lines all
//!   read `CLOSED` is published as `opened`, with `pr create` called as before. Any other word
//!   on any line (`DRAFT`, `garbage`) fails the run: `failed`, exit 1, no `pr create`, no
//!   public branch, public `main` unmoved and no push to the private data repo.

#![allow(dead_code)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use aoc_publish::PUBLIC_REPO;

const P1: &str = "7001234";
const P2: &str = "8002345";

static N: AtomicUsize = AtomicUsize::new(0);

/// Unix seconds for 2026-12-`day` at `h:m` UTC.
fn dec(day: i64, h: i64, m: i64) -> i64 {
    ((20454 + 334 + day - 1) * 24 + h) * 3600 + m * 60
}

/// Day 5 is over at December 6, 05:00 UTC.
fn after_day5() -> i64 {
    dec(6, 7, 0)
}

fn tmp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!(
        "b64-{}-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst),
        name
    ));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_AUTHOR_NAME", "Seed")
        .env("GIT_AUTHOR_EMAIL", "seed@example.invalid")
        .env("GIT_COMMITTER_NAME", "Seed")
        .env("GIT_COMMITTER_EMAIL", "seed@example.invalid")
        .output()
        .expect("git starts");
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn seed_repo(root: &Path, name: &str) -> (PathBuf, PathBuf) {
    let bare = root.join(format!("{name}.git"));
    fs::create_dir_all(&bare).unwrap();
    git(&bare, &["init", "--bare", "-b", "main", "--quiet"]);
    let seed = root.join(format!("{name}-seed"));
    fs::create_dir_all(&seed).unwrap();
    git(&seed, &["init", "-b", "main", "--quiet"]);
    git(&seed, &["remote", "add", "origin", bare.to_str().unwrap()]);
    (bare, seed)
}

fn commit_push(seed: &Path, msg: &str) {
    git(seed, &["add", "-A"]);
    git(seed, &["commit", "--quiet", "-m", msg]);
    git(seed, &["push", "--quiet", "-u", "origin", "main"]);
}

// ---- fixture rows ----

struct Rec {
    rig: &'static str,
    part: u8,
    issue: u32,
    wall: f64,
    answer: &'static str,
}

impl Rec {
    fn path(&self) -> String {
        format!("2026/records/day-05-part-{}-i{}-{}-r1.jsonl", self.part, self.issue, self.rig)
    }
    fn row(&self) -> String {
        format!(
            concat!(
                "{{\"answer\":\"{answer}\",\"cost_usd\":1.5,\"day\":5,\"kind\":\"run\",",
                "\"mode\":\"live\",\"part\":{part},\"rig\":\"{rig}\",\"role\":\"solver\",\"run\":1,",
                "\"tokens_input\":1000,\"tokens_output\":2000,\"wall_seconds\":{wall}}}\n"
            ),
            answer = self.answer,
            part = self.part,
            rig = self.rig,
            wall = self.wall,
        )
    }
}

fn day5_records() -> Vec<Rec> {
    vec![
        Rec { rig: "rig-a", part: 1, issue: 11, wall: 6101.0, answer: P1 },
        Rec { rig: "rig-a", part: 2, issue: 12, wall: 6102.0, answer: P2 },
        Rec { rig: "rig-b", part: 1, issue: 11, wall: 6201.0, answer: P1 },
        Rec { rig: "rig-b", part: 2, issue: 12, wall: 6202.0, answer: P2 },
    ]
}

fn day5_ledger() -> String {
    let c = "0123456789abcdef0123456789abcdef01234567";
    format!("accepted 5 1 {c} {P1}\ndone 5 1 verdict\naccepted 5 2 {c} {P2}\n")
}

// ---- the cached day: made-up pages and input ----

/// Part 1's page: a three-line example block with entities (`3>4 [a]`, `<5 and 6`, `7 & 8`)
/// and a one-line block.
const PAGE1: &str = "<html><body><article><h2>--- Day 5: Widget Sorting ---</h2>\n\
<p>For example:</p>\n\
<pre><code>3&gt;4 [a]\n&lt;5 and 6  \n7 &amp; 8\n</code></pre>\n\
<p>A short one:</p>\n\
<pre><code>lone-line-example</code></pre>\n\
</article></body></html>\n";

/// Part 2's page: a two-line example block (`p2<first>`, `p2 second & third`).
const PAGE2: &str = "<html><body><article><h2>--- Part Two ---</h2>\n\
<pre><code>p2&lt;first&gt;\np2 second &amp; third\n</code></pre>\n\
</article></body></html>\n";

/// Four input lines, none blank.
const INPUT: &str = "qzx 4401\nwvu 7720\nrtp 1183\nmnb 9056\n";

/// The example block of part 1 as a source would hold it, indented.
const BLOCK1_IN_SOURCE: &str = "    3>4 [a]\n    <5 and 6\n    7 & 8\n";

// ---- the world ----

struct World {
    root: PathBuf,
    data_bare: PathBuf,
    data_seed: PathBuf,
    data: PathBuf,
    public_bare: PathBuf,
    public: PathBuf,
    af: PathBuf,
    home: PathBuf,
    bin: PathBuf,
    gh: PathBuf,
}

struct Out {
    code: i32,
    stdout: String,
    stderr: String,
}

const FAKE_GH: &str = r#"#!/usr/bin/env bash
dir="${FAKE_GH_DIR:?}"
n=$(ls "$dir" | grep -c '^call-[0-9]*$')
n=$((n+1))
f="$dir/call-$n"
printf '%s\n' "$@" > "$f"
cat > "$f.stdin" 2>/dev/null </dev/stdin || true
if [ "$1" = pr ] && [ "$2" = list ]; then
  head=""; prev=""
  for a in "$@"; do
    if [ "$prev" = --head ]; then head="$a"; fi
    prev="$a"
  done
  awk -v h="$head" '$1 == h { print $2 }' "$dir/states" 2>/dev/null
  exit 0
fi
echo "https://example.invalid/pull/1"
"#;

/// The workspace member that holds a rig's puzzle binary.
fn member(rig: &str, day: u8) -> String {
    if rig == "rig-b" { "solve".into() } else { format!("day{day:02}") }
}

/// The paths of every `src/` file of a crate, below the crate: what the PR copies.
fn src_paths(rig: &str, day: u8) -> Vec<String> {
    let m = member(rig, day);
    vec![
        "common/src/lib.rs".into(),
        "common/src/nested/util.rs".into(),
        format!("{m}/src/bin/extra.rs"),
        format!("{m}/src/main.rs"),
    ]
}

/// A Cargo workspace as the data repo holds it, with vendored crates and a `target/`.
fn crate_files(rig: &str, day: u8) -> Vec<(String, String)> {
    let base = format!("2026/rigs/{rig}/day-{day:02}");
    let m = member(rig, day);
    let mut v: Vec<(String, String)> = vec![
        (format!("{base}/Cargo.toml"), "[workspace]\nmembers = [\"common\"]\n".into()),
        (format!("{base}/Cargo.lock"), "# lock\n".into()),
        (format!("{base}/PLAN.md"), "PRIVATE-PLAN-MARKER\n".into()),
        (format!("{base}/input.txt"), "PRIVATE-INPUT-MARKER\n".into()),
        (format!("{base}/common/Cargo.toml"), "[package]\nname = \"common\"\n".into()),
        (format!("{base}/common/src/lib.rs"), format!("pub fn shared() {{}} // {rig} day {day}\n")),
        (format!("{base}/common/src/nested/util.rs"), "pub fn u() {}\n".into()),
        (format!("{base}/common/tests/t.rs"), "// COMMON-TEST-MARKER\n".into()),
        (format!("{base}/{m}/Cargo.toml"), "[package]\nname = \"sol\"\n".into()),
        (
            format!("{base}/{m}/src/main.rs"),
            format!("// {rig} day {day}\nfn main() {{ println!(\"done\"); }}\n"),
        ),
        (format!("{base}/{m}/src/bin/extra.rs"), "fn main() {}\n".into()),
        (format!("{base}/vendor/somecrate/src/lib.rs"), "// VENDOR-MARKER\n".into()),
        (format!("{base}/target/debug/build/x/src/gen.rs"), "// TARGET-MARKER\n".into()),
    ];
    v.sort();
    v
}

/// Where rig-a's `common/src/lib.rs` lives in the data repo, and in the PR.
const LIB_DATA: &str = "2026/rigs/rig-a/day-05/common/src/lib.rs";
const LIB_PR: &str = "2026/day-05/rig-a/common/src/lib.rs";

impl World {
    fn new(name: &str) -> World {
        let root = tmp(name);
        let (data_bare, data_seed) = seed_repo(&root, "data");
        write(&data_seed.join("README.md"), "data\n");
        commit_push(&data_seed, "init");
        let data = root.join("data-checkout");
        git(&root, &["clone", "--quiet", data_bare.to_str().unwrap(), data.to_str().unwrap()]);
        for rig in ["rig-a", "rig-b"] {
            for (p, t) in crate_files(rig, 5) {
                write(&data_seed.join(p), &t);
            }
        }
        for r in day5_records() {
            write(&data_seed.join(r.path()), &r.row());
        }
        commit_push(&data_seed, "records and crates");

        let (public_bare, public_seed) = seed_repo(&root, "public");
        write(&public_seed.join("README.md"), "public\n<!-- scorecard:start -->\n<!-- scorecard:end -->\n");
        write(&public_seed.join("config/publish.toml"), "lines = [\"rig-a\", \"rig-b\"]\n");
        commit_push(&public_seed, "init");
        let public = root.join("public-checkout");
        git(&root, &["clone", "--quiet", public_bare.to_str().unwrap(), public.to_str().unwrap()]);

        let af = root.join("af");
        write(&af.join("ledger.txt"), &day5_ledger());
        let cache = af.join("cache/aoc/2026/day-05");
        write(&cache.join("page-part1.html"), PAGE1);
        write(&cache.join("page-part2.html"), PAGE2);
        write(&cache.join("input.txt"), INPUT);
        let home = root.join("home");
        fs::create_dir_all(&home).unwrap();
        let bin = root.join("bin");
        let ghdir = root.join("gh-calls");
        fs::create_dir_all(&ghdir).unwrap();
        write(&bin.join("gh"), FAKE_GH);
        fs::set_permissions(bin.join("gh"), fs::Permissions::from_mode(0o755)).unwrap();
        World { root, data_bare, data_seed, data, public_bare, public, af, home, bin, gh: ghdir }
    }

    /// The PRs the fake `gh` reports, one `HEAD STATE` line each.
    fn states(&self, lines: &[&str]) {
        let mut t = lines.join("\n");
        t.push('\n');
        write(&self.gh.join("states"), &t);
    }

    fn data_main(&self) -> String {
        git(&self.data_bare, &["rev-parse", "main"])
    }

    fn cache(&self, file: &str) -> PathBuf {
        self.af.join("cache/aoc/2026/day-05").join(file)
    }

    fn run(&self, args: &[&str], now: i64) -> Out {
        let path = format!("{}:{}", self.bin.display(), std::env::var("PATH").unwrap_or_default());
        let mut c = Command::new(env!("CARGO_BIN_EXE_aoc-publish"));
        c.args(args)
            .env_clear()
            .env("PATH", path)
            .env("HOME", &self.home)
            .env("AF_HOME", &self.af)
            .env("AOC_DATA_DIR", &self.data)
            .env("AF_PUBLIC_DIR", &self.public)
            .env("AF_NOW", now.to_string())
            .env("FAKE_GH_DIR", &self.gh)
            .env("GIT_AUTHOR_NAME", "Publisher")
            .env("GIT_AUTHOR_EMAIL", "publisher@example.invalid")
            .env("GIT_COMMITTER_NAME", "Publisher")
            .env("GIT_COMMITTER_EMAIL", "publisher@example.invalid");
        let out = c.output().expect("aoc-publish starts");
        Out {
            code: out.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        }
    }

    fn gh_calls(&self) -> Vec<Vec<String>> {
        let mut calls = Vec::new();
        for n in 1.. {
            let f = self.gh.join(format!("call-{n}"));
            let Ok(text) = fs::read_to_string(&f) else { break };
            calls.push(text.lines().map(String::from).collect());
        }
        calls
    }

    fn public_branches(&self) -> Vec<String> {
        git(&self.public_bare, &["for-each-ref", "--format=%(refname:short)", "refs/heads/"])
            .lines()
            .map(String::from)
            .collect()
    }

    fn public_main(&self) -> String {
        git(&self.public_bare, &["rev-parse", "main"])
    }

    /// The files the PR branch adds to the public `main`, sorted.
    fn pr_files(&self, day: u8) -> Vec<String> {
        let branch = format!("publish/day-{day:02}-full");
        let mut v: Vec<String> = git(&self.public_bare, &["diff", "--name-only", "main", &branch])
            .lines()
            .map(String::from)
            .filter(|f| f != "README.md" && f != "2026/scoreboard.md")
            .collect();
        v.sort();
        v
    }

    /// A published file, byte for byte.
    fn pr_raw(&self, day: u8, path: &str) -> String {
        let out = Command::new("git")
            .arg("-C")
            .arg(&self.public_bare)
            .args(["show", &format!("publish/day-{day:02}-full:{path}")])
            .output()
            .expect("git starts");
        assert!(out.status.success(), "no {path} in the PR: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap()
    }

    fn seed_data(&self, path: &str, text: &str, msg: &str) {
        write(&self.data_seed.join(path), text);
        commit_push(&self.data_seed, msg);
    }
}

fn pr_list(day: u8) -> Vec<String> {
    [
        "pr",
        "list",
        "--repo",
        PUBLIC_REPO,
        "--state",
        "all",
        "--head",
        &format!("publish/day-{day:02}-full"),
        "--json",
        "state",
        "--jq",
        ".[].state",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

fn pr_create(day: u8) -> Vec<String> {
    [
        "pr",
        "create",
        "--repo",
        PUBLIC_REPO,
        "--base",
        "main",
        "--head",
        &format!("publish/day-{day:02}-full"),
        "--title",
        &format!("publish: day {day} solutions and scoreboard"),
        "--body-file",
        "-",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// The whole published tree of a day in these worlds: the scoreboard, the records, and for
/// each line its `src/` files and `PLAN.md` (the crates hold no `DECISION.md` or `README.md`,
/// and the data repo no book chapter).
fn src_files(day: u8, rigs: &[&str]) -> Vec<String> {
    let mut v = vec![
        format!("2026/day-{day:02}/scoreboard.md"),
        format!("2026/day-{day:02}/records.jsonl"),
    ];
    for r in rigs {
        v.push(format!("2026/day-{day:02}/{r}/PLAN.md"));
        for f in src_paths(r, day) {
            v.push(format!("2026/day-{day:02}/{r}/{f}"));
        }
    }
    v.sort();
    v
}

fn assert_opened(w: &World, o: &Out, day: u8) {
    assert_eq!(o.stdout, "opened\n", "stderr: {}", o.stderr);
    assert_eq!(o.code, 0);
    assert_eq!(w.gh_calls(), vec![pr_list(day), pr_create(day)]);
}

fn assert_nothing_published(w: &World, public_before: &str) {
    assert!(w.gh_calls().iter().all(|c| !c.contains(&"create".to_string())), "a PR was opened");
    assert_eq!(w.public_branches(), vec!["main".to_string()]);
    assert_eq!(w.public_main(), public_before);
}

fn assert_failed(w: &World, o: &Out, public_before: &str) {
    assert_eq!(o.stdout, "failed\n", "stderr: {}", o.stderr);
    assert_eq!(o.code, 1);
    assert_nothing_published(w, public_before);
}

fn assert_leak(w: &World, o: &Out, public_before: &str) {
    assert_eq!(o.stdout, "leak\n", "stderr: {}", o.stderr);
    assert_eq!(o.code, 4);
    assert_nothing_published(w, public_before);
}

/// Seeds `source` as rig-a's `common/src/lib.rs`, runs, and expects `opened` with the file
/// published as `expected`, byte for byte, and the same files as an ordinary day.
fn assert_published_as(name: &str, source: &str, expected: &str) {
    let w = World::new(name);
    w.seed_data(LIB_DATA, source, "a source");
    let o = w.run(&["backfill", "5"], after_day5());
    assert_opened(&w, &o, 5);
    assert_eq!(w.pr_files(5), src_files(5, &["rig-a", "rig-b"]));
    assert_eq!(w.pr_raw(5, LIB_PR), expected);
}

// ---- the existence check ----

/// The states the fake reports for day 5, run once, and the outcome.
fn run_with(name: &str, states: &[&str]) -> (World, Out, String, String) {
    let w = World::new(name);
    let public_before = w.public_main();
    let data_before = w.data_main();
    w.states(states);
    let o = w.run(&["backfill", "5"], after_day5());
    (w, o, public_before, data_before)
}

fn assert_already_exists(w: &World, o: &Out, public_before: &str) {
    assert_eq!(o.stdout, "already-exists\n", "stderr: {}", o.stderr);
    assert_eq!(o.code, 0);
    assert_eq!(w.gh_calls(), vec![pr_list(5)]);
    assert_eq!(w.public_branches(), vec!["main".to_string()]);
    assert_eq!(w.public_main(), public_before);
}

fn assert_unexpected_fails(w: &World, o: &Out, public_before: &str, data_before: &str) {
    assert_eq!(o.stdout, "failed\n", "stderr: {}", o.stderr);
    assert_eq!(o.code, 1);
    assert_eq!(w.gh_calls(), vec![pr_list(5)], "only the check ran");
    assert_nothing_published(w, public_before);
    assert_eq!(w.data_main(), data_before, "the private repo was pushed to");
}

#[test]
fn the_pr_list_call_is_pinned_argument_for_argument() {
    let (w, o, _, _) = run_with("argv", &[]);
    assert_eq!(o.stdout, "opened\n", "stderr: {}", o.stderr);
    let calls = w.gh_calls();
    assert_eq!(calls[0], pr_list(5));
    assert_eq!(calls[0].last().unwrap(), ".[].state");
    assert_eq!(calls.len(), 2);
}

#[test]
fn a_day_whose_only_pr_is_closed_is_published_as_opened() {
    let (w, o, _, _) = run_with("closed-only", &["publish/day-05-full CLOSED"]);
    assert_opened(&w, &o, 5);
    assert_eq!(w.pr_files(5), src_files(5, &["rig-a", "rig-b"]));
}

#[test]
fn several_closed_prs_are_published_as_opened() {
    let (w, o, _, _) = run_with("closed-twice", &["publish/day-05-full CLOSED", "publish/day-05-full CLOSED"]);
    assert_opened(&w, &o, 5);
}

#[test]
fn a_day_with_no_pr_is_published_as_opened() {
    let (w, o, _, _) = run_with("none", &["publish/day-04-full OPEN", "publish/day-06-full MERGED"]);
    assert_opened(&w, &o, 5);
}

#[test]
fn a_day_with_an_open_pr_is_already_exists() {
    let (w, o, public_before, _) = run_with("open", &["publish/day-05-full OPEN"]);
    assert_already_exists(&w, &o, &public_before);
}

#[test]
fn a_day_with_a_merged_pr_is_already_exists() {
    let (w, o, public_before, _) = run_with("merged", &["publish/day-05-full MERGED"]);
    assert_already_exists(&w, &o, &public_before);
}

#[test]
fn a_closed_pr_beside_a_merged_one_is_already_exists_in_either_order() {
    let (w, o, public_before, _) =
        run_with("closed-merged", &["publish/day-05-full CLOSED", "publish/day-05-full MERGED"]);
    assert_already_exists(&w, &o, &public_before);
    let (w, o, public_before, _) =
        run_with("merged-closed", &["publish/day-05-full MERGED", "publish/day-05-full CLOSED"]);
    assert_already_exists(&w, &o, &public_before);
}

#[test]
fn a_closed_pr_beside_an_open_one_is_already_exists() {
    let (w, o, public_before, _) =
        run_with("closed-open", &["publish/day-05-full CLOSED", "publish/day-05-full OPEN"]);
    assert_already_exists(&w, &o, &public_before);
}

#[test]
fn an_unexpected_state_word_fails_with_nothing_published() {
    for (i, word) in ["DRAFT", "garbage"].iter().enumerate() {
        let line = format!("publish/day-05-full {word}");
        let (w, o, public_before, data_before) = run_with(&format!("odd-{i}"), &[&line]);
        assert_unexpected_fails(&w, &o, &public_before, &data_before);
    }
}

#[test]
fn an_unexpected_word_beside_a_closed_pr_fails_and_beside_an_open_one_still_fails() {
    let (w, o, public_before, data_before) =
        run_with("closed-odd", &["publish/day-05-full CLOSED", "publish/day-05-full DRAFT"]);
    assert_unexpected_fails(&w, &o, &public_before, &data_before);
    let (w, o, public_before, data_before) =
        run_with("open-odd", &["publish/day-05-full OPEN", "publish/day-05-full garbage"]);
    assert_unexpected_fails(&w, &o, &public_before, &data_before);
}

#[test]
fn a_closed_day_published_again_then_reads_as_already_exists_once_open() {
    let (w, o, _, _) = run_with("again", &["publish/day-05-full CLOSED"]);
    assert_opened(&w, &o, 5);
    // The closed PR's branch is deleted by hand before a day is published again, so the
    // second run, with the new PR open beside the closed one, only reports.
    w.states(&["publish/day-05-full CLOSED", "publish/day-05-full OPEN"]);
    let o = w.run(&["backfill", "5"], after_day5());
    assert_eq!(o.stdout, "already-exists\n", "stderr: {}", o.stderr);
    assert_eq!(o.code, 0);
    let calls = w.gh_calls();
    assert_eq!(calls.len(), 3);
    assert_eq!(calls[2], pr_list(5));
}
