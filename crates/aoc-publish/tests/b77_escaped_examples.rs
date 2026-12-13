//! Acceptance tests for B-77: the publish checks and redaction read a text line holding `\n`
//! escapes as the lines it encodes (docs/plan.md#publish). Every page, input line, answer and
//! source below is made up. The harness, fixture day 5, cached pages, input, markers and
//! scoreboard layout are those of `b67_every_line.rs`, copied here.
//!
//! In this file a `\n` inside a fixture string means the two characters backslash and n, as
//! written in Rust source or markdown, and is written `\\n` in the Rust literals below.
//!
//! Choices the spec leaves open:
//!
//! * A plan line holding an escaped run is replaced whole by one marker, and the scoreboard
//!   counts one marker for it, under `[puzzle example removed]` or `[input removed]`.
//! * A line's `src/` holding an escaped run in a non-test constant is withheld with its design
//!   files, named `- rig-b: example-block` or `- rig-b: input-run`, as for B-67's block runs.
//! * Inside a `#[cfg(test)]` module the same strings are removed with the module: the line
//!   publishes, the scoreboard's withheld section is the single bullet `- none`, and the
//!   published source no longer holds the strings.

#![allow(dead_code)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use aoc_publish::PUBLIC_REPO;

const P1: &str = "7001234";
const P2: &str = "8002345";
const WRONG_B2: &str = "9993456";
const WRONG_A1: &str = "5550001";
const BRANCH: &str = "publish/day-05-full";
const RIGS: [&str; 3] = ["rig-a", "rig-b", "rig-g"];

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
        "b77-{}-{}-{}",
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
    run: u32,
    wall: f64,
    answer: String,
    /// A second row in the same file: another role, with fields the solver's row lacks.
    extra: bool,
}

impl Rec {
    fn path(&self) -> String {
        format!(
            "2026/records/day-05-part-{}-i{}-{}-r{}.jsonl",
            self.part, self.issue, self.rig, self.run
        )
    }
    fn row(&self) -> String {
        let mut s = format!(
            concat!(
                "{{\"answer\":\"{answer}\",\"category\":\"none\",\"cost_usd\":1.5,\"day\":5,",
                "\"kind\":\"run\",\"mode\":\"live\",\"part\":{part},\"plan_ok\":null,",
                "\"rig\":\"{rig}\",\"role\":\"solver\",\"run\":{run},",
                "\"tokens_input\":1000,\"tokens_output\":2000,\"wall_seconds\":{wall}}}\n"
            ),
            answer = self.answer,
            part = self.part,
            rig = self.rig,
            run = self.run,
            wall = self.wall,
        );
        if self.extra {
            s.push_str(&format!(
                concat!(
                    "{{\"answer\":null,\"cost_usd\":0.25,\"day\":5,\"decision_note\":\"kept the heap\",",
                    "\"kind\":\"run\",\"mode\":\"live\",\"part\":{part},\"rig\":\"{rig}\",",
                    "\"role\":\"validator\",\"verdict\":\"pass\",\"wall_seconds\":{wall}}}\n"
                ),
                part = self.part,
                rig = self.rig,
                wall = self.wall + 0.5,
            ));
        }
        s
    }
}

fn rec(rig: &'static str, part: u8, issue: u32, run: u32, wall: f64, answer: &str, extra: bool) -> Rec {
    Rec { rig, part, issue, run, wall, answer: answer.to_string(), extra }
}

fn day5_records(p1: &str, p2: &str) -> Vec<Rec> {
    vec![
        rec("rig-a", 1, 11, 1, 6100.0, WRONG_A1, false),
        rec("rig-a", 1, 11, 2, 6101.0, p1, true),
        rec("rig-a", 2, 12, 1, 6102.0, p2, false),
        rec("rig-b", 1, 11, 1, 6201.0, p1, false),
        rec("rig-b", 2, 12, 1, 6202.0, WRONG_B2, true),
        rec("rig-g", 1, 11, 1, 6301.0, p1, false),
        rec("rig-g", 2, 12, 1, 6302.0, p2, false),
    ]
}

fn ledger(p1: &str, p2: &str) -> String {
    let c = "0123456789abcdef0123456789abcdef01234567";
    format!("accepted 5 1 {c} {p1}\ndone 5 1 verdict\naccepted 5 2 {c} {p2}\n")
}

// ---- the cached day: made-up pages and input ----

