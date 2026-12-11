//! Acceptance tests for B-61: `aoc-publish` reads the run records as plain JSON
//! (docs/plan.md#publish). The rows below carry every key of a real row on the data repo,
//! including an object (`counters`), an array (`failed_examples`) and `null` numbers, which
//! `RunRecord`'s strict parser refuses. The harness and the interfaces are those of the B-60
//! tests (`b60_publish_records.rs`), copied here. Every value is made up.
//!
//! Interfaces these tests fix beyond B-60's:
//!
//! * A row's `null` or missing `cost_usd`, `tokens_input` or `wall_seconds` is no value, and
//!   the public scoreboard shows a dash in its place (a `-`, an en dash or an em dash, set
//!   apart from the rest of the line by spaces or table bars).
//! * A record line that is not JSON, or a record file with no line, makes the run print
//!   `failed` (exit 1), with no `gh pr create`, no branch and nothing pushed.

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
        "b61-{}-{}-{}",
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

// ---- fixture rows: every key of a real row ----

struct Rec {
    rig: &'static str,
    part: u8,
    issue: u32,
    run: u32,
    wall: f64,
    answer: &'static str,
    cost: Option<f64>,
    tokens_in: Option<u64>,
}

fn num<T: std::fmt::Display>(v: Option<T>) -> String {
    v.map(|x| x.to_string()).unwrap_or_else(|| "null".into())
}

impl Rec {
    fn path(&self) -> String {
        format!("2026/records/day-05-part-{}-i{}-{}-r{}.jsonl", self.part, self.issue, self.rig, self.run)
    }
    /// One row with the real key set, in sorted key order, as the factory writes it.
    fn row(&self) -> String {
        format!(
            concat!(
                "{{\"answer\":\"{answer}\",\"build_seconds\":null,\"category\":\"parsing\",",
                "\"category_own\":\"parsing\",\"category_own_part2\":null,\"category_part2\":null,",
                "\"controller\":\"factory-controller\",\"controller_version\":\"0.1.0\",",
                "\"cost_usd\":{cost},\"counters\":{{\"edits\":12,\"reads\":{{\"files\":3,\"lines\":null}}}},",
                "\"day\":5,\"effort\":\"high\",\"ended\":true,\"ended_at\":\"2026-12-05T05:10:00Z\",",
                "\"failed_attempts\":0,\"failed_builds\":0,",
                "\"failed_examples\":[{{\"name\":\"ex1\",\"got\":\"1\"}},\"ex2\"],",
                "\"gate_path\":null,\"harness\":\"claude-code\",\"harness_adapter_sha256\":\"{h}\",",
                "\"harness_version\":\"2.1.0\",\"issue\":{issue},\"issue_id\":\"day-05\",",
                "\"issue_kind\":\"puzzle\",\"kind\":\"run\",\"language\":\"rust\",\"lines_of_code\":88,",
                "\"mode\":\"live\",\"model\":\"opus-5.5\",\"model_adapter_sha256\":\"{h}\",",
                "\"model_seconds\":null,\"part\":{part},\"plan_coverage_ok\":true,\"plan_first\":true,",
                "\"plan_front_matter\":true,\"plan_missing\":[],\"plan_present\":true,",
                "\"plan_self_test\":null,\"principle\":\"divide\",\"principle_part2\":null,",
                "\"provider\":\"anthropic\",\"queue_wait_seconds\":null,\"recipe_sha256\":\"{h}\",",
                "\"red_first\":true,\"rig\":\"{rig}\",\"role\":\"solver\",\"run\":{run},",
                "\"run_seconds\":{wall},\"started_at\":\"2026-12-05T05:00:00Z\",\"test_runs\":4,",
                "\"tokens_cache_write\":null,\"tokens_cached\":1000,\"tokens_input\":{tin},",
                "\"tokens_output\":2000,\"tokens_reasoning\":null,\"tool_calls\":31,",
                "\"user_template_sha256\":\"{h}\",\"verdict\":null,\"wall_seconds\":{wall}}}\n"
            ),
            answer = self.answer,
            cost = num(self.cost),
            h = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            issue = self.issue,
            part = self.part,
            rig = self.rig,
            run = self.run,
            wall = self.wall,
            tin = num(self.tokens_in),
        )
    }
}

#[allow(clippy::too_many_arguments)]
fn rec(
    rig: &'static str,
    part: u8,
    issue: u32,
    run: u32,
    wall: f64,
    answer: &'static str,
    cost: Option<f64>,
    tokens_in: Option<u64>,
) -> Rec {
    Rec { rig, part, issue, run, wall, answer, cost, tokens_in }
}

