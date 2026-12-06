//! Acceptance tests for B-60: publishing from the records the factory keeps
//! (docs/plan.md#publish). They drive the `aoc-publish` binary, with real `git` on local
//! bare repos for the data repo and the public repo, a fake `gh` on `PATH`, a fixture
//! `gate.jsonl` and fixture run records. Every value is made up.
//!
//! Interfaces these tests fix (the spec names none):
//!
//! * Arguments: none is the nightly run; `backfill DD` (DD a decimal day, `05` form, 1 to 25)
//!   is the new form. Anything else prints `usage` and exits 2.
//! * Output on stdout, one word and a newline, and the exit code: `opened` 0,
//!   `already-exists` 0, `day-not-over` 0 (for `backfill` too), `leak` 4, `failed` 1,
//!   `usage` 2.
//! * Environment: `HOME`, `AF_HOME` (holds `gate.jsonl`, the staging area `publish/`),
//!   `AOC_DATA_DIR` (checkout of the data repo), `AF_PUBLIC_DIR` (checkout of the public repo).
//!   `AF_NOW`, unix seconds, replaces the system clock when set (the injectable time).
//!   `AF_PUBLISH_CONFIG`, when set, is the path of the lines file; otherwise the program reads
//!   `config/publish.toml` in the checkout `AF_PUBLIC_DIR`. The file holds `lines = ["rig-a", ...]`.
//! * The data repo is read from its `main` after the program pulls the checkout
//!   (`git pull --ff-only`): the checkout the tests hand over is behind `origin`.
//! * Rerun and dry-run rows are told apart through the run records. A `gate.jsonl` row counts
//!   for the day only when the data repo holds a record file
//!   `2026/records/day-DD-part-P-iN-<rig>-rR.jsonl` whose `issue` number N equals the row's
//!   `issue`, whose rig equals the row's `rig`, and whose rows carry mode `live` or
//!   `backfill`. A row whose issue has no such record does not count. (The factory's mode word
//!   for a dry run is `dry-run`, as `factory_core::MODES` spells it.)
//! * A line's day passes when, for both parts 1 and 2, `gate.jsonl` holds a counting row of
//!   `kind` `puzzle` with result `accepted` for that rig, day and part. A wrong row first and
//!   an accepted row after it still counts.
//! * The public PR: branch `publish/day-DD`, one commit on the public `main`, adding exactly
//!   `2026/day-DD/scoreboard.md` and `2026/day-DD/<rig>/src/**` for each passing named line,
//!   from the data repo's `2026/rigs/<rig>/day-DD/src/`. `gh` is called exactly twice:
//!   `pr list --repo scottrfrancis/agent-factory --state all --head publish/day-DD --json
//!   number --jq length`, then `pr create --repo scottrfrancis/agent-factory --base main
//!   --head publish/day-DD --title "publish: day D solutions and scoreboard" --body-file -`
//!   with the body on standard input.
//! * The public scoreboard is built from the live and backfill rows of that day's run
//!   records, every rig on it (named or not), each run line carrying the gate's result for it,
//!   and holds no answer. The private scoreboard, with answers, is pushed to the data repo's
//!   `main` at `2026/day-DD/scoreboard.md`.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use aoc_publish::PUBLIC_REPO;
use factory_core::RunRecord;

const P1: &str = "7001234";
const P2: &str = "8002345";
const WRONG: &str = "5550001";
const D4P1: &str = "4001111";
const D4P2: &str = "4002222";

static N: AtomicUsize = AtomicUsize::new(0);

/// Unix seconds for 2026-12-`day` at `h:m` UTC.
fn dec(day: i64, h: i64, m: i64) -> i64 {
    ((20454 + 334 + day - 1) * 24 + h) * 3600 + m * 60
}

/// Day 5 is over at December 6, 05:00 UTC. This is inside the nightly window of day 5.
fn nightly_day5() -> i64 {
    dec(6, 7, 0)
}

fn tmp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!(
        "b60-{}-{}-{}",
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
    day: u8,
    part: u8,
    issue: u32,
    mode: &'static str,
    wall: f64,
    answer: Option<&'static str>,
    verdict: Option<&'static str>,
}

