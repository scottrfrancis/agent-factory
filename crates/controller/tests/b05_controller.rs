//! Acceptance tests for B-05: the controller and its Docker runner, puzzle and build paths
//! (docs/plan.md#controller). Standard library only, plus the workspace crates `factory-core`,
//! `acceptance` and `poller`, which B-05 depends on.
//!
//! The spec names no Rust items, so these tests fix the public API of the `controller` crate
//! (library name `controller`; the crate also holds the binary that wires the real `gh`, Docker
//! and clock into it). The crate is a new workspace member, `crates/controller`.
//!
//! * `controller::Error`: derives `Debug`; has the unit variant `NotRed` (a build issue's
//!   acceptance tests pass on the base commit), `Executor(String)` (a test executor or the
//!   Docker call failed) and others the tests do not name.
//! * `controller::RunSpec`, pub fields, `Debug + Clone`: one rig container.
//!   `name: String` (container name), `image: String`, `rig: factory_core::Rig`,
//!   `workspace: PathBuf` (mounted read-write), `puzzle_dir: Option<PathBuf>` (puzzle text and
//!   input, mounted read-only), `network: String` (the internal network with the proxy),
//!   `proxy_key: String`, `proxy_base_url: String`.
//! * `controller::Limits { wall: Duration, token_budget: u64 }`, pub fields.
//! * `controller::RunStatus`: `Finished`, `WallClock`, `TokenBudget`; `Debug + PartialEq + Clone`.
//! * `controller::check_limits(limits: &Limits, elapsed: Duration, tokens_used: u64)
//!   -> Option<RunStatus>`: `Some(WallClock)` once `elapsed` is at or past `limits.wall`,
//!   `Some(TokenBudget)` once `tokens_used` is above the budget, `None` otherwise. When both
//!   hold, the wall clock wins.
//! * `controller::Counters`, pub fields, `Debug`: `turns`, `tool_calls`, `test_runs`,
//!   `failed_builds` (all `u64`) and `last_event: String`, read by
//!   `Counters::from_stream(text: &str) -> Counters` from a Claude Code `stream-json` log, one
//!   JSON object per line. A turn is an `assistant` event. A tool call is a `tool_use` content
//!   block. A test run is a `Bash` tool call whose command contains `cargo test`. A failed
//!   build is a `tool_result` with `"is_error":true` for a `Bash` call whose command contains
//!   `cargo build`. `last_event` is the `type` of the last line that is a JSON object with a
//!   `type`; lines that are not are skipped.
//! * `controller::RunResult { status: RunStatus, counters: Counters }`, pub fields.
//! * `controller::Runner`, the Strategy trait, object safe:
//!   `fn run(&self, spec: &RunSpec, limits: &Limits) -> Result<RunResult, Error>`.
//! * `controller::DockerRunner::new()`, which implements `Runner`, with
//!   `fn command(&self, spec: &RunSpec) -> Vec<String>` (the argv of the rig container, program
//!   first) and `fn stop_command(&self, name: &str) -> Vec<String>` (stops the whole container,
//!   ends with the name). The rig command is `docker run --rm --name <name> --network <network>`,
//!   mounts the workspace read-write and `puzzle_dir` read-only, passes exactly two environment
//!   variables, as `-e NAME=value` or `--env NAME=value`, the proxy key and the proxy base URL
//!   (no bare `-e NAME`, no `--env-file`), and has the image before the harness's own
//!   arguments. A `claude-code` rig runs with `--output-format stream-json --verbose`, a `pi`
//!   rig with `--mode json`.
//! * `controller::solver_container_command(image: &str, name: &str, binary: &Path,
//!   case_dir: &Path, memory_mb: u64, limit: Duration) -> Vec<String>`: the container that runs
//!   a solver's binary, built by the acceptance runner's `container_command`.
//! * `controller::apply_verdict(bounds: &mut acceptance::Bounds, verdict:
//!   &factory_core::Verdict)`: `too-high`, `too-low` and `wrong` with an answer are recorded as
//!   that rejection; every other verdict changes nothing.
//! * `controller::puzzle_result(report: &acceptance::Report, rig: &str, part: u8, branch: &str,
//!   base: &str, commit: &str, answer: &str) -> Option<factory_core::ResultComment>`: `Some`
//!   only when the report passed and the answer fits the comment's answer pattern.
//! * `controller::TestExecutor`, trait: `fn passes(&self, commit: &str, tests: &[String]) ->
//!   Result<bool, Error>` (do the acceptance tests pass at that commit?).
//!   `controller::verify_red(exec: &E, base: &str, tests: &[String]) -> Result<(), Error>`
//!   is `Ok` only when the tests fail on `base`; they pass: `Err(Error::NotRed)`; the executor
//!   fails or a path is not an acceptance test path: some other `Err`.
//! * `controller::tests_unchanged(base_root: &Path, work_root: &Path, tests: &[String])
//!   -> Result<bool, Error>`: each test path has the same bytes in both trees; a missing file
//!   is a change.
//! * `controller::Github`, trait: `fn comments(&self, issue: u64) ->
//!   Result<Vec<poller::Comment>, Error>` and `fn post_comment(&self, issue: u64, body: &str)
//!   -> Result<(), Error>`. `controller::Posted`: `New`, `AlreadyThere`; `Debug + PartialEq`.
//!   `controller::post_result(gh: &G, issue: u64, comment: &ResultComment)
//!   -> Result<Posted, Error>` posts the rendered comment unless Scott's account already
//!   posted an identical result on the issue.
//! * `controller::may_start_run(stop_dir: &Path) -> bool`: false while `stop_dir/STOP` exists.
//! * `controller::Rerun`: `Again`, `StopLine`; `Debug + PartialEq`.
//!   `controller::rerun_decision(failed_reruns: u32) -> Rerun`: `Again` below three failed
//!   reruns, `StopLine` from three.

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use acceptance::{Bounds, CaseResult, Outcome, Report};
use controller::{
    Counters, DockerRunner, Error, Github, Limits, Posted, Rerun, RunResult, RunSpec, RunStatus,
    Runner, TestExecutor, apply_verdict, check_limits, may_start_run, post_result, puzzle_result,
    rerun_decision, solver_container_command, tests_unchanged, verify_red,
};
use factory_core::{ResultComment, Rig, SCOTT_ACCOUNT, Verdict};