/// rig-a part 1 has no cost and rig-b part 1 has no input tokens; the rest have both.
fn day5_records() -> Vec<Rec> {
    vec![
        rec("rig-a", 1, 11, 1, 6101.0, P1, None, Some(18303)),
        rec("rig-a", 2, 12, 1, 6102.0, P2, Some(6.102), Some(18306)),
        rec("rig-b", 1, 11, 1, 6201.0, P1, Some(6.201), None),
        rec("rig-b", 2, 12, 1, 6202.0, P2, Some(6.202), Some(18606)),
    ]
}

fn day5_ledger() -> String {
    let c = "0123456789abcdef0123456789abcdef01234567";
    format!("accepted 5 1 {c} {P1}\ndone 5 1 verdict\naccepted 5 2 {c} {P2}\n")
}

// ---- the world ----

/// B-62: the publish filter reads the day's cached puzzle pages and input, so each world has a
/// made-up cache whose example and input lines appear in none of its sources.
fn write_cache(af: &Path, day: u8) {
    let dir = af.join(format!("cache/aoc/2026/day-{day:02}"));
    write(&dir.join("page-part1.html"), "<article><pre><code>qzv-example-one\nqzv-example-two\n</code></pre></article>\n");
    write(&dir.join("page-part2.html"), "<article><pre><code>qzv-example-three\nqzv-example-four\n</code></pre></article>\n");
    write(&dir.join("input.txt"), "qzv-input-one\nqzv-input-two\nqzv-input-three\n");
}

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
  if grep -qx -- "$head" "$dir/existing" 2>/dev/null; then echo OPEN; fi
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
        (format!("{base}/TRANSCRIPT.md"), "PRIVATE-TRANSCRIPT-MARKER\n".into()),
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
        (format!("{base}/tests/examples.rs"), "// EXAMPLE-INPUT-MARKER 1 2 3\n".into()),
        (format!("{base}/vendor/somecrate/Cargo.toml"), "[package]\nname = \"somecrate\"\n".into()),
        (format!("{base}/vendor/somecrate/src/lib.rs"), "// VENDOR-MARKER\n".into()),
        (format!("{base}/target/debug/build/x/src/gen.rs"), "// TARGET-MARKER\n".into()),
    ];
    v.sort();
    v
}

impl World {
    fn new(name: &str) -> World {
        let root = tmp(name);
        let (data_bare, data_seed) = seed_repo(&root, "data");
        write(&data_seed.join("README.md"), "data\n");
        commit_push(&data_seed, "init");
        // The checkout the program is handed is cloned now, so it is behind origin below.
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
        write_cache(&af, 5);
        let home = root.join("home");
        fs::create_dir_all(&home).unwrap();
        let bin = root.join("bin");
        let ghdir = root.join("gh-calls");
        fs::create_dir_all(&ghdir).unwrap();
        write(&bin.join("gh"), FAKE_GH);
        fs::set_permissions(bin.join("gh"), fs::Permissions::from_mode(0o755)).unwrap();
        World { root, data_bare, data_seed, data, public_bare, public, af, home, bin, gh: ghdir }
    }

    fn run(&self, args: &[&str], now: i64) -> Out {
        self.run_with(args, now, &[])
    }

