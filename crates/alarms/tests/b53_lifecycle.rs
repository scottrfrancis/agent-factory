//! Acceptance tests for B-53 (docs/plan.md#control-tower): an alarm posts once when it raises and
//! once when it clears, a `high` one posts again every 12 hours while it holds, the state file
//! survives a restart, a failed query raises nothing and three failed runs raise `alarms blind`,
//! thresholds come from the config, and `af_alarm_active` goes to hasami's metrics. The program,
//! the fakes and the queries are fixed in `b53_common/mod.rs`. Standard library only.

mod b53_common;

use b53_common::*;

fn world_at(spend: &str, budget: &str) -> World {
    let mut w = World::new();
    w.key("rig-a", spend, budget);
    w
}

#[test]
fn an_alarm_that_holds_posts_nothing_more_until_it_clears_and_then_posts_its_clear_once() {
    let mut w = world_at("5.00", "10");
    w.run(T0);
    w.run(T0 + 5 * MIN);
    w.run(T0 + 10 * MIN);
    assert_eq!(w.messages().len(), 1, "{:?}", w.messages());
    w.key("rig-a", "1.00", "10");
    w.run(T0 + 15 * MIN);
    let m = w.messages();
    assert_eq!(m.len(), 2, "{m:?}");
    assert_clear(&m[1], "budget-warning", "rig-a");
    w.run(T0 + 20 * MIN);
    assert_eq!(w.messages().len(), 2, "a clear posts once");
}

#[test]
fn a_low_alarm_posts_once_however_long_it_holds() {
    let w = world_at("5.00", "10");
    w.run(T0);
    w.run(T0 + 12 * HOUR);
    w.run(T0 + 48 * HOUR);
    assert_eq!(w.messages().len(), 1, "{:?}", w.messages());
}

#[test]
fn a_high_alarm_posts_again_only_after_twelve_hours_while_it_holds() {
    let w = world_at("8.00", "10");
    w.run(T0);
    assert_eq!(w.about("budget-critical").len(), 1);
    w.run(T0 + 12 * HOUR - 1);
    assert_eq!(w.about("budget-critical").len(), 1, "11 h 59 min 59 s is not yet 12 hours");
    w.run(T0 + 12 * HOUR);
    let m = w.about("budget-critical");
    assert_eq!(m.len(), 2, "{m:?}");
    assert_raise(&m[1], "budget-critical", "rig-a", "HIGH", Some("top up the key"));
    // The next post counts from the last one.
    w.run(T0 + 23 * HOUR);
    assert_eq!(w.about("budget-critical").len(), 2);
    w.run(T0 + 24 * HOUR);
    assert_eq!(w.about("budget-critical").len(), 3);
}

#[test]
fn the_repeat_interval_is_read_from_the_config() {
    let w = world_at("8.00", "10");
    w.config_with("high_hours = 12", "high_hours = 1");
    w.run(T0);
    w.run(T0 + HOUR - 1);
    assert_eq!(w.about("budget-critical").len(), 1);
    w.run(T0 + HOUR);
    assert_eq!(w.about("budget-critical").len(), 2);
}

#[test]
fn a_key_that_goes_from_half_to_eighty_percent_raises_the_high_alarm_without_posting_the_low_one_again() {
    let mut w = world_at("5.50", "10");
    w.run(T0);
    assert_eq!(w.messages().len(), 1);
    w.key("rig-a", "8.50", "10");
    w.run(T0 + 5 * MIN);
    let m = w.messages();
    assert_eq!(m.len(), 2, "{m:?}");
    assert_raise(&m[1], "budget-critical", "rig-a", "HIGH", None);
    assert!(!m[1].contains("budget-warning"), "{m:?}");
}

#[test]
fn a_key_that_falls_back_below_half_clears_every_budget_alarm_it_raised() {
    let mut w = world_at("5.50", "10");
    w.run(T0);
    w.key("rig-a", "8.50", "10");
    w.run(T0 + 5 * MIN);
    w.key("rig-a", "1.00", "10");
    w.run(T0 + 10 * MIN);
    let m = w.messages();
    assert_eq!(m.len(), 4, "{m:?}");
    let cleared: Vec<&String> = m[2..].iter().collect();
    assert!(cleared.iter().all(|x| x.contains("cleared")), "{m:?}");
    assert!(cleared.iter().any(|x| x.contains("budget-warning")) && cleared.iter().any(|x| x.contains("budget-critical")), "{m:?}");
}

