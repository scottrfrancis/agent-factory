//! Acceptance tests for B-07: intake, parts 1 and 2 (docs/plan.md#intake).
//! Standard library only, plus the workspace crates `aoc-client` and
//! `factory-core` that B-07 depends on.
//!
//! The spec names no Rust items, so these tests fix the public API of the
//! `aoc-intake` crate (library name `aoc_intake`, next to the `aoc-intake`
//! binary, which only wires the real client, repo and clock into it):
//!
//! * `aoc_intake::unlock_day(now: i64) -> Option<u8>`: `now` is Unix seconds.
//!   Puzzles unlock at 00:00 EST (05:00 UTC, fixed offset UTC-5). The result
//!   is the EST calendar day when the EST month is December and the day is
//!   1 to 25, else `None`.
//! * `aoc_intake::Repo`, the seam for the private data repo and its issues:
//!   - `fn issue_exists(&self, day: u8, part: u8) -> Result<bool, Error>`
//!   - `fn commit_input(&self, path: &str, contents: &str) -> Result<String, Error>`
//!     commits the file and returns the 40-hex commit that holds it (the same
//!     commit when the contents are unchanged);
//!   - `fn open_issue(&self, title: &str, body: &str, labels: &[String]) -> Result<(), Error>`
//! * `aoc_intake::Config::new(cache_dir: PathBuf, stop_dir: PathBuf)`: the
//!   cache lives outside every repo; `stop_dir/STOP` is the STOP file.
//! * `aoc_intake::run_part1(client: &aoc_client::Client<F>, repo: &R,
//!   config: &Config, now: i64) -> Result<Outcome, Error>`: works out the day
//!   from `now`.
//! * `aoc_intake::run_part2(client, repo, config, day: u8) -> Result<Outcome, Error>`:
//!   the gate's path, run once AoC accepts part 1.
//! * `aoc_intake::Outcome`: `Opened`, `AlreadyExists`, `BeforeUnlock`,
//!   `Stopped`; derives `Debug`, `PartialEq`.
//! * `aoc_intake::Error`: derives `Debug`; has `LoggedOut` (the session cookie
//!   expired, so the job raises an alert) and `Repo(String)`, and others the
//!   tests do not name.
//!
//! An opened issue has a body that `factory_core::PuzzleIssue::parse` accepts
//! as hasami's (day, part, `2026/day-NN/input.txt`, the day URL). Its text
//! holds the puzzle page's text and a link to the input at the commit:
//! `https://github.com/scottrfrancis/agent-factory-data/blob/<commit>/2026/day-NN/input.txt`.
//! Its labels include `puzzle`, `day-NN` and `part-N`. The input itself is
//! never in the body. The cache keeps the page for each part and the input
//! under `cache_dir`; a cache hit sends no request.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use aoc_client::{Client, Error as AocError, Fetch, Request, Response};
use aoc_intake::{Config, Error, Outcome, Repo, run_part1, run_part2, unlock_day};
use factory_core::{HASAMI_ACCOUNT, PuzzleIssue};

const HASH: &str = "0123456789abcdef0123456789abcdef01234567";
const PAGE_URL: &str = "https://adventofcode.com/2026/day/7";
const INPUT_URL: &str = "https://adventofcode.com/2026/day/7/input";
const INPUT: &str = "3\n1\n4\n1\n5\n";
const INPUT_LINK: &str = "https://github.com/scottrfrancis/agent-factory-data/blob/0123456789abcdef0123456789abcdef01234567/2026/day-07/input.txt";

/// Unix seconds for 2026-12-`day` at `h:m` UTC (day 0 is 2026-11-30).
fn dec(day: i64, h: i64, m: i64) -> i64 {
    // 2026-01-01 is day 20454 since the epoch; December 1 is day 334 of the year.
    ((20454 + 334 + day - 1) * 24 + h) * 3600 + m * 60
}

fn at_intake() -> i64 {
    dec(7, 5, 2)
}

// ---------- synthetic pages ----------

