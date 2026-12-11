//! Acceptance tests for B-96 (docs/plan.md#gate): `aoc-gate puzzle` takes an exclusive lock on
//! `$AF_HOME/state/gate-puzzle.lock` before it lists any issue and holds it until it exits.
//!
//! Level: the real `aoc-gate puzzle` program, run as a child process against fakes on its PATH
//! (see `b96_common`), as B-30 and B-50 do. The spec names no Rust API, so none is required. A
//! lock held by the test is `std::fs::File::lock` on the lock file; a holder that is killed is a
//! real gate run, stuck inside a fake `gh` after it listed its first issue, then killed.
//!
//! Coverage of the spec's cases:
//! * two runs started together, one pending result, no accepted answer: exactly one request to
//!   AoC, one `accepted` line in the ledger, no `STOP`, neither run failing;
//! * a run that finds the lock held lists no issue and stays running, then finishes once the
//!   test releases the lock;
//! * a run holding the lock keeps it while it works, and after it is killed the next run takes
//!   the lock at once and finishes;
//! * the lock file is created when missing and is still there after the run;
//! * a run wrapped in `flock /tmp/af-gate-puzzle.lock` finishes, and holds its own, different
//!   lock file while it does.

mod b96_common;

use std::fs::{self, File, OpenOptions};
use std::process::Command;
use std::time::Duration;

use b96_common::{World, err_text, finish_within, out_word};

/// Generous: a pass with the fakes takes a few seconds at most.
const LONG: u64 = 90;

fn open_lock(w: &World) -> File {
    OpenOptions::new().create(true).append(true).open(w.lock_path()).unwrap()
}

#[test]
fn two_runs_started_together_submit_once_and_write_no_stop() {
    let w = World::new();
    let a = w.spawn();
    let b = w.spawn();
    let a = finish_within(a, LONG).expect("run a finishes");
    let b = finish_within(b, LONG).expect("run b finishes");
    let words = [out_word(&a), out_word(&b)];
    for (o, word) in [&a, &b].iter().zip(&words) {
        assert!(o.status.success() && word != "failed" && !word.contains("stopped"), "{word:?}: {}", err_text(o));
    }
    assert!(words.iter().any(|x| x == "accepted"), "one run reports the acceptance: {words:?}");
    assert_eq!(w.log("curl.log").len(), 1, "exactly one submission to AoC: {:?}", w.log("curl.log"));
    let accepted: Vec<_> = w.ledger().into_iter().filter(|l| l.starts_with("accepted 7 1 ")).collect();
    assert_eq!(accepted.len(), 1, "one accepted line: {:?}", w.ledger());
    assert!(!w.stopped(), "no STOP written");
    assert!(w.log("docker.log").iter().filter(|l| l.contains("--name")).count() <= 1, "the second run runs no container: {:?}", w.log("docker.log"));
}

#[test]
fn a_run_that_finds_the_lock_held_waits_and_finishes_once_it_is_released() {
    let w = World::new();
    let lock = open_lock(&w);
    lock.lock().unwrap();
    let mut child = w.spawn();
    // It waits: no issue is listed and it does not exit while the lock is held.
    std::thread::sleep(Duration::from_secs(3));
    assert!(child.try_wait().unwrap().is_none(), "the run must wait for the lock, not exit");
    assert!(w.log("gh.log").is_empty(), "the run listed an issue before it had the lock: {:?}", w.log("gh.log"));
    lock.unlock().unwrap();
    let out = finish_within(child, LONG).expect("the run finishes after the release");
    assert!(out.status.success(), "{:?}: {}", out_word(&out), err_text(&out));
    assert_eq!(out_word(&out), "accepted", "{}", err_text(&out));
    assert_eq!(w.log("curl.log").len(), 1);
}

#[test]
fn a_run_holds_the_lock_while_it_works_and_the_next_run_takes_it_at_once_after_it_is_killed() {
    let w = World::new();
    w.set("gh-hangs", true);
    let mut holder = w.spawn();
    assert!(w.wait_until(LONG, || !w.log("gh.log").is_empty()), "the holder never reached gh");
    let probe = open_lock(&w);
    assert!(probe.try_lock().is_err(), "the run lists issues without holding the lock");
    holder.kill().unwrap();
    holder.wait().unwrap();
    assert!(probe.try_lock().is_ok(), "a killed run left the lock held");
    probe.unlock().unwrap();

    w.set("gh-hangs", false);
    let started = std::time::Instant::now();
    let out = finish_within(w.spawn(), LONG).expect("the next run finishes");
    assert_eq!(out_word(&out), "accepted", "{}", err_text(&out));
    assert!(started.elapsed() < Duration::from_secs(LONG / 2), "the next run waited on a stale lock");
}

#[test]
fn the_lock_file_is_created_when_missing_and_left_in_place() {
    let w = World::new();
    assert!(!w.lock_path().exists());
    let out = finish_within(w.spawn(), LONG).expect("the run finishes");
    assert!(out.status.success(), "{:?}: {}", out_word(&out), err_text(&out));
    assert!(w.lock_path().is_file(), "no lock file at {:?}", w.lock_path());
    let again = finish_within(w.spawn(), LONG).expect("the second run finishes");
    assert!(again.status.success(), "{}", err_text(&again));
    assert!(w.lock_path().is_file(), "the lock file was deleted");
}

#[test]
fn a_run_wrapped_in_flock_on_the_scripts_lock_finishes_without_deadlock() {
    let w = World::new();
    let mut flock = Command::new("flock");
    flock.arg("/tmp/af-gate-puzzle.lock").arg(env!("CARGO_BIN_EXE_aoc-gate"));
    // `wrap` appends the `puzzle` argument after the gate's path.
    let child = w.wrap(flock).spawn().expect("flock is installed");
    let out = finish_within(child, LONG).expect("the wrapped run deadlocked");
    assert!(out.status.success(), "{:?}: {}", out_word(&out), err_text(&out));
    assert_eq!(out_word(&out), "accepted", "{}", err_text(&out));
    assert!(w.lock_path().is_file(), "the gate took its own lock file, not the scripts'");
    assert_ne!(w.lock_path().to_str().unwrap(), "/tmp/af-gate-puzzle.lock");
    let _ = fs::metadata("/tmp/af-gate-puzzle.lock");
}
