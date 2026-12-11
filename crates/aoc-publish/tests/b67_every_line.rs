//! Acceptance tests for B-67: the public PR carries every line's code, its design files and the
//! day's run records (docs/plan.md#publish, ADR-0016). Every page, input line, answer and
//! source below is made up. The harness is that of `b64_closed_pr.rs`, copied here and widened:
//! rigs `rig-a`, `rig-b` and `rig-g` are named in `config/publish.toml`; each crate on the data
//! repo holds `PLAN.md`, `DECISION.md`, `README.md`, `TRANSCRIPT.md`, a run directory and the
//! usual `src/`, `tests/`, `vendor/` and `target/` trees; the data repo also holds the book
//! chapter `2026/book/day-05.md`; the fake `gh` answers `pr list` from the per-test file
//! `states`, one `HEAD STATE` per line, as in B-64.
//!
//! Fixture day 5: `rig-a` and `rig-g` are right on both parts, `rig-b` is wrong on part 2.
//! Accepted answers are `7001234` (part 1) and `8002345` (part 2). Wrong answers in the records
//! are `9993456` (`rig-b`, part 2) and `5550001` (`rig-a`'s first part 1 run).
//!
//! Interfaces these tests fix, where the spec leaves them open:
//!
//! * Branch and layout. The branch is `publish/day-05-full`. The existence check runs `gh pr
//!   list --repo scottrfrancis/agent-factory --state all --head publish/day-05-full --json
//!   state --jq .[].state`; `pr create` is B-64's call with `--head publish/day-05-full`. The
//!   title is not pinned. Under `2026/day-05/` the PR holds `scoreboard.md`, `book.md`,
//!   `records.jsonl`, and for each published line `<rig>/PLAN.md`, `DECISION.md`, `README.md`
//!   and its `src/` trees at their paths below the crate, and nothing else.
//! * Markers: `[answer]`, `[puzzle example removed]`, `[input removed]`, `[puzzle text removed]`.
//!   An answer is replaced as a word, inside its line. An example run, an input line and a line
//!   of puzzle prose replace the whole line: a run of example lines becomes one marker line,
//!   and each line of an input run becomes its own `[input removed]` line. An example run's
//!   lines must also be consecutive in the block, and hold eight characters or more together.
//! * Scoreboard, in `scoreboard.md`:
//!   - a section headed `## Withheld lines` whose bullets are `- <rig>: <check>`, `<check>`
//!     being `example-block`, `input-run` or `answer`, the check the line's `src/` failed;
//!     with no withheld line the section holds the single bullet `- none`;
//!   - a section headed `## Redactions` with one bullet per marker, `- [answer]: N`,
//!     `- [puzzle example removed]: N`, `- [input removed]: N` and `- [puzzle text removed]: N`,
//!     N being the number of markers written into the day's published markdown, 0 included;
//!   - when an accepted answer is shorter than three characters, the line `Markdown withheld:
//!     an accepted answer is shorter than three characters`.
//! * `records.jsonl` holds each row of `2026/records/day-05-*.jsonl` on the data repo, files in
//!   byte order of their names and rows in file order, one JSON object per line, with the
//!   `answer` key removed and every other key and value unchanged. A row holding an accepted
//!   answer anywhere else fails the run as `leak` (stdout `leak`, exit 4, nothing published).
//! * A line whose `src/` fails a check is withheld whole: no file of it, design files included,
//!   is published, and the other lines publish as `opened`.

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
        "b67-{}-{}-{}",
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

// ---- layout ----

