//! Acceptance tests for B-18: intake's dryrun mode (docs/plan.md#dry-run). Standard library,
//! plus the workspace crates `aoc-client` and `factory-core`.
//!
//! The spec names no Rust items, so these tests fix the additions to `aoc_intake`. The existing
//! `Repo` trait is left alone (earlier tests implement it), and the dry run gets its own seam,
//! which reads the committed material and opens the issue:
//!
//! * `aoc_intake::DryRunRepo`:
//!   - `fn read_file(&self, path: &str) -> Result<String, Error>`: a file of the data repo, by
//!     path from its root, such as `dryrun/2023/day-05/part1.md`;
//!   - `fn issue_exists(&self, year: u16, day: u8, part: u8) -> Result<bool, Error>`;
//!   - `fn file_commit(&self, path: &str) -> Result<String, Error>`: the 40-hex commit that holds
//!     the file (the material is already committed, so nothing is committed or pushed);
//!   - `fn open_issue(&self, title: &str, body: &str, labels: &[String]) -> Result<(), Error>`.
//! * `aoc_intake::run_dryrun(client, repo, config, year: u16, day: u8) -> Result<Outcome, Error>`:
//!   opens the part 1 issue from `part1.md`, `Opened`, or `AlreadyExists`, or `Stopped` when
//!   `STOP` exists.
//! * `aoc_intake::run_dryrun_part2(client, repo, config, year, day)`: the gate's path after part 1
//!   is accepted; it opens the part 2 issue from `puzzle.md`.
//!
//! The client is passed so the tests can show that no request goes to AoC. The issue body parses
//! with `PuzzleIssue::parse_marked` (see the factory-core B-18 tests) as a dry-run issue for the
//! day and part, with input `dryrun/YYYY/day-NN/input.txt`. Its text holds the material's text
//! and a link to the input at the commit:
//! `https://github.com/scottrfrancis/agent-factory-data/blob/<commit>/dryrun/YYYY/day-NN/input.txt`.
//! Its labels include `puzzle`, `day-NN` and `part-N`. Neither the input nor `answers.json` is
//! ever read into the body; intake never reads `answers.json` at all.
//!
//! The binary: `aoc-intake dryrun YYYY DD` is a known form of arguments, so with the environment
//! unset it fails on setup and prints `failed`, where an unknown form prints `usage`.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use aoc_client::{Client, Error as AocError, Fetch, Request, Response};
use aoc_intake::{Config, DryRunRepo, Error, Outcome, run_dryrun, run_dryrun_part2};
use factory_core::{HASAMI_ACCOUNT, PuzzleIssue};

const HASH: &str = "0123456789abcdef0123456789abcdef01234567";
const PART1: &str = "PART-ONE-TEXT: count the lamps.";
const BOTH: &str = "BOTH-PARTS-TEXT: count the lamps, then twice.";
const INPUT: &str = "INPUT-LINE-3\nINPUT-LINE-1\n";
const ANSWERS: &str = "{\"part1\": \"SECRET-ANSWER-ONE\", \"part2\": \"SECRET-ANSWER-TWO\"}";

#[derive(Clone, Default)]
struct FakeFetch {
    seen: Arc<Mutex<Vec<Request>>>,
}
impl Fetch for FakeFetch {
    fn send(&self, request: &Request) -> Result<Response, AocError> {
        self.seen.lock().unwrap().push(request.clone());
        Err(AocError::Transport("a dry run must send nothing".into()))
    }
}
fn client(f: &FakeFetch) -> Client<FakeFetch> {
    Client::new(f.clone(), "tok-0123456789", "agent-factory-intake/0.1 (contact: author@example.invalid)")
}

#[derive(Clone, Default)]
struct FakeRepo {
    missing: bool,
    reads: Arc<Mutex<Vec<String>>>,
    issues: Arc<Mutex<Vec<(String, String, Vec<String>)>>>,
}
impl FakeRepo {
    fn parsed(&self) -> Vec<(PuzzleIssue, bool)> {
        self.issues
            .lock()
            .unwrap()
            .iter()
            .map(|(_, b, _)| PuzzleIssue::parse_marked(HASAMI_ACCOUNT, b).expect("body parses"))
            .collect()
    }
}
impl DryRunRepo for FakeRepo {
    fn read_file(&self, path: &str) -> Result<String, Error> {
        self.reads.lock().unwrap().push(path.to_string());
        if self.missing {
            return Err(Error::Repo(format!("no {path}")));
        }
        match path {
            "dryrun/2023/day-05/part1.md" => Ok(PART1.into()),
            "dryrun/2023/day-05/puzzle.md" => Ok(BOTH.into()),
            "dryrun/2023/day-05/input.txt" => Ok(INPUT.into()),
            "dryrun/2023/day-05/answers.json" => Ok(ANSWERS.into()),
            _ => Err(Error::Repo(format!("no {path}"))),
        }
    }
    fn issue_exists(&self, year: u16, day: u8, part: u8) -> Result<bool, Error> {
        Ok(self.issues.lock().unwrap().iter().any(|(_, b, _)| {
            let (i, _) = PuzzleIssue::parse_marked(HASAMI_ACCOUNT, b).unwrap();
            i.day == day && i.part == part && i.input.contains(&format!("dryrun/{year}/"))
        }))
    }
    fn file_commit(&self, _path: &str) -> Result<String, Error> {
        Ok(HASH.into())
    }
    fn open_issue(&self, title: &str, body: &str, labels: &[String]) -> Result<(), Error> {
        self.issues.lock().unwrap().push((title.into(), body.into(), labels.to_vec()));
        Ok(())
    }
}