    fn run_with(&self, args: &[&str], now: i64, extra: &[(&str, &str)]) -> Out {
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
        for (k, v) in extra {
            c.env(k, v);
        }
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

    fn gh_stdin(&self, n: usize) -> String {
        fs::read_to_string(self.gh.join(format!("call-{n}.stdin"))).unwrap_or_default()
    }

    fn set_existing(&self, branch: &str) {
        write(&self.gh.join("existing"), &format!("{branch}\n"));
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

    fn data_main(&self) -> String {
        git(&self.data_bare, &["rev-parse", "main"])
    }

    /// The files the PR branch adds to the public `main`, sorted.
    fn pr_files(&self, day: u8) -> Vec<String> {
        let branch = format!("publish/day-{day:02}-full");
        let mut v: Vec<String> =
            git(&self.public_bare, &["diff", "--name-only", "main", &branch])
                .lines()
                .map(String::from)
                .filter(|f| f != "README.md" && f != "2026/scoreboard.md")
                .collect();
        v.sort();
        v
    }

    fn pr_file(&self, day: u8, path: &str) -> String {
        git(&self.public_bare, &["show", &format!("publish/day-{day:02}-full:{path}")])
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

/// A run that failed: `failed`, exit 1, no PR, no branch, nothing pushed to either repo.
fn assert_failed_with_nothing_published(w: &World, o: &Out, public_before: &str, data_before: &str) {
    assert_eq!(o.stdout, "failed\n", "stderr: {}", o.stderr);
    assert_eq!(o.code, 1);
    assert!(w.gh_calls().iter().all(|c| !c.contains(&"create".to_string())), "a PR was opened");
    assert_eq!(w.public_branches(), vec!["main".to_string()]);
    assert_eq!(w.public_main(), public_before);
    assert_eq!(w.data_main(), data_before);
}

// ---- real-shaped rows ----

#[test]
fn rows_with_every_real_key_and_null_numbers_publish() {
    let w = World::new("real");
    let o = w.run(&["backfill", "5"], after_day5());
    assert_opened(&w, &o, 5);
    assert_eq!(w.pr_files(5), src_files(5, &["rig-a", "rig-b"]));
}

#[test]
fn the_public_scoreboard_shows_a_dash_for_a_missing_number_and_holds_no_answer() {
    let w = World::new("board");
    let o = w.run(&["backfill", "5"], after_day5());
    assert_opened(&w, &o, 5);
    let board = w.pr_file(5, "2026/day-05/scoreboard.md");
    for a in [P1, P2] {
        assert!(!board.contains(a), "the scoreboard holds an answer: {board}");
    }
    let line = |rig: &str, wall: &str| -> String {
        board
            .lines()
            .find(|l| l.contains(rig) && l.contains(wall))
            .unwrap_or_else(|| panic!("no line for {rig} with {wall}: {board}"))
            .to_string()
    };
    // The cells of a line, with the rig's name taken out (it holds a hyphen).
    let has_dash = |l: &str, rig: &str| {
        l.replace(rig, "")
            .split(|c: char| c.is_whitespace() || c == '|')
            .any(|t| matches!(t, "-" | "\u{2013}" | "\u{2014}"))
    };
    // rig-a part 1: no cost. Its tokens are there.
    let l = line("rig-a", "6101");
    assert!(has_dash(&l, "rig-a"), "no dash for the missing cost: {l}");
    assert!(l.contains("18303"), "{l}");
    // rig-b part 1: no input tokens. Its cost is there.
    let l = line("rig-b", "6201");
    assert!(has_dash(&l, "rig-b"), "no dash for the missing tokens: {l}");
    assert!(l.contains("6.20"), "{l}");
    // rig-b part 2 has every number, and no dash.
    let l = line("rig-b", "6202");
    assert!(!has_dash(&l, "rig-b"), "a dash on a full line: {l}");
    assert!(l.contains("18606") && l.contains("6.20"), "{l}");
}

// ---- rows that must still fail ----

#[test]
fn a_record_line_that_is_not_json_fails_with_nothing_published() {
    let w = World::new("notjson");
    let public_before = w.public_main();
    let data_before = w.data_main();
    let r = &day5_records()[0];
    w.seed_data(&r.path(), &format!("{}this is not json\n", r.row()), "a bad line");
    let data_bad = w.data_main();
    let o = w.run(&["backfill", "5"], after_day5());
    assert_failed_with_nothing_published(&w, &o, &public_before, &data_bad);
    assert_ne!(data_bad, data_before);
    // Fixed, the same run publishes.
    w.seed_data(&r.path(), &r.row(), "the line removed");
    let o = w.run(&["backfill", "5"], after_day5());
    assert_opened(&w, &o, 5);
    assert_eq!(w.pr_files(5), src_files(5, &["rig-a", "rig-b"]));
}

#[test]
fn an_empty_record_file_fails_with_nothing_published() {
    let w = World::new("empty");
    let public_before = w.public_main();
    let r = &day5_records()[3];
    w.seed_data(&r.path(), "", "an empty file");
    let data_empty = w.data_main();
    let o = w.run(&["backfill", "5"], after_day5());
    assert_failed_with_nothing_published(&w, &o, &public_before, &data_empty);
    // Filled, the same run publishes.
    w.seed_data(&r.path(), &r.row(), "the row restored");
    let o = w.run(&["backfill", "5"], after_day5());
    assert_opened(&w, &o, 5);
    assert_eq!(w.pr_files(5), src_files(5, &["rig-a", "rig-b"]));
}
