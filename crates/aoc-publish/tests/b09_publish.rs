//! Acceptance tests for B-09: publish and its data-diode filter (docs/plan.md#publish).
//! Standard library only, plus the workspace crate `factory-core` (B-08's record and
//! scoreboard) that B-09 depends on.
//!
//! The spec names no Rust items, so these tests fix the public API of the `aoc-publish`
//! crate (library name `aoc_publish`, next to the `aoc-publish` binary that wires the
//! real `gh` repo and clock into it):
//!
//! * `aoc_publish::Solution { rig: String, crate_dir: PathBuf }`, pub fields, `Debug + Clone`:
//!   one passing rig crate, as a full crate directory from the private data repo.
//! * `aoc_publish::stage(day: u8, solutions: &[Solution], scoreboard: &str,
//!   answers: &[String], out: &Path) -> Result<Vec<PathBuf>, Error>` is the filter. It copies
//!   only each crate's `src/` tree, to `out/2026/day-NN/<rig>/src/...`, and writes
//!   `scoreboard` to `out/2026/day-NN/scoreboard.md`. Nothing else is copied: not `tests/`,
//!   `Cargo.toml`, `input.txt`, `target/`, and not a symlink that points out of `src/`. If
//!   any non-empty accepted answer appears as a substring of the scoreboard or of a file it
//!   would copy, it returns `Err(Error::Leak(_))` and leaves nothing under `out`. An answer
//!   that appears only in a file the filter does not copy is no leak. On success it returns
//!   the published paths, relative to `out`, sorted.
//! * `aoc_publish::accepted_answers(records: &[RunRecord]) -> Vec<String>`: the answers of the
//!   records whose verdict is `accepted`, sorted and without duplicates.
//! * `aoc_publish::write_private(data_dir: &Path, day: u8, records: &[RunRecord])
//!   -> Result<(), Error>` writes `data_dir/2026/day-NN/records.jsonl` (the records, readable
//!   with `factory_core::read_records`) and `data_dir/2026/day-NN/scoreboard.md` (the
//!   scoreboard rendered with answers). Running it again with the same records changes nothing.
//! * `aoc_publish::PublicRepo`, the seam for the public repo:
//!   - `fn pr_exists(&self, branch: &str) -> Result<bool, Error>`
//!   - `fn open_pr(&self, branch: &str, title: &str, body: &str, staged: &Path) -> Result<(), Error>`
//!     where `staged` is a directory holding exactly what `stage` wrote.
//! * `aoc_publish::Config::new(stage_dir: PathBuf, stop_dir: PathBuf)`: `stop_dir/STOP` is
//!   the STOP file; `stage_dir` is where `run` stages.
//! * `aoc_publish::run(repo: &R, config: &Config, now: i64, day: u8, solutions: &[Solution],
//!   scoreboard: &str, answers: &[String]) -> Result<Outcome, Error>`. A day is over at the
//!   next unlock, 05:00 UTC on December `day`+1 (also for day 25). Before that it returns
//!   `DayNotOver`. With STOP present it returns `Stopped`. If the PR's branch exists it
//!   returns `AlreadyExists`. Otherwise it stages, and on success opens exactly one PR and
//!   returns `Opened`. On a leak it opens no PR and returns the error. The branch name
//!   contains `day-NN` and only `[a-z0-9/-]`; the title names the day; the title and body
//!   hold no answer.
//! * `aoc_publish::Outcome`: `Opened`, `AlreadyExists`, `DayNotOver`, `Stopped`; derives
//!   `Debug`, `PartialEq`.
//! * `aoc_publish::Error`: derives `Debug`; has `Leak(String)` and `Repo(String)`, and others
//!   the tests do not name.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use aoc_publish::{
    Config, Error, Outcome, PublicRepo, Solution, accepted_answers, run, stage, write_private,
};
use factory_core::{RunRecord, Scoreboard, read_records};

const ANSWER: &str = "48151623420";
const ANSWER2: &str = "9876543210,55";

static N: AtomicUsize = AtomicUsize::new(0);

