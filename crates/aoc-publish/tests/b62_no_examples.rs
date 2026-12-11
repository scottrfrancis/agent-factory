//! Acceptance tests for B-62: the publish filter keeps the puzzle's examples and input out of
//! the published code (docs/plan.md#publish). Every puzzle page, example, input line and
//! source below is made up. The harness is that of `b61_real_rows.rs`, copied here, plus the
//! day's cache (`$AF_HOME/cache/aoc/2026/day-05/`: `page-part1.html`, `page-part2.html` and
//! `input.txt`), which `World::new` fills.
//!
//! Interfaces these tests fix:
//!
//! * Test items. Every item marked `#[cfg(test)]` (a module or a function, found by matching
//!   its braces) is removed from each published `.rs` file. The removed text runs from the
//!   start of the line that holds `#[cfg(test)]` to the item's closing `}` and the line
//!   terminator after it, and every other byte of the file is kept. The tests put such items
//!   at column 0, on lines of their own. `#[cfg(not(test))]` items stay.
//! * The brace match skips line and block comments (block comments nest), string, raw string
//!   (`r"…"`, `r#"…"#`, `r##"…"##`), byte string and byte raw string literals, and character
//!   literals such as `'}'` and `'\''`, and does not take a lifetime for a character literal.
//!   A `#[cfg(test)]` inside any of these is not an attribute.
//! * A file whose `#[cfg(test)]` item never closes fails the run: `failed`, exit 1, nothing
//!   published (no `gh pr create`, no branch, public `main` unmoved).
//! * A `src/` file that the crate declares only as `#[cfg(test)] mod NAME;`, such as
//!   `src/tests.rs`, is not published. A file declared without `#[cfg(test)]` still is.
//! * The check reads the pages and the input from `$AF_HOME/cache/aoc/2026/day-DD/`. An
//!   example block is the text of a `<pre><code>` element with its HTML entities (`&lt;`,
//!   `&gt;`, `&amp;`) decoded, split into lines, each trimmed. A block of two or more
//!   non-blank lines found as the same trimmed lines on consecutive lines of the text to be
//!   published (after the test items are removed) is a leak. A one-line block is not.
//! * Any three consecutive non-blank lines of `input.txt`, trimmed, found on consecutive
//!   lines of the text to be published are a leak. Two are not.
//! * A leak in one line's `src/` withholds that line (since B-67): the day opens without any
//!   file of it, and its scoreboard names the line under `## Withheld lines` as
//!   `- <rig>: example-block` or `- <rig>: input-run`. Only a leak in every line's `src/`
//!   prints `leak`, exit 4, and publishes nothing.
//! * A day with neither cached page fails: `failed`, exit 1, nothing published.
//!
//! The tests that expect a refusal end by fixing the cause and expecting `opened`, so none
//! passes by accident.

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
        "b62-{}-{}-{}",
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

/// The day opened with `rig` withheld for `check`: the tree holds the `others` and none of
/// `rig`'s files, and the scoreboard names `rig` and the check.
fn assert_withheld(w: &World, o: &Out, rig: &str, check: &str, others: &[&str]) {
    assert_opened(w, o, 5);
    assert_eq!(w.pr_files(5), src_files(5, others));
    let board = w.pr_raw(5, "2026/day-05/scoreboard.md");
    assert!(board.lines().any(|l| l.trim() == format!("- {rig}: {check}")), "{board}");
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

// ---- stripping test items ----

#[test]
fn a_cfg_test_module_holding_examples_and_input_is_removed_and_the_rest_kept() {
    // The module holds the part 1 example block and three input lines, as real lines, so
    // only the removal keeps the run from failing as a leak.
    let source = format!(
        "pub fn shared() {{}} // rig-a day 5\n\
         #[cfg(test)]\n\
         mod tests {{\n\
         \x20   const EXAMPLE: &str = r\"\n{BLOCK1_IN_SOURCE}\";\n\
         \x20   const INPUT: &str = r\"\n    qzx 4401\n    wvu 7720\n    rtp 1183\n\";\n\
         \x20   #[test]\n\
         \x20   fn t() {{ assert!(EXAMPLE.len() > 1); }}\n\
         }}\n\
         pub fn after() -> u32 {{ 2 }}\n"
    );
    assert_published_as(
        "strip-mod",
        &source,
        "pub fn shared() {} // rig-a day 5\npub fn after() -> u32 { 2 }\n",
    );
}

#[test]
fn a_cfg_test_function_is_removed_and_the_rest_kept() {
    let source = "pub fn a() -> u32 { 1 }\n\
                  #[cfg(test)]\n\
                  fn helper() -> &'static str {\n\
                  \x20   \"EXAMPLE-MARKER {\"\n\
                  }\n\
                  pub fn b() -> u32 { 2 }\n";
    assert_published_as("strip-fn", source, "pub fn a() -> u32 { 1 }\npub fn b() -> u32 { 2 }\n");
}

#[test]
fn braces_comments_strings_and_chars_in_a_cfg_test_module_do_not_end_the_match_early() {
    let source = r#####"pub fn before() -> u32 { 1 }
#[cfg(test)]
mod tests {
    // a stray } in a line comment, and #[cfg(test)] mod z {
    /* a } in a block comment /* nested } */ still } inside */
    const A: &str = "}";
    const B: &str = "esc \" } and { ";
    const C: &str = r"}";
    const D: &str = r#"a"} # "#;
    const E: &str = r##"x"#}y {"##;
    const F: &[u8] = b"}";
    const G: &[u8] = br#"}{"#;
    const H: char = '}';
    const I: char = '{';
    const J: char = '\'';
    const K: u8 = b'}';
    fn lt<'a>(x: &'a str) -> &'a str { x }
    #[cfg(test)]
    fn nested() { let _ = "{"; }
    #[test]
    fn t() { assert_eq!(A, "}"); }
}
pub fn after() -> u32 { 2 }
"#####;
    assert_published_as(
        "strip-tokens",
        source,
        "pub fn before() -> u32 { 1 }\npub fn after() -> u32 { 2 }\n",
    );
}