static N: AtomicUsize = AtomicUsize::new(0);

fn tmp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!(
        "b05-{}-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst),
        name
    ));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

const KEY: &str = "sk-proxy-key-1234";
const URL: &str = "http://litellm:4000";
const H40: &str = "0123456789abcdef0123456789abcdef01234567";
const H40B: &str = "89abcdef0123456789abcdef0123456789abcdef";

fn spec(harness: &str) -> RunSpec {
    RunSpec {
        name: "af-run-1".into(),
        image: "af-rig:test".into(),
        rig: Rig {
            name: "rig-a".into(),
            harness: harness.into(),
            model: "claude-opus-5-5".into(),
            provider: "anthropic".into(),
            effort: None,
        },
        workspace: PathBuf::from("/srv/af/work/ws1"),
        puzzle_dir: Some(PathBuf::from("/srv/af/work/puzzle1")),
        network: "af-rigs".into(),
        proxy_key: KEY.into(),
        proxy_base_url: URL.into(),
    }
}

fn window(argv: &[String], a: &str, b: &str) -> bool {
    argv.windows(2).any(|w| w[0] == a && w[1] == b)
}

fn env_args(argv: &[String]) -> Vec<String> {
    let mut out = vec![];
    for (i, a) in argv.iter().enumerate() {
        if a == "-e" || a == "--env" {
            out.push(argv.get(i + 1).cloned().unwrap_or_default());
        }
    }
    out
}