#[test]
fn an_alarm_that_cleared_posts_a_new_raise_when_its_condition_returns() {
    let mut w = world_at("5.00", "10");
    w.run(T0);
    w.key("rig-a", "1.00", "10");
    w.run(T0 + 5 * MIN);
    w.key("rig-a", "5.00", "10");
    w.run(T0 + 10 * MIN);
    let m = w.messages();
    assert_eq!(m.len(), 3, "{m:?}");
    assert_raise(&m[2], "budget-warning", "rig-a", "LOW", None);
}

#[test]
fn the_state_file_survives_a_restart_so_that_nothing_posts_twice() {
    let w = world_at("8.00", "10");
    w.run(T0);
    assert!(w.state_file().is_file(), "the state is kept in {}", w.state_file().display());
    assert_eq!(w.messages().len(), 1);
    // Each run is a new process, which knows only the file.
    w.run(T0 + 5 * MIN);
    w.run(T0 + 10 * MIN);
    assert_eq!(w.messages().len(), 1, "{:?}", w.messages());
}

#[test]
fn without_its_state_file_the_helper_posts_the_raise_again() {
    let w = world_at("8.00", "10");
    w.run(T0);
    std::fs::remove_file(w.state_file()).unwrap();
    w.run(T0 + 5 * MIN);
    assert_eq!(w.messages().len(), 2, "the file is what holds the alarm: {:?}", w.messages());
}

#[test]
fn spend_outside_its_purpose_clears_when_a_seat_of_the_key_starts_running() {
    let mut w = World::new();
    w.key("rig-a", "10.51", "100");
    w.answer(SPEND_15M, vector(&[(&[("key", "rig-a")], "10.00")]));
    w.run(T0);
    assert_eq!(w.messages().len(), 1);
    w.answer(RUN, vector(&[(&[("item", "day-05-part-1"), ("rig", "rig-a"), ("harness", "claude-code"), ("model", "m")], "1")]));
    w.run(T0 + 5 * MIN);
    let m = w.messages();
    assert_eq!(m.len(), 2, "{m:?}");
    assert_clear(&m[1], "outside-purpose", "rig-a");
}

#[test]
fn the_budget_fractions_are_read_from_the_config() {
    let w = world_at("3.00", "10");
    w.config_with("warning = 0.5", "warning = 0.3");
    w.config_with("critical = 0.8", "critical = 0.6");
    w.run(T0);
    assert_eq!(w.about("budget-warning").len(), 1, "{:?}", w.messages());
    assert!(w.about("budget-critical").is_empty());
    let w2 = world_at("6.00", "10");
    w2.config_with("warning = 0.5", "warning = 0.3");
    w2.config_with("critical = 0.8", "critical = 0.6");
    w2.run(T0);
    assert_eq!(w2.about("budget-critical").len(), 1, "{:?}", w2.messages());
}

#[test]
fn the_outside_purpose_rise_is_read_from_the_config() {
    let mut w = World::new();
    w.config_with("usd = 0.5", "usd = 2.0");
    w.key("rig-a", "12.01", "100");
    w.answer(SPEND_15M, vector(&[(&[("key", "rig-a")], "10.00")]));
    w.run(T0);
    assert_eq!(w.about("outside-purpose").len(), 1, "a rise of $2.01 passes $2: {:?}", w.messages());
    let mut w = World::new();
    w.config_with("usd = 0.5", "usd = 2.0");
    w.key("rig-a", "11.50", "100");
    w.answer(SPEND_15M, vector(&[(&[("key", "rig-a")], "10.00")]));
    w.run(T0);
    assert!(w.messages().is_empty(), "a rise of $1.50 is under $2: {:?}", w.messages());
}

#[test]
fn the_slow_run_factor_is_read_from_the_config() {
    let mut w = World::new();
    w.config_with("factor = 2.0", "factor = 3.0");
    w.answer(WALL, vector(&[(&[("rig", "rig-a"), ("quantile", "0.5")], "300"), (&[("rig", "rig-a"), ("quantile", "0.9")], "900")]));
    w.answer(LIVE, vector(&[(&[("rig", "rig-a")], "2700")]));
    w.run(T0);
    assert!(w.messages().is_empty(), "{:?}", w.messages());
    w.answer(LIVE, vector(&[(&[("rig", "rig-a")], "2701")]));
    w.run(T0 + 5 * MIN);
    assert_eq!(w.about("slow-run").len(), 1, "{:?}", w.messages());
}