fn page(main: &str) -> String {
    format!(
        "<!DOCTYPE html>\n<html lang=\"en-us\"><head><title>Day 7 - Advent of Code 2026</title></head>\n\
         <body><main>\n{main}\n</main></body></html>\n"
    )
}
fn part1_page() -> String {
    page("<article class=\"day-desc\"><h2>--- Day 7: Invented Lights ---</h2><p>Count the lamps.</p></article>")
}
fn part2_page() -> String {
    page("<article class=\"day-desc\"><h2>--- Day 7: Invented Lights ---</h2><p>Count the lamps.</p></article>\
          <article class=\"day-desc\"><h2 id=\"part2\">--- Part Two ---</h2><p>Now count the lamps twice.</p></article>")
}
fn logged_out_page() -> String {
    page("<article><p>To play, please identify yourself via one of these services:</p><p><a href=\"/auth/github\">[GitHub]</a></p></article>")
}

// ---------- fakes ----------

#[derive(Clone, Default)]
struct FakeFetch {
    routes: Arc<Mutex<Vec<(String, Response)>>>,
    seen: Arc<Mutex<Vec<Request>>>,
}

impl FakeFetch {
    fn with(routes: &[(&str, &str)]) -> Self {
        let f = FakeFetch::default();
        for (url, body) in routes {
            f.routes.lock().unwrap().push((
                url.to_string(),
                Response { status: 200, body: body.to_string() },
            ));
        }
        f
    }
    fn urls(&self) -> Vec<String> {
        self.seen.lock().unwrap().iter().map(|r| r.url.clone()).collect()
    }
}

impl Fetch for FakeFetch {
    fn send(&self, request: &Request) -> Result<Response, AocError> {
        self.seen.lock().unwrap().push(request.clone());
        let routes = self.routes.lock().unwrap();
        match routes.iter().find(|(u, _)| *u == request.url) {
            Some((_, r)) => Ok(r.clone()),
            None => Err(AocError::Transport(format!("unexpected request to {}", request.url))),
        }
    }
}

fn client(f: &FakeFetch) -> Client<FakeFetch> {
    Client::new(f.clone(), "tok-0123456789", "agent-factory-intake/0.1 (contact: author@example.invalid)")
}

#[derive(Clone, Default)]
struct FakeRepo {
    issues: Arc<Mutex<Vec<(String, String, Vec<String>)>>>,
    commits: Arc<Mutex<Vec<(String, String)>>>,
}

impl FakeRepo {
    fn parsed(&self) -> Vec<PuzzleIssue> {
        self.issues
            .lock()
            .unwrap()
            .iter()
            .map(|(_, body, _)| PuzzleIssue::parse(HASAMI_ACCOUNT, body).expect("issue body parses"))
            .collect()
    }
    fn issue_count(&self) -> usize {
        self.issues.lock().unwrap().len()
    }
    fn commit_count(&self) -> usize {
        self.commits.lock().unwrap().len()
    }
}

impl Repo for FakeRepo {
    fn issue_exists(&self, day: u8, part: u8) -> Result<bool, Error> {
        Ok(self.parsed().iter().any(|i| i.day == day && i.part == part))
    }
    fn commit_input(&self, path: &str, contents: &str) -> Result<String, Error> {
        self.commits.lock().unwrap().push((path.to_string(), contents.to_string()));
        Ok(HASH.to_string())
    }
    fn open_issue(&self, title: &str, body: &str, labels: &[String]) -> Result<(), Error> {
        self.issues
            .lock()
            .unwrap()
            .push((title.to_string(), body.to_string(), labels.to_vec()));
        Ok(())
    }
}

struct TempDir(PathBuf);
impl TempDir {
    fn new() -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let p = std::env::temp_dir().join(format!(
            "b07-intake-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        fs::create_dir_all(&p).unwrap();
        TempDir(p)
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Env {
    cache: TempDir,
    stop: TempDir,
}
impl Env {
    fn new() -> Self {
        Env { cache: TempDir::new(), stop: TempDir::new() }
    }
    fn config(&self) -> Config {
        Config::new(self.cache.0.clone(), self.stop.0.clone())
    }
}

fn files_under(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                out.extend(files_under(&p));
            } else {
                out.push(p);
            }
        }
    }
    out
}

