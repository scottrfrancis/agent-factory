//! Acceptance tests for B-19: the mutation report moves to the controller on dev, `cargo mutants
//! --in-diff` within a 15-minute limit, and the gate stops running it (docs/plan.md#controller).
//! Standard library plus the workspace crates `factory-core` and `controller`, and `serde_json`,
//! which `controller` already depends on.
//!
//! The spec names no interfaces, so this file fixes them. They follow B-05's `Github` seam and
//! the gate's old mutation code, which moves into `factory-core` so both sides share it.
//!
//! `factory_core::mutants` (the rule and the format the gate used):
//! * `Mutant { pub file: String, pub line: u32, pub description: String }`; derives `Debug`,
//!   `Clone`, `PartialEq`, `Eq`.
//! * `parse_missed(text: &str) -> Vec<Mutant>`: `cargo mutants`' `missed.txt`, one survivor a
//!   line as `<file>:<line>:<column>: <description>` (the column is optional); lines that do not
//!   fit are skipped.
//! * `critical(m: &Mutant) -> bool`: a survivor in a parser, a bound or the runner (the file or
//!   description names parse, bound, runner, classify, filter or thread.rs, in any case), except
//!   that a survivor in any `src/main.rs` is never critical.
//! * `hardening_issue(id: &str, commit: &str, survivors: &[&Mutant]) -> (String, String)`: the
//!   title `Harden the tests after <id>: surviving mutants` and a body that names the id and
//!   commit and lists each survivor as ``- `<file>:<line>`: <description>`` on its own line.
//!
//! `controller::mutation` (also re-exported at the crate root as `post_then_mutate`):
//! * `MUTATION_LIMIT: Duration`, 15 minutes.
//! * `mutants_args(diff_file: &str) -> Vec<String>`: the arguments after `cargo`, starting with
//!   `mutants`, with `--in-diff <diff_file>`, `--jobs 3` and the `mutants` profile.
//! * `diff_args(base: &str, commit: &str) -> Vec<String>`: the arguments after `git` that print
//!   the diff from `base` to `commit`.
//! * `container_command(image, name: &str, workspace, diff_file: &Path, limit: Duration)
//!   -> Vec<String>`: the argv, program first, of the `docker run` that runs `cargo mutants`
//!   with no network, offline, the container named `name`, and nothing from the host
//!   environment, Docker socket or gh config.
//! * `run_with_limit(program: &str, args: &[&str], limit: Duration) -> Result<Limited, Error>`:
//!   runs a process, kills it at `limit` and keeps what it printed. `Limited { pub stdout:
//!   String, pub timed_out: bool }`.
//! * `trait MutationHost { fn diff(&self, base: &str, commit: &str) -> Result<String, Error>;
//!   fn run_mutants(&self, commit: &str, diff: &str, limit: Duration) -> Result<MutationRun,
//!   Error>; fn open_issue(&self, title: &str, body: &str) -> Result<(), Error>; }`, and
//!   `MutationRun { pub missed: String, pub timed_out: bool }` (`missed` is `missed.txt`, partial
//!   when `timed_out`).
//! * `MutationReport { pub survivors: Vec<Mutant>, pub timed_out: bool }` with
//!   `to_json(&self) -> serde_json::Value`, the build's run record entry: `survivors` (objects
//!   with `file`, `line`, `description`), `timed_out` and `limit_seconds`.
//! * `post_then_mutate<G: Github + ?Sized, H: MutationHost + ?Sized>(gh: &G, host: &H, issue: u64,
//!   id: &str, comment: &ResultComment) -> Result<MutationReport, Error>`: posts the result
//!   comment with `post_result`, and only then takes the diff, runs the mutants with
//!   `MUTATION_LIMIT` and opens one hardening issue when any survivor is critical.

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use controller::mutation::{
    Limited, MUTATION_LIMIT, MutationHost, MutationReport, MutationRun, container_command, diff_args,
    mutants_args, run_with_limit,
};
use controller::{Error, Github, post_then_mutate};
use factory_core::mutants::{Mutant, critical, hardening_issue, parse_missed};
use factory_core::{ResultComment, SCOTT_ACCOUNT};