// ---- the rig container -------------------------------------------------------------------

#[test]
fn rig_container_is_a_fresh_named_docker_run_on_the_internal_network() {
    let argv = DockerRunner::new().command(&spec("claude-code"));
    assert_eq!(argv[0], "docker");
    assert_eq!(argv[1], "run");
    assert!(argv.iter().any(|a| a == "--rm"), "{argv:?}");
    assert!(window(&argv, "--name", "af-run-1"), "{argv:?}");
    assert!(window(&argv, "--network", "af-rigs"), "{argv:?}");
    assert!(argv.iter().any(|a| a == "af-rig:test"), "{argv:?}");
}

#[test]
fn rig_container_carries_no_gh_token_no_gh_config_and_no_docker_socket() {
    for harness in ["claude-code", "pi"] {
        let argv = DockerRunner::new().command(&spec(harness));
        let all = argv.join(" ");
        for bad in [
            "GH_TOKEN",
            "GITHUB_TOKEN",
            "GH_ENTERPRISE_TOKEN",
            "/gh",
            ".config/gh",
            "docker.sock",
            "/var/run",
            "--privileged",
            "--env-file",
            "--network host",
            "--network=host",
            "--pid",
            "--volumes-from",
        ] {
            assert!(!all.contains(bad), "{bad} in {all}");
        }
    }
}

#[test]
fn rig_container_environment_is_only_the_proxy_key_and_base_url() {
    for harness in ["claude-code", "pi"] {
        let argv = DockerRunner::new().command(&spec(harness));
        let envs = env_args(&argv);
        assert_eq!(envs.len(), 2, "{envs:?}");
        for e in &envs {
            assert!(e.contains('='), "an env flag without a value inherits from the host: {e}");
        }
        assert!(envs.iter().any(|e| e.ends_with(&format!("={KEY}"))), "{envs:?}");
        assert!(envs.iter().any(|e| e.ends_with(&format!("={URL}"))), "{envs:?}");
        assert!(!argv.iter().any(|a| a.starts_with("--env=") || a.starts_with("-e=")), "{argv:?}");
    }
}

#[test]
fn rig_container_mounts_the_workspace_writable_and_the_puzzle_read_only() {
    let argv = DockerRunner::new().command(&spec("claude-code"));
    let ws: Vec<&String> = argv.iter().filter(|a| a.contains("/srv/af/work/ws1")).collect();
    let pz: Vec<&String> = argv.iter().filter(|a| a.contains("/srv/af/work/puzzle1")).collect();
    assert_eq!(ws.len(), 1, "{argv:?}");
    assert_eq!(pz.len(), 1, "{argv:?}");
    assert!(!ws[0].contains("readonly") && !ws[0].ends_with(":ro"), "{}", ws[0]);
    assert!(pz[0].contains("readonly") || pz[0].ends_with(":ro"), "{}", pz[0]);
}

#[test]
fn rig_container_without_puzzle_dir_mounts_only_the_workspace() {
    let mut s = spec("claude-code");
    s.puzzle_dir = None;
    let argv = DockerRunner::new().command(&s);
    assert!(!argv.join(" ").contains("puzzle1"));
    assert!(argv.iter().any(|a| a.contains("/srv/af/work/ws1")));
}

#[test]
fn each_harness_runs_with_streaming_output() {
    let claude = DockerRunner::new().command(&spec("claude-code"));
    assert!(window(&claude, "--output-format", "stream-json"), "{claude:?}");
    assert!(claude.iter().any(|a| a == "--verbose"), "{claude:?}");
    let image_at = claude.iter().position(|a| a == "af-rig:test").unwrap();
    let fmt_at = claude.iter().position(|a| a == "--output-format").unwrap();
    assert!(image_at < fmt_at, "harness arguments follow the image");

    let pi = DockerRunner::new().command(&spec("pi"));
    assert!(window(&pi, "--mode", "json"), "{pi:?}");
    assert!(!pi.iter().any(|a| a == "stream-json"), "{pi:?}");
}

