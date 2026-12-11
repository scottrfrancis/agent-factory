//! Acceptance tests for B-88, retired variables (docs/plan.md#rigs-in-configuration): the
//! controller reads every image and limit from `config/classes.toml` and `config/rigs.toml`, so
//! `AF_PART_SECONDS`, `AF_EXPLAINER_SECONDS`, `AF_SOLVER_TOKENS`, `AF_VALIDATOR_TOKENS`,
//! `AF_SOLUTION_SECONDS` and `AF_PUZZLE_IMAGE` are retired: a pass started with one of them set
//! stops before it starts a seat, and its standard output or standard error names the variable.
//!
//! The world is a rerun of day 5 part 1 on one rig, `rig-c`, in the form `config/rigs.toml` had
//! before B-88, so that the control (no variable set) runs on the base commit too.

mod b88_common;

use b88_common::*;

const RIGS: &str = "{ rigs = { rig-c = { harness = \"pi\", model = \"coder\", provider = \"litellm\" } } }";

fn world_of(name: &str) -> World {
    rerun_world(name, RIGS, &classes_toml(), &["rig-c"])
}

#[test]
fn without_a_retired_variable_the_pass_seats_the_rig() {
    let w = world_of("retired-control");
    w.run_ok(&[]);
    assert_eq!(seen(&w, "rig-c").len(), 1, "{}", w.controller_log());
}

macro_rules! retired {
    ($test:ident, $var:literal, $value:literal) => {
        #[test]
        fn $test() {
            let w = world_of(concat!("retired-", stringify!($test)));
            let out = w.run(&[($var, $value)]);
            let output = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
            assert!(output.contains($var), "the output names the variable: {output:?}");
            assert!(seen(&w, "rig-c").is_empty(), "no seat started: {}", w.log("docker.log"));
            assert!(puzzle_rows(&w).is_empty(), "nothing recorded: {:?}", puzzle_rows(&w));
        }
    };
}

retired!(a_pass_with_af_part_seconds_set_stops_and_names_it, "AF_PART_SECONDS", "5");
retired!(a_pass_with_af_explainer_seconds_set_stops_and_names_it, "AF_EXPLAINER_SECONDS", "5");
retired!(a_pass_with_af_solver_tokens_set_stops_and_names_it, "AF_SOLVER_TOKENS", "100");
retired!(a_pass_with_af_validator_tokens_set_stops_and_names_it, "AF_VALIDATOR_TOKENS", "100");
retired!(a_pass_with_af_solution_seconds_set_stops_and_names_it, "AF_SOLUTION_SECONDS", "5");
retired!(a_pass_with_af_puzzle_image_set_stops_and_names_it, "AF_PUZZLE_IMAGE", "af-puzzle:other");