fn normal_fetch() -> FakeFetch {
    FakeFetch::with(&[(PAGE_URL, &part1_page()), (INPUT_URL, INPUT)])
}

// ---------- the clock ----------

#[test]
fn unlock_day_follows_est_midnight() {
    assert_eq!(unlock_day(dec(1, 4, 59) + 59), None); // 23:59:59 EST on Nov 30
    assert_eq!(unlock_day(dec(1, 5, 0)), Some(1));
    assert_eq!(unlock_day(dec(7, 5, 2)), Some(7));
    assert_eq!(unlock_day(dec(7, 4, 59)), Some(6));
    assert_eq!(unlock_day(dec(25, 5, 0)), Some(25));
    assert_eq!(unlock_day(dec(26, 4, 59)), Some(25));
    assert_eq!(unlock_day(dec(26, 5, 0)), None);
    assert_eq!(unlock_day(dec(0, 12, 0)), None);
}

// ---------- part 1 ----------

#[test]
fn part1_commits_input_and_opens_the_issue() {
    let env = Env::new();
    let fetch = normal_fetch();
    let repo = FakeRepo::default();

    let out = run_part1(&client(&fetch), &repo, &env.config(), at_intake()).unwrap();
    assert_eq!(out, Outcome::Opened);

    assert_eq!(
        *repo.commits.lock().unwrap(),
        vec![("2026/day-07/input.txt".to_string(), INPUT.to_string())]
    );
    let issues = repo.parsed();
    assert_eq!(issues.len(), 1);
    let issue = &issues[0];
    assert_eq!((issue.day, issue.part), (7, 1));
    assert_eq!(issue.input, "2026/day-07/input.txt");
    assert_eq!(issue.url, PAGE_URL);
    assert!(issue.text.contains("Count the lamps."));
    assert!(!issue.text.contains("Now count the lamps twice."));
    assert!(issue.text.contains(INPUT_LINK), "text: {}", issue.text);

    let (title, body, labels) = repo.issues.lock().unwrap()[0].clone();
    assert!(!title.is_empty());
    assert!(body.len() <= 65_536);
    for want in ["puzzle", "day-07", "part-1"] {
        assert!(labels.iter().any(|l| l == want), "labels {labels:?} lack {want}");
    }
}

#[test]
fn part1_requests_each_page_once_with_the_session() {
    let env = Env::new();
    let fetch = normal_fetch();
    run_part1(&client(&fetch), &FakeRepo::default(), &env.config(), at_intake()).unwrap();
    let mut urls = fetch.urls();
    urls.sort();
    assert_eq!(urls, vec![PAGE_URL.to_string(), INPUT_URL.to_string()]);
    assert!(fetch.seen.lock().unwrap().iter().all(|r| r.cookie == "session=tok-0123456789"));
}

#[test]
fn a_large_input_stays_a_file() {
    let env = Env::new();
    let big: String = (0..200_000).map(|i| format!("{}\n", i % 10)).collect();
    assert!(big.len() > 65_536);
    let fetch = FakeFetch::with(&[(PAGE_URL, &part1_page()), (INPUT_URL, &big)]);
    let repo = FakeRepo::default();
    run_part1(&client(&fetch), &repo, &env.config(), at_intake()).unwrap();
    let (_, body, _) = repo.issues.lock().unwrap()[0].clone();
    assert!(body.len() <= 65_536, "body is {} characters", body.len());
    assert_eq!(repo.commits.lock().unwrap()[0].1, big);
}

#[test]
fn the_cache_holds_the_input_and_the_page_outside_the_repos() {
    let env = Env::new();
    let fetch = normal_fetch();
    run_part1(&client(&fetch), &FakeRepo::default(), &env.config(), at_intake()).unwrap();
    let files = files_under(&env.cache.0);
    let texts: Vec<String> = files.iter().map(|p| fs::read_to_string(p).unwrap_or_default()).collect();
    assert!(texts.iter().any(|t| t == INPUT), "no cached input in {files:?}");
    assert!(texts.iter().any(|t| t.contains("Count the lamps.")), "no cached page in {files:?}");
}

// ---------- the four named cases ----------

