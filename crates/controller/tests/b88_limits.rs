//! Acceptance tests for B-88, limits in `config/rigs.toml` (docs/plan.md#rigs-in-configuration,
//! ADR-0022): `wall_seconds`, `tokens`, `runs`, `solution_seconds`, `solution_memory_mb` and
//! `min_left_usd` each come from `[limits]` and are overridden per rig. (The roles' own overrides
//! are in tests/b88_roles.rs.)
//!
//! The real `controller` binary runs reruns of day 5 part 1 from `$AF_HOME` (tests/b88_common),
//! against the fake `docker` of B-78, and the fake `curl` of B-41 for a key's budget.
//!
//! What each limit shows as:
//!
//! * `wall_seconds`: a hung seat is stopped at the limit and its row says `after_wall`.
//! * `tokens`: a seat whose stream passes the budget is stopped, and its row's verdict says
//!   `TokenBudget`.
//! * `runs`: a rig whose answer keeps failing the suite runs once more on each later pass, up to
//!   the limit, and no more.
//! * `solution_seconds` and `solution_memory_mb`: the argv of the container that runs a rig's
//!   solution on a case, `--ulimit cpu=<s>:<s>` and `--memory <mb>m`, in the fake's `solve.log`,
//!   on the line that names the rig's own directory.
//! * `min_left_usd`: a rig whose key has less than that left is not started, and the log says
//!   `budget-out`.

mod b88_common;

use b88_common::*;

