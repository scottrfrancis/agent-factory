//! Shared harness for the B-95 acceptance tests (docs/plan.md#publish). It is B-67's harness
//! (`b67_every_line.rs`) copied and reshaped for the scorecard: a data repo with run records for
//! days 1 to 4, a hasami ledger, a cache for each day, a public repo with a README holding the
//! scorecard markers, and B-67's fake `gh`. Every answer, page and input below is made up.
//!
//! The tests drive the `aoc-publish` binary, so the API they fix is its output, not a Rust
//! function: the files the day's PR adds to the public repo and the PR body that `gh pr create`
//! reads from stdin.
//!
//! The world. Lines `rig-a`, `rig-b` and `rig-g` are named in `config/publish.toml`; no line has a
//! crate, so a PR holds `2026/day-DD/records.jsonl` and `2026/day-DD/scoreboard.md`, plus the two
//! summaries. Accepted answers are 7 digits (`DPxxxxx`: day, part), apart from the tests that
//! choose their own. The runs of days 1 to 3 (newest run per line and part is what counts):
//!
//! | day | rig-a | rig-b | rig-g |
//! | --- | --- | --- | --- |
//! | 1 | p1 older live run wrong, newest a rerun right; p2 right | right, right | right, right |
//! | 2 | right, right | p1 a rerun right; p2 wrong | no run |
//! | 3 | right, right | p1 only, wrong | p1 right; p2 a rerun right |
//!
//! `rig-a` also has a day 4 (both parts right), which is not over when the tests run on day 3's
//! night. `rig-g` records no `tokens_output` (`null`) and no `cost_usd`.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use aoc_publish::PUBLIC_REPO;

pub const RIGS: [&str; 3] = ["rig-a", "rig-b", "rig-g"];
pub const START: &str = "<!-- scorecard:start -->";
pub const END: &str = "<!-- scorecard:end -->";

/// Accepted answers, days 1 to 4, parts 1 and 2.
pub const ACCEPTED: [[&str; 2]; 4] =
    [["1100111", "1200222"], ["2100333", "2200444"], ["3100555", "3200666"], ["4100777", "4200888"]];
/// Wrong answers in the records: rig-a's superseded day 1 run, rig-b's day 2 part 2 and day 3
/// part 1.
pub const WRONG: [&str; 3] = ["9001001", "9002002", "9003003"];

static N: AtomicUsize = AtomicUsize::new(0);

/// Unix seconds for 2026-12-`day` at `h:m` UTC.
pub fn dec(day: i64, h: i64, m: i64) -> i64 {
    ((20454 + 334 + day - 1) * 24 + h) * 3600 + m * 60
}

/// Day 3 is over at December 4, 05:00 UTC; day 4 is not.
pub fn night_of_day3() -> i64 {
    dec(4, 7, 0)
}

/// Day 2 is over, day 3 is not.
pub fn night_of_day2() -> i64 {
    dec(3, 7, 0)
}

pub fn branch(day: u8) -> String {
    format!("publish/day-{day:02}-full")
}

