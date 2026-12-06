//! Acceptance tests for B-53 (docs/plan.md#control-tower): each rule of the `alarms` helper raises
//! at its threshold and not below it, with its priority and its response in the message. The
//! program, the fakes and the queries are fixed in `b53_common/mod.rs`. Standard library only.
//! Every number is made up.

mod b53_common;

use b53_common::*;

fn key_at(spend: &str, budget: &str) -> World {
    let mut w = World::new();
    w.key("rig-a", spend, budget);
    w
}

#[test]
fn a_key_below_half_its_budget_raises_nothing() {
    let w = key_at("4.99", "10");
    w.run(T0);
    assert_eq!(w.messages(), Vec::<String>::new());
}

#[test]
fn a_key_at_half_its_budget_raises_a_low_budget_alarm_that_asks_to_top_up_the_key() {
    let w = key_at("5.00", "10");
    w.run(T0);
    let m = w.messages();
    assert_eq!(m.len(), 1, "{m:?}");
    assert_raise(&m[0], "budget-warning", "rig-a", "LOW", Some("top up the key"));
}

#[test]
fn a_key_just_below_eighty_percent_raises_only_the_low_alarm() {
    let w = key_at("7.99", "10");
    w.run(T0);
    let m = w.messages();
    assert_eq!(m.len(), 1, "{m:?}");
    assert_raise(&m[0], "budget-warning", "rig-a", "LOW", None);
    assert!(w.about("budget-critical").is_empty());
}

#[test]
fn a_key_at_eighty_percent_raises_a_high_budget_alarm_that_asks_to_top_up_the_key() {
    let w = key_at("8.00", "10");
    w.run(T0);
    let m = w.about("budget-critical");
    assert_eq!(m.len(), 1, "{:?}", w.messages());
    assert_raise(&m[0], "budget-critical", "rig-a", "HIGH", Some("top up the key"));
    assert!(w.about("budget-spent").is_empty(), "{:?}", w.messages());
}

#[test]
fn a_key_that_has_spent_its_budget_raises_a_high_spent_alarm() {
    let w = key_at("10.00", "10");
    w.run(T0);
    let m = w.about("budget-spent");
    assert_eq!(m.len(), 1, "{:?}", w.messages());
    assert_raise(&m[0], "budget-spent", "rig-a", "HIGH", Some("top up the key"));
}

#[test]
fn each_key_is_judged_on_its_own_budget() {
    let mut w = World::new();
    w.answer(SPEND, vector(&[(&[("key", "rig-a")], "9.00"), (&[("key", "validator")], "1.00")]));
    w.answer(BUDGET, vector(&[(&[("key", "rig-a")], "10"), (&[("key", "validator")], "10")]));
    w.run(T0);
    let m = w.messages();
    assert!(m.iter().any(|x| x.contains("budget-critical") && x.contains("rig-a")), "{m:?}");
    assert!(m.iter().all(|x| !x.contains("validator")), "{m:?}");
}

#[test]
fn a_spend_that_carried_forward_to_25_december_passes_the_budget_raises_a_low_projection_alarm() {
    let mut w = World::new();
    // 40 of 100 now, 36 a day ago: four dollars a day, 18.5 to 19.5 days left, so 114 to 118.
    w.key("rig-a", "40", "100");
    w.answer(SPEND_24H, vector(&[(&[("key", "rig-a")], "36")]));
    w.run(T0);
    let m = w.about("projection");
    assert_eq!(m.len(), 1, "{:?}", w.messages());
    assert_raise(&m[0], "projection", "rig-a", "LOW", None);
    assert_eq!(w.messages().len(), 1, "no budget alarm below half: {:?}", w.messages());
}

#[test]
fn a_spend_that_carried_forward_stays_within_the_budget_raises_no_projection_alarm() {
    let mut w = World::new();
    // Three dollars a day: 95.5 to 98.5 by 25 December.
    w.key("rig-a", "40", "100");
    w.answer(SPEND_24H, vector(&[(&[("key", "rig-a")], "37")]));
    w.run(T0);
    assert_eq!(w.messages(), Vec::<String>::new());
}