#[test]
fn an_existing_issue_means_no_work() {
    let env = Env::new();
    let repo = FakeRepo::default();
    run_part1(&client(&normal_fetch()), &repo, &env.config(), at_intake()).unwrap();
    let commits = repo.commit_count();

    let again = FakeFetch::default();
    let out = run_part1(&client(&again), &repo, &env.config(), at_intake()).unwrap();
    assert_eq!(out, Outcome::AlreadyExists);
    assert!(again.urls().is_empty(), "requests: {:?}", again.urls());
    assert_eq!(repo.issue_count(), 1);
    assert_eq!(repo.commit_count(), commits);
}

#[test]
fn a_run_before_the_unlock_sends_nothing() {
    for now in [dec(1, 4, 59), dec(0, 5, 2)] {
        let env = Env::new();
        let fetch = normal_fetch();
        let repo = FakeRepo::default();
        let out = run_part1(&client(&fetch), &repo, &env.config(), now).unwrap();
        assert_eq!(out, Outcome::BeforeUnlock);
        assert!(fetch.urls().is_empty());
        assert_eq!(repo.issue_count(), 0);
        assert_eq!(repo.commit_count(), 0);
    }
    // After the event as well.
    let env = Env::new();
    let fetch = normal_fetch();
    let out = run_part1(&client(&fetch), &FakeRepo::default(), &env.config(), dec(26, 5, 2)).unwrap();
    assert_eq!(out, Outcome::BeforeUnlock);
    assert!(fetch.urls().is_empty());
}

#[test]
fn a_cache_hit_sends_no_request() {
    let env = Env::new();
    run_part1(&client(&normal_fetch()), &FakeRepo::default(), &env.config(), at_intake()).unwrap();

    // The issue was lost, for example by a failed run after the fetch.
    let fresh_repo = FakeRepo::default();
    let silent = FakeFetch::default();
    let out = run_part1(&client(&silent), &fresh_repo, &env.config(), at_intake()).unwrap();
    assert_eq!(out, Outcome::Opened);
    assert!(silent.urls().is_empty(), "requests: {:?}", silent.urls());
    let issues = fresh_repo.parsed();
    assert_eq!(issues.len(), 1);
    assert!(issues[0].text.contains("Count the lamps."));
    assert_eq!(fresh_repo.commits.lock().unwrap()[0].1, INPUT);
}

#[test]
fn the_logged_out_page_stops_intake() {
    let env = Env::new();
    let fetch = FakeFetch::with(&[(PAGE_URL, &logged_out_page()), (INPUT_URL, INPUT)]);
    let repo = FakeRepo::default();
    let err = run_part1(&client(&fetch), &repo, &env.config(), at_intake()).unwrap_err();
    assert!(matches!(err, Error::LoggedOut), "got {err:?}");
    assert_eq!(repo.issue_count(), 0);
    assert_eq!(repo.commit_count(), 0);
    assert!(files_under(&env.cache.0).is_empty(), "the logged-out page was cached");
}

#[test]
fn the_logged_out_input_stops_intake() {
    let env = Env::new();
    let out_text = "Puzzle inputs differ by user.  Please log in to get your puzzle input.\n";
    let fetch = FakeFetch::with(&[(PAGE_URL, &part1_page()), (INPUT_URL, out_text)]);
    let repo = FakeRepo::default();
    let err = run_part1(&client(&fetch), &repo, &env.config(), at_intake()).unwrap_err();
    assert!(matches!(err, Error::LoggedOut), "got {err:?}");
    assert_eq!(repo.issue_count(), 0);
    assert_eq!(repo.commit_count(), 0);
    assert!(
        !files_under(&env.cache.0)
            .iter()
            .any(|p| fs::read_to_string(p).map(|t| t == out_text).unwrap_or(false)),
        "the logged-out input was cached"
    );
}

#[test]
fn a_failed_fetch_opens_nothing() {
    let env = Env::new();
    let fetch = FakeFetch::with(&[(PAGE_URL, &part1_page())]); // the input request fails
    let repo = FakeRepo::default();
    assert!(run_part1(&client(&fetch), &repo, &env.config(), at_intake()).is_err());
    assert_eq!(repo.issue_count(), 0);
}