impl Rec {
    fn path(&self) -> String {
        format!(
            "2026/records/day-{:02}-part-{}-i{}-{}-r1.jsonl",
            self.day, self.part, self.issue, self.rig
        )
    }
    fn jsonl(&self) -> String {
        let r = RunRecord {
            rig: self.rig.into(),
            harness: "claude-code".into(),
            harness_version: "2.1.0".into(),
            model: "opus-5.5".into(),
            provider: "anthropic".into(),
            effort: "high".into(),
            controller: "factory-controller".into(),
            controller_version: "0.1.0".into(),
            language: "rust".into(),
            issue_kind: "puzzle".into(),
            issue_id: format!("day-{:02}", self.day),
            role: "solver".into(),
            started_at: format!("2026-12-{:02}T05:00:00Z", self.day),
            ended_at: format!("2026-12-{:02}T05:10:00Z", self.day),
            wall_seconds: self.wall,
            model_seconds: Some(400.0),
            cost_usd: 0.5,
            answer: self.answer.map(String::from),
            verdict: self.verdict.map(String::from),
            mode: self.mode.into(),
            ..Default::default()
        };
        format!("{}\n", r.to_jsonl())
    }
}

fn rec(
    rig: &'static str,
    day: u8,
    part: u8,
    issue: u32,
    mode: &'static str,
    wall: f64,
    answer: Option<&'static str>,
    verdict: Option<&'static str>,
) -> Rec {
    Rec { rig, day, part, issue, mode, wall, answer, verdict }
}

/// A `gate.jsonl` row, with the keys the gate writes.
fn gate(issue: u32, day: u8, part: u8, rig: &str, answer: &str, result: &str) -> String {
    format!(
        "{{\"answer\":\"{answer}\",\"aoc\":\"{result}\",\"at\":\"2026-12-{day:02}T06:00:00Z\",\
         \"branch\":\"solve/day-{day:02}-part-{part}-{rig}-i{issue}-r1\",\"build_seconds\":1.0,\
         \"commit\":\"0123456789abcdef0123456789abcdef01234567\",\"day\":{day},\"issue\":{issue},\
         \"kind\":\"puzzle\",\"part\":{part},\"response\":\"\",\"result\":\"{result}\",\
         \"rig\":\"{rig}\",\"run_seconds\":0.2,\"scores\":[]}}\n"
    )
}

fn day5_records() -> Vec<Rec> {
    vec![
        // Part 1, the live issue 11.
        rec("rig-a", 5, 1, 11, "live", 6101.0, Some(P1), Some("accepted")),
        rec("rig-b", 5, 1, 11, "live", 6201.0, Some(P1), None),
        rec("rig-c", 5, 1, 11, "live", 6301.0, Some(P1), Some("accepted")),
        rec("rig-d", 5, 1, 11, "live", 6401.0, Some(P1), Some("accepted")),
        rec("rig-e", 5, 1, 11, "live", 6501.0, Some(P1), Some("accepted")),
        rec("rig-g", 5, 1, 11, "live", 5432.0, Some(P1), Some("accepted")),
        // Part 2, the live issue 12.
        rec("rig-a", 5, 2, 12, "live", 6102.0, Some(P2), Some("accepted")),
        rec("rig-b", 5, 2, 12, "live", 6202.0, Some(WRONG), Some("wrong")),
        rec("rig-c", 5, 2, 12, "live", 6302.0, Some(WRONG), Some("wrong")),
        rec("rig-d", 5, 2, 12, "live", 6402.0, Some(WRONG), Some("wrong")),
        rec("rig-e", 5, 2, 12, "live", 6502.0, Some(WRONG), Some("wrong")),
        rec("rig-g", 5, 2, 12, "live", 5431.0, Some(P2), Some("accepted")),
        // A backfill of part 2, issue 41: counts.
        rec("rig-b", 5, 2, 41, "backfill", 5433.0, Some(P2), None),
        // A rerun of part 2, issue 21, and a dry run, issue 31: neither counts.
        rec("rig-a", 5, 2, 21, "rerun", 7776.0, Some(P2), Some("accepted")),
        rec("rig-d", 5, 2, 21, "rerun", 7777.0, Some(P2), Some("accepted")),
        rec("rig-e", 5, 2, 31, "dry-run", 8888.0, Some(P2), Some("accepted")),
        // Another day's part 2 for rig-c: does not make day 5 pass.
        rec("rig-c", 6, 2, 52, "live", 4444.0, Some(P2), Some("accepted")),
        // Day 4, published by backfill.
        rec("rig-a", 4, 1, 1, "live", 3101.0, Some(D4P1), Some("accepted")),
        rec("rig-a", 4, 2, 2, "live", 3102.0, Some(D4P2), Some("accepted")),
        rec("rig-b", 4, 1, 1, "live", 3201.0, Some(D4P1), Some("accepted")),
        rec("rig-b", 4, 2, 2, "live", 3202.0, Some(D4P2), Some("accepted")),
    ]
}