#[test]
fn a_rise_of_more_than_fifty_cents_in_fifteen_minutes_with_no_seat_running_raises_a_high_alarm() {
    let mut w = World::new();
    w.key("rig-a", "10.51", "100");
    w.answer(SPEND_15M, vector(&[(&[("key", "rig-a")], "10.00")]));
    w.run(T0);
    let m = w.about("outside-purpose");
    assert_eq!(m.len(), 1, "{:?}", w.messages());
    assert_raise(&m[0], "outside-purpose", "rig-a", "HIGH", Some("find what is using the key"));
}

#[test]
fn a_rise_of_exactly_fifty_cents_raises_nothing() {
    let mut w = World::new();
    w.key("rig-a", "10.5", "100");
    w.answer(SPEND_15M, vector(&[(&[("key", "rig-a")], "10.0")]));
    w.run(T0);
    assert_eq!(w.messages(), Vec::<String>::new());
}

#[test]
fn a_rise_while_a_seat_of_that_key_runs_is_its_purpose_and_raises_nothing() {
    let mut w = World::new();
    w.key("rig-a", "10.51", "100");
    w.answer(SPEND_15M, vector(&[(&[("key", "rig-a")], "10.00")]));
    w.answer(RUN, vector(&[(&[("item", "day-05-part-1"), ("rig", "rig-a"), ("harness", "claude-code"), ("model", "m")], "1")]));
    w.run(T0);
    assert_eq!(w.messages(), Vec::<String>::new());
}

#[test]
fn a_run_of_another_key_does_not_excuse_a_rise() {
    let mut w = World::new();
    w.key("rig-a", "10.51", "100");
    w.answer(SPEND_15M, vector(&[(&[("key", "rig-a")], "10.00")]));
    w.answer(RUN, vector(&[(&[("item", "day-05-part-1"), ("rig", "validator"), ("harness", "claude-code"), ("model", "m")], "1")]));
    w.run(T0);
    assert_eq!(w.about("outside-purpose").len(), 1, "{:?}", w.messages());
}

#[test]
fn the_explainers_run_excuses_a_rise_on_the_explainers_key() {
    let mut w = World::new();
    w.key("explainer", "10.51", "100");
    w.answer(SPEND_15M, vector(&[(&[("key", "explainer")], "10.00")]));
    w.answer(RUN, vector(&[(&[("item", "day-05-part-1"), ("rig", "explainer"), ("harness", "claude-code"), ("model", "m")], "1")]));
    w.run(T0);
    assert_eq!(w.messages(), Vec::<String>::new());
}

#[test]
fn a_seat_running_longer_than_twice_its_rigs_ninetieth_percentile_raises_a_low_slow_run_alarm() {
    let mut w = World::new();
    w.answer(WALL, vector(&[(&[("rig", "rig-a"), ("quantile", "0.5")], "300"), (&[("rig", "rig-a"), ("quantile", "0.9")], "900")]));
    w.answer(LIVE, vector(&[(&[("rig", "rig-a")], "1801")]));
    w.run(T0);
    let m = w.messages();
    assert_eq!(m.len(), 1, "{m:?}");
    assert_raise(&m[0], "slow-run", "rig-a", "LOW", None);
}

#[test]
fn a_seat_at_twice_the_ninetieth_percentile_or_less_raises_nothing() {
    let mut w = World::new();
    w.answer(WALL, vector(&[(&[("rig", "rig-a"), ("quantile", "0.5")], "100"), (&[("rig", "rig-a"), ("quantile", "0.9")], "900")]));
    // 1000 s is over twice the median and under twice the 90th percentile.
    w.answer(LIVE, vector(&[(&[("rig", "rig-a")], "1000")]));
    w.run(T0);
    assert_eq!(w.messages(), Vec::<String>::new());
    w.answer(LIVE, vector(&[(&[("rig", "rig-a")], "1800")]));
    w.run(T0 + 5 * MIN);
    assert_eq!(w.messages(), Vec::<String>::new());
}

#[test]
fn a_rig_with_no_exported_quantiles_has_no_slow_run_alarm() {
    let mut w = World::new();
    // The controller exports quantiles only for a rig with five rows; rig-b has fewer.
    w.answer(WALL, vector(&[(&[("rig", "rig-a"), ("quantile", "0.5")], "300"), (&[("rig", "rig-a"), ("quantile", "0.9")], "900")]));
    w.answer(LIVE, vector(&[(&[("rig", "rig-b")], "99999"), (&[("rig", "rig-a")], "1801")]));
    w.run(T0);
    let m = w.messages();
    assert_eq!(m.len(), 1, "only rig-a has quantiles: {m:?}");
    assert_raise(&m[0], "slow-run", "rig-a", "LOW", None);
}

