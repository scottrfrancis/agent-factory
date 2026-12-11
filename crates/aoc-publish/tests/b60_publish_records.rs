//! Acceptance tests for B-60: publishing from the records and the ledger the factory keeps
//! (docs/plan.md#publish). They drive the `aoc-publish` binary, with real `git` on local
//! bare repos for the data repo and the public repo, a fake `gh` on `PATH`, a fixture
//! `ledger.txt` and fixture run records. Every value is made up.
//!
//! Interfaces these tests fix (the spec names none):
//!
//! * Arguments: none is the nightly run; `backfill DD` (DD a decimal day, `5` or `05`, 1 to 25)
//!   is the new form. Anything else prints `usage` and exits 2.
//! * Output on stdout, one word and a newline, and the exit code: `opened` 0,
//!   `already-exists` 0, `day-not-over` 0 (for `backfill` too), `leak` 4, `failed` 1,
//!   `usage` 2.
//! * Environment: `HOME`, `AF_HOME` (holds `ledger.txt` and the staging area `publish/`),
//!   `AOC_DATA_DIR` (checkout of the data repo), `AF_PUBLIC_DIR` (checkout of the public repo).
//!   `AF_NOW`, unix seconds, replaces the system clock when set (the injectable time).
//!   `AF_PUBLISH_CONFIG`, when set, is the path of the lines file; otherwise the program reads
//!   `config/publish.toml` in the checkout `AF_PUBLIC_DIR`. The file holds `lines = ["rig-a", ...]`.
//!   The tests write no `gate.jsonl`: the program must not need it.
//! * The data repo is read from its `main` after the program pulls the checkout
//!   (`git pull --ff-only`): the checkout the tests hand over is behind `origin`.
//! * A line's answer on a part is right when its newest run record for that day and part,
//!   among `2026/records/day-DD-part-P-iN-<rig>-rR.jsonl`, holds in `answer` (compared as a
//!   string) the answer of the ledger's `accepted D P COMMIT ANSWER` line for that day and
//!   part. Newest is the highest issue N, then the highest run R, compared as numbers (issue 9
//!   is older than issue 11, run 9 older than run 10). A record with a null answer is not
//!   right. A rerun's record counts like a live run's. Other ledger lines (`done D P step`,
//!   build lines) are ignored. A line passes the day when it is right on both parts.
//! * The public PR: branch `publish/day-DD-full`, one commit on the public `main`, adding
//!   `2026/day-DD/scoreboard.md`, `2026/day-DD/records.jsonl` and, for each named line that has
//!   a crate (passing or not, since B-67), every `src/` directory under
//!   `2026/rigs/<rig>/day-DD/` on the data repo's `main`, file for file, at
//!   `2026/day-DD/<rig>/<path below the crate>`, plus the crate's `PLAN.md` at
//!   `2026/day-DD/<rig>/PLAN.md` (the fixtures hold no `DECISION.md`, `README.md` or book
//!   chapter). Nothing under `vendor/` or `target/`, no `tests/`, `Cargo.toml`, `Cargo.lock`,
//!   `TRANSCRIPT.md` or input. A leak in one line's `src/` withholds that line, names it on the
//!   scoreboard (`- <rig>: answer`) and the day still opens. `gh` is called
//!   exactly twice: `pr list --repo scottrfrancis/agent-factory --state all --head
//!   publish/day-DD-full --json state --jq '.[].state'`, then `pr create --repo
//!   scottrfrancis/agent-factory --base main --head publish/day-DD-full --title "publish: day D
//!   solutions and scoreboard" --body-file -` with the body on standard input.
//! * The public scoreboard lists, for every rig with records that day (named or not), its
//!   newest run on each part: one line holding the rig, the run's wall seconds, tokens
//!   (input count), cost, and the mode word (`live`, `backfill` or `rerun`), and the word
//!   `right` or `wrong` for whether the answer was right. An older run of the same rig and
//!   part is not listed. It holds no answer. The private scoreboard, with answers, is pushed
//!   to the data repo's `main` at `2026/day-DD/scoreboard.md`.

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
    run: u32,
    mode: &'static str,
    wall: f64,
    answer: Option<&'static str>,
}