#[test]
fn stop_command_stops_the_named_container() {
    let argv = DockerRunner::new().stop_command("af-run-1");
    assert_eq!(argv[0], "docker");
    assert!(argv.iter().any(|a| a == "kill" || a == "stop" || a == "rm"), "{argv:?}");
    assert_eq!(argv.last().map(String::as_str), Some("af-run-1"));
}

// ---- the Strategy ---------------------------------------------------------------------------

struct Fake;
impl Runner for Fake {
    fn run(&self, spec: &RunSpec, _limits: &Limits) -> Result<RunResult, Error> {
        Ok(RunResult { status: RunStatus::Finished, counters: Counters::from_stream(&spec.name) })
    }
}

#[test]
fn a_fake_runner_and_the_docker_runner_are_interchangeable() {
    let fake: Box<dyn Runner> = Box::new(Fake);
    let limits = Limits { wall: Duration::from_secs(60), token_budget: 1000 };
    let r = fake.run(&spec("pi"), &limits).unwrap();
    assert_eq!(r.status, RunStatus::Finished);
    fn takes_runner<R: Runner>(_: &R) {}
    takes_runner(&DockerRunner::new());
}

// ---- the solver's binary ------------------------------------------------------------------------

#[test]
fn solver_binary_container_has_no_network_and_an_empty_environment() {
    let argv = solver_container_command(
        "af-toolchain:test",
        "af-solver-1",
        Path::new("/w/solution"),
        Path::new("/w/case"),
        512,
        Duration::from_secs(10),
    );
    assert_eq!(argv[0], "docker");
    assert!(window(&argv, "--network", "none"), "{argv:?}");
    assert!(env_args(&argv).is_empty(), "{argv:?}");
    assert!(!argv.iter().any(|a| a == "--env-file" || a.starts_with("--env")), "{argv:?}");
    assert!(argv.iter().any(|a| a == "--memory"), "{argv:?}");
    assert!(window(&argv, "--name", "af-solver-1"), "{argv:?}");
    assert!(!argv.join(" ").contains("docker.sock"));
}

// ---- counters from a recorded stream ---------------------------------------------------------------