#[test]
fn a_backend_waiting_for_fifteen_minutes_raises_a_low_alarm_and_a_backend_at_zero_raises_nothing() {
    let mut w = World::new();
    w.answer(WAITING, vector(&[(&[("backend", "devai-vllm")], "1"), (&[("backend", "studio-omlx")], "0")]));
    w.run(T0);
    let m = w.messages();
    assert_eq!(m.len(), 1, "{m:?}");
    assert_raise(&m[0], "backend-waiting", "devai-vllm", "LOW", None);
}

#[test]
fn a_line_stopped_on_dev_for_ten_minutes_raises_a_high_alarm_that_asks_to_read_the_reason() {
    let mut w = World::new();
    w.answer(STOPPED, vector(&[(&[("host", "dev")], "1")]));
    w.run(T0);
    let m = w.messages();
    assert_eq!(m.len(), 1, "{m:?}");
    assert_raise(&m[0], "line-stopped", "dev", "HIGH", Some("read the reason"));
}

#[test]
fn a_line_that_is_not_stopped_on_dev_raises_nothing() {
    let mut w = World::new();
    w.answer(STOPPED, vector(&[(&[("host", "dev")], "0")]));
    w.run(T0);
    assert_eq!(w.messages(), Vec::<String>::new());
}

#[test]
fn a_stop_file_on_hasami_older_than_ten_minutes_raises_a_high_alarm() {
    let w = World::new();
    w.stop_file(T0, 601);
    w.run(T0);
    let m = w.messages();
    assert_eq!(m.len(), 1, "{m:?}");
    assert_raise(&m[0], "line-stopped", "hasami", "HIGH", Some("read the reason"));
}

#[test]
fn a_stop_file_on_hasami_younger_than_ten_minutes_raises_nothing() {
    let w = World::new();
    w.stop_file(T0, 599);
    w.run(T0);
    assert_eq!(w.messages(), Vec::<String>::new());
}

#[test]
fn a_stop_file_on_hasami_does_not_stop_the_alarms_helper_from_judging_the_rest() {
    let w = key_at("8.00", "10");
    w.stop_file(T0, 3600);
    w.run(T0);
    assert_eq!(w.about("budget-critical").len(), 1, "{:?}", w.messages());
    assert_eq!(w.about("line-stopped").len(), 1, "{:?}", w.messages());
}

#[test]
fn a_part_with_no_result_two_hours_after_it_opened_raises_a_high_alarm() {
    let mut w = World::new();
    w.answer(
        CODE_MAX,
        vector(&[
            (&[("kind", "part"), ("item", "day-05-part-1")], "5"),
            (&[("kind", "part"), ("item", "day-05-part-2")], "7"),
            (&[("kind", "part"), ("item", "day-06-part-1")], "3"),
            (&[("kind", "part"), ("item", "day-07-part-1")], "6"),
        ]),
    );
    // day-06-part-1 opened within the two hours, so it is not in the older series.
    w.answer(
        CODE_2H,
        vector(&[
            (&[("kind", "part"), ("item", "day-05-part-1")], "2"),
            (&[("kind", "part"), ("item", "day-05-part-2")], "2"),
            (&[("kind", "part"), ("item", "day-07-part-1")], "2"),
        ]),
    );
    w.run(T0);
    let m = w.messages();
    assert_eq!(m.len(), 2, "{m:?}");
    let first = w.about("day-05-part-1");
    assert_eq!(first.len(), 1, "{m:?}");
    assert_raise(&first[0], "no-answer", "day-05-part-1", "HIGH", None);
    let submitted = w.about("day-07-part-1");
    assert_eq!(submitted.len(), 1, "a part submitted but with no verdict yet has no result: {m:?}");
    assert!(w.about("day-05-part-2").is_empty() && w.about("day-06-part-1").is_empty(), "{m:?}");
}

#[test]
fn every_post_goes_to_the_factory_channel_through_openclaw_and_the_run_asks_prometheus_each_question() {
    let w = key_at("8.00", "10");
    w.run(T0);
    // `messages` fails unless each call was `message send --channel slack --target C0FACTORY -m`.
    assert!(!w.messages().is_empty());
    let q = w.queries();
    for want in ALL_QUERIES {
        assert!(q.iter().any(|x| x == want), "no query {want:?} in {q:?}");
    }
}