fn tmp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!(
        "b09-{}-{}-{}",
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

/// A full rig crate as the private data repo holds it.
fn rig_crate(root: &Path, rig: &str) -> PathBuf {
    let c = root.join(rig);
    write(&c.join("Cargo.toml"), "[package]\nname = \"sol\"\n");
    write(&c.join("Cargo.lock"), "# lock\n");
    write(&c.join("src/main.rs"), "mod util;\nfn main() { println!(\"done\"); }\n");
    write(&c.join("src/util.rs"), "pub fn f() {}\n");
    write(&c.join("src/bin/extra.rs"), "fn main() {}\n");
    write(&c.join("tests/examples.rs"), "// EXAMPLE-INPUT-MARKER 1 2 3 and expected 4242\n");
    write(&c.join("input.txt"), "PRIVATE-INPUT-MARKER\n");
    write(&c.join("target/debug/junk"), "TARGET-MARKER\n");
    c
}

fn sol(rig: &str, dir: PathBuf) -> Solution {
    Solution { rig: rig.into(), crate_dir: dir }
}

/// Every file under `root`, relative path (with `/`) to contents.
fn tree(root: &Path) -> BTreeMap<String, String> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, String>) {
        let Ok(rd) = fs::read_dir(dir) else { return };
        for e in rd {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(root, &p, out);
            } else {
                let rel = p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
                out.insert(rel, String::from_utf8_lossy(&fs::read(&p).unwrap()).into_owned());
            }
        }
    }
    let mut m = BTreeMap::new();
    walk(root, root, &mut m);
    m
}

#[allow(clippy::needless_update)]
fn record(rig: &str, day: u8, answer: Option<&str>, verdict: &str, cost: f64) -> RunRecord {
    RunRecord {
        rig: rig.into(),
        harness: "claude-code".into(),
        harness_version: "2.1.0".into(),
        model: "opus-5.5".into(),
        provider: "anthropic".into(),
        effort: "high".into(),
        controller: "factory-controller".into(),
        controller_version: "0.1.0".into(),
        language: "rust".into(),
        issue_kind: "puzzle".into(),
        issue_id: format!("day-{day:02}"),
        role: "solver".into(),
        started_at: format!("2026-12-{day:02}T05:00:00Z"),
        ended_at: format!("2026-12-{day:02}T05:10:00Z"),
        wall_seconds: 600.0,
        model_seconds: Some(400.0),
        queue_wait_seconds: None,
        tokens_input: 1000,
        tokens_cached: 200,
        tokens_output: 300,
        tokens_reasoning: 40,
        cost_usd: cost,
        tool_calls: 5,
        test_runs: 6,
        failed_builds: 0,
        failed_attempts: 0,
        answer: answer.map(String::from),
        verdict: Some(verdict.into()),
        build_seconds: 1.0,
        run_seconds: 0.2,
        lines_of_code: 120,
        mode: "live".into(),
        // Fields added after this test default, so a new field does not break it.
        ..Default::default()
    }
}

/// Unix seconds for 2026-12-`day` at `h:m` UTC.
fn dec(day: i64, h: i64, m: i64) -> i64 {
    ((20454 + 334 + day - 1) * 24 + h) * 3600 + m * 60
}

#[derive(Clone, Default)]
struct FakeRepo {
    existing: Arc<Mutex<Vec<String>>>,
    prs: Arc<Mutex<Vec<(String, String, String, BTreeMap<String, String>)>>>,
}

impl FakeRepo {
    fn with_branch(b: &str) -> Self {
        let r = FakeRepo::default();
        r.existing.lock().unwrap().push(b.into());
        r
    }
    fn count(&self) -> usize {
        self.prs.lock().unwrap().len()
    }
}

impl PublicRepo for FakeRepo {
    fn pr_exists(&self, branch: &str) -> Result<bool, Error> {
        Ok(self.existing.lock().unwrap().iter().any(|b| b == branch))
    }
    fn open_pr(&self, branch: &str, title: &str, body: &str, staged: &Path) -> Result<(), Error> {
        self.prs
            .lock()
            .unwrap()
            .push((branch.into(), title.into(), body.into(), tree(staged)));
        Ok(())
    }
}

fn config(name: &str) -> (Config, PathBuf, PathBuf) {
    let stage_dir = tmp(&format!("{name}-stage"));
    let stop_dir = tmp(&format!("{name}-stop"));
    (Config::new(stage_dir.clone(), stop_dir.clone()), stage_dir, stop_dir)
}

const CLEAN_BOARD: &str = "# Scoreboard\n\n| rig-a | 1 | 1 | $0.50 |\n";

// ---- the filter ----