#[test]
fn every_named_line_is_published_with_its_src_and_design_files_beside_the_chapter_and_records() {
    let w = World::new("layout");
    let o = w.backfill();
    assert_opened(&w, &o);
    assert_eq!(w.pr_files(), full_files(&RIGS));
    assert_eq!(w.public_branches(), vec!["main".to_string(), BRANCH.to_string()]);
    // Clean design files and the chapter pass through byte for byte.
    for rig in RIGS {
        assert_eq!(
            w.pr_raw(&pr_path(rig, "PLAN.md")),
            format!("# Plan of {rig}\n\nSort the widgets with a heap.\n")
        );
        assert_eq!(
            w.pr_raw(&pr_path(rig, "DECISION.md")),
            format!("# Decision of {rig}\n\nA heap, because it is simple.\n")
        );
        assert_eq!(
            w.pr_raw(&pr_path(rig, "README.md")),
            format!("# {rig} day 5\n\nRun it with cargo.\n")
        );
    }
    assert_eq!(w.pr_raw("2026/day-05/book.md"), BOOK_TEXT);
}

#[test]
fn a_line_wrong_on_part_two_is_published_with_its_src_and_design_files() {
    let w = World::new("wrong-p2");
    let o = w.backfill();
    assert_opened(&w, &o);
    let files = w.pr_files();
    for f in src_paths("rig-b", 5) {
        assert!(files.contains(&pr_path("rig-b", &f)), "missing rig-b {f}: {files:?}");
    }
    for f in ["PLAN.md", "DECISION.md", "README.md"] {
        assert!(files.contains(&pr_path("rig-b", f)), "missing rig-b {f}");
    }
    // The scoreboard still shows it wrong.
    let board = w.pr_raw("2026/day-05/scoreboard.md");
    assert!(board.lines().any(|l| l.contains("rig-b") && l.contains("wrong")), "{board}");
}

#[test]
fn line_g_is_published_when_named() {
    let w = World::new("line-g");
    let o = w.backfill();
    assert_opened(&w, &o);
    let files = w.pr_files();
    for f in src_paths("rig-g", 5) {
        assert!(files.contains(&pr_path("rig-g", &f)), "missing rig-g {f}");
    }
    assert!(files.contains(&pr_path("rig-g", "PLAN.md")));
}

#[test]
fn transcripts_manifests_tests_vendor_target_and_run_directories_are_never_published() {
    let w = World::new("never");
    let o = w.backfill();
    assert_opened(&w, &o);
    for f in w.pr_files() {
        for bad in ["TRANSCRIPT", "Cargo.toml", "Cargo.lock", "/tests/", "/vendor/", "/target/", "/runs/", "input.txt"] {
            assert!(!f.contains(bad), "{f} is published");
        }
        let text = w.pr_raw(&f);
        assert!(!text.contains("MARKER"), "{f} holds private text");
    }
}

#[test]
fn the_scoreboard_holds_no_answer_and_names_no_withheld_line_on_an_ordinary_day() {
    let w = World::new("board");
    let o = w.backfill();
    assert_opened(&w, &o);
    let board = w.pr_raw("2026/day-05/scoreboard.md");
    for a in [P1, P2, WRONG_B2, WRONG_A1] {
        assert!(!board.contains(a), "the scoreboard holds {a}");
    }
    assert_eq!(section(&board, "## Withheld lines"), vec!["- none".to_string()]);
    for m in ["[answer]", "[puzzle example removed]", "[input removed]", "[puzzle text removed]"] {
        assert_eq!(marker_count(&board, m), 0, "{m}");
    }
}

// ---- the branch ----

#[test]
fn the_branch_is_publish_day_dd_full_and_the_old_branchs_merged_pr_does_not_count() {
    let w = World::new("old-merged");
    w.states(&["publish/day-05 MERGED", "publish/day-05 OPEN"]);
    let o = w.backfill();
    assert_opened(&w, &o);
    assert_eq!(w.public_branches(), vec!["main".to_string(), BRANCH.to_string()]);
}