/// Part 1's page: a three-line example block with entities, a one-line block and a paragraph
/// of prose (outside `<pre>`) whose words the redaction compares.
const PAGE1: &str = "<html><body><article><h2>--- Day 5: Widget Sorting ---</h2>\n\
<p>For example:</p>\n\
<pre><code>3&gt;4 [a]\n&lt;5 and 6  \n7 &amp; 8\n</code></pre>\n\
<p>A short one:</p>\n\
<pre><code>lone-line-example</code></pre>\n\
<p>The sorter pegs every widget against the brass gauge until a bell rings twice softly.</p>\n\
</article></body></html>\n";

/// Part 2's page: a five-line example block and a block of two short lines.
const PAGE2: &str = "<html><body><article><h2>--- Part Two ---</h2>\n\
<pre><code>ex-one 11\nex-two 22\nex-three 33\nex-four 44\nex-five 55\n</code></pre>\n\
<pre><code>pq\nrs\n</code></pre>\n\
</article></body></html>\n";

/// Five input lines, none blank; the last is long.
const INPUT: &str = "qzx 4401\nwvu 7720\nrtp 1183\nmnb 9056\nkjhgfdsa-long-input-row-0123456789-zyx\n";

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

/// A Cargo workspace as the data repo holds it, with design files, a transcript, run
/// directories, vendored crates and a `target/`.
fn crate_files(rig: &str, day: u8) -> Vec<(String, String)> {
    let base = format!("2026/rigs/{rig}/day-{day:02}");
    let m = member(rig, day);
    let mut v: Vec<(String, String)> = vec![
        (format!("{base}/Cargo.toml"), "[workspace]\nmembers = [\"common\"]\n".into()),
        (format!("{base}/Cargo.lock"), "# PRIVATE-LOCK-MARKER\n".into()),
        (format!("{base}/PLAN.md"), format!("# Plan of {rig}\n\nSort the widgets with a heap.\n")),
        (format!("{base}/DECISION.md"), format!("# Decision of {rig}\n\nA heap, because it is simple.\n")),
        (format!("{base}/README.md"), format!("# {rig} day {day}\n\nRun it with cargo.\n")),
        (format!("{base}/TRANSCRIPT.md"), "PRIVATE-TRANSCRIPT-MARKER\n".into()),
        (format!("{base}/input.txt"), "PRIVATE-INPUT-MARKER\n".into()),
        (format!("{base}/runs/run-1/stream.jsonl"), "PRIVATE-STREAM-MARKER\n".into()),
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

const BOOK_DATA: &str = "2026/book/day-05.md";
const BOOK_TEXT: &str = "# Day 5\n\nThe rigs sorted widgets.\n";

fn plan_data(rig: &str) -> String {
    format!("2026/rigs/{rig}/day-05/PLAN.md")
}

fn lib_data(rig: &str) -> String {
    format!("2026/rigs/{rig}/day-05/common/src/lib.rs")
}

impl World {
    fn new(name: &str) -> World {
        World::with(name, P1, P2)
    }

    fn with(name: &str, p1: &str, p2: &str) -> World {
        let root = tmp(name);
        let (data_bare, data_seed) = seed_repo(&root, "data");
        write(&data_seed.join("README.md"), "data\n");
        commit_push(&data_seed, "init");
        let data = root.join("data-checkout");
        git(&root, &["clone", "--quiet", data_bare.to_str().unwrap(), data.to_str().unwrap()]);
        for rig in RIGS {
            for (p, t) in crate_files(rig, 5) {
                write(&data_seed.join(p), &t);
            }
        }
        write(&data_seed.join(BOOK_DATA), BOOK_TEXT);
        for r in day5_records(p1, p2) {
            write(&data_seed.join(r.path()), &r.row());
        }
        commit_push(&data_seed, "records, book and crates");

        let (public_bare, public_seed) = seed_repo(&root, "public");
        write(&public_seed.join("README.md"), "public\n<!-- scorecard:start -->\n<!-- scorecard:end -->\n");
        write(
            &public_seed.join("config/publish.toml"),
            "lines = [\"rig-a\", \"rig-b\", \"rig-g\"]\n",
        );
        commit_push(&public_seed, "init");
        let public = root.join("public-checkout");
        git(&root, &["clone", "--quiet", public_bare.to_str().unwrap(), public.to_str().unwrap()]);

        let af = root.join("af");
        write(&af.join("ledger.txt"), &ledger(p1, p2));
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

    fn backfill(&self) -> Out {
        self.run(&["backfill", "5"], after_day5())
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
    fn pr_files(&self) -> Vec<String> {
        let mut v: Vec<String> = git(&self.public_bare, &["diff", "--name-only", "main", BRANCH])
            .lines()
            .map(String::from)
            .filter(|f| f != "README.md" && f != "2026/scoreboard.md")
            .collect();
        v.sort();
        v
    }

    /// A published file, byte for byte, or `None` when the PR has no such file.
    fn pr_try(&self, path: &str) -> Option<String> {
        let out = Command::new("git")
            .arg("-C")
            .arg(&self.public_bare)
            .args(["show", &format!("{BRANCH}:{path}")])
            .output()
            .expect("git starts");
        out.status.success().then(|| String::from_utf8(out.stdout).unwrap())
    }

    fn pr_raw(&self, path: &str) -> String {
        self.pr_try(path).unwrap_or_else(|| panic!("no {path} in the PR; files: {:?}", self.pr_files()))
    }

    fn seed_data(&self, path: &str, text: &str, msg: &str) {
        write(&self.data_seed.join(path), text);
        commit_push(&self.data_seed, msg);
    }
}

fn pr_list() -> Vec<String> {
    [
        "pr",
        "list",
        "--repo",
        PUBLIC_REPO,
        "--state",
        "all",
        "--head",
        BRANCH,
        "--json",
        "state",
        "--jq",
        ".[].state",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// `pr create`, with the title (index 9) left out: the tests do not pin it.
fn pr_create_without_title() -> Vec<String> {
    [
        "pr",
        "create",
        "--repo",
        PUBLIC_REPO,
        "--base",
        "main",
        "--head",
        BRANCH,
        "--title",
        "<title>",
        "--body-file",
        "-",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

fn assert_opened(w: &World, o: &Out) {
    assert_eq!(o.stdout, "opened\n", "stderr: {}", o.stderr);
    assert_eq!(o.code, 0);
    let calls = w.gh_calls();
    assert_eq!(calls.len(), 2, "calls: {calls:?}");
    assert_eq!(calls[0], pr_list());
    let mut create = calls[1].clone();
    assert!(create.len() == 12 && !create[9].is_empty(), "create: {create:?}");
    create[9] = "<title>".into();
    assert_eq!(create, pr_create_without_title());
}

fn assert_nothing_published(w: &World, public_before: &str) {
    assert!(w.gh_calls().iter().all(|c| !c.contains(&"create".to_string())), "a PR was opened");
    assert_eq!(w.public_branches(), vec!["main".to_string()]);
    assert_eq!(w.public_main(), public_before);
}

fn assert_leak(w: &World, o: &Out, public_before: &str) {
    assert_eq!(o.stdout, "leak\n", "stderr: {}", o.stderr);
    assert_eq!(o.code, 4);
    assert_nothing_published(w, public_before);
}

/// Every file an ordinary day publishes for `rigs`, sorted.
fn full_files(rigs: &[&str]) -> Vec<String> {
    let d = "2026/day-05";
    let mut v = vec![format!("{d}/scoreboard.md"), format!("{d}/book.md"), format!("{d}/records.jsonl")];
    for r in rigs {
        for f in src_paths(r, 5) {
            v.push(format!("{d}/{r}/{f}"));
        }
        for f in ["PLAN.md", "DECISION.md", "README.md"] {
            v.push(format!("{d}/{r}/{f}"));
        }
    }
    v.sort();
    v
}

fn pr_path(rig: &str, file: &str) -> String {
    format!("2026/day-05/{rig}/{file}")
}

/// Seeds `plan` as rig-a's `PLAN.md`, runs, expects `opened`, and returns the published copy.
fn publish_plan(name: &str, plan: &str) -> String {
    let w = World::new(name);
    w.seed_data(&plan_data("rig-a"), plan, "a plan");
    let o = w.backfill();
    assert_opened(&w, &o);
    w.pr_raw(&pr_path("rig-a", "PLAN.md"))
}

/// The bullets under `## heading` in the scoreboard, up to the next heading.
fn section(board: &str, heading: &str) -> Vec<String> {
    let mut lines = board.lines().skip_while(|l| l.trim() != heading);
    assert!(lines.next().is_some(), "no `{heading}` section in:\n{board}");
    lines
        .take_while(|l| !l.starts_with('#'))
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

fn marker_count(board: &str, marker: &str) -> u32 {
    let prefix = format!("- {marker}: ");
    let hits: Vec<&str> = board.lines().filter(|l| l.starts_with(&prefix)).collect();
    assert_eq!(hits.len(), 1, "want one `{prefix}N` line in:\n{board}");
    hits[0][prefix.len()..].trim().parse().unwrap()
}

// ---- plans ----

#[test]
fn a_plan_line_joining_two_example_lines_with_escapes_is_replaced_whole_and_counted() {
    let w = World::new("esc-example");
    w.seed_data(
        &plan_data("rig-a"),
        "Start\nassert_eq!(run(\"ex-two 22\\nex-three 33\"), 5);\nEnd\n",
        "a plan",
    );
    let o = w.backfill();
    assert_opened(&w, &o);
    assert_eq!(
        w.pr_raw(&pr_path("rig-a", "PLAN.md")),
        "Start\n[puzzle example removed]\nEnd\n"
    );
    let board = w.pr_raw("2026/day-05/scoreboard.md");
    assert_eq!(marker_count(&board, "[puzzle example removed]"), 1, "{board}");
    assert_eq!(marker_count(&board, "[input removed]"), 0, "{board}");
}

#[test]
fn a_plan_line_joining_three_input_lines_with_escapes_is_replaced_whole_and_counted() {
    let w = World::new("esc-input");
    w.seed_data(
        &plan_data("rig-a"),
        "Start\n- the call was `run(\"qzx 4401\\nwvu 7720\\nrtp 1183\")`\nEnd\n",
        "a plan",
    );
    let o = w.backfill();
    assert_opened(&w, &o);
    assert_eq!(w.pr_raw(&pr_path("rig-a", "PLAN.md")), "Start\n[input removed]\nEnd\n");
    let board = w.pr_raw("2026/day-05/scoreboard.md");
    assert_eq!(marker_count(&board, "[input removed]"), 1, "{board}");
    assert_eq!(marker_count(&board, "[puzzle example removed]"), 0, "{board}");
}

#[test]
fn a_plan_line_with_one_example_piece_pieces_out_of_order_or_short_pieces_is_kept() {
    // One example line; two example lines out of order; pq and rs are four characters together.
    // Filler lines keep the lines themselves from forming a run across line breaks.
    let plan = "Start\nrun(\"ex-one 11\\nnothing\")\nBetween\nrun(\"ex-two 22\\nex-one 11\")\n\
                Between\nrun(\"pq\\nrs\")\nEnd\n";
    assert_eq!(publish_plan("esc-kept", plan), plan);
}

#[test]
fn a_plan_line_with_two_input_pieces_is_kept() {
    let plan = "Start\nrun(\"qzx 4401\\nwvu 7720\")\nEnd\n";
    assert_eq!(publish_plan("esc-two-input", plan), plan);
}

// ---- a line's src ----

fn assert_withheld(w: &World, rig: &str, check: &str) {
    let o = w.backfill();
    assert_opened(w, &o);
    let others: Vec<&str> = RIGS.iter().copied().filter(|r| *r != rig).collect();
    assert_eq!(w.pr_files(), full_files(&others));
    let board = w.pr_raw("2026/day-05/scoreboard.md");
    assert_eq!(section(&board, "## Withheld lines"), vec![format!("- {rig}: {check}")]);
    for f in w.pr_files() {
        let text = w.pr_raw(&f);
        assert!(!text.contains("ex-two 22") && !text.contains("qzx 4401"), "{f}");
    }
}

#[test]
fn a_src_constant_joining_two_example_lines_with_escapes_withholds_the_line() {
    let w = World::new("esc-src-example");
    w.seed_data(
        &lib_data("rig-b"),
        "pub const E: &str = \"ex-two 22\\nex-three 33\";\n",
        "a leaky source",
    );
    assert_withheld(&w, "rig-b", "example-block");
}

#[test]
fn a_src_constant_joining_three_input_lines_with_escapes_withholds_the_line() {
    let w = World::new("esc-src-input");
    w.seed_data(
        &lib_data("rig-b"),
        "pub const I: &str = \"qzx 4401\\nwvu 7720\\nrtp 1183\";\n",
        "a leaky source",
    );
    assert_withheld(&w, "rig-b", "input-run");
}

#[test]
fn the_same_strings_inside_a_cfg_test_module_are_removed_and_withhold_nothing() {
    let w = World::new("esc-src-test");
    w.seed_data(
        &lib_data("rig-b"),
        "pub fn shared() {}\n\n#[cfg(test)]\nmod tests {\n    \
         const E: &str = \"ex-two 22\\nex-three 33\";\n    \
         const I: &str = \"qzx 4401\\nwvu 7720\\nrtp 1183\";\n}\n",
        "a source with tests",
    );
    let o = w.backfill();
    assert_opened(&w, &o);
    assert_eq!(w.pr_files(), full_files(&RIGS));
    let board = w.pr_raw("2026/day-05/scoreboard.md");
    assert_eq!(section(&board, "## Withheld lines"), vec!["- none".to_string()]);
    let lib = w.pr_raw(&pr_path("rig-b", "common/src/lib.rs"));
    assert!(lib.contains("pub fn shared() {}"), "{lib}");
    assert!(!lib.contains("ex-two 22") && !lib.contains("qzx 4401"), "{lib}");
}