#[test]
fn copies_only_src_and_the_scoreboard() {
    let data = tmp("data");
    let a = rig_crate(&data, "rig-a");
    let b = rig_crate(&data, "rig-b");
    let out = tmp("out");
    let paths = stage(
        7,
        &[sol("rig-a", a), sol("rig-b", b)],
        CLEAN_BOARD,
        &[ANSWER.to_string()],
        &out,
    )
    .unwrap();

    let t = tree(&out);
    let keys: Vec<&str> = t.keys().map(String::as_str).collect();
    assert_eq!(
        keys,
        vec![
            "2026/day-07/rig-a/src/bin/extra.rs",
            "2026/day-07/rig-a/src/main.rs",
            "2026/day-07/rig-a/src/util.rs",
            "2026/day-07/rig-b/src/bin/extra.rs",
            "2026/day-07/rig-b/src/main.rs",
            "2026/day-07/rig-b/src/util.rs",
            "2026/day-07/scoreboard.md",
        ]
    );
    assert_eq!(t["2026/day-07/scoreboard.md"], CLEAN_BOARD);
    assert_eq!(t["2026/day-07/rig-a/src/util.rs"], "pub fn f() {}\n");

    let mut listed: Vec<String> =
        paths.iter().map(|p| p.to_string_lossy().replace('\\', "/")).collect();
    let sorted = {
        let mut s = listed.clone();
        s.sort();
        s
    };
    assert_eq!(listed, sorted, "returned paths are sorted");
    listed.sort();
    assert_eq!(listed, t.keys().cloned().collect::<Vec<_>>());
}

#[test]
fn a_crates_tests_directory_is_not_copied() {
    let data = tmp("data-tests");
    let a = rig_crate(&data, "rig-a");
    let out = tmp("out-tests");
    stage(3, &[sol("rig-a", a)], CLEAN_BOARD, &[ANSWER.to_string()], &out).unwrap();
    for (path, text) in tree(&out) {
        assert!(!path.contains("tests"), "copied {path}");
        assert!(!text.contains("EXAMPLE-INPUT-MARKER"), "{path} carries test content");
        assert!(!text.contains("PRIVATE-INPUT-MARKER"), "{path} carries the input");
        assert!(!text.contains("TARGET-MARKER"), "{path} carries build output");
    }
}

#[test]
fn an_answer_only_in_tests_is_no_leak() {
    let data = tmp("data-testsans");
    let a = rig_crate(&data, "rig-a");
    write(&a.join("tests/answer.rs"), &format!("assert_eq!(solve(), \"{ANSWER}\");\n"));
    write(&a.join("input.txt"), &format!("{ANSWER}\n"));
    let out = tmp("out-testsans");
    stage(3, &[sol("rig-a", a)], CLEAN_BOARD, &[ANSWER.to_string()], &out).unwrap();
    assert!(!tree(&out).values().any(|t| t.contains(ANSWER)));
}

#[test]
fn a_scoreboard_that_leaks_an_answer_fails_and_publishes_nothing() {
    let data = tmp("data-leak");
    let a = rig_crate(&data, "rig-a");
    let out = tmp("out-leak");
    let board = format!("# Scoreboard\n\n| day-07 | rig-a | accepted | {ANSWER} |\n");
    let err = stage(7, &[sol("rig-a", a)], &board, &[ANSWER.to_string()], &out).unwrap_err();
    assert!(matches!(err, Error::Leak(_)), "{err:?}");
    assert!(tree(&out).is_empty(), "files left behind: {:?}", tree(&out).keys());
}

#[test]
fn any_one_of_several_answers_in_the_scoreboard_is_a_leak() {
    let data = tmp("data-leak2");
    let a = rig_crate(&data, "rig-a");
    let out = tmp("out-leak2");
    let board = format!("# Scoreboard\n\nnote: {ANSWER2}\n");
    let err = stage(
        7,
        &[sol("rig-a", a)],
        &board,
        &[ANSWER.to_string(), ANSWER2.to_string()],
        &out,
    )
    .unwrap_err();
    assert!(matches!(err, Error::Leak(_)), "{err:?}");
    assert!(tree(&out).is_empty());
}