impl Rec {
    fn path(&self) -> String {
        format!(
            "2026/records/day-{:02}-part-{}-i{}-{}-r{}.jsonl",
            self.day, self.part, self.issue, self.rig, self.run
        )
    }
    /// Tokens in are three times the wall time and cost is a thousandth of it, so each
    /// run's figures are its own.
    fn tokens(&self) -> u64 {
        (self.wall * 3.0) as u64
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
            tokens_input: self.tokens(),
            cost_usd: self.wall / 1000.0,
            answer: self.answer.map(String::from),
            // The record's own verdict is left empty: rightness comes from the ledger.
            verdict: None,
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
    run: u32,
    mode: &'static str,
    wall: f64,
    answer: Option<&'static str>,
) -> Rec {
    Rec { rig, day, part, issue, run, mode, wall, answer }
}

fn day5_records() -> Vec<Rec> {
    vec![
        // rig-a: an older wrong run on issue 9, then the right one on issue 11 (9 < 11).
        rec("rig-a", 5, 1, 9, 1, "live", 6191.0, Some(WRONG)),
        rec("rig-a", 5, 1, 11, 1, "live", 6101.0, Some(P1)),
        rec("rig-a", 5, 2, 12, 1, "live", 6102.0, Some(P2)),
        // rig-b: on issue 11, run 9 is wrong and run 10 is right (9 < 10). Part 2 was wrong
        // live and is right on the newer rerun.
        rec("rig-b", 5, 1, 11, 9, "live", 6209.0, Some(WRONG)),
        rec("rig-b", 5, 1, 11, 10, "live", 6210.0, Some(P1)),
        rec("rig-b", 5, 2, 12, 1, "live", 6202.0, Some(WRONG)),
        rec("rig-b", 5, 2, 21, 1, "rerun", 6221.0, Some(P2)),
        // rig-c: right on part 2 live, but the newer rerun is wrong.
        rec("rig-c", 5, 1, 11, 1, "live", 6301.0, Some(P1)),
        rec("rig-c", 5, 2, 12, 1, "live", 6302.0, Some(P2)),
        rec("rig-c", 5, 2, 21, 1, "rerun", 6321.0, Some(WRONG)),
        // rig-d: part 1 right on a backfill; part 2 holds part 1's answer.
        rec("rig-d", 5, 1, 41, 1, "backfill", 6401.0, Some(P1)),
        rec("rig-d", 5, 2, 12, 1, "live", 6402.0, Some(P1)),
        // rig-e: part 1 right; part 2 has no answer.
        rec("rig-e", 5, 1, 11, 1, "live", 6501.0, Some(P1)),
        rec("rig-e", 5, 2, 12, 1, "live", 6502.0, None),
        // rig-g: right on both parts, but not named in the config.
        rec("rig-g", 5, 1, 11, 1, "live", 5432.0, Some(P1)),
        rec("rig-g", 5, 2, 12, 1, "live", 5431.0, Some(P2)),
        // Another day for rig-c: does not make day 5 pass or appear on its board.
        rec("rig-c", 6, 2, 52, 1, "live", 4444.0, Some(P2)),
        // Day 4, published by backfill.
        rec("rig-a", 4, 1, 1, 1, "live", 3101.0, Some(D4P1)),
        rec("rig-a", 4, 2, 2, 1, "live", 3102.0, Some(D4P2)),
        rec("rig-b", 4, 1, 1, 1, "live", 3201.0, Some(D4P1)),
        rec("rig-b", 4, 2, 2, 1, "live", 3202.0, Some(D4P2)),
    ]
}

/// The ledger: accepted lines for days 4 and 5 (and 6), and lines to ignore.
fn day5_ledger() -> String {
    let c = "0123456789abcdef0123456789abcdef01234567";
    format!(
        "build B-12 accepted {c}\n\
         accepted 3 1 {c} 3001111\n\
         accepted 4 1 {c} {D4P1}\n\
         done 4 1 verdict\n\
         accepted 4 2 {c} {D4P2}\n\
         done 4 2 merged\n\
         accepted 5 1 {c} {P1}\n\
         done 5 1 verdict\n\
         accepted 5 2 {c} {P2}\n\
         build B-60 accepted {c}\n\
         accepted 6 2 {c} {P2}\n"
    )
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
        write(&public_seed.join("README.md"), "public\n<!-- scorecard:start -->\n<!-- scorecard:end -->\n");
        write(
            &public_seed.join("config/publish.toml"),
            "lines = [\"rig-a\", \"rig-b\", \"rig-c\", \"rig-d\", \"rig-e\", \"rig-f\"]\n",
        );
        commit_push(&public_seed, "init");
        let public = root.join("public-checkout");
        git(&root, &["clone", "--quiet", public_bare.to_str().unwrap(), public.to_str().unwrap()]);

        let af = root.join("af");
        write(&af.join("ledger.txt"), &day5_ledger());
        write_cache(&af, 4);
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

/// The lines `config/publish.toml` names in these worlds; each has a crate for day 5.
const NAMED: [&str; 6] = ["rig-a", "rig-b", "rig-c", "rig-d", "rig-e", "rig-f"];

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

// ---- which lines are published ----

#[test]
fn every_named_line_with_a_crate_is_published_whether_or_not_it_is_right() {
    let w = World::new("lines");
    let o = w.run(&[], nightly_day5());
    assert_opened(&w, &o, 5);
    // rig-a and rig-b are right on both parts. rig-d is right on part 1 only (its part 2
    // answer is part 1's), rig-e has no answer on part 2 and rig-c's newest part 2 run is wrong:
    // all are published now, and so is rig-f, which has a crate but no records. rig-g has a
    // crate and is not named.
    assert_eq!(
        w.pr_files(5),
        src_files(5, &NAMED)
    );
    // Who is right still shows on the scoreboard.
    let board = w.pr_file(5, "2026/day-05/scoreboard.md");
    let line = |wall: &str| board.lines().find(|l| l.contains(wall)).unwrap().to_string();
    let l = line("6102");
    assert!(l.contains("rig-a") && l.contains("right") && !l.contains("wrong"), "{l}");
    let l = line("6402");
    assert!(l.contains("rig-d") && l.contains("wrong"), "{l}");
    let l = line("6401");
    assert!(l.contains("rig-d") && l.contains("right") && !l.contains("wrong"), "{l}");
}

#[test]
fn the_newest_run_decides_by_issue_then_run_as_numbers() {
    let w = World::new("newest");
    let o = w.run(&[], nightly_day5());
    assert_opened(&w, &o, 5);
    let files = w.pr_files(5);
    // rig-a: wrong on issue 9, right on issue 11. A text order would take issue 9 as newest.
    assert!(files.iter().any(|f| f.contains("/rig-a/")), "{files:?}");
    // rig-b part 1: wrong on run 9, right on run 10 of the same issue.
    assert!(files.iter().any(|f| f.contains("/rig-b/")), "{files:?}");
}

#[test]
fn a_rerun_with_the_accepted_answer_counts_and_a_newer_wrong_run_beats_an_older_right_one() {
    let w = World::new("rerun");
    let o = w.run(&[], nightly_day5());
    assert_opened(&w, &o, 5);
    let board = w.pr_file(5, "2026/day-05/scoreboard.md");
    let line = |wall: &str| board.lines().find(|l| l.contains(wall)).unwrap().to_string();
    // rig-b part 2 was wrong live and is right on the newer rerun: counted right.
    let l = line("6221");
    assert!(l.contains("rig-b") && l.contains("rerun") && l.contains("right") && !l.contains("wrong"), "{l}");
    // rig-c part 2 was right live and wrong on the newer rerun: not right. Its code is
    // published all the same.
    let l = line("6321");
    assert!(l.contains("rig-c") && l.contains("rerun") && l.contains("wrong"), "{l}");
    assert!(!board.contains("6302"), "the older right run is not listed: {board}");
    assert!(w.pr_files(5).iter().any(|f| f.contains("/rig-c/")));
}

#[test]
fn a_workspace_crate_has_every_src_copied_at_its_path_and_nothing_else() {
    let w = World::new("workspace");
    let before = w.public_main();
    let o = w.run(&[], nightly_day5());
    assert_opened(&w, &o, 5);
    let files = w.pr_files(5);
    for f in &files {
        for banned in [
            "/vendor/", "/target/", "/tests/", "Cargo.toml", "Cargo.lock", "TRANSCRIPT.md",
            "input.txt",
        ] {
            assert!(!f.contains(banned), "{f} must not be published");
        }
        // Only the scoreboard, the records, each line's PLAN.md and `src/` files remain.
        let ok = f == "2026/day-05/scoreboard.md"
            || f == "2026/day-05/records.jsonl"
            || (f.starts_with("2026/day-05/rig-") && (f.ends_with("/PLAN.md") || f.contains("/src/")));
        assert!(ok, "{f} must not be published");
        if f.ends_with("PLAN.md") {
            assert_eq!(f.matches('/').count(), 3, "{f}: PLAN.md only at the crate's root");
        }
    }
    for (rig, m) in [("rig-a", "day05"), ("rig-b", "solve")] {
        assert!(files.contains(&format!("2026/day-05/{rig}/PLAN.md")), "PLAN.md of {rig} missing");
        for f in [
            "common/src/lib.rs".to_string(),
            "common/src/nested/util.rs".to_string(),
            format!("{m}/src/main.rs"),
            format!("{m}/src/bin/extra.rs"),
        ] {
            assert!(files.contains(&format!("2026/day-05/{rig}/{f}")), "{f} of {rig} missing: {files:?}");
        }
    }
    // The checkout was behind origin: the crate comes from the data repo's main.
    assert_eq!(
        w.pr_file(5, "2026/day-05/rig-a/day05/src/main.rs"),
        "// rig-a day 5\nfn main() { println!(\"done\"); }"
    );
    assert_eq!(w.pr_file(5, "2026/day-05/rig-a/common/src/lib.rs"), "pub fn shared() {} // rig-a day 5");
    assert_eq!(w.pr_file(5, "2026/day-05/rig-b/solve/src/bin/extra.rs"), "fn main() {}");
    // One commit on the public main, and the public main itself is untouched.
    assert_eq!(w.public_main(), before);
    assert_eq!(git(&w.public_bare, &["rev-list", "--count", "main..publish/day-05-full"]), "1");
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
fn the_public_scoreboard_lists_each_lines_newest_run_per_part_without_an_answer() {
    let w = World::new("board");
    let o = w.run(&[], nightly_day5());
    assert_opened(&w, &o, 5);
    let board = w.pr_file(5, "2026/day-05/scoreboard.md");
    for a in [P1, P2, WRONG] {
        assert!(!board.contains(a), "the scoreboard holds an answer: {board}");
    }
    let line = |rig: &str, wall: &str| -> String {
        board
            .lines()
            .find(|l| l.contains(rig) && l.contains(wall))
            .unwrap_or_else(|| panic!("no line for {rig} with {wall}: {board}"))
            .to_string()
    };
    // Mode, and whether the newest run was right.
    let l = line("rig-a", "6101");
    assert!(l.contains("live") && l.contains("right") && !l.contains("wrong"), "{l}");
    let l = line("rig-b", "6210");
    assert!(l.contains("live") && l.contains("right") && !l.contains("wrong"), "{l}");
    let l = line("rig-b", "6221");
    assert!(l.contains("rerun") && l.contains("right") && !l.contains("wrong"), "{l}");
    let l = line("rig-c", "6321");
    assert!(l.contains("rerun") && l.contains("wrong"), "{l}");
    let l = line("rig-d", "6401");
    assert!(l.contains("backfill") && l.contains("right") && !l.contains("wrong"), "{l}");
    let l = line("rig-d", "6402");
    assert!(l.contains("live") && l.contains("wrong"), "{l}");
    let l = line("rig-e", "6502");
    assert!(l.contains("wrong"), "{l}");
    // Tokens and cost of a run: rig-g part 1, 5432 s, 16296 tokens in, $5.43.
    let l = line("rig-g", "5432");
    assert!(l.contains("16296") && l.contains("5.43"), "{l}");
    // Only the newest run of a rig and part is listed, and only that day's.
    for older in ["6191", "6209", "6202", "6302", "4444", "3101"] {
        assert!(!board.contains(older), "the run with wall time {older} should not be here: {board}");
    }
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
    // Every published line is named, rig-c included; rig-g is not named in the config.
    for rig in ["rig-a", "rig-b", "rig-c"] {
        assert!(body.contains(rig), "{rig} missing from {body}");
    }
    assert!(!body.contains("rig-g"), "{body}");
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
    assert_eq!(w.public_branches(), vec!["main".to_string(), "publish/day-05-full".to_string()]);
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
    w.set_existing("publish/day-05-full");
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
    // December 28: past every day's nightly window (day 25's ends on December 27, 05:00 UTC).
    let late = dec(28, 12, 0);
    let n = w.run(&[], late);
    assert_eq!(n.stdout, "day-not-over\n", "stderr: {}", n.stderr);
    assert_eq!(w.gh_calls(), Vec::<Vec<String>>::new());

    let o = w.run(&["backfill", "04"], late);
    assert_opened(&w, &o, 4);
    assert_eq!(w.pr_files(4), src_files(4, &["rig-a", "rig-b"]));
    assert_eq!(w.public_branches(), vec!["main".to_string(), "publish/day-04-full".to_string()]);
    let board = w.pr_file(4, "2026/day-04/scoreboard.md");
    assert!(board.contains("3101") && board.contains("3202"), "{board}");
    for a in [D4P1, D4P2] {
        assert!(!board.contains(a), "the scoreboard holds an answer");
    }
    assert!(!board.contains("6101"), "day 5's runs are not on day 4's board: {board}");
}

#[test]
fn backfill_takes_the_day_with_or_without_a_leading_zero() {
    let w = World::new("backfill-forms");
    let late = dec(28, 12, 0);
    let o = w.run(&["backfill", "5"], late);
    assert_opened(&w, &o, 5);
    assert_eq!(w.pr_files(5), src_files(5, &NAMED));
    // The same day in the other form finds its PR (the fake gh knows the branch).
    w.set_existing("publish/day-05-full");
    let o2 = w.run(&["backfill", "05"], late);
    assert_eq!(o2.stdout, "already-exists\n", "stderr: {}", o2.stderr);
    let o3 = w.run(&["backfill", "4"], late);
    assert_eq!(o3.stdout, "opened\n", "stderr: {}", o3.stderr);
    assert!(w.public_branches().contains(&"publish/day-04-full".to_string()));
}

#[test]
fn backfill_publishes_the_same_tree_as_the_nightly_run_for_the_same_day() {
    let w = World::new("backfill-same");
    let o = w.run(&["backfill", "05"], dec(28, 12, 0));
    assert_opened(&w, &o, 5);
    assert_eq!(w.pr_files(5), src_files(5, &NAMED));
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
    w.set_existing("publish/day-04-full");
    let before = w.public_main();
    let o = w.run(&["backfill", "04"], dec(28, 12, 0));
    assert_eq!(o.stdout, "already-exists\n", "stderr: {}", o.stderr);
    assert_eq!(o.code, 0);
    assert_eq!(w.gh_calls(), vec![pr_list(4)]);
    assert_nothing_published(&w, &before);
}

// ---- refusals: nothing published ----

#[test]
fn an_accepted_answer_planted_in_a_solutions_src_withholds_that_line_and_the_others_publish() {
    let w = World::new("leak");
    w.seed_data(
        "2026/rigs/rig-a/day-05/common/src/lib.rs",
        &format!("pub fn f() {{ let _ = \"{P2}\"; }}\n"),
        "plant an answer",
    );
    let o = w.run(&[], nightly_day5());
    assert_opened(&w, &o, 5);
    assert!(!o.stderr.contains(P2), "the message names no answer");
    // rig-a has no file in the PR; the other five lines publish.
    let others = ["rig-b", "rig-c", "rig-d", "rig-e", "rig-f"];
    assert_eq!(w.pr_files(5), src_files(5, &others));
    let board = w.pr_file(5, "2026/day-05/scoreboard.md");
    assert!(board.lines().any(|l| l.trim() == "- rig-a: answer"), "{board}");
    // The answer is nowhere in what is published.
    for f in w.pr_files(5) {
        assert!(!w.pr_file(5, &f).contains(P2), "{f} holds the answer");
    }
    assert!(!w.gh_stdin(2).contains(P2));
}

#[test]
fn a_planted_answer_withholds_that_line_of_a_backfill_too() {
    let w = World::new("leak-backfill");
    w.seed_data(
        "2026/rigs/rig-b/day-04/solve/src/main.rs",
        &format!("fn main() {{ println!(\"{D4P1}\"); }}\n"),
        "plant an answer",
    );
    let o = w.run(&["backfill", "04"], dec(28, 12, 0));
    assert_opened(&w, &o, 4);
    assert_eq!(w.pr_files(4), src_files(4, &["rig-a"]));
    let board = w.pr_file(4, "2026/day-04/scoreboard.md");
    assert!(board.lines().any(|l| l.trim() == "- rig-b: answer"), "{board}");
    for f in w.pr_files(4) {
        assert!(!w.pr_file(4, &f).contains(D4P1), "{f} holds the answer");
    }
}

#[test]
fn a_missing_ledger_fails_with_nothing_published() {
    let w = World::new("noledger");
    fs::remove_file(w.af.join("ledger.txt")).unwrap();
    let before = w.public_main();
    let data_before = w.data_main();
    let o = w.run(&[], nightly_day5());
    assert_eq!(o.stdout, "failed\n");
    assert_eq!(o.code, 1);
    assert_nothing_published(&w, &before);
    assert_eq!(w.data_main(), data_before, "nothing was pushed to the data repo");
    // With the ledger back, the same world publishes.
    write(&w.af.join("ledger.txt"), &day5_ledger());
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
    let o = w.run_with(&["backfill", "04"], dec(28, 12, 0), &[("AOC_DATA_DIR", gone.to_str().unwrap())]);
    assert_eq!(o.stdout, "failed\n", "stderr: {}", o.stderr);
    assert_eq!(o.code, 1);
    assert_nothing_published(&w, &before);
    let o2 = w.run(&["backfill", "04"], dec(28, 12, 0));
    assert_opened(&w, &o2, 4);
}