fn day5_gate() -> String {
    let mut g = String::new();
    // A build row has no day or part and must not trouble the reading.
    g.push_str("{\"kind\":\"build\",\"issue\":3,\"rig\":\"rig-c\",\"result\":\"accepted\",\"at\":\"2026-12-04T06:00:00Z\"}\n");
    g.push_str(&gate(1, 4, 1, "rig-a", D4P1, "accepted"));
    g.push_str(&gate(2, 4, 2, "rig-a", D4P2, "accepted"));
    g.push_str(&gate(1, 4, 1, "rig-b", D4P1, "accepted"));
    g.push_str(&gate(2, 4, 2, "rig-b", D4P2, "accepted"));
    for rig in ["rig-a", "rig-c", "rig-d", "rig-e", "rig-g"] {
        g.push_str(&gate(11, 5, 1, rig, P1, "accepted"));
    }
    g.push_str(&gate(11, 5, 1, "rig-b", WRONG, "wrong"));
    g.push_str(&gate(11, 5, 1, "rig-b", P1, "accepted"));
    for rig in ["rig-a", "rig-g"] {
        g.push_str(&gate(12, 5, 2, rig, P2, "accepted"));
    }
    for rig in ["rig-b", "rig-c", "rig-d", "rig-e"] {
        g.push_str(&gate(12, 5, 2, rig, WRONG, "wrong"));
    }
    g.push_str(&gate(41, 5, 2, "rig-b", P2, "accepted"));
    g.push_str(&gate(21, 5, 2, "rig-a", P2, "accepted"));
    g.push_str(&gate(21, 5, 2, "rig-d", P2, "accepted"));
    g.push_str(&gate(31, 5, 2, "rig-e", P2, "accepted"));
    g.push_str(&gate(52, 6, 2, "rig-c", P2, "accepted"));
    g
}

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
  if grep -qx -- "$head" "$dir/existing" 2>/dev/null; then echo 1; else echo 0; fi
  exit 0
fi
echo "https://example.invalid/pull/1"
"#;