#[test]
fn a_real_scoreboard_rendered_with_answers_is_refused_and_without_is_accepted() {
    let records = vec![
        record("rig-a", 7, Some(ANSWER), "accepted", 0.5),
        record("rig-b", 7, Some("1"), "wrong", 0.25),
    ];
    let sb = Scoreboard::from_records(&records);
    let answers = accepted_answers(&records);

    let data = tmp("data-sb");
    let a = rig_crate(&data, "rig-a");
    let out = tmp("out-sb-private");
    let err = stage(7, &[sol("rig-a", a.clone())], &sb.render(true), &answers, &out).unwrap_err();
    assert!(matches!(err, Error::Leak(_)), "{err:?}");

    let out = tmp("out-sb-public");
    stage(7, &[sol("rig-a", a)], &sb.render(false), &answers, &out).unwrap();
    assert!(!tree(&out).values().any(|t| t.contains(ANSWER)));
}

#[test]
fn an_answer_hard_coded_in_src_is_a_leak() {
    let data = tmp("data-src");
    let a = rig_crate(&data, "rig-a");
    write(&a.join("src/util.rs"), &format!("pub fn f() -> &'static str {{ \"{ANSWER}\" }}\n"));
    let out = tmp("out-src");
    let err = stage(7, &[sol("rig-a", a)], CLEAN_BOARD, &[ANSWER.to_string()], &out).unwrap_err();
    assert!(matches!(err, Error::Leak(_)), "{err:?}");
    assert!(tree(&out).is_empty());
}

#[test]
fn an_empty_answer_list_or_empty_answer_never_leaks() {
    let data = tmp("data-empty");
    let a = rig_crate(&data, "rig-a");
    let out = tmp("out-empty");
    stage(7, &[sol("rig-a", a)], CLEAN_BOARD, &[String::new()], &out).unwrap();
    assert!(!tree(&out).is_empty());
}

#[cfg(unix)]
#[test]
fn a_symlink_out_of_src_is_not_followed() {
    let data = tmp("data-link");
    let a = rig_crate(&data, "rig-a");
    write(&data.join("secret.txt"), "SYMLINK-SECRET-MARKER\n");
    std::os::unix::fs::symlink(data.join("secret.txt"), a.join("src/secret.rs")).unwrap();
    let out = tmp("out-link");
    // Either refusing or skipping the link is acceptable; copying its target is not.
    let _ = stage(7, &[sol("rig-a", a)], CLEAN_BOARD, &[ANSWER.to_string()], &out);
    assert!(!tree(&out).values().any(|t| t.contains("SYMLINK-SECRET-MARKER")));
}

// ---- answers and the private repo ----

#[test]
fn accepted_answers_lists_only_accepted_sorted_and_deduplicated() {
    let records = vec![
        record("rig-a", 7, Some(ANSWER2), "accepted", 0.1),
        record("rig-b", 7, Some(ANSWER), "accepted", 0.1),
        record("rig-c", 7, Some(ANSWER), "accepted", 0.1),
        record("rig-d", 7, Some("13"), "wrong", 0.1),
        record("rig-e", 7, None, "accepted", 0.1),
    ];
    let mut want = vec![ANSWER.to_string(), ANSWER2.to_string()];
    want.sort();
    assert_eq!(accepted_answers(&records), want);
    assert!(accepted_answers(&[]).is_empty());
}

#[test]
fn write_private_keeps_records_and_the_scoreboard_with_answers() {
    let records = vec![
        record("rig-a", 7, Some(ANSWER), "accepted", 0.5),
        record("rig-b", 7, Some("1"), "wrong", 0.25),
    ];
    let data = tmp("private");
    write_private(&data, 7, &records).unwrap();

    let jsonl = data.join("2026/day-07/records.jsonl");
    let back = read_records(&jsonl).unwrap();
    assert_eq!(back.len(), 2);
    assert_eq!(back, records);

    let board = fs::read_to_string(data.join("2026/day-07/scoreboard.md")).unwrap();
    assert_eq!(board, Scoreboard::from_records(&records).render(true));
    assert!(board.contains(ANSWER));

    let before = tree(&data);
    write_private(&data, 7, &records).unwrap();
    assert_eq!(tree(&data), before, "a second run changes nothing");
}

// ---- the run ----

fn solutions(name: &str) -> Vec<Solution> {
    let data = tmp(name);
    vec![sol("rig-a", rig_crate(&data, "rig-a"))]
}