#[test]
fn the_projection_date_is_read_from_the_config() {
    let mut w = World::new();
    // Four dollars a day passes 100 by 25 December but not by 10 December (4 days left: 56).
    w.config_with("2026-12-25", "2026-12-10");
    w.key("rig-a", "40", "100");
    w.answer(SPEND_24H, vector(&[(&[("key", "rig-a")], "36")]));
    w.run(T0);
    assert!(w.messages().is_empty(), "{:?}", w.messages());
    w.config_with("2026-12-10", "2026-12-25");
    w.run(T0 + 5 * MIN);
    assert_eq!(w.about("projection").len(), 1, "the same spend passes the budget by 25 December: {:?}", w.messages());
}

#[test]
fn a_failed_query_raises_nothing_and_is_logged() {
    let mut w = world_at("8.00", "10");
    w.fail(BUDGET);
    w.run(T0);
    assert!(w.messages().is_empty(), "{:?}", w.messages());
    assert!(!w.log().trim().is_empty(), "the failure is logged in af/logs/alarms.log");
}

#[test]
fn a_failed_query_does_not_clear_an_alarm_that_holds() {
    let mut w = world_at("8.00", "10");
    w.run(T0);
    assert_eq!(w.messages().len(), 1);
    w.fail_all();
    w.run(T0 + 5 * MIN);
    assert_eq!(w.messages().len(), 1, "no answer is not evidence that the condition went: {:?}", w.messages());
}

#[test]
fn three_failed_runs_in_a_row_raise_a_high_alarms_blind_once() {
    let mut w = World::new();
    w.fail_all();
    w.run_any(T0);
    w.run_any(T0 + 5 * MIN);
    assert!(w.messages().is_empty(), "two failed runs raise nothing: {:?}", w.messages());
    w.run_any(T0 + 10 * MIN);
    let m = w.messages();
    assert_eq!(m.len(), 1, "{m:?}");
    assert_raise(&m[0], "blind", "prometheus", "HIGH", Some("alarms blind"));
    w.run_any(T0 + 15 * MIN);
    w.run_any(T0 + 20 * MIN);
    assert_eq!(w.messages().len(), 1, "{:?}", w.messages());
}

#[test]
fn a_run_that_gets_its_answers_resets_the_count_of_failed_runs() {
    let mut w = World::new();
    w.fail_all();
    w.run_any(T0);
    w.run_any(T0 + 5 * MIN);
    w.clear_answers();
    w.run(T0 + 10 * MIN);
    w.fail_all();
    w.run_any(T0 + 15 * MIN);
    w.run_any(T0 + 20 * MIN);
    assert!(w.messages().is_empty(), "{:?}", w.messages());
    w.run_any(T0 + 25 * MIN);
    assert_eq!(w.about("blind").len(), 1, "the third failed run since the good one raises it: {:?}", w.messages());
}

#[test]
fn alarms_blind_clears_when_prometheus_answers_again() {
    let mut w = World::new();
    w.fail_all();
    for i in 0..3 {
        w.run_any(T0 + i * 5 * MIN);
    }
    w.clear_answers();
    w.run(T0 + 15 * MIN);
    let m = w.messages();
    assert_eq!(m.len(), 2, "{m:?}");
    assert_clear(&m[1], "blind", "prometheus");
}

#[test]
fn a_raised_alarm_is_exported_as_af_alarm_active_with_its_priority_and_a_cleared_one_is_not() {
    let mut w = world_at("5.00", "10");
    w.run(T0);
    assert!(w.metrics().contains("af_alarm_active{alarm=\"budget-warning\",subject=\"rig-a\",priority=\"low\"} 1"), "{}", w.metrics());
    w.key("rig-a", "8.00", "10");
    w.run(T0 + 5 * MIN);
    let m = w.metrics();
    assert!(m.contains("af_alarm_active{alarm=\"budget-critical\",subject=\"rig-a\",priority=\"high\"} 1"), "{m}");
    assert!(m.contains("af_alarm_active{alarm=\"budget-warning\",subject=\"rig-a\",priority=\"low\"} 1"), "{m}");
    w.key("rig-a", "1.00", "10");
    w.run(T0 + 10 * MIN);
    assert!(!w.metrics().contains("af_alarm_active{"), "{}", w.metrics());
}