const BASE: &str = "0123456789abcdef0123456789abcdef01234567";
const COMMIT: &str = "89abcdef0123456789abcdef0123456789abcdef";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(rel: &str) -> String {
    fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn m(file: &str, line: u32, d: &str) -> Mutant {
    Mutant { file: file.into(), line, description: d.into() }
}

fn comment() -> ResultComment {
    ResultComment {
        kind: "build".into(),
        part: None,
        rig: "rig-a".into(),
        branch: "build/B-19-1".into(),
        base: BASE.into(),
        commit: COMMIT.into(),
        answer: None,
        tests: Some("crates/controller/tests/b19_mutation_report.rs".into()),
    }
}

// ---------- fakes with one shared event log ----------

type Log = Rc<RefCell<Vec<String>>>;

struct FakeGh {
    log: Log,
}

impl Github for FakeGh {
    fn comments(&self, _issue: u64) -> Result<Vec<poller::Comment>, Error> {
        self.log.borrow_mut().push("comments".into());
        Ok(vec![])
    }
    fn post_comment(&self, _issue: u64, _body: &str) -> Result<(), Error> {
        self.log.borrow_mut().push("post".into());
        Ok(())
    }
}

struct FakeHost {
    log: Log,
    run: MutationRun,
    seen: RefCell<Vec<(String, String, Duration)>>,
    diffs: RefCell<Vec<(String, String)>>,
    issues: RefCell<Vec<(String, String)>>,
}

impl FakeHost {
    fn new(log: &Log, missed: &str, timed_out: bool) -> Self {
        FakeHost {
            log: log.clone(),
            run: MutationRun { missed: missed.into(), timed_out },
            seen: RefCell::default(),
            diffs: RefCell::default(),
            issues: RefCell::default(),
        }
    }
}

impl MutationHost for FakeHost {
    fn diff(&self, base: &str, commit: &str) -> Result<String, Error> {
        self.log.borrow_mut().push("diff".into());
        self.diffs.borrow_mut().push((base.into(), commit.into()));
        Ok("DIFF TEXT".into())
    }
    fn run_mutants(&self, commit: &str, diff: &str, limit: Duration) -> Result<MutationRun, Error> {
        self.log.borrow_mut().push("mutants".into());
        self.seen.borrow_mut().push((commit.into(), diff.into(), limit));
        Ok(MutationRun { missed: self.run.missed.clone(), timed_out: self.run.timed_out })
    }
    fn open_issue(&self, title: &str, body: &str) -> Result<(), Error> {
        self.log.borrow_mut().push("issue".into());
        self.issues.borrow_mut().push((title.into(), body.into()));
        Ok(())
    }
}

fn go(missed: &str, timed_out: bool) -> (MutationReport, FakeHost, Log) {
    let log: Log = Rc::default();
    let gh = FakeGh { log: log.clone() };
    let host = FakeHost::new(&log, missed, timed_out);
    let report = post_then_mutate(&gh, &host, 42, "B-19", &comment()).expect("the mutation pass runs");
    (report, host, log)
}

fn pos(log: &Log, what: &str) -> usize {
    log.borrow().iter().position(|e| e == what).unwrap_or_else(|| panic!("{what} never happened: {:?}", log.borrow()))
}

// ---------- the shared rule and format ----------

#[test]
fn missed_txt_parses_with_and_without_a_column() {
    let text = "crates/a/src/lib.rs:12:5: replace f -> bool with true\n\
                crates/b/src/x.rs:7: replace g -> u32 with 0\n\
                garbage\n\
                :3:1: no file\n";
    assert_eq!(
        parse_missed(text),
        vec![m("crates/a/src/lib.rs", 12, "replace f -> bool with true"), m("crates/b/src/x.rs", 7, "replace g -> u32 with 0")]
    );
    assert!(parse_missed("").is_empty());
}

#[test]
fn parsers_bounds_and_the_runner_are_critical_and_main_rs_never_is() {
    assert!(critical(&m("crates/factory-core/src/thread.rs", 3, "replace x with y")));
    assert!(critical(&m("crates/acceptance/src/lib.rs", 3, "replace parse_case -> bool with true")));
    assert!(critical(&m("crates/acceptance/src/lib.rs", 3, "replace check_bounds with ()")));
    assert!(critical(&m("crates/controller/src/runner.rs", 3, "replace limit with 0")));
    assert!(!critical(&m("crates/factory-core/src/record.rs", 3, "replace total -> u64 with 0")));
    assert!(!critical(&m("crates/controller/src/main.rs", 9, "replace parse_args -> Config with Default::default()")));
    assert!(!critical(&m("crates/aoc-gate/src/main.rs", 9, "replace runner_name with String::new()")));
}

#[test]
fn the_hardening_issue_has_the_gates_format() {
    let a = m("crates/a/src/parse.rs", 12, "replace >= with > in parse_x");
    let b = m("crates/b/src/runner.rs", 7, "replace g -> bool with true");
    let (title, body) = hardening_issue("B-19", COMMIT, &[&a, &b]);
    assert_eq!(title, "Harden the tests after B-19: surviving mutants");
    assert!(body.contains("B-19") && body.contains(COMMIT));
    assert!(body.lines().any(|l| l == "- `crates/a/src/parse.rs:12`: replace >= with > in parse_x"), "{body}");
    assert!(body.lines().any(|l| l == "- `crates/b/src/runner.rs:7`: replace g -> bool with true"), "{body}");
}

// ---------- the command ----------

#[test]
fn the_limit_is_fifteen_minutes() {
    assert_eq!(MUTATION_LIMIT, Duration::from_secs(15 * 60));
}

#[test]
fn the_mutants_arguments_diff_jobs_and_profile() {
    let args = mutants_args("/work/build.diff");
    assert_eq!(args.first().map(String::as_str), Some("mutants"));
    let i = args.iter().position(|a| a == "--in-diff").expect("--in-diff");
    assert_eq!(args.get(i + 1).map(String::as_str), Some("/work/build.diff"));
    let j = args.iter().position(|a| a == "--jobs").expect("--jobs");
    assert_eq!(args.get(j + 1).map(String::as_str), Some("3"));
    let joined = args.join(" ");
    assert!(joined.contains("--profile=mutants") || joined.contains("--profile mutants"), "{joined}");
    assert!(!args.iter().any(|a| a == "--package" || a == "--workspace"), "a diff run names no crates: {joined}");
}

#[test]
fn the_diff_runs_from_the_base_commit_to_the_solvers_commit() {
    let args = diff_args(BASE, COMMIT);
    assert!(args.iter().any(|a| a == "diff"), "{args:?}");
    let joined = args.join(" ");
    let (b, c) = (joined.find(BASE).expect("base"), joined.find(COMMIT).expect("commit"));
    assert!(b < c, "{joined}");
    assert!(!args.iter().any(|a| a == "--stat" || a == "--name-only" || a == "--name-status"), "{joined}");
}

#[test]
fn the_container_has_no_network_and_no_host_secrets() {
    let argv = container_command("af-build:stage0", "mut-b19", Path::new("/ws"), Path::new("/ws/b.diff"), MUTATION_LIMIT);
    assert_eq!(argv[0], "docker");
    assert_eq!(argv[1], "run");
    let joined = argv.join(" ");
    assert!(joined.contains("--network none") || joined.contains("--network=none"), "{joined}");
    assert!(joined.contains("--name mut-b19") || joined.contains("--name=mut-b19"), "{joined}");
    assert!(argv.iter().any(|a| a == "af-build:stage0"));
    assert!(joined.contains("--offline") || joined.contains("CARGO_NET_OFFLINE=true"), "{joined}");
    assert!(joined.contains("cargo mutants") || joined.contains("cargo-mutants"), "{joined}");
    assert!(joined.contains("--in-diff") && joined.contains("/ws/b.diff"), "{joined}");
    for bad in ["docker.sock", "GH_TOKEN", ".config/gh", "LITELLM"] {
        assert!(!joined.contains(bad), "{bad} in {joined}");
    }
}

#[test]
fn a_process_is_killed_at_its_limit_and_keeps_what_it_printed() {
    let t = Instant::now();
    let out: Limited =
        run_with_limit("sh", &["-c", "echo partial; exec sleep 30"], Duration::from_millis(400)).expect("runs");
    assert!(out.timed_out);
    assert!(out.stdout.contains("partial"), "{:?}", out.stdout);
    assert!(t.elapsed() < Duration::from_secs(15), "not killed at the limit");
}

#[test]
fn a_process_within_its_limit_is_not_timed_out() {
    let out = run_with_limit("sh", &["-c", "echo done"], Duration::from_secs(30)).expect("runs");
    assert!(!out.timed_out);
    assert!(out.stdout.contains("done"));
}

// ---------- the pass ----------

#[test]
fn the_result_comment_is_posted_before_the_mutation_run_starts() {
    let (_, _, log) = go("", false);
    assert!(pos(&log, "post") < pos(&log, "diff"));
    assert!(pos(&log, "diff") < pos(&log, "mutants"));
}

#[test]
fn the_run_gets_the_base_to_commit_diff_and_the_limit() {
    let (_, host, _) = go("", false);
    assert_eq!(*host.diffs.borrow(), vec![(BASE.to_string(), COMMIT.to_string())]);
    assert_eq!(*host.seen.borrow(), vec![(COMMIT.to_string(), "DIFF TEXT".to_string(), MUTATION_LIMIT)]);
}

#[test]
fn a_run_stopped_at_the_limit_still_records_its_partial_report() {
    let (report, host, _) = go("crates/a/src/lib.rs:4:1: replace f -> u8 with 0\n", true);
    assert!(report.timed_out);
    assert_eq!(report.survivors, vec![m("crates/a/src/lib.rs", 4, "replace f -> u8 with 0")]);
    let j = report.to_json();
    assert_eq!(j["timed_out"], true);
    assert_eq!(j["limit_seconds"], 900);
    assert_eq!(j["survivors"][0]["file"], "crates/a/src/lib.rs");
    assert_eq!(j["survivors"][0]["line"], 4);
    assert_eq!(j["survivors"][0]["description"], "replace f -> u8 with 0");
    assert!(host.issues.borrow().is_empty(), "a survivor outside parsers, bounds and the runner opens no issue");
}

#[test]
fn survivors_in_a_parser_or_a_bound_open_one_hardening_issue() {
    let missed = "crates/factory-core/src/thread.rs:12:5: replace >= with > in parse_x\n\
                  crates/acceptance/src/lib.rs:30:9: replace check_bounds -> bool with true\n\
                  crates/factory-core/src/record.rs:8:5: replace total -> u64 with 0\n";
    let (report, host, log) = go(missed, false);
    assert!(!report.timed_out);
    assert_eq!(report.survivors.len(), 3, "the report keeps every survivor");
    let issues = host.issues.borrow();
    assert_eq!(issues.len(), 1, "one issue for all of them");
    let a = m("crates/factory-core/src/thread.rs", 12, "replace >= with > in parse_x");
    let b = m("crates/acceptance/src/lib.rs", 30, "replace check_bounds -> bool with true");
    assert_eq!(issues[0], hardening_issue("B-19", COMMIT, &[&a, &b]));
    assert!(!issues[0].1.contains("record.rs"));
    assert!(pos(&log, "mutants") < pos(&log, "issue"));
}

#[test]
fn a_survivor_in_main_rs_or_a_clean_run_opens_no_issue() {
    let (report, host, _) = go("crates/controller/src/main.rs:9:5: replace parse_args -> Config with Default::default()\n", false);
    assert_eq!(report.survivors.len(), 1);
    assert!(host.issues.borrow().is_empty());
    let (report, host, _) = go("", false);
    assert!(report.survivors.is_empty() && !report.timed_out);
    assert!(host.issues.borrow().is_empty());
    assert_eq!(report.to_json()["survivors"].as_array().map(Vec::len), Some(0));
}

#[test]
fn a_comment_already_posted_is_not_posted_again_but_the_run_still_follows() {
    struct Already(Log, ResultComment);
    impl Github for Already {
        fn comments(&self, _: u64) -> Result<Vec<poller::Comment>, Error> {
            Ok(vec![poller::Comment { id: 1, author: SCOTT_ACCOUNT.into(), body: self.1.render() }])
        }
        fn post_comment(&self, _: u64, _: &str) -> Result<(), Error> {
            self.0.borrow_mut().push("post".into());
            Ok(())
        }
    }
    let log: Log = Rc::default();
    let host = FakeHost::new(&log, "", false);
    post_then_mutate(&Already(log.clone(), comment()), &host, 42, "B-19", &comment()).expect("runs");
    assert!(!log.borrow().iter().any(|e| e == "post"), "a restart never comments twice");
}

// ---------- configuration and wiring ----------

#[test]
fn mutants_config_excludes_every_main_rs() {
    let t = read(".cargo/mutants.toml");
    assert!(t.contains("exclude_globs"), "{t}");
    assert!(t.contains("crates/*/src/main.rs"), "{t}");
}

#[test]
fn the_workspace_has_a_mutants_profile_without_debug_information() {
    let t = read("Cargo.toml");
    let start = t.find("[profile.mutants]").expect("[profile.mutants]");
    let rest = &t[start + "[profile.mutants]".len()..];
    let section = rest.split("\n[").next().unwrap();
    let compact: String = section.lines().map(|l| l.split('#').next().unwrap().replace(' ', "")).collect::<Vec<_>>().join("\n");
    assert!(compact.contains("debug=false") || compact.contains("debug=0"), "{section}");
    assert!(compact.contains("inherits="), "a custom profile inherits: {section}");
}

#[test]
fn the_gate_no_longer_runs_cargo_mutants() {
    let src = read("crates/aoc-gate/src/main.rs");
    assert!(!src.contains("missed.txt"), "the gate reads no mutation report");
    assert!(!src.contains("[\"mutants\""), "the gate starts no cargo mutants");
    assert!(!src.contains("--no-shuffle"));
    assert!(src.contains("fn mutants"), "BuildChecks::mutants stays, so B-06's tests keep their shape");
}

#[test]
fn the_controller_program_runs_the_mutation_pass() {
    let src = read("crates/controller/src/main.rs");
    assert!(src.contains("post_then_mutate"), "the build path posts the result and then mutates through one call");
}
