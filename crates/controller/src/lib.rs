//! The controller on dev (docs/plan.md#controller).
//!
//! A coded controller owns the control flow, so no model decides what happens
//! next (ADR-0005). Starting a run is a Strategy: [`Runner`] is the one trait,
//! and [`DockerRunner`] is the implementation that starts one-shot rig
//! containers. The puzzle path checks a solver's binary only through the
//! acceptance runner's container, turns hasami's rejections into bounds, and
//! comments only an answer inside the bounds whose binary passes the suite of
//! the puzzle's examples, or that two or more rigs print ([`consensus`]). The build path
//! follows docs/plan.md#how-a-build-issue-runs, and after the result comment
//! [`post_then_mutate`] runs the mutation report on the lines the build
//! changed (the [`mutation`] module). The binary in `main.rs` wires
//! the real `gh`, Docker and clock into these pieces.
//!
//! The explainer runs alongside the next puzzle (B-51): [`detached::Detached`]
//! is the Strategy that keeps a container the pass does not wait for.
//!
//! Line G runs on BladeRunner14 (B-55, ADR-0014): [`remote::RemoteRunner`] is the
//! second Strategy behind [`Runner`], driving the laptop over `ssh`, and
//! [`af_remote`] is the forced command there, the `af-remote` binary.
//!
//! A line whose rig names a graph (B-78, ADR-0020) runs its seat as the graph's
//! sessions: [`graph_run`] walks the graph as a state machine over its data,
//! each node a Command executed by the Docker runner.
//!
//! Every rig, node and role names a rig class (B-88, ADR-0022), the Type Object of
//! `factory_core::classes`: [`equipment`] gives each its class, proxy key and limits
//! from `config/`, and checks the configuration for `controller check-config`.
//!
//! A line is held while its `control.json` stops it (B-81, ADR-0021): [`hold`] moves the
//! retired hold file's names there on its first read, and says which rigs are held now.
//!
//! Each line drains its own backlog in a process of its own, `af-line` (B-82, ADR-0021):
//! [`line_runner`] runs each item's nodes with the Docker and remote runners, acts on resets,
//! stops and pins, and writes only through the line's runner handle.
//!
//! The orchestrator test delegates feature work to line H's worker (B-103): [`delegate`] serves
//! its requests from a spool, running each on the laptop with the remote runner and writing back
//! only a diff, a test report and a record.

pub mod af_remote;
pub mod budget;
pub mod build;
pub mod controls;
pub mod delegate;
pub mod detached;
pub mod equipment;
pub mod error;
pub mod explainer;
pub mod fill;
pub mod github;
pub mod graph_run;
pub mod hold;
pub mod line_runner;
pub mod mutation;
pub mod mutants_weekly;
pub mod part;
pub mod plan;
pub mod probe;
pub mod prompts;
pub mod puzzle;
pub mod remote;
pub mod render;
pub mod retry;
pub mod runner;
pub mod stream;
pub mod tar;
pub mod tower;
pub mod transcript;
pub mod usage;

pub use build::{
    BuildAction, IssueView, append_cargo_output, Rerun, TestExecutor, may_start_run, next_build_action, rerun_decision,
    tests_unchanged, verify_red,
};
pub use error::Error;
pub use github::{Github, Posted, post_result, post_stuck};
pub use hold::{HOLD_MIGRATED, HoldMigration, held_now, migrate_hold};
pub use mutation::post_then_mutate;
pub use part::{
    FailedCase, FailureStep, HOLD_FILE, MAX_RUNS, NO_PART1, Origin, PartPlan, PartState, PartThread, REAL_CASE, RECORDS_DIR,
    RigRerun, RunState, Quorum, STUCK_HEADLINE, SolverPlan, consensus, held_lines, last_branch, last_record, part1_base,
    part1_newest, part2_origin, plan_failure, plan_failure_limited, plan_failure_under, plan_failure_with, plan_part, plan_part_with, record_run, rerun_feedback,
    solve_branch, solve_branch_run, to_comment, to_comment_under,
};
pub use retry::{
    COMMENT_RETRY_DELAY, GitRemote, Pushed, Remote, post_result_with_retry, push_branch, push_command, retry_allowed,
};
pub use puzzle::{
    apply_verdict, failed_case, puzzle_result, run_suite_in_container, run_suite_timed, run_suite_with_failures,
};
pub use runner::{
    DockerRunner, Limits, RunResult, RunSpec, RunStatus, Runner, check_limits,
    solver_container_command,
};
pub use plan::{CATEGORIES, PLAN_FILE, PlanFacts};
pub use stream::{Counters, StreamReader};
pub use tower::{BuildTower, PartTower};

/// The controller's version, recorded in every run record.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