#[test]
fn cfg_test_inside_comments_strings_and_cfg_not_test_is_not_an_attribute() {
    // Everything here stays except the real module. The strings and comments hold unbalanced
    // braces and the attribute's text.
    let source = r#####"pub const A: &str = "#[cfg(test)] mod x {";
// #[cfg(test)] mod y {
/// #[cfg(test)] fn doc() {
/* #[cfg(test)] mod z { */
pub const B: &str = r#"#[cfg(test)] fn f() {"#;
pub const C: char = '{';
pub fn open() -> &'static str { "{" }
#[cfg(not(test))]
pub fn real() -> u32 { 7 }
#[cfg(test)]
mod tests {
    fn t() {}
}
pub fn close() -> &'static str { "}" }
"#####;
    let expected = source.replace("#[cfg(test)]\nmod tests {\n    fn t() {}\n}\n", "");
    assert_ne!(expected, source);
    assert_published_as("strip-notattr", source, &expected);
}

#[test]
fn a_file_whose_cfg_test_item_never_closes_fails_with_nothing_published() {
    let w = World::new("unbalanced");
    let public_before = w.public_main();
    w.seed_data(
        LIB_DATA,
        "pub fn a() {}\n#[cfg(test)]\nmod tests {\n    fn t() {\n}\n",
        "an unclosed module",
    );
    let o = w.run(&["backfill", "5"], after_day5());
    assert_failed(&w, &o, &public_before);
    // Closed, the same run publishes.
    w.seed_data(LIB_DATA, "pub fn a() {}\n#[cfg(test)]\nmod tests {\n    fn t() {\n    }\n}\n", "closed");
    let o = w.run(&["backfill", "5"], after_day5());
    assert_opened(&w, &o, 5);
    assert_eq!(w.pr_raw(5, LIB_PR), "pub fn a() {}\n");
}

// ---- test-only files ----

#[test]
fn a_file_declared_only_under_cfg_test_is_left_out_and_an_ordinary_module_stays() {
    let w = World::new("testfile");
    w.seed_data(
        LIB_DATA,
        "pub fn shared() {}\n#[cfg(test)]\nmod tests;\nmod helpers;\n",
        "declare modules",
    );
    // The test file holds the example block as real lines.
    w.seed_data(
        "2026/rigs/rig-a/day-05/common/src/tests.rs",
        &format!("const EXAMPLE: &str = r\"\n{BLOCK1_IN_SOURCE}\";\n"),
        "a test file",
    );
    w.seed_data("2026/rigs/rig-a/day-05/common/src/helpers.rs", "pub fn h() {}\n", "a helper");
    let o = w.run(&["backfill", "5"], after_day5());
    assert_opened(&w, &o, 5);
    let mut want = src_files(5, &["rig-a", "rig-b"]);
    want.push("2026/day-05/rig-a/common/src/helpers.rs".into());
    want.sort();
    assert_eq!(w.pr_files(5), want);
    assert_eq!(w.pr_raw(5, "2026/day-05/rig-a/common/src/helpers.rs"), "pub fn h() {}\n");
}

// ---- examples and input ----