const STREAM: &str = r#"{"type":"system","subtype":"init","model":"claude-opus-5-5"}
{"type":"assistant","message":{"content":[{"type":"text","text":"Reading."},{"type":"tool_use","id":"t1","name":"Read","input":{"file_path":"puzzle.md"}}]}}
{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"text"}]}}
this line is not json
{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t2","name":"Bash","input":{"command":"cargo build --offline"}}]}}
{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t2","is_error":true,"content":"error[E0425]"}]}}
{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t3","name":"Bash","input":{"command":"cargo test --offline"}},{"type":"tool_use","id":"t4","name":"Bash","input":{"command":"ls"}}]}}
{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t3","content":"ok"},{"type":"tool_result","tool_use_id":"t4","content":"a"}]}}
{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t5","name":"Bash","input":{"command":"cargo test --offline"}}]}}
{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t5","content":"ok"}]}}
{"type":"result","subtype":"success","num_turns":4}
"#;

#[test]
fn counters_are_read_from_a_recorded_event_stream() {
    let c = Counters::from_stream(STREAM);
    assert_eq!(c.turns, 4, "{c:?}");
    assert_eq!(c.tool_calls, 5, "{c:?}");
    assert_eq!(c.test_runs, 2, "{c:?}");
    assert_eq!(c.failed_builds, 1, "{c:?}");
    assert_eq!(c.last_event, "result", "{c:?}");
}

#[test]
fn counters_of_a_partial_stream_stop_at_its_last_event() {
    let cut: String = STREAM.lines().take(3).collect::<Vec<_>>().join("\n");
    let c = Counters::from_stream(&cut);
    assert_eq!((c.turns, c.tool_calls, c.test_runs, c.failed_builds), (1, 1, 0, 0), "{c:?}");
    assert_eq!(c.last_event, "user");
    let empty = Counters::from_stream("");
    assert_eq!((empty.turns, empty.tool_calls), (0, 0));
}

// ---- limits ---------------------------------------------------------------------------------------------

#[test]
fn a_run_is_stopped_at_its_wall_clock_limit() {
    let l = Limits { wall: Duration::from_secs(600), token_budget: 1_000_000 };
    assert_eq!(check_limits(&l, Duration::from_secs(599), 10), None);
    assert_eq!(check_limits(&l, Duration::from_secs(600), 10), Some(RunStatus::WallClock));
    assert_eq!(check_limits(&l, Duration::from_secs(9000), 10), Some(RunStatus::WallClock));
}

#[test]
fn a_run_is_stopped_at_its_token_budget() {
    let l = Limits { wall: Duration::from_secs(600), token_budget: 50_000 };
    assert_eq!(check_limits(&l, Duration::from_secs(1), 0), None);
    assert_eq!(check_limits(&l, Duration::from_secs(1), 49_999), None);
    assert_eq!(check_limits(&l, Duration::from_secs(1), 50_001), Some(RunStatus::TokenBudget));
    assert_eq!(
        check_limits(&l, Duration::from_secs(700), 50_001),
        Some(RunStatus::WallClock),
        "the wall clock wins when both hold"
    );
}

#[test]
fn the_line_stops_after_three_failed_reruns() {
    assert_eq!(rerun_decision(0), Rerun::Again);
    assert_eq!(rerun_decision(2), Rerun::Again);
    assert_eq!(rerun_decision(3), Rerun::StopLine);
    assert_eq!(rerun_decision(10), Rerun::StopLine);
}

#[test]
fn no_run_starts_while_stop_exists() {
    let dir = tmp("stop");
    assert!(may_start_run(&dir));
    fs::write(dir.join("STOP"), "").unwrap();
    assert!(!may_start_run(&dir));
    fs::remove_file(dir.join("STOP")).unwrap();
    assert!(may_start_run(&dir));
}

// ---- a rejection turned into bounds ----------------------------------------------------------------------------

fn verdict(result: &str, answer: Option<&str>) -> Verdict {
    Verdict {
        commit: H40.into(),
        answer: answer.map(String::from),
        result: result.into(),
        wait_seconds: None,
    }
}

#[test]
fn rejections_become_bounds_even_out_of_order() {
    let mut b = Bounds::default();
    apply_verdict(&mut b, &verdict("too-high", Some("900")));
    apply_verdict(&mut b, &verdict("too-low", Some("100")));
    apply_verdict(&mut b, &verdict("too-low", Some("300")));
    apply_verdict(&mut b, &verdict("too-high", Some("500")));
    apply_verdict(&mut b, &verdict("too-low", Some("200")));
    assert_eq!(b.low_bound().as_deref(), Some("300"));
    assert_eq!(b.high_bound().as_deref(), Some("500"));
    assert!(b.check("400").is_ok());
    assert!(b.check("300").is_err());
    assert!(b.check("500").is_err());
}

#[test]
fn a_wrong_verdict_excludes_that_answer_and_a_big_answer_is_bounded() {
    let mut b = Bounds::default();
    apply_verdict(&mut b, &verdict("wrong", Some("42")));
    assert!(b.check("42").is_err());
    assert!(b.check("43").is_ok());
    apply_verdict(&mut b, &verdict("too-high", Some("9223372036854775808")));
    assert!(b.check("9223372036854775809").is_err());
    assert!(b.check("9223372036854775807").is_ok());
}

#[test]
fn other_verdicts_change_no_bounds() {
    let mut b = Bounds::default();
    for r in ["accepted", "wait", "mismatch", "build-failed", "tests-failed", "not-red", "out-of-scope"] {
        apply_verdict(&mut b, &verdict(r, Some("77")));
    }
    assert_eq!(b, Bounds::default());
    apply_verdict(&mut b, &verdict("too-high", None));
    assert_eq!(b, Bounds::default());
}

// ---- an answer that fails the suite is never commented ---------------------------------------------------

fn report(outcomes: &[Outcome], real: Option<Outcome>) -> Report {
    Report {
        results: outcomes
            .iter()
            .enumerate()
            .map(|(i, o)| CaseResult { name: format!("{:02}", i + 1), outcome: *o })
            .collect(),
        real: real.map(|o| CaseResult { name: "real".into(), outcome: o }),
    }
}

#[test]
fn only_a_passing_suite_yields_a_result_comment() {
    let ok = report(&[Outcome::Pass, Outcome::Pass], Some(Outcome::Pass));
    let c = puzzle_result(&ok, "rig-a", 1, "solve/day-05-part-1-rig-a", H40, H40B, "12345").unwrap();
    assert_eq!(c.kind, "puzzle");
    assert_eq!(c.part, Some(1));
    assert_eq!(c.rig, "rig-a");
    assert_eq!(c.base, H40);
    assert_eq!(c.commit, H40B);
    assert_eq!(c.answer.as_deref(), Some("12345"));
    assert!(ResultComment::parse(SCOTT_ACCOUNT, &c.render()).is_ok());

    for bad in [
        report(&[Outcome::Pass, Outcome::Wrong], Some(Outcome::Pass)),
        report(&[Outcome::Pass, Outcome::TimedOut], None),
        report(&[Outcome::Crashed], None),
        report(&[Outcome::OutputTooLarge], None),
        report(&[Outcome::Pass], Some(Outcome::OutOfBounds)),
        report(&[Outcome::Pass], Some(Outcome::Wrong)),
    ] {
        assert!(puzzle_result(&bad, "rig-a", 1, "solve/day-05-part-1-rig-a", H40, H40B, "12345").is_none());
    }
}

#[test]
fn an_answer_that_fails_its_pattern_is_never_commented() {
    let ok = report(&[Outcome::Pass], Some(Outcome::Pass));
    for answer in ["", "has space", "semi;colon", &"9".repeat(65), "$(rm)"] {
        assert!(
            puzzle_result(&ok, "rig-a", 2, "solve/day-05-part-2-rig-a", H40, H40B, answer).is_none(),
            "{answer:?}"
        );
    }
}

// ---- build issues ---------------------------------------------------------------------------------------------

struct Exec(Result<bool, ()>, RefCell<Vec<String>>);
impl TestExecutor for Exec {
    fn passes(&self, commit: &str, _tests: &[String]) -> Result<bool, Error> {
        self.1.borrow_mut().push(commit.to_string());
        // an executor failure must not read as red
        self.0.map_err(|_| Error::Executor("docker unavailable".into()))
    }
}

fn tests_list() -> Vec<String> {
    vec!["crates/controller/tests/b05_controller.rs".to_string()]
}

#[test]
fn a_build_issue_whose_tests_pass_on_the_base_commit_is_not_red() {
    let exec = Exec(Ok(true), RefCell::new(vec![]));
    let err = verify_red(&exec, H40, &tests_list()).unwrap_err();
    assert!(matches!(err, Error::NotRed), "{err:?}");
    assert_eq!(exec.1.borrow().as_slice(), [H40], "the tests run at the base commit");
}

#[test]
fn a_build_issue_whose_tests_fail_on_the_base_commit_is_red() {
    let exec = Exec(Ok(false), RefCell::new(vec![]));
    assert!(verify_red(&exec, H40, &tests_list()).is_ok());
}

#[test]
fn an_executor_failure_is_not_red() {
    let exec = Exec(Err(()), RefCell::new(vec![]));
    let err = verify_red(&exec, H40, &tests_list()).unwrap_err();
    assert!(!matches!(err, Error::NotRed), "{err:?}");
}

#[test]
fn a_test_path_outside_the_pattern_is_refused() {
    let exec = Exec(Ok(false), RefCell::new(vec![]));
    for bad in ["src/lib.rs", "crates/x/tests/../../a.rs", "-crates/x/tests/a.rs", "crates/x/tests/a b.rs"] {
        assert!(verify_red(&exec, H40, &[bad.to_string()]).is_err(), "{bad}");
    }
    assert!(verify_red(&exec, H40, &[]).is_err(), "no tests is not red");
}

#[test]
fn acceptance_test_files_must_be_unchanged_after_the_solver() {
    let base = tmp("base");
    let work = tmp("work");
    let rel = "crates/x/tests/a.rs";
    for root in [&base, &work] {
        fs::create_dir_all(root.join("crates/x/tests")).unwrap();
        fs::write(root.join(rel), "#[test] fn t() {}").unwrap();
    }
    let tests = vec![rel.to_string()];
    assert!(tests_unchanged(&base, &work, &tests).unwrap());
    fs::write(work.join(rel), "#[test] fn t() { }").unwrap();
    assert!(!tests_unchanged(&base, &work, &tests).unwrap());
    fs::remove_file(work.join(rel)).unwrap();
    assert!(!tests_unchanged(&base, &work, &tests).unwrap(), "a deleted test is a change");
}

// ---- a restart does not comment the same result twice -----------------------------------------------------------

struct FakeGh {
    comments: RefCell<Vec<poller::Comment>>,
    posts: RefCell<usize>,
}
impl FakeGh {
    fn new() -> Self {
        Self { comments: RefCell::new(vec![]), posts: RefCell::new(0) }
    }
}
impl Github for FakeGh {
    fn comments(&self, _issue: u64) -> Result<Vec<poller::Comment>, Error> {
        Ok(self.comments.borrow().clone())
    }
    fn post_comment(&self, _issue: u64, body: &str) -> Result<(), Error> {
        *self.posts.borrow_mut() += 1;
        let id = self.comments.borrow().len() as u64 + 1;
        self.comments.borrow_mut().push(poller::Comment {
            id,
            author: SCOTT_ACCOUNT.into(),
            body: body.into(),
        });
        Ok(())
    }
}

fn build_result(commit: &str) -> ResultComment {
    ResultComment {
        kind: "build".into(),
        part: None,
        rig: "rig-a".into(),
        branch: "build/b-05".into(),
        base: H40.into(),
        commit: commit.into(),
        answer: None,
        tests: Some("crates/controller/tests/b05_controller.rs".into()),
    }
}

#[test]
fn a_restart_does_not_comment_the_same_result_twice() {
    let gh = FakeGh::new();
    let c = build_result(H40B);
    assert_eq!(post_result(&gh, 7, &c).unwrap(), Posted::New);
    // the controller restarts, and its in-memory state is gone: only the issue remembers
    assert_eq!(post_result(&gh, 7, &c).unwrap(), Posted::AlreadyThere);
    assert_eq!(*gh.posts.borrow(), 1);
    assert!(ResultComment::parse(SCOTT_ACCOUNT, &gh.comments.borrow()[0].body).is_ok());
}

#[test]
fn a_new_commit_after_a_rejection_is_commented() {
    let gh = FakeGh::new();
    assert_eq!(post_result(&gh, 7, &build_result(H40B)).unwrap(), Posted::New);
    assert_eq!(post_result(&gh, 7, &build_result(H40)).unwrap(), Posted::New);
    assert_eq!(*gh.posts.borrow(), 2);
}

#[test]
fn an_identical_text_from_another_account_does_not_count_as_posted() {
    let gh = FakeGh::new();
    let c = build_result(H40B);
    gh.comments.borrow_mut().push(poller::Comment { id: 1, author: "someone-else".into(), body: c.render() });
    assert_eq!(post_result(&gh, 7, &c).unwrap(), Posted::New);
    assert_eq!(*gh.posts.borrow(), 1);
}