pub fn tmp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("b95-{}-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst), name));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

pub fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

pub fn git(dir: &Path, args: &[&str]) -> String {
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
    assert!(out.status.success(), "git {args:?} failed: {}", String::from_utf8_lossy(&out.stderr));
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

pub fn commit_push(seed: &Path, msg: &str) {
    git(seed, &["add", "-A"]);
    git(seed, &["commit", "--quiet", "-m", msg]);
    git(seed, &["push", "--quiet", "-u", "origin", "main"]);
}

// ---- the runs ----

#[derive(Clone)]
pub struct Rec {
    pub day: u8,
    pub part: u8,
    pub run: u32,
    pub rig: &'static str,
    pub mode: &'static str,
    /// `None` is a right answer: the day and part's accepted one.
    pub wrong: Option<&'static str>,
    pub wall: f64,
    pub tin: u64,
    pub tout: Option<u64>,
    pub cost: Option<f64>,
}

impl Rec {
    pub fn path(&self) -> String {
        format!("2026/records/day-{:02}-part-{}-i{}{}-{}-r{}.jsonl", self.day, self.part, self.day, self.part, self.rig, self.run)
    }

    pub fn answer(&self, accepted: &[[String; 2]; 4]) -> String {
        match self.wrong {
            Some(w) => w.to_string(),
            None => accepted[usize::from(self.day) - 1][usize::from(self.part) - 1].clone(),
        }
    }

    pub fn row(&self, accepted: &[[String; 2]; 4]) -> String {
        let tout = self.tout.map_or("null".to_string(), |t| t.to_string());
        let cost = self.cost.map_or(String::new(), |c| format!("\"cost_usd\":{c},"));
        format!(
            "{{\"answer\":\"{}\",{cost}\"day\":{},\"kind\":\"run\",\"mode\":\"{}\",\"part\":{},\"rig\":\"{}\",\"role\":\"solver\",\
             \"run\":{},\"tokens_input\":{},\"tokens_output\":{tout},\"wall_seconds\":{}}}\n",
            self.answer(accepted),
            self.day,
            self.mode,
            self.part,
            self.rig,
            self.run,
            self.tin,
            self.wall,
        )
    }
}

#[allow(clippy::too_many_arguments)]
fn r(
    day: u8,
    part: u8,
    run: u32,
    rig: &'static str,
    mode: &'static str,
    wrong: Option<&'static str>,
    wall: f64,
    tin: u64,
    tout: Option<u64>,
    cost: Option<f64>,
) -> Rec {
    Rec { day, part, run, rig, mode, wrong, wall, tin, tout, cost }
}

/// Every run record of the world.
pub fn records() -> Vec<Rec> {
    let (l, rr) = ("live", "rerun");
    vec![
        // rig-a: the day 1 part 1 run r1 is superseded by the rerun r2 and must count nowhere.
        r(1, 1, 1, "rig-a", l, Some(WRONG[0]), 111.0, 9_000_000, Some(9_000_000), Some(99.0)),
        r(1, 1, 2, "rig-a", rr, None, 3630.0, 1_040_000, Some(210_000), Some(1.234)),
        r(1, 2, 1, "rig-a", l, None, 5400.0, 2_060_000, Some(310_000), Some(2.345)),
        r(2, 1, 1, "rig-a", l, None, 1830.0, 520_000, Some(110_000), Some(0.567)),
        r(2, 2, 1, "rig-a", l, None, 7230.0, 3_020_000, Some(420_000), Some(3.456)),
        r(3, 1, 1, "rig-a", l, None, 2484.0, 640_000, Some(130_000), Some(0.678)),
        r(3, 2, 1, "rig-a", l, None, 4500.0, 1_100_000, Some(250_000), Some(1.789)),
        r(4, 1, 1, "rig-a", l, None, 600.0, 5_000_000, Some(5_000_000), Some(50.0)),
        r(4, 2, 1, "rig-a", l, None, 600.0, 5_000_000, Some(5_000_000), Some(50.0)),
        // rig-b
        r(1, 1, 1, "rig-b", l, None, 2000.0, 700_000, Some(150_000), Some(0.801)),
        r(1, 2, 1, "rig-b", l, None, 3000.0, 1_300_000, Some(200_000), Some(1.402)),
        r(2, 1, 1, "rig-b", rr, None, 1500.0, 400_000, Some(90_000), Some(0.303)),
        r(2, 2, 1, "rig-b", l, Some(WRONG[1]), 6000.0, 2_240_000, Some(370_000), Some(2.104)),
        r(3, 1, 1, "rig-b", l, Some(WRONG[2]), 2700.0, 850_000, Some(160_000), Some(0.996)),
        // rig-g: no tokens_output and no cost_usd anywhere, and no run on day 2.
        r(1, 1, 1, "rig-g", l, None, 1200.0, 300_000, None, None),
        r(1, 2, 1, "rig-g", l, None, 2400.0, 600_000, None, None),
        r(3, 1, 1, "rig-g", l, None, 1800.0, 450_000, None, None),
        r(3, 2, 1, "rig-g", rr, None, 3000.0, 780_000, None, None),
    ]
}

/// Every `answer` value in the records and the ledger's accepted answers.
pub fn all_answers(accepted: &[[String; 2]; 4]) -> Vec<String> {
    let mut v: Vec<String> = records().iter().map(|r| r.answer(accepted)).collect();
    v.extend(accepted.iter().flatten().cloned());
    v.sort();
    v.dedup();
    v
}

// ---- the cached days: made-up pages and input ----

fn page(day: u8, part: u8) -> String {
    format!(
        "<html><body><article><h2>--- Day {day}: Gadget {part} ---</h2>\n<p>For example:</p>\n\
         <pre><code>ex-alpha-{day}{part} 11\nex-beta-{day}{part} 22\n</code></pre>\n</article></body></html>\n"
    )
}

fn input(day: u8) -> String {
    format!("qzx-{day} 4401\nwvu-{day} 7720\nrtp-{day} 1183\nmnb-{day} 9056\n")
}

pub const README: &str = "# Agent factory\r\n\r\nIntro with unicode: caf\u{e9} \u{2014} done.  \r\n\
<!-- scorecard:start -->\nOLD-BLOCK-TEXT\n<!-- scorecard:end -->\n\
\n## How it works\n\n\ttabbed line  \nlast line without a newline";

// ---- the world ----

pub struct Opts {
    pub accepted: [[String; 2]; 4],
    /// The days the ledger records accepted answers for.
    pub ledger_days: Vec<usize>,
    pub readme: String,
}

impl Default for Opts {
    fn default() -> Opts {
        Opts {
            accepted: ACCEPTED.map(|d| d.map(String::from)),
            ledger_days: vec![1, 2, 3, 4],
            readme: README.to_string(),
        }
    }
}

pub struct World {
    pub root: PathBuf,
    pub data_bare: PathBuf,
    pub data: PathBuf,
    pub public_bare: PathBuf,
    pub public_seed: PathBuf,
    pub public: PathBuf,
    pub af: PathBuf,
    pub home: PathBuf,
    pub bin: PathBuf,
    pub gh: PathBuf,
    pub opts: Opts,
}

pub struct Out {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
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

impl World {
    pub fn new(name: &str) -> World {
        World::with(name, Opts::default())
    }

    pub fn with(name: &str, opts: Opts) -> World {
        let root = tmp(name);
        let (data_bare, data_seed) = seed_repo(&root, "data");
        write(&data_seed.join("README.md"), "data\n");
        for rec in records() {
            write(&data_seed.join(rec.path()), &rec.row(&opts.accepted));
        }
        commit_push(&data_seed, "records");
        let data = root.join("data-checkout");
        git(&root, &["clone", "--quiet", data_bare.to_str().unwrap(), data.to_str().unwrap()]);

        let (public_bare, public_seed) = seed_repo(&root, "public");
        write(&public_seed.join("README.md"), &opts.readme);
        write(&public_seed.join("config/publish.toml"), "lines = [\"rig-a\", \"rig-b\", \"rig-g\"]\n");
        commit_push(&public_seed, "init");
        let public = root.join("public-checkout");
        git(&root, &["clone", "--quiet", public_bare.to_str().unwrap(), public.to_str().unwrap()]);

        let af = root.join("af");
        let c = "0123456789abcdef0123456789abcdef01234567";
        let mut ledger = String::new();
        for &d in &opts.ledger_days {
            for p in 1..=2 {
                ledger.push_str(&format!("accepted {d} {p} {c} {}\ndone {d} {p} verdict\n", opts.accepted[d - 1][p - 1]));
            }
        }
        write(&af.join("ledger.txt"), &ledger);
        for d in 1..=4u8 {
            let cache = af.join(format!("cache/aoc/2026/day-{d:02}"));
            write(&cache.join("page-part1.html"), &page(d, 1));
            write(&cache.join("page-part2.html"), &page(d, 2));
            write(&cache.join("input.txt"), &input(d));
        }
        let home = root.join("home");
        fs::create_dir_all(&home).unwrap();
        let bin = root.join("bin");
        let ghdir = root.join("gh-calls");
        fs::create_dir_all(&ghdir).unwrap();
        write(&bin.join("gh"), FAKE_GH);
        fs::set_permissions(bin.join("gh"), fs::Permissions::from_mode(0o755)).unwrap();
        write(&ghdir.join("states"), "");
        World { root, data_bare, data, public_bare, public_seed, public, af, home, bin, gh: ghdir, opts }
    }

    pub fn run(&self, args: &[&str], now: i64) -> Out {
        let path = format!("{}:{}", self.bin.display(), std::env::var("PATH").unwrap_or_default());
        let out = Command::new(env!("CARGO_BIN_EXE_aoc-publish"))
            .args(args)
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
            .env("GIT_COMMITTER_EMAIL", "publisher@example.invalid")
            .output()
            .expect("aoc-publish starts");
        Out {
            code: out.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        }
    }

    /// The nightly run on the night day 3 ends: it publishes day 3.
    pub fn nightly(&self) -> Out {
        self.run(&[], night_of_day3())
    }

    pub fn gh_calls(&self) -> Vec<Vec<String>> {
        let mut calls = Vec::new();
        for n in 1.. {
            let Ok(text) = fs::read_to_string(self.gh.join(format!("call-{n}"))) else { break };
            calls.push(text.lines().map(String::from).collect());
        }
        calls
    }

    /// What `gh pr create` read from stdin, the PR body.
    pub fn pr_body(&self) -> String {
        for (i, call) in self.gh_calls().iter().enumerate() {
            if call.contains(&"create".to_string()) {
                return fs::read_to_string(self.gh.join(format!("call-{}.stdin", i + 1))).unwrap();
            }
        }
        panic!("no PR was created");
    }

    pub fn public_branches(&self) -> Vec<String> {
        git(&self.public_bare, &["for-each-ref", "--format=%(refname:short)", "refs/heads/"]).lines().map(String::from).collect()
    }

    pub fn public_main(&self) -> String {
        git(&self.public_bare, &["rev-parse", "main"])
    }

    pub fn data_main(&self) -> String {
        git(&self.data_bare, &["rev-parse", "main"])
    }

    /// The files the PR on `branch` adds to or changes in the public `main`, sorted.
    pub fn pr_files(&self, branch: &str) -> Vec<String> {
        let mut v: Vec<String> =
            git(&self.public_bare, &["diff", "--name-only", "main", branch]).lines().map(String::from).collect();
        v.sort();
        v
    }

    pub fn pr_try(&self, branch: &str, path: &str) -> Option<String> {
        let out = Command::new("git")
            .arg("-C")
            .arg(&self.public_bare)
            .args(["show", &format!("{branch}:{path}")])
            .output()
            .expect("git starts");
        out.status.success().then(|| String::from_utf8(out.stdout).unwrap())
    }

    pub fn pr_raw(&self, branch: &str, path: &str) -> String {
        self.pr_try(branch, path).unwrap_or_else(|| panic!("no {path} in the PR; files: {:?}", self.pr_files(branch)))
    }
}

/// The run opened the day's PR from `branch`: one `pr list`, then one `pr create`.
pub fn assert_opened(w: &World, o: &Out, day: u8) {
    assert_eq!(o.stdout, "opened\n", "stderr: {}", o.stderr);
    assert_eq!(o.code, 0);
    let calls = w.gh_calls();
    assert_eq!(calls.len(), 2, "calls: {calls:?}");
    assert_eq!(calls[0].first().map(String::as_str), Some("pr"));
    assert!(calls[0].contains(&branch(day)) && calls[0].contains(&PUBLIC_REPO.to_string()), "{:?}", calls[0]);
    assert!(calls[1].contains(&"create".to_string()) && calls[1].contains(&branch(day)), "{:?}", calls[1]);
}

/// Nothing was published: no PR, no branch, public `main` unchanged, and the data repo too.
pub fn assert_nothing_published(w: &World, public_before: &str, data_before: &str) {
    assert!(w.gh_calls().iter().all(|c| !c.contains(&"create".to_string())), "a PR was opened");
    assert_eq!(w.public_branches(), vec!["main".to_string()]);
    assert_eq!(w.public_main(), public_before);
    assert_eq!(w.data_main(), data_before);
}

pub fn assert_failed(o: &Out) {
    assert_eq!(o.stdout, "failed\n", "stderr: {}", o.stderr);
    assert_eq!(o.code, 1);
}

// ---- reading the summaries ----

/// The markdown tables of `text`: each run of lines starting with `|`, as rows of trimmed cells,
/// without the separator row (the second row, made of dashes and colons).
pub fn tables(text: &str) -> Vec<Vec<Vec<String>>> {
    let mut out: Vec<Vec<Vec<String>>> = Vec::new();
    let mut cur: Vec<Vec<String>> = Vec::new();
    for line in text.lines().map(str::trim).chain(std::iter::once("")) {
        if line.starts_with('|') {
            let inner = line.trim_start_matches('|').trim_end_matches('|');
            cur.push(inner.split('|').map(|c| c.trim().to_string()).collect());
        } else if !cur.is_empty() {
            if cur.len() > 1 && cur[1].iter().all(|c| !c.is_empty() && c.chars().all(|ch| ch == '-' || ch == ':')) {
                cur.remove(1);
            }
            out.push(std::mem::take(&mut cur));
        }
    }
    out
}

/// The days-by-lines table: the line names of the header and, for each day, its link target
/// and its cells in the header's order.
#[derive(Debug, PartialEq)]
pub struct DaysTable {
    pub lines: Vec<String>,
    pub links: BTreeMap<u8, String>,
    pub cells: BTreeMap<u8, BTreeMap<String, String>>,
}

fn link_target(cell: &str) -> Option<String> {
    let start = cell.find("](")? + 2;
    let len = cell[start..].find(')')?;
    Some(cell[start..start + len].to_string())
}

fn link_day(target: &str) -> Option<u8> {
    let at = target.find("day-")? + 4;
    target.get(at..at + 2)?.parse().ok()
}

/// Finds the table whose rows each start with a link to a `day-DD/scoreboard.md`.
pub fn days_table(text: &str) -> DaysTable {
    for t in tables(text) {
        if t.len() < 2 || !t[1..].iter().all(|row| link_target(&row[0]).is_some_and(|l| l.ends_with("scoreboard.md"))) {
            continue;
        }
        let lines: Vec<String> = t[0][1..].to_vec();
        let mut table = DaysTable { lines: lines.clone(), links: BTreeMap::new(), cells: BTreeMap::new() };
        for row in &t[1..] {
            let target = link_target(&row[0]).unwrap();
            let day = link_day(&target).unwrap_or_else(|| panic!("no day in link {target}"));
            assert_eq!(row.len(), lines.len() + 1, "row {row:?} against header {lines:?}");
            table.links.insert(day, target);
            table.cells.insert(day, lines.iter().cloned().zip(row[1..].iter().cloned()).collect());
        }
        return table;
    }
    panic!("no days-by-lines table in:\n{text}");
}

/// The per-line table of 2026/scoreboard.md: ten columns, line first. Rows by line name, the
/// cells after the name: days right on both parts, parts right of run, live runs, reruns,
/// median wall minutes of part 1 and of part 2, tokens in and out in millions, cost.
pub fn line_table(text: &str) -> BTreeMap<String, Vec<String>> {
    for t in tables(text) {
        if t[0].len() != 10 {
            continue;
        }
        let h: Vec<String> = t[0].iter().map(|c| c.to_lowercase()).collect();
        assert!(h[3].contains("live") && h[4].contains("rerun") && h[5].contains('1') && h[6].contains('2') && h[9].contains("cost"), "{h:?}");
        return t[1..].iter().map(|row| (row[0].clone(), row[1..].to_vec())).collect();
    }
    panic!("no per-line table in:\n{text}");
}

/// The text between the scorecard markers of a README, and the number of each marker.
pub fn block(readme: &str) -> String {
    assert_eq!(readme.matches(START).count(), 1, "start markers");
    assert_eq!(readme.matches(END).count(), 1, "end markers");
    let a = readme.find(START).unwrap() + START.len();
    let b = readme.find(END).unwrap();
    assert!(a <= b, "end before start");
    readme[a..b].to_string()
}

/// A minutes cell is the median rounded to whole minutes or to one decimal.
pub fn assert_minutes(cell: &str, median: f64, what: &str) {
    assert!(cell == format!("{median:.0}") || cell == format!("{median:.1}"), "{what}: {cell:?} for {median}");
}

/// A cell of millions of tokens (a trailing `M` allowed) or of dollars (a leading `$` allowed).
pub fn plain(cell: &str) -> String {
    cell.trim().trim_start_matches('$').trim_end_matches('M').trim().to_string()
}