#[test]
fn a_stop_file_makes_intake_do_nothing() {
    let env = Env::new();
    fs::write(env.stop.0.join("STOP"), "").unwrap();
    let fetch = normal_fetch();
    let repo = FakeRepo::default();
    let out = run_part1(&client(&fetch), &repo, &env.config(), at_intake()).unwrap();
    assert_eq!(out, Outcome::Stopped);
    assert!(fetch.urls().is_empty());
    assert_eq!(repo.issue_count(), 0);
    assert_eq!(repo.commit_count(), 0);

    let out2 = run_part2(&client(&fetch), &repo, &env.config(), 7).unwrap();
    assert_eq!(out2, Outcome::Stopped);
    assert!(fetch.urls().is_empty());
}

// ---------- part 2 ----------

fn after_part1(env: &Env, repo: &FakeRepo) {
    run_part1(&client(&normal_fetch()), repo, &env.config(), at_intake()).unwrap();
}

#[test]
fn part2_opens_its_issue_on_the_cached_input() {
    let env = Env::new();
    let repo = FakeRepo::default();
    after_part1(&env, &repo);

    // Only the day page is routed, so any request for the input fails.
    let fetch = FakeFetch::with(&[(PAGE_URL, &part2_page())]);
    let out = run_part2(&client(&fetch), &repo, &env.config(), 7).unwrap();
    assert_eq!(out, Outcome::Opened);
    assert_eq!(fetch.urls(), vec![PAGE_URL.to_string()]);

    let issues = repo.parsed();
    assert_eq!(issues.len(), 2);
    let p2 = issues.iter().find(|i| i.part == 2).expect("a part 2 issue");
    assert_eq!(p2.day, 7);
    assert_eq!(p2.input, "2026/day-07/input.txt");
    assert_eq!(p2.url, PAGE_URL);
    assert!(p2.text.contains("Now count the lamps twice."));
    assert!(p2.text.contains(INPUT_LINK));
    let labels = repo.issues.lock().unwrap()[1].2.clone();
    for want in ["puzzle", "day-07", "part-2"] {
        assert!(labels.iter().any(|l| l == want), "labels {labels:?} lack {want}");
    }
}

#[test]
fn part2_is_idempotent() {
    let env = Env::new();
    let repo = FakeRepo::default();
    after_part1(&env, &repo);
    let fetch = FakeFetch::with(&[(PAGE_URL, &part2_page())]);
    assert_eq!(run_part2(&client(&fetch), &repo, &env.config(), 7).unwrap(), Outcome::Opened);

    let silent = FakeFetch::default();
    let out = run_part2(&client(&silent), &repo, &env.config(), 7).unwrap();
    assert_eq!(out, Outcome::AlreadyExists);
    assert!(silent.urls().is_empty());
    assert_eq!(repo.issue_count(), 2);
}

#[test]
fn part2_without_its_text_opens_nothing() {
    let env = Env::new();
    let repo = FakeRepo::default();
    after_part1(&env, &repo);
    // The page still shows only part 1.
    let fetch = FakeFetch::with(&[(PAGE_URL, &part1_page())]);
    assert!(run_part2(&client(&fetch), &repo, &env.config(), 7).is_err());
    assert_eq!(repo.issue_count(), 1);
}

#[test]
fn part2_on_the_logged_out_page_is_an_alert() {
    let env = Env::new();
    let repo = FakeRepo::default();
    after_part1(&env, &repo);
    let fetch = FakeFetch::with(&[(PAGE_URL, &logged_out_page())]);
    let err = run_part2(&client(&fetch), &repo, &env.config(), 7).unwrap_err();
    assert!(matches!(err, Error::LoggedOut), "got {err:?}");
    assert_eq!(repo.issue_count(), 1);
}

#[test]
fn part2_rejects_a_day_outside_1_to_25() {
    let env = Env::new();
    for day in [0u8, 26, 255] {
        let fetch = FakeFetch::default();
        let repo = FakeRepo::default();
        assert!(run_part2(&client(&fetch), &repo, &env.config(), day).is_err());
        assert!(fetch.urls().is_empty());
        assert_eq!(repo.issue_count(), 0);
    }
}