#[test]
fn an_open_or_merged_pr_on_the_full_branch_is_already_exists() {
    for (i, state) in ["OPEN", "MERGED"].iter().enumerate() {
        let w = World::new(&format!("exists-{i}"));
        let before = w.public_main();
        w.states(&[&format!("{BRANCH} {state}")]);
        let o = w.backfill();
        assert_eq!(o.stdout, "already-exists\n", "stderr: {}", o.stderr);
        assert_eq!(o.code, 0);
        assert_eq!(w.gh_calls(), vec![pr_list()]);
        assert_eq!(w.public_branches(), vec!["main".to_string()]);
        assert_eq!(w.public_main(), before);
    }
}

#[test]
fn a_closed_pr_on_the_full_branch_is_published_again() {
    let w = World::new("full-closed");
    w.states(&[&format!("{BRANCH} CLOSED")]);
    let o = w.backfill();
    assert_opened(&w, &o);
}

// ---- answers ----

#[test]
fn accepted_and_wrong_answers_in_a_plan_become_markers_and_a_longer_number_stays() {
    let got = publish_plan(
        "answers",
        &format!(
            "Part 1 gave {P1}.\nPart 2 gave {P2}, then {WRONG_B2} was tried.\n\
             Not these: 1{P1} and {P1}5.\nEarly try {WRONG_A1}.\n"
        ),
    );
    assert_eq!(
        got,
        format!(
            "Part 1 gave [answer].\nPart 2 gave [answer], then [answer] was tried.\n\
             Not these: 1{P1} and {P1}5.\nEarly try [answer].\n"
        )
    );
}

#[test]
fn a_two_character_accepted_answer_withholds_the_days_markdown_and_the_scoreboard_says_so() {
    let w = World::with("short-answer", "42", P2);
    let o = w.backfill();
    assert_eq!(o.stdout, "opened\n", "stderr: {}", o.stderr);
    assert_eq!(o.code, 0);
    let files = w.pr_files();
    assert!(!files.iter().any(|f| f.ends_with(".md") && !f.ends_with("scoreboard.md")), "{files:?}");
    for rig in RIGS {
        for f in src_paths(rig, 5) {
            assert!(files.contains(&pr_path(rig, &f)), "code of {rig} is missing: {f}");
        }
    }
    assert!(files.contains(&"2026/day-05/scoreboard.md".to_string()));
    let board = w.pr_raw("2026/day-05/scoreboard.md");
    assert!(
        board.lines().any(|l| l.trim()
            == "Markdown withheld: an accepted answer is shorter than three characters"),
        "{board}"
    );
}

// ---- examples ----

#[test]
fn an_example_block_of_five_lines_in_a_plan_becomes_one_marker() {
    let got = publish_plan(
        "ex-five",
        "Start\nex-one 11\nex-two 22\nex-three 33\nex-four 44\nex-five 55\nEnd\n",
    );
    assert_eq!(got, "Start\n[puzzle example removed]\nEnd\n");
}

#[test]
fn two_consecutive_example_lines_become_one_marker_and_one_example_line_is_kept() {
    let got = publish_plan(
        "ex-two",
        "Start\nex-two 22\nex-three 33\nBetween\nex-one 11\nEnd\n",
    );
    assert_eq!(got, "Start\n[puzzle example removed]\nBetween\nex-one 11\nEnd\n");
}

#[test]
fn example_lines_that_are_not_consecutive_in_the_block_or_are_too_short_are_kept() {
    // ex-one and ex-three sit apart in the block; pq and rs are four characters together.
    let plan = "Start\nex-one 11\nex-three 33\nBetween\npq\nrs\nEnd\n";
    assert_eq!(publish_plan("ex-apart", plan), plan);
}

#[test]
fn an_indented_example_run_inside_a_fence_is_replaced_and_the_fence_stays() {
    let got = publish_plan(
        "ex-fence",
        "Text\n```\n    ex-one 11\n    ex-two 22\n```\nEnd\n",
    );
    assert_eq!(got, "Text\n```\n[puzzle example removed]\n```\nEnd\n");
}

// ---- input ----