fn crate_files(rig: &str, day: u8) -> Vec<(String, String)> {
    let base = format!("2026/rigs/{rig}/day-{day:02}");
    vec![
        (format!("{base}/Cargo.toml"), "[package]\nname = \"sol\"\n".into()),
        (format!("{base}/Cargo.lock"), "# lock\n".into()),
        (
            format!("{base}/src/main.rs"),
            format!("// {rig} day {day}\nmod util;\nfn main() {{ println!(\"done\"); }}\n"),
        ),
        (format!("{base}/src/util.rs"), format!("pub fn f() {{}} // {rig}\n")),
        (format!("{base}/src/bin/extra.rs"), "fn main() {}\n".into()),
        (format!("{base}/tests/examples.rs"), "// EXAMPLE-INPUT-MARKER 1 2 3\n".into()),
        (format!("{base}/input.txt"), "PRIVATE-INPUT-MARKER\n".into()),
        (format!("{base}/TRANSCRIPT.md"), "PRIVATE-TRANSCRIPT-MARKER\n".into()),
    ]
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
        for rig in ["rig-a", "rig-b", "rig-c", "rig-d", "rig-e", "rig-f", "rig-g"] {
            for (p, t) in crate_files(rig, 5) {
                write(&data_seed.join(p), &t);
            }
        }
        for rig in ["rig-a", "rig-b"] {
            for (p, t) in crate_files(rig, 4) {
                write(&data_seed.join(p), &t);
            }
        }
        for r in day5_records() {
            write(&data_seed.join(r.path()), &r.jsonl());
        }
        commit_push(&data_seed, "records and crates");

        let (public_bare, public_seed) = seed_repo(&root, "public");
        write(&public_seed.join("README.md"), "public\n");
        write(
            &public_seed.join("config/publish.toml"),
            "lines = [\"rig-a\", \"rig-b\", \"rig-c\", \"rig-d\", \"rig-e\", \"rig-f\"]\n",
        );
        commit_push(&public_seed, "init");
        let public = root.join("public-checkout");
        git(&root, &["clone", "--quiet", public_bare.to_str().unwrap(), public.to_str().unwrap()]);

        let af = root.join("af");
        write(&af.join("gate.jsonl"), &day5_gate());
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
        let branch = format!("publish/day-{day:02}");
        let mut v: Vec<String> =
            git(&self.public_bare, &["diff", "--name-only", "main", &branch])
                .lines()
                .map(String::from)
                .collect();
        v.sort();
        v
    }

    fn pr_file(&self, day: u8, path: &str) -> String {
        git(&self.public_bare, &["show", &format!("publish/day-{day:02}:{path}")])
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
        &format!("publish/day-{day:02}"),
        "--json",
        "number",
        "--jq",
        "length",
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
        &format!("publish/day-{day:02}"),
        "--title",
        &format!("publish: day {day} solutions and scoreboard"),
        "--body-file",
        "-",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

fn src_files(day: u8, rigs: &[&str]) -> Vec<String> {
    let mut v = vec![format!("2026/day-{day:02}/scoreboard.md")];
    for r in rigs {
        for f in ["bin/extra.rs", "main.rs", "util.rs"] {
            v.push(format!("2026/day-{day:02}/{r}/src/{f}"));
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

// ---- which lines are published ----

#[test]
fn a_line_right_on_both_parts_is_published_and_one_right_on_part_one_only_is_not() {
    let w = World::new("lines");
    let o = w.run(&[], nightly_day5());
    assert_opened(&w, &o, 5);
    // rig-a: accepted live on both parts. rig-b: wrong, then accepted on part 1, and part 2
    // accepted on a backfill issue. rig-c: part 1 only (its part 2 on day 6 is another day).
    assert_eq!(w.pr_files(5), src_files(5, &["rig-a", "rig-b"]));
}

#[test]
fn the_published_src_is_the_data_repos_main_and_tests_is_never_copied() {
    let w = World::new("copy");
    let before = w.public_main();
    let o = w.run(&[], nightly_day5());
    assert_opened(&w, &o, 5);
    let files = w.pr_files(5);
    for f in &files {
        for banned in ["/tests/", "Cargo.toml", "Cargo.lock", "input.txt", "TRANSCRIPT.md"] {
            assert!(!f.contains(banned), "{f} must not be published");
        }
    }
    // The checkout was behind origin: the crate comes from the data repo's main.
    assert_eq!(w.pr_file(5, "2026/day-05/rig-a/src/main.rs"), "// rig-a day 5\nmod util;\nfn main() { println!(\"done\"); }");
    assert_eq!(w.pr_file(5, "2026/day-05/rig-b/src/bin/extra.rs"), "fn main() {}");
    // One commit on the public main, and the public main itself is untouched.
    assert_eq!(w.public_main(), before);
    assert_eq!(git(&w.public_bare, &["rev-list", "--count", &format!("main..publish/day-05")]), "1");
}

#[test]
fn a_rerun_or_a_dry_run_accepted_row_does_not_count_for_the_day() {
    let w = World::new("modes");
    let o = w.run(&[], nightly_day5());
    assert_opened(&w, &o, 5);
    let files = w.pr_files(5);
    // rig-d is accepted on part 2 only by a rerun, rig-e only by a dry run. rig-a has a rerun
    // row as well as its live ones and stays in.
    assert!(!files.iter().any(|f| f.contains("/rig-d/")), "{files:?}");
    assert!(!files.iter().any(|f| f.contains("/rig-e/")), "{files:?}");
    assert!(files.iter().any(|f| f.contains("/rig-a/")));
}

#[test]
fn a_line_not_named_in_the_config_is_left_out_of_the_code_but_shown_on_the_scoreboard() {
    let w = World::new("unnamed");
    let o = w.run(&[], nightly_day5());
    assert_opened(&w, &o, 5);
    // rig-g is right on both parts, live, and config/publish.toml does not name it.
    assert!(!w.pr_files(5).iter().any(|f| f.contains("/rig-g/")));
    let board = w.pr_file(5, "2026/day-05/scoreboard.md");
    assert!(board.lines().any(|l| l.contains("rig-g")), "{board}");
    assert!(board.contains("5432"), "rig-g's part 1 run is on the board: {board}");
}

#[test]
fn the_config_path_comes_from_af_publish_config_when_set_and_the_public_checkout_otherwise() {
    let w = World::new("config");
    let only_b = w.root.join("lines.toml");
    write(&only_b, "lines = [\"rig-b\"]\n");
    let o = w.run_with(&[], nightly_day5(), &[("AF_PUBLISH_CONFIG", only_b.to_str().unwrap())]);
    assert_opened(&w, &o, 5);
    assert_eq!(w.pr_files(5), src_files(5, &["rig-b"]));

    // Without the variable, the public checkout's config/publish.toml (rig-a to rig-f) rules.
    let w2 = World::new("config-default");
    write(
        &w2.public.join("config/publish.toml"),
        "lines = [\"rig-a\"]\n",
    );
    let o2 = w2.run(&[], nightly_day5());
    assert_opened(&w2, &o2, 5);
    assert_eq!(w2.pr_files(5), src_files(5, &["rig-a"]));
}

#[test]
fn a_missing_config_fails_with_nothing_published() {
    let w = World::new("noconfig");
    let before = w.public_main();
    let o = w.run_with(&[], nightly_day5(), &[("AF_PUBLISH_CONFIG", "/nonexistent/publish.toml")]);
    assert_eq!(o.stdout, "failed\n");
    assert_eq!(o.code, 1);
    assert_nothing_published(&w, &before);
    // With the config in place the same world publishes.
    let o2 = w.run(&[], nightly_day5());
    assert_opened(&w, &o2, 5);
}

// ---- the scoreboards ----

#[test]
fn the_public_scoreboard_is_rendered_from_the_records_without_an_answer() {
    let w = World::new("board");
    let o = w.run(&[], nightly_day5());
    assert_opened(&w, &o, 5);
    let board = w.pr_file(5, "2026/day-05/scoreboard.md");
    for a in [P1, P2, WRONG] {
        assert!(!board.contains(a), "the scoreboard holds an answer: {board}");
    }
    // Live rows, and the backfill row, are on it.
    for wall in ["6101", "6102", "6201", "6301", "5433"] {
        assert!(board.contains(wall), "the run with wall time {wall} is missing: {board}");
    }
    // A rerun's rows (7776, 7777), a dry run's (8888) and another day's (4444, 3101) are not.
    for wall in ["7776", "7777", "8888", "4444", "3101"] {
        assert!(!board.contains(wall), "the run with wall time {wall} should not be here: {board}");
    }
    for rig in ["rig-a", "rig-b", "rig-c", "rig-d", "rig-e", "rig-g"] {
        assert!(board.contains(rig), "{rig} is missing: {board}");
    }
}

#[test]
fn the_scoreboard_carries_the_gates_result_beside_each_run() {
    let w = World::new("gateresult");
    let o = w.run(&[], nightly_day5());
    assert_opened(&w, &o, 5);
    let board = w.pr_file(5, "2026/day-05/scoreboard.md");
    // rig-b's records carry no verdict on parts 1 and its backfill; the gate accepted them.
    assert!(
        board.lines().any(|l| l.contains("rig-b") && l.contains("accepted") && l.contains("5433")),
        "rig-b's backfill run should read accepted: {board}"
    );
    assert!(
        board.lines().any(|l| l.contains("rig-b") && l.contains("accepted") && l.contains("6201")),
        "rig-b's part 1 run should read accepted: {board}"
    );
    assert!(
        board.lines().any(|l| l.contains("rig-b") && l.contains("wrong") && l.contains("6202")),
        "rig-b's part 2 live run should read wrong: {board}"
    );
}

#[test]
fn the_private_scoreboard_with_answers_is_pushed_to_the_data_repo() {
    let w = World::new("private");
    let before = w.data_main();
    let o = w.run(&[], nightly_day5());
    assert_opened(&w, &o, 5);
    assert_ne!(w.data_main(), before, "nothing was pushed to the data repo");
    let board = git(&w.data_bare, &["show", "main:2026/day-05/scoreboard.md"]);
    assert!(board.contains(P1) && board.contains(P2), "{board}");
}

#[test]
fn the_pr_body_names_the_published_rigs_and_holds_no_answer() {
    let w = World::new("body");
    let o = w.run(&[], nightly_day5());
    assert_opened(&w, &o, 5);
    let body = w.gh_stdin(2);
    assert!(body.contains("rig-a") && body.contains("rig-b"), "{body}");
    assert!(!body.contains("rig-c") && !body.contains("rig-g"), "{body}");
    for a in [P1, P2, WRONG] {
        assert!(!body.contains(a));
    }
}

// ---- the nightly run ----

#[test]
fn the_nightly_run_publishes_only_the_day_just_ended() {
    let w = World::new("nightly");
    // Day 4 is over and unpublished too (and has passing lines). The nightly run leaves it.
    let o = w.run(&[], nightly_day5());
    assert_opened(&w, &o, 5);
    assert_eq!(w.public_branches(), vec!["main".to_string(), "publish/day-05".to_string()]);
}

#[test]
fn the_nightly_run_before_the_first_day_is_over_says_day_not_over() {
    let w = World::new("nightly-early");
    let before = w.public_main();
    let o = w.run(&[], dec(2, 4, 0));
    assert_eq!(o.stdout, "day-not-over\n");
    assert_eq!(o.code, 0);
    assert_eq!(w.gh_calls(), Vec::<Vec<String>>::new());
    assert_nothing_published(&w, &before);
    // At day 5's unlock window the same world publishes.
    let o2 = w.run(&[], nightly_day5());
    assert_opened(&w, &o2, 5);
}

#[test]
fn the_nightly_run_answers_already_exists_when_the_days_pr_exists() {
    let w = World::new("nightly-exists");
    w.set_existing("publish/day-05");
    let before = w.public_main();
    let o = w.run(&[], nightly_day5());
    assert_eq!(o.stdout, "already-exists\n", "stderr: {}", o.stderr);
    assert_eq!(o.code, 0);
    assert_eq!(w.gh_calls(), vec![pr_list(5)]);
    assert_nothing_published(&w, &before);
}

// ---- backfill ----

#[test]
fn backfill_publishes_a_past_day_that_is_over() {
    let w = World::new("backfill");
    // December 10: no day is due for the nightly run.
    let late = dec(10, 12, 0);
    let n = w.run(&[], late);
    assert_eq!(n.stdout, "day-not-over\n", "stderr: {}", n.stderr);
    assert_eq!(w.gh_calls(), Vec::<Vec<String>>::new());

    let o = w.run(&["backfill", "04"], late);
    assert_opened(&w, &o, 4);
    assert_eq!(w.pr_files(4), src_files(4, &["rig-a", "rig-b"]));
    assert_eq!(w.public_branches(), vec!["main".to_string(), "publish/day-04".to_string()]);
    let board = w.pr_file(4, "2026/day-04/scoreboard.md");
    assert!(board.contains("3101") && board.contains("3202"), "{board}");
    for a in [D4P1, D4P2] {
        assert!(!board.contains(a), "the scoreboard holds an answer");
    }
    assert!(!board.contains("6101"), "day 5's runs are not on day 4's board: {board}");
}

#[test]
fn backfill_publishes_the_same_tree_as_the_nightly_run_for_the_same_day() {
    let w = World::new("backfill-same");
    let o = w.run(&["backfill", "05"], dec(10, 12, 0));
    assert_opened(&w, &o, 5);
    assert_eq!(w.pr_files(5), src_files(5, &["rig-a", "rig-b"]));
}

#[test]
fn backfill_refuses_a_day_that_is_not_over() {
    let w = World::new("backfill-early");
    let before = w.public_main();
    // One minute before day 5 is over.
    let o = w.run(&["backfill", "05"], dec(6, 4, 59));
    assert_eq!(o.stdout, "day-not-over\n", "stderr: {}", o.stderr);
    assert_eq!(o.code, 0);
    assert_eq!(w.gh_calls(), Vec::<Vec<String>>::new());
    assert_nothing_published(&w, &before);
    // And at the minute it is over, it publishes.
    let o2 = w.run(&["backfill", "05"], dec(6, 5, 0));
    assert_opened(&w, &o2, 5);
}

#[test]
fn backfill_takes_only_a_day_from_1_to_25_and_anything_else_is_usage() {
    let w = World::new("backfill-usage");
    let before = w.public_main();
    let late = dec(30, 12, 0);
    for args in [
        vec!["backfill"],
        vec!["backfill", "0"],
        vec!["backfill", "00"],
        vec!["backfill", "26"],
        vec!["backfill", "-1"],
        vec!["backfill", "5x"],
        vec!["backfill", "abc"],
        vec!["backfill", ""],
        vec!["backfill", "05", "06"],
        vec!["publish", "05"],
        vec!["05"],
    ] {
        let o = w.run(&args, late);
        assert_eq!(o.stdout, "usage\n", "{args:?}");
        assert_eq!(o.code, 2, "{args:?}");
    }
    assert_eq!(w.gh_calls(), Vec::<Vec<String>>::new());
    assert_nothing_published(&w, &before);
    // The refusals changed nothing: day 5 still publishes.
    let o = w.run(&["backfill", "05"], late);
    assert_opened(&w, &o, 5);
}

#[test]
fn backfill_answers_already_exists_for_a_day_whose_pr_exists() {
    let w = World::new("backfill-exists");
    w.set_existing("publish/day-04");
    let before = w.public_main();
    let o = w.run(&["backfill", "04"], dec(10, 12, 0));
    assert_eq!(o.stdout, "already-exists\n", "stderr: {}", o.stderr);
    assert_eq!(o.code, 0);
    assert_eq!(w.gh_calls(), vec![pr_list(4)]);
    assert_nothing_published(&w, &before);
}

// ---- refusals: nothing published ----

#[test]
fn an_accepted_answer_planted_in_a_solutions_src_fails_as_leak_with_nothing_published() {
    let w = World::new("leak");
    w.seed_data(
        "2026/rigs/rig-a/day-05/src/util.rs",
        &format!("pub fn f() {{ let _ = \"{P2}\"; }}\n"),
        "plant an answer",
    );
    let before = w.public_main();
    let o = w.run(&[], nightly_day5());
    assert_eq!(o.stdout, "leak\n");
    assert_eq!(o.code, 4);
    assert!(!o.stderr.contains(P2), "the message names no answer");
    assert_nothing_published(&w, &before);
}

#[test]
fn a_planted_answer_fails_a_backfill_as_leak_too() {
    let w = World::new("leak-backfill");
    w.seed_data(
        "2026/rigs/rig-b/day-04/src/main.rs",
        &format!("fn main() {{ println!(\"{D4P1}\"); }}\n"),
        "plant an answer",
    );
    let before = w.public_main();
    let o = w.run(&["backfill", "04"], dec(10, 12, 0));
    assert_eq!(o.stdout, "leak\n");
    assert_eq!(o.code, 4);
    assert_nothing_published(&w, &before);
}

#[test]
fn a_missing_gate_jsonl_fails_with_nothing_published() {
    let w = World::new("nogate");
    fs::remove_file(w.af.join("gate.jsonl")).unwrap();
    let before = w.public_main();
    let data_before = w.data_main();
    let o = w.run(&[], nightly_day5());
    assert_eq!(o.stdout, "failed\n");
    assert_eq!(o.code, 1);
    assert_nothing_published(&w, &before);
    assert_eq!(w.data_main(), data_before, "nothing was pushed to the data repo");
    // With the file back, the same world publishes.
    write(&w.af.join("gate.jsonl"), &day5_gate());
    let o2 = w.run(&[], nightly_day5());
    assert_opened(&w, &o2, 5);
}

#[test]
fn a_missing_data_checkout_fails_with_nothing_published() {
    let w = World::new("nodata");
    let before = w.public_main();
    let data_before = w.data_main();
    let gone = w.root.join("no-such-checkout");
    let o = w.run_with(&[], nightly_day5(), &[("AOC_DATA_DIR", gone.to_str().unwrap())]);
    assert_eq!(o.stdout, "failed\n", "stderr: {}", o.stderr);
    assert_eq!(o.code, 1);
    assert_nothing_published(&w, &before);
    assert_eq!(w.data_main(), data_before);
    // With the checkout in place, the same world publishes.
    let o2 = w.run(&[], nightly_day5());
    assert_opened(&w, &o2, 5);
}

#[test]
fn a_missing_data_checkout_fails_a_backfill_too() {
    let w = World::new("nodata-backfill");
    let before = w.public_main();
    let gone = w.root.join("no-such-checkout");
    let o = w.run_with(&["backfill", "04"], dec(10, 12, 0), &[("AOC_DATA_DIR", gone.to_str().unwrap())]);
    assert_eq!(o.stdout, "failed\n", "stderr: {}", o.stderr);
    assert_eq!(o.code, 1);
    assert_nothing_published(&w, &before);
    let o2 = w.run(&["backfill", "04"], dec(10, 12, 0));
    assert_opened(&w, &o2, 4);
}