#[test]
fn an_example_block_left_in_a_non_test_constant_withholds_that_line() {
    let w = World::new("leak-example");
    // The lines are indented, and the page's entities are decoded to compare.
    let leaking = format!(
        "pub const LONE: &str = \"lone-line-example\";\npub const EXAMPLE: &str = r#\"\n{BLOCK1_IN_SOURCE}\"#;\n"
    );
    w.seed_data(LIB_DATA, &leaking, "an example in a constant");
    let o = w.run(&["backfill", "5"], after_day5());
    assert_withheld(&w, &o, "rig-a", "example-block", &["rig-b"]);
    // Without the block, and with the one-line example still there, a fresh day publishes
    // both lines and withholds none.
    let w = World::new("leak-example-fixed");
    w.seed_data(LIB_DATA, "pub const LONE: &str = \"lone-line-example\";\n", "the block removed");
    let o = w.run(&["backfill", "5"], after_day5());
    assert_opened(&w, &o, 5);
    assert_eq!(w.pr_files(5), src_files(5, &["rig-a", "rig-b"]));
    assert!(w.pr_raw(5, "2026/day-05/scoreboard.md").lines().any(|l| l.trim() == "- none"));
}

#[test]
fn an_example_block_of_part_two_in_another_rigs_source_withholds_that_line() {
    let w = World::new("leak-part2");
    let path = "2026/rigs/rig-b/day-05/solve/src/main.rs";
    w.seed_data(
        path,
        "fn main() {}\nconst E: &str = r#\"\n  p2<first>\n  p2 second & third\n\"#;\n",
        "a part 2 example",
    );
    let o = w.run(&["backfill", "5"], after_day5());
    assert_withheld(&w, &o, "rig-b", "example-block", &["rig-a"]);
    // One line only is no block: a fresh day publishes both lines.
    let w = World::new("leak-part2-fixed");
    w.seed_data(path, "fn main() {}\nconst E: &str = \"p2<first>\";\n", "one line only");
    let o = w.run(&["backfill", "5"], after_day5());
    assert_opened(&w, &o, 5);
    assert_eq!(w.pr_files(5), src_files(5, &["rig-a", "rig-b"]));
}

#[test]
fn three_consecutive_input_lines_in_a_source_withhold_that_line() {
    let w = World::new("leak-input3");
    w.seed_data(
        LIB_DATA,
        "pub const I: &str = r#\"\n   wvu 7720\n\trtp 1183  \n  mnb 9056\n\"#;\n",
        "three input lines",
    );
    let o = w.run(&["backfill", "5"], after_day5());
    assert_withheld(&w, &o, "rig-a", "input-run", &["rig-b"]);
    // Removed, a fresh day publishes both lines.
    let w = World::new("leak-input3-fixed");
    w.seed_data(LIB_DATA, "pub fn shared() {}\n", "removed");
    let o = w.run(&["backfill", "5"], after_day5());
    assert_opened(&w, &o, 5);
    assert_eq!(w.pr_files(5), src_files(5, &["rig-a", "rig-b"]));
}

#[test]
fn two_consecutive_input_lines_in_a_source_are_not_a_leak() {
    // Two pairs, each of two consecutive lines of the input, apart in the source. A first run
    // with three in a row confirms the check is live, so this cannot pass on a missing check:
    // it withholds the line.
    let w = World::new("leak-input2");
    w.seed_data(LIB_DATA, "// qzx 4401\n// wvu 7720\n// rtp 1183\n", "three in a row");
    let o = w.run(&["backfill", "5"], after_day5());
    assert_withheld(&w, &o, "rig-a", "input-run", &["rig-b"]);
    let w = World::new("leak-input2-pairs");
    w.seed_data(
        LIB_DATA,
        "// qzx 4401\n// wvu 7720\npub fn between() {}\n// rtp 1183\n// mnb 9056\n",
        "two and two",
    );
    let o = w.run(&["backfill", "5"], after_day5());
    assert_opened(&w, &o, 5);
    assert_eq!(w.pr_files(5), src_files(5, &["rig-a", "rig-b"]));
    assert!(w.pr_raw(5, "2026/day-05/scoreboard.md").lines().any(|l| l.trim() == "- none"));
}

// ---- no cached page ----

#[test]
fn a_day_with_no_cached_page_fails_with_nothing_published() {
    let w = World::new("nopage");
    let public_before = w.public_main();
    fs::remove_file(w.cache("page-part1.html")).unwrap();
    fs::remove_file(w.cache("page-part2.html")).unwrap();
    let o = w.run(&["backfill", "5"], after_day5());
    assert_failed(&w, &o, &public_before);
    // With the pages back, the same run publishes.
    write(&w.cache("page-part1.html"), PAGE1);
    write(&w.cache("page-part2.html"), PAGE2);
    let o = w.run(&["backfill", "5"], after_day5());
    assert_opened(&w, &o, 5);
    assert_eq!(w.pr_files(5), src_files(5, &["rig-a", "rig-b"]));
}