#[test]
fn a_line_holding_24_characters_of_an_input_line_is_replaced_and_23_are_kept() {
    let got = publish_plan(
        "in-24",
        "Start\nsee kjhgfdsa-long-input-row- end\nsee kjhgfdsa-long-input-row end\nEnd\n",
    );
    assert_eq!(got, "Start\n[input removed]\nsee kjhgfdsa-long-input-row end\nEnd\n");
}

#[test]
fn three_consecutive_short_input_lines_are_replaced_and_two_are_kept() {
    let got = publish_plan("in-three", "Start\nqzx 4401\nwvu 7720\nrtp 1183\nEnd\n");
    assert_eq!(got, "Start\n[input removed]\n[input removed]\n[input removed]\nEnd\n");
    let two = "Start\nqzx 4401\nwvu 7720\nEnd\n";
    assert_eq!(publish_plan("in-two", two), two);
}

// ---- puzzle prose ----

#[test]
fn twelve_consecutive_words_of_puzzle_prose_are_replaced_and_eleven_are_kept() {
    let twelve = "Their log says: Sorter pegs, every widget against the BRASS gauge until a bell rings!";
    let eleven = "We saw sorter pegs every widget against the brass gauge until a bell and moved on.";
    let got = publish_plan("prose", &format!("Start\n{twelve}\n{eleven}\nEnd\n"));
    assert_eq!(got, format!("Start\n[puzzle text removed]\n{eleven}\nEnd\n"));
}

// ---- the other markdown ----

#[test]
fn the_book_chapter_is_published_as_book_md_redacted() {
    let w = World::new("book");
    w.seed_data(
        BOOK_DATA,
        &format!("# Day 5\n\nThe line rig-a found {P1} first.\nex-one 11\nex-two 22\nDone.\n"),
        "a chapter",
    );
    let o = w.backfill();
    assert_opened(&w, &o);
    assert_eq!(
        w.pr_raw("2026/day-05/book.md"),
        "# Day 5\n\nThe line rig-a found [answer] first.\n[puzzle example removed]\nDone.\n"
    );
}

#[test]
fn every_design_file_is_redacted_not_only_the_plan() {
    let w = World::new("design");
    w.seed_data("2026/rigs/rig-g/day-05/DECISION.md", &format!("Chose it for {P2}.\n"), "decision");
    w.seed_data("2026/rigs/rig-g/day-05/README.md", &format!("Prints {P1}.\n"), "readme");
    let o = w.backfill();
    assert_opened(&w, &o);
    assert_eq!(w.pr_raw(&pr_path("rig-g", "DECISION.md")), "Chose it for [answer].\n");
    assert_eq!(w.pr_raw(&pr_path("rig-g", "README.md")), "Prints [answer].\n");
}

#[test]
fn the_scoreboard_counts_each_kind_of_redaction() {
    let w = World::new("counts");
    w.seed_data(
        &plan_data("rig-a"),
        &format!(
            "a {P1} here\nb {P2} there\nex-one 11\nex-two 22\nex-three 33\n\
             see kjhgfdsa-long-input-row- end\n\
             Sorter pegs every widget against the brass gauge until a bell rings.\n"
        ),
        "a plan",
    );
    let o = w.backfill();
    assert_opened(&w, &o);
    assert_eq!(
        w.pr_raw(&pr_path("rig-a", "PLAN.md")),
        "a [answer] here\nb [answer] there\n[puzzle example removed]\n[input removed]\n[puzzle text removed]\n"
    );
    let board = w.pr_raw("2026/day-05/scoreboard.md");
    assert_eq!(marker_count(&board, "[answer]"), 2);
    assert_eq!(marker_count(&board, "[puzzle example removed]"), 1);
    assert_eq!(marker_count(&board, "[input removed]"), 1);
    assert_eq!(marker_count(&board, "[puzzle text removed]"), 1);
}

// ---- records ----