#[test]
fn opens_one_pr_at_the_next_unlock_with_the_filtered_tree() {
    let (cfg, _, _) = config("open");
    let repo = FakeRepo::default();
    let out = run(
        &repo,
        &cfg,
        dec(8, 5, 0),
        7,
        &solutions("open-data"),
        CLEAN_BOARD,
        &[ANSWER.to_string()],
    )
    .unwrap();
    assert_eq!(out, Outcome::Opened);
    assert_eq!(repo.count(), 1);

    let prs = repo.prs.lock().unwrap();
    let (branch, title, body, files) = &prs[0];
    assert!(branch.contains("day-07"), "{branch}");
    assert!(
        !branch.is_empty()
            && branch.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '/' || c == '-'),
        "{branch}"
    );
    assert!(title.contains('7'), "{title}");
    assert!(!title.contains(ANSWER) && !body.contains(ANSWER));
    let keys: Vec<&str> = files.keys().map(String::as_str).collect();
    assert_eq!(
        keys,
        vec![
            "2026/day-07/rig-a/src/bin/extra.rs",
            "2026/day-07/rig-a/src/main.rs",
            "2026/day-07/rig-a/src/util.rs",
            "2026/day-07/scoreboard.md",
        ]
    );
}

#[test]
fn nothing_is_published_while_the_day_is_not_over() {
    for now in [dec(7, 5, 0), dec(7, 23, 59), dec(8, 4, 59)] {
        let (cfg, _, _) = config("early");
        let repo = FakeRepo::default();
        let out = run(&repo, &cfg, now, 7, &solutions("early-data"), CLEAN_BOARD, &[]).unwrap();
        assert_eq!(out, Outcome::DayNotOver, "now={now}");
        assert_eq!(repo.count(), 0);
    }
}

#[test]
fn a_later_run_still_publishes_and_day_25_ends_on_december_26() {
    let (cfg, _, _) = config("late");
    let repo = FakeRepo::default();
    let out = run(&repo, &cfg, dec(10, 9, 0), 7, &solutions("late-data"), CLEAN_BOARD, &[]).unwrap();
    assert_eq!(out, Outcome::Opened);

    let (cfg, _, _) = config("d25");
    let repo = FakeRepo::default();
    assert_eq!(
        run(&repo, &cfg, dec(26, 4, 59), 25, &solutions("d25-data"), CLEAN_BOARD, &[]).unwrap(),
        Outcome::DayNotOver
    );
    assert_eq!(
        run(&repo, &cfg, dec(26, 5, 0), 25, &solutions("d25-data2"), CLEAN_BOARD, &[]).unwrap(),
        Outcome::Opened
    );
    assert!(repo.prs.lock().unwrap()[0].0.contains("day-25"));
}

#[test]
fn a_stop_file_stops_the_helper() {
    let (cfg, _, stop_dir) = config("stop");
    fs::write(stop_dir.join("STOP"), "").unwrap();
    let repo = FakeRepo::default();
    let out = run(&repo, &cfg, dec(8, 5, 0), 7, &solutions("stop-data"), CLEAN_BOARD, &[]).unwrap();
    assert_eq!(out, Outcome::Stopped);
    assert_eq!(repo.count(), 0);
}

#[test]
fn a_second_run_does_not_open_a_second_pr() {
    let (cfg, _, _) = config("again");
    let repo = FakeRepo::default();
    run(&repo, &cfg, dec(8, 5, 0), 7, &solutions("again-data"), CLEAN_BOARD, &[]).unwrap();
    let branch = repo.prs.lock().unwrap()[0].0.clone();

    let repo2 = FakeRepo::with_branch(&branch);
    let out = run(&repo2, &cfg, dec(8, 5, 5), 7, &solutions("again-data2"), CLEAN_BOARD, &[]).unwrap();
    assert_eq!(out, Outcome::AlreadyExists);
    assert_eq!(repo2.count(), 0);
}

#[test]
fn a_leaking_scoreboard_opens_no_pr() {
    let (cfg, _, _) = config("runleak");
    let repo = FakeRepo::default();
    let board = format!("# Scoreboard\n\n| day-07 | rig-a | accepted | {ANSWER} |\n");
    let err = run(
        &repo,
        &cfg,
        dec(8, 5, 0),
        7,
        &solutions("runleak-data"),
        &board,
        &[ANSWER.to_string()],
    )
    .unwrap_err();
    assert!(matches!(err, Error::Leak(_)), "{err:?}");
    assert_eq!(repo.count(), 0);
}