/// [`LIMITS`] with the values in `over` in place of the defaults.
fn limits(over: &[(&str, &str)]) -> String {
    LIMITS
        .lines()
        .map(|l| match over.iter().find(|(k, _)| l.starts_with(&format!("{k} "))) {
            Some((k, v)) => format!("{k} = {v}"),
            None => l.to_string(),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A rerun of day 5 part 1 limited to `names`, the rigs on `rigs` and the limits `limits`.
fn world_of(name: &str, limits: &str, rigs: &str, names: &[&str]) -> World {
    rerun_world(name, &rigs_toml(limits, rigs, ROLES), &classes_toml(), names)
}

const C: &str = "rig-c = { class = \"claude-code-opus\", provider = \"anthropic\" }";
const D: &str = "rig-d = { class = \"claude-code-haiku\", provider = \"anthropic\" }";

// ---- wall_seconds ------------------------------------------------------------------------

#[test]
fn a_seat_is_stopped_at_the_wall_limit_of_the_limits_table() {
    let w = world_of("wall", &limits(&[("wall_seconds", "4")]), C, &["rig-c"]);
    hang(&w, "rig-c", 1);
    w.run_ok(&[]);
    let row = row_of(&w, "rig-c");
    assert_eq!(row["after_wall"], true, "checked after the wall limit: {row}");
}

#[test]
fn a_rigs_own_wall_limit_stops_that_rig_and_no_other() {
    let rigs = format!("rig-c = {{ class = \"claude-code-opus\", provider = \"anthropic\", wall_seconds = 4 }}\n{D}");
    let w = world_of("wall-rig", &limits(&[]), &rigs, &["rig-c", "rig-d"]);
    hang(&w, "rig-c", 1);
    w.run_ok(&[]);
    assert_eq!(row_of(&w, "rig-c")["after_wall"], true, "rig-c reached its own limit");
    assert_eq!(row_of(&w, "rig-d")["after_wall"], false, "rig-d runs under the table's limit");
}

// ---- tokens ------------------------------------------------------------------------------

#[test]
fn a_seat_is_stopped_at_the_token_limit_of_the_limits_table() {
    let w = world_of("tokens", &limits(&[("tokens", "100")]), C, &["rig-c"]);
    bigtokens(&w, "rig-c", 1);
    hang(&w, "rig-c", 1);
    w.run_ok(&[]);
    let row = row_of(&w, "rig-c");
    assert!(verdict(&row).starts_with("stopped") && verdict(&row).contains("TokenBudget"), "{row}");
}

#[test]
fn a_rigs_own_token_limit_stops_that_rig_and_no_other() {
    let rigs = format!("rig-c = {{ class = \"claude-code-opus\", provider = \"anthropic\", tokens = 100 }}\n{D}");
    let w = world_of("tokens-rig", &limits(&[]), &rigs, &["rig-c", "rig-d"]);
    bigtokens(&w, "rig-c", 1);
    hang(&w, "rig-c", 1);
    bigtokens(&w, "rig-d", 1);
    w.run_ok(&[]);
    assert!(verdict(&row_of(&w, "rig-c")).contains("TokenBudget"), "rig-c: {}", row_of(&w, "rig-c"));
    assert!(!verdict(&row_of(&w, "rig-d")).contains("TokenBudget"), "rig-d spent 5 million under the table's 50 million: {}", row_of(&w, "rig-d"));
}

// ---- runs --------------------------------------------------------------------------------

/// Passes `n` times, a second apart, with every container of `rigs` a wrong answer, a different
/// one for each rig, since lines that agree on an answer go to the gate by consensus.
fn wrong_passes(w: &World, rigs: &[&str], n: usize) {
    for (i, rig) in rigs.iter().enumerate() {
        for k in 1..=4 {
            on_container(w, rig, k, &crate_with(w, &format!("echo {}", 7 + i)));
        }
    }
    for i in 0..n {
        if i > 0 {
            next_second();
        }
        let _ = w.run(&[]);
    }
}

#[test]
fn a_rig_runs_no_more_than_the_runs_of_the_limits_table() {
    let w = world_of("runs", &limits(&[("runs", "2")]), C, &["rig-c"]);
    wrong_passes(&w, &["rig-c"], 4);
    assert_eq!(seen(&w, "rig-c").len(), 2, "{}", w.controller_log());
}

#[test]
fn a_rig_whose_answer_keeps_failing_runs_once_more_on_each_pass_up_to_the_limit() {
    let w = world_of("runs-three", &limits(&[("runs", "3")]), C, &["rig-c"]);
    wrong_passes(&w, &["rig-c"], 4);
    assert_eq!(seen(&w, "rig-c").len(), 3, "{}", w.controller_log());
}

#[test]
fn a_rigs_own_runs_override_the_limits_table_for_that_rig_only() {
    let rigs = format!("rig-c = {{ class = \"claude-code-opus\", provider = \"anthropic\", runs = 1 }}\n{D}");
    let w = world_of("runs-rig", &limits(&[("runs", "3")]), &rigs, &["rig-c", "rig-d"]);
    wrong_passes(&w, &["rig-c", "rig-d"], 4);
    assert_eq!(seen(&w, "rig-c").len(), 1, "{}", w.controller_log());
    assert_eq!(seen(&w, "rig-d").len(), 3, "{}", w.controller_log());
}

// ---- solution_seconds and solution_memory_mb ---------------------------------------------

/// The lines of `solve.log` that run `rig`'s solution.
fn solves(w: &World, rig: &str) -> Vec<String> {
    w.log("solve.log").lines().filter(|l| l.contains(&format!("/{rig}/"))).map(String::from).collect()
}

#[test]
fn a_solution_runs_for_the_solution_seconds_of_the_limits_table() {
    let w = world_of("solution-seconds", &limits(&[("solution_seconds", "7")]), C, &["rig-c"]);
    w.run_ok(&[]);
    let lines = solves(&w, "rig-c");
    assert!(!lines.is_empty(), "{}", w.log("solve.log"));
    assert!(lines.iter().all(|l| l.contains("--ulimit cpu=7:7")), "{lines:?}");
}

#[test]
fn a_solution_runs_in_the_solution_memory_of_the_limits_table() {
    let w = world_of("solution-memory", &limits(&[("solution_memory_mb", "1234")]), C, &["rig-c"]);
    w.run_ok(&[]);
    let lines = solves(&w, "rig-c");
    assert!(!lines.is_empty(), "{}", w.log("solve.log"));
    assert!(lines.iter().all(|l| l.contains("--memory 1234m")), "{lines:?}");
}

#[test]
fn a_rigs_own_solution_limits_apply_to_its_solution_and_no_other() {
    let rigs = format!("rig-c = {{ class = \"claude-code-opus\", provider = \"anthropic\", solution_seconds = 9, solution_memory_mb = 777 }}\n{D}");
    let w = world_of("solution-rig", &limits(&[("solution_seconds", "7"), ("solution_memory_mb", "1234")]), &rigs, &["rig-c", "rig-d"]);
    w.run_ok(&[]);
    let (c, d) = (solves(&w, "rig-c"), solves(&w, "rig-d"));
    assert!(!c.is_empty() && !d.is_empty(), "{}", w.log("solve.log"));
    assert!(c.iter().all(|l| l.contains("--ulimit cpu=9:9") && l.contains("--memory 777m")), "{c:?}");
    assert!(d.iter().all(|l| l.contains("--ulimit cpu=7:7") && l.contains("--memory 1234m")), "{d:?}");
}

// ---- min_left_usd ------------------------------------------------------------------------

/// A world whose rig-c key has $1.00 left of $10.00.
fn dollar_left(name: &str, limits: &str, rigs: &str) -> World {
    let w = world_of(name, limits, rigs, &["rig-c"]);
    fake_curl(&w);
    key_info(&w, "key-rig-c", 9.0, 10.0);
    w
}

#[test]
fn a_seat_whose_key_has_less_left_than_the_limits_table_asks_is_not_started() {
    let w = dollar_left("left-table", &limits(&[("min_left_usd", "2.0")]), C);
    w.run_ok(&[]);
    assert!(seen(&w, "rig-c").is_empty(), "the key has $1.00 left: {}", w.log("docker.log"));
    assert!(w.controller_log().contains("budget-out"), "{}", w.controller_log());
}

#[test]
fn a_seat_whose_key_has_more_left_than_the_limits_table_asks_is_started() {
    let w = dollar_left("left-enough", &limits(&[("min_left_usd", "0.5")]), C);
    w.run_ok(&[]);
    assert_eq!(seen(&w, "rig-c").len(), 1, "{}", w.controller_log());
}

#[test]
fn a_rigs_own_min_left_overrides_the_limits_table_so_the_rig_starts_on_less() {
    let rigs = "rig-c = { class = \"claude-code-opus\", provider = \"anthropic\", min_left_usd = 0.5 }";
    let w = dollar_left("left-rig-lower", &limits(&[("min_left_usd", "2.0")]), rigs);
    w.run_ok(&[]);
    assert_eq!(seen(&w, "rig-c").len(), 1, "{}", w.controller_log());
}

#[test]
fn a_rigs_own_min_left_overrides_the_limits_table_so_the_rig_waits_for_more() {
    let rigs = "rig-c = { class = \"claude-code-opus\", provider = \"anthropic\", min_left_usd = 2.0 }";
    let w = dollar_left("left-rig-higher", &limits(&[("min_left_usd", "0.5")]), rigs);
    w.run_ok(&[]);
    assert!(seen(&w, "rig-c").is_empty(), "{}", w.log("docker.log"));
}