struct Tmp(PathBuf);
impl Tmp {
    fn new() -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let p = std::env::temp_dir().join(format!("b18-intake-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        fs::create_dir_all(&p).unwrap();
        Tmp(p)
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn config(cache: &Tmp, stop: &Tmp) -> Config {
    Config::new(cache.0.clone(), stop.0.clone())
}

#[test]
fn part_one_opens_from_part1_md_and_sends_no_request() {
    let (cache, stop) = (Tmp::new(), Tmp::new());
    let (fetch, repo) = (FakeFetch::default(), FakeRepo::default());

    let out = run_dryrun(&client(&fetch), &repo, &config(&cache, &stop), 2023, 5).unwrap();

    assert_eq!(out, Outcome::Opened);
    assert!(fetch.seen.lock().unwrap().is_empty(), "no request goes to AoC");
    let parsed = repo.parsed();
    assert_eq!(parsed.len(), 1);
    let (issue, dry) = &parsed[0];
    assert!(*dry);
    assert_eq!((issue.day, issue.part), (5, 1));
    assert_eq!(issue.input, "dryrun/2023/day-05/input.txt");
    assert!(issue.text.contains(PART1), "{}", issue.text);
    assert!(!issue.text.contains("BOTH-PARTS-TEXT"));
    assert!(issue.text.contains(&format!(
        "https://github.com/scottrfrancis/agent-factory-data/blob/{HASH}/dryrun/2023/day-05/input.txt"
    )));
    let labels = repo.issues.lock().unwrap()[0].2.clone();
    for l in ["puzzle", "day-05", "part-1"] {
        assert!(labels.iter().any(|x| x == l), "{labels:?}");
    }
}

#[test]
fn the_body_holds_neither_the_input_nor_an_answer_and_answers_json_is_never_read() {
    let (cache, stop) = (Tmp::new(), Tmp::new());
    let (fetch, repo) = (FakeFetch::default(), FakeRepo::default());
    run_dryrun(&client(&fetch), &repo, &config(&cache, &stop), 2023, 5).unwrap();
    let body = repo.issues.lock().unwrap()[0].1.clone();
    assert!(!body.contains("INPUT-LINE"), "{body}");
    assert!(!body.contains("SECRET-ANSWER"), "{body}");
    assert!(repo.reads.lock().unwrap().iter().all(|p| !p.ends_with("answers.json")));
}

#[test]
fn part_two_opens_from_the_committed_puzzle_md_without_a_fetch() {
    let (cache, stop) = (Tmp::new(), Tmp::new());
    let (fetch, repo) = (FakeFetch::default(), FakeRepo::default());

    let out = run_dryrun_part2(&client(&fetch), &repo, &config(&cache, &stop), 2023, 5).unwrap();

    assert_eq!(out, Outcome::Opened);
    assert!(fetch.seen.lock().unwrap().is_empty());
    let parsed = repo.parsed();
    assert_eq!(parsed.len(), 1);
    let (issue, dry) = &parsed[0];
    assert!(*dry);
    assert_eq!((issue.day, issue.part), (5, 2));
    assert_eq!(issue.input, "dryrun/2023/day-05/input.txt");
    assert!(issue.text.contains(BOTH), "{}", issue.text);
    assert!(!issue.text.contains("PART-ONE-TEXT"));
    assert!(!issue.text.contains("SECRET-ANSWER"));
    let labels = repo.issues.lock().unwrap()[0].2.clone();
    for l in ["puzzle", "day-05", "part-2"] {
        assert!(labels.iter().any(|x| x == l), "{labels:?}");
    }
}

#[test]
fn an_existing_issue_means_no_second_one() {
    let (cache, stop) = (Tmp::new(), Tmp::new());
    let (fetch, repo) = (FakeFetch::default(), FakeRepo::default());
    let cfg = config(&cache, &stop);
    assert_eq!(run_dryrun(&client(&fetch), &repo, &cfg, 2023, 5).unwrap(), Outcome::Opened);
    assert_eq!(run_dryrun(&client(&fetch), &repo, &cfg, 2023, 5).unwrap(), Outcome::AlreadyExists);
    assert_eq!(repo.issues.lock().unwrap().len(), 1);
}

#[test]
fn a_stop_file_stops_it() {
    let (cache, stop) = (Tmp::new(), Tmp::new());
    fs::write(stop.0.join("STOP"), "x\n").unwrap();
    let (fetch, repo) = (FakeFetch::default(), FakeRepo::default());
    let out = run_dryrun(&client(&fetch), &repo, &config(&cache, &stop), 2023, 5).unwrap();
    assert_eq!(out, Outcome::Stopped);
    assert!(repo.issues.lock().unwrap().is_empty());
}

#[test]
fn missing_material_or_a_bad_day_opens_nothing() {
    let (cache, stop) = (Tmp::new(), Tmp::new());
    let fetch = FakeFetch::default();
    let repo = FakeRepo { missing: true, ..Default::default() };
    assert!(run_dryrun(&client(&fetch), &repo, &config(&cache, &stop), 2023, 5).is_err());
    assert!(run_dryrun_part2(&client(&fetch), &repo, &config(&cache, &stop), 2023, 5).is_err());
    let repo = FakeRepo::default();
    for day in [0u8, 26] {
        assert!(run_dryrun(&client(&fetch), &repo, &config(&cache, &stop), 2023, day).is_err());
    }
    assert!(repo.issues.lock().unwrap().is_empty());
    assert!(fetch.seen.lock().unwrap().is_empty());
}

#[test]
fn the_binary_knows_the_dryrun_form() {
    let out = Command::new(env!("CARGO_BIN_EXE_aoc-intake"))
        .args(["dryrun", "2023", "05"])
        .env_clear()
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "failed");
    assert_eq!(out.status.code(), Some(1));
}