fn parse_rows(text: &str) -> Vec<serde_json::Value> {
    text.lines().filter(|l| !l.trim().is_empty()).map(|l| serde_json::from_str(l).unwrap()).collect()
}

#[test]
fn records_jsonl_has_every_row_in_file_name_order_without_the_answer_field() {
    let w = World::new("records");
    let o = w.backfill();
    assert_opened(&w, &o);
    let mut recs = day5_records(P1, P2);
    recs.sort_by_key(|r| r.path());
    let mut want = Vec::new();
    for r in &recs {
        for mut row in parse_rows(&r.row()) {
            row.as_object_mut().unwrap().remove("answer");
            want.push(row);
        }
    }
    assert_eq!(want.len(), 9);
    let got_text = w.pr_raw("2026/day-05/records.jsonl");
    let got = parse_rows(&got_text);
    assert_eq!(got, want);
    assert_eq!(got_text.lines().count(), 9, "one object per line");
    for row in &got {
        assert!(row.get("answer").is_none());
    }
    // Rows of both roles and of the wrong line are there, with their other fields.
    assert!(got.iter().any(|r| r["role"] == "validator" && r["verdict"] == "pass"));
    assert!(got.iter().any(|r| r["rig"] == "rig-b" && r["part"] == 2));
    for a in [P1, P2, WRONG_B2, WRONG_A1] {
        assert!(!got_text.contains(a), "records.jsonl holds {a}");
    }
}

#[test]
fn a_row_whose_verdict_holds_an_accepted_answer_fails_as_leak_with_nothing_published() {
    let w = World::new("records-leak");
    let before = w.public_main();
    let r = rec("rig-b", 1, 11, 1, 6201.0, P1, false);
    let leaky = format!(
        "{}{{\"answer\":null,\"day\":5,\"role\":\"validator\",\"rig\":\"rig-b\",\"verdict\":\"got {P1} ok\"}}\n",
        r.row()
    );
    w.seed_data(&r.path(), &leaky, "a leaky row");
    let o = w.backfill();
    assert_leak(&w, &o, &before);
}

// ---- a line whose code fails a check ----

#[test]
fn a_line_whose_src_fails_a_check_is_withheld_with_its_design_files_and_named_with_the_check() {
    let cases: [(&str, String, &str); 3] = [
        (
            "example-block",
            "pub const E: &str = \"\n    3>4 [a]\n    <5 and 6\n    7 & 8\n\";\n".to_string(),
            "example-block",
        ),
        (
            "input-run",
            "pub const I: &str = \"\nqzx 4401\nwvu 7720\nrtp 1183\n\";\n".to_string(),
            "input-run",
        ),
        ("answer", format!("pub const A: u64 = {P1};\n"), "answer"),
    ];
    for (name, source, check) in cases {
        let w = World::new(&format!("withheld-{name}"));
        w.seed_data(&lib_data("rig-b"), &source, "a leaky source");
        let o = w.backfill();
        assert_opened(&w, &o);
        assert_eq!(w.pr_files(), full_files(&["rig-a", "rig-g"]), "{name}");
        assert!(
            !w.pr_files().iter().any(|f| f.starts_with("2026/day-05/rig-b/")),
            "{name}: a rig-b file is published"
        );
        let board = w.pr_raw("2026/day-05/scoreboard.md");
        assert_eq!(section(&board, "## Withheld lines"), vec![format!("- rig-b: {check}")], "{name}");
        // The comparison still has every row, the withheld line's included.
        let rows = parse_rows(&w.pr_raw("2026/day-05/records.jsonl"));
        assert!(rows.iter().any(|r| r["rig"] == "rig-b"), "{name}");
        // The withheld source text is nowhere in the PR.
        for f in w.pr_files() {
            let text = w.pr_raw(&f);
            assert!(!text.contains("3>4 [a]") && !text.contains("qzx 4401"), "{name}: {f}");
        }
    }
}
