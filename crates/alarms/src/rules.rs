//! The rules (docs/plan.md#control-tower, B-53): pure functions from one run's answers to the
//! alarms whose conditions hold. The rules are a table of Strategies, each judging its own
//! alarms from the queries it needs. A rule whose query failed judges nothing: its alarms are
//! unknown for the run, so none raises and none clears.
//!
//! Labels read from Prometheus pass the data-diode allow list before they become a subject:
//! the rig-name pattern, which every key, rig, backend, host and part item meets. A sample
//! that fails it is dropped. Where two series give one subject, such as a part's code from dev
//! and from hasami, the highest value counts.

use std::collections::{BTreeMap, BTreeSet};

use factory_core::status::STATES;
use factory_core::thread::is_rig_name;

use crate::alarm::{
    Alarm, BACKEND_WAITING, BLIND, BUDGET_CRITICAL, BUDGET_SPENT, BUDGET_WARNING, Def, LINE_STOPPED, NO_ANSWER,
    OUTSIDE_PURPOSE, PROJECTION, SLOW_RUN,
};
use crate::config::{Config, DAY};
use crate::prom::{BUDGET, CODE_2H, CODE_MAX, LIVE, RUN, SPEND, SPEND_15M, SPEND_24H, STOPPED, Sample, WAITING, WALL};

/// The state code of `accepted`: a part whose highest code reaches it has a result.
pub const ACCEPTED_CODE: f64 = 7.0;
/// How long `STOP` must have stood on hasami to stop the line, in seconds.
pub const STOP_SECONDS: u64 = 600;
/// The failed runs in a row that make the alarms blind.
pub const BLIND_RUNS: u32 = 3;

/// One run's answers: each query's samples, or `None` for a query that failed.
#[derive(Debug, Clone, Default)]
pub struct Answers(pub BTreeMap<&'static str, Option<Vec<Sample>>>);

impl Answers {
    /// A query's samples, or `None` when it failed or was not asked.
    pub fn get(&self, query: &str) -> Option<&[Sample]> {
        self.0.get(query)?.as_deref()
    }

    /// Did any query fail?
    pub fn any_failed(&self) -> bool {
        self.0.values().any(Option::is_none)
    }

    /// A query's samples by the label `label`, for the samples whose labels include `only`:
    /// the highest value of each subject that passes the rig-name pattern.
    fn by(&self, query: &str, label: &str, only: Option<(&str, &str)>) -> Option<BTreeMap<String, f64>> {
        let mut out: BTreeMap<String, f64> = BTreeMap::new();
        for s in self.get(query)? {
            if only.is_some_and(|(k, v)| s.label(k) != Some(v)) {
                continue;
            }
            let Some(subject) = s.label(label).filter(|x| is_rig_name(x)) else { continue };
            let v = out.entry(subject.to_string()).or_insert(s.value);
            *v = v.max(s.value);
        }
        Some(out)
    }
}

/// What a run judges from.
pub struct Input<'a> {
    pub cfg: &'a Config,
    pub answers: &'a Answers,
    /// The run's time, in seconds since the epoch.
    pub now: u64,
    /// How long hasami's `STOP` has stood, if it exists.
    pub stop_age: Option<u64>,
    /// The failed runs in a row, this one included.
    pub failed_runs: u32,
}

/// What a run found: each alarm whose condition holds, with what holds, and the alarms it
/// could not judge, each by its id and, where the rule judges one subject, that subject.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Judged {
    pub active: BTreeMap<Alarm, String>,
    pub unknown: Vec<(&'static str, Option<&'static str>)>,
}

impl Judged {
    /// Was the alarm out of this run's sight?
    pub fn is_unknown(&self, a: &Alarm) -> bool {
        self.unknown.iter().any(|(id, subject)| *id == a.def.id && subject.is_none_or(|s| s == a.subject))
    }
}

type Found = Option<Vec<(Alarm, String)>>;

/// A rule: the alarms it judges, the one subject it is limited to, and its judgement.
struct Rule {
    defs: &'static [&'static Def],
    subject: Option<&'static str>,
    judge: fn(&Input) -> Found,
}

const RULES: &[Rule] = &[
    Rule { defs: &[&BUDGET_WARNING, &BUDGET_CRITICAL, &BUDGET_SPENT], subject: None, judge: budget },
    Rule { defs: &[&PROJECTION], subject: None, judge: projection },
    Rule { defs: &[&OUTSIDE_PURPOSE], subject: None, judge: outside_purpose },
    Rule { defs: &[&SLOW_RUN], subject: None, judge: slow_run },
    Rule { defs: &[&BACKEND_WAITING], subject: None, judge: backend_waiting },
    Rule { defs: &[&LINE_STOPPED], subject: Some("dev"), judge: dev_stopped },
    Rule { defs: &[&LINE_STOPPED], subject: Some("hasami"), judge: hasami_stopped },
    Rule { defs: &[&NO_ANSWER], subject: None, judge: no_answer },
    Rule { defs: &[&BLIND], subject: None, judge: blind },
];

/// Judges every rule.
pub fn evaluate(input: &Input) -> Judged {
    let mut j = Judged::default();
    for rule in RULES {
        match (rule.judge)(input) {
            Some(found) => j.active.extend(found),
            None => j.unknown.extend(rule.defs.iter().map(|d| (d.id, rule.subject))),
        }
    }
    j
}

fn dollars(x: f64) -> String {
    format!("${x:.2}")
}

/// A key at its budget's warning or critical fraction, or spent.
fn budget(i: &Input) -> Found {
    let spend = i.answers.by(SPEND, "key", None)?;
    let budgets = i.answers.by(BUDGET, "key", None)?;
    let mut out = Vec::new();
    for (key, s) in &spend {
        let Some(b) = budgets.get(key).copied().filter(|b| *b > 0.0) else { continue };
        let frac = s / b;
        let detail = format!("{key} has spent {} of its {} budget ({:.0}%)", dollars(*s), dollars(b), frac * 100.0);
        for (def, holds) in
            [(&BUDGET_WARNING, frac >= i.cfg.budget.warning), (&BUDGET_CRITICAL, frac >= i.cfg.budget.critical), (&BUDGET_SPENT, *s >= b)]
        {
            if holds {
                out.push((Alarm::new(def, key), detail.clone()));
            }
        }
    }
    Some(out)
}

/// A key whose last 24 hours of spend, carried forward to the end of the projection's date,
/// passes its budget.
fn projection(i: &Input) -> Found {
    let spend = i.answers.by(SPEND, "key", None)?;
    let budgets = i.answers.by(BUDGET, "key", None)?;
    let before = i.answers.by(SPEND_24H, "key", None)?;
    let days = i.cfg.horizon().saturating_sub(i.now) as f64 / DAY as f64;
    let mut out = Vec::new();
    for (key, s) in &spend {
        let (Some(b), Some(s0)) = (budgets.get(key).copied().filter(|b| *b > 0.0), before.get(key)) else { continue };
        let rate = s - s0;
        let reach = s + rate * days;
        if reach > b {
            let detail = format!(
                "{key} spent {} in the last 24 hours, and at that rate reaches {} of its {} budget by {}",
                dollars(rate),
                dollars(reach),
                dollars(b),
                i.cfg.projection.until
            );
            out.push((Alarm::new(&PROJECTION, key), detail));
        }
    }
    Some(out)
}

/// A key whose spend rose by more than the threshold in 15 minutes while none of its seats ran.
/// The rise is compared in whole cents, so a rise of exactly the threshold never raises.
fn outside_purpose(i: &Input) -> Found {
    let spend = i.answers.by(SPEND, "key", None)?;
    let before = i.answers.by(SPEND_15M, "key", None)?;
    let running: BTreeSet<String> = i.answers.by(RUN, "rig", None)?.into_iter().filter(|(_, v)| *v > 0.0).map(|(r, _)| r).collect();
    let limit = (i.cfg.outside_purpose.usd * 100.0).round();
    let mut out = Vec::new();
    for (key, s) in &spend {
        let Some(s0) = before.get(key) else { continue };
        let rise = s - s0;
        if (rise * 100.0).round() > limit && !running.contains(key) {
            let detail = format!("{key}'s spend rose {} in 15 minutes while none of its seats ran", dollars(rise));
            out.push((Alarm::new(&OUTSIDE_PURPOSE, key), detail));
        }
    }
    Some(out)
}

/// A running seat past the factor times its rig's 90th percentile of wall time. A rig with no
/// exported quantiles, which the controller exports only from five rows, is never slow.
fn slow_run(i: &Input) -> Found {
    let live = i.answers.by(LIVE, "rig", None)?;
    let p90 = i.answers.by(WALL, "rig", Some(("quantile", "0.9")))?;
    let factor = i.cfg.slow_run.factor;
    let mut out = Vec::new();
    for (rig, secs) in &live {
        let Some(p) = p90.get(rig) else { continue };
        if *secs > factor * p {
            let detail = format!(
                "{rig}'s run has taken {:.0} min, more than {factor} times its 90th percentile of {:.0} min",
                secs / 60.0,
                p / 60.0
            );
            out.push((Alarm::new(&SLOW_RUN, rig), detail));
        }
    }
    Some(out)
}

/// A backend with runs waiting on it for the whole of 15 minutes.
fn backend_waiting(i: &Input) -> Found {
    let waiting = i.answers.by(WAITING, "backend", None)?;
    Some(
        waiting
            .into_iter()
            .filter(|(_, n)| *n > 0.0)
            .map(|(b, _)| {
                let detail = format!("{b} has had runs waiting on it for 15 minutes");
                (Alarm::new(&BACKEND_WAITING, &b), detail)
            })
            .collect(),
    )
}

/// `STOP` on dev for the whole of 10 minutes, from the controller's `af_line_stopped`.
fn dev_stopped(i: &Input) -> Found {
    let stopped = i.answers.get(STOPPED)?.iter().any(|s| s.value > 0.0);
    Some(if stopped { vec![(Alarm::new(&LINE_STOPPED, "dev"), "STOP has stood on dev for 10 minutes".into())] } else { vec![] })
}

/// hasami's own `STOP`, read from its file, standing for 10 minutes.
fn hasami_stopped(i: &Input) -> Found {
    Some(match i.stop_age {
        Some(age) if age >= STOP_SECONDS => {
            vec![(Alarm::new(&LINE_STOPPED, "hasami"), format!("STOP has stood on hasami for {} minutes", age / 60))]
        }
        _ => vec![],
    })
}

/// A part with no result at the gate two hours after its issue opened: its highest code over
/// two hours is below `accepted`, and it existed two hours ago.
fn no_answer(i: &Input) -> Found {
    let highest = i.answers.by(CODE_MAX, "item", None)?;
    let older = i.answers.by(CODE_2H, "item", None)?;
    let mut out = Vec::new();
    for (item, code) in &highest {
        if *code < ACCEPTED_CODE && older.contains_key(item) {
            let state = STATES.get(*code as usize).copied().unwrap_or("unknown");
            let detail = format!("{item} has no result at the gate two hours after its issue opened, and got as far as {state}");
            out.push((Alarm::new(&NO_ANSWER, item), detail));
        }
    }
    Some(out)
}

/// Prometheus failing on [`BLIND_RUNS`] runs in a row.
fn blind(i: &Input) -> Found {
    let n = i.failed_runs;
    Some(if n >= BLIND_RUNS {
        vec![(Alarm::new(&BLIND, "prometheus"), format!("Prometheus failed to answer on {n} runs in a row"))]
    } else {
        vec![]
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prom::QUERIES;

    const T0: u64 = 1_796_558_400;

    fn cfg() -> Config {
        Config::parse(include_str!("../../../config/alarms.toml")).unwrap()
    }

    fn s(labels: &[(&str, &str)], value: f64) -> Sample {
        Sample { labels: labels.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), value }
    }

    /// Every query answered with no samples, then the given answers.
    fn answers(given: Vec<(&'static str, Option<Vec<Sample>>)>) -> Answers {
        let mut a = Answers(QUERIES.iter().map(|q| (*q, Some(vec![]))).collect());
        a.0.extend(given);
        a
    }

    fn judge(a: &Answers) -> Judged {
        judge_with(a, None, 0)
    }

    fn judge_with(a: &Answers, stop_age: Option<u64>, failed_runs: u32) -> Judged {
        evaluate(&Input { cfg: &cfg(), answers: a, now: T0, stop_age, failed_runs })
    }

    fn ids(j: &Judged) -> Vec<String> {
        j.active.keys().map(|a| format!("{} {}", a.def.id, a.subject)).collect()
    }

    fn key(name: &str, spend: f64, budget: f64) -> Vec<(&'static str, Option<Vec<Sample>>)> {
        vec![
            (SPEND, Some(vec![s(&[("key", name)], spend)])),
            (BUDGET, Some(vec![s(&[("key", name)], budget)])),
            (SPEND_15M, Some(vec![s(&[("key", name)], spend)])),
            (SPEND_24H, Some(vec![s(&[("key", name)], spend)])),
        ]
    }

    #[test]
    fn quiet_answers_hold_nothing_and_leave_nothing_unknown() {
        assert_eq!(judge(&answers(vec![])), Judged::default());
    }

    #[test]
    fn each_budget_level_holds_from_its_fraction_and_a_spent_key_from_its_whole_budget() {
        assert_eq!(ids(&judge(&answers(key("rig-a", 4.99, 10.0)))), Vec::<String>::new());
        assert_eq!(ids(&judge(&answers(key("rig-a", 5.0, 10.0)))), ["budget-warning rig-a"]);
        assert_eq!(ids(&judge(&answers(key("rig-a", 8.0, 10.0)))), ["budget-critical rig-a", "budget-warning rig-a"]);
        assert_eq!(ids(&judge(&answers(key("rig-a", 9.99, 10.0)))), ["budget-critical rig-a", "budget-warning rig-a"]);
        assert_eq!(
            ids(&judge(&answers(key("rig-a", 10.0, 10.0)))),
            ["budget-critical rig-a", "budget-spent rig-a", "budget-warning rig-a"]
        );
        let j = judge(&answers(key("rig-a", 8.0, 10.0)));
        assert_eq!(j.active.values().next().unwrap(), "rig-a has spent $8.00 of its $10.00 budget (80%)");
    }

    #[test]
    fn a_key_with_no_budget_or_a_budget_of_zero_is_not_judged() {
        let mut a = answers(key("rig-a", 5.0, 0.0));
        assert!(judge(&a).active.is_empty());
        a.0.insert(BUDGET, Some(vec![s(&[("key", "rig-b")], 10.0)]));
        assert!(judge(&a).active.is_empty());
    }

    #[test]
    fn a_failed_spend_or_budget_query_leaves_the_budget_alarms_and_the_projection_unknown() {
        for q in [SPEND, BUDGET] {
            let mut a = answers(key("rig-a", 9.0, 10.0));
            a.0.insert(q, None);
            let j = judge(&a);
            assert!(j.active.keys().all(|x| !x.def.id.starts_with("budget") && x.def.id != "projection"), "{q}");
            for id in ["budget-warning", "budget-critical", "budget-spent", "projection"] {
                assert!(j.unknown.contains(&(id, None)), "{q} {id}");
            }
        }
    }

    #[test]
    fn a_projection_carries_the_last_days_spend_to_the_end_of_its_date() {
        // 19.5 days to 2026-12-26T00:00Z: 40 + 3.1 * 19.5 = 100.45 passes 100, and 3.07 a day
        // (99.865) does not, which a horizon at the start of 25 December (97.35) could not tell.
        let mut a = answers(key("rig-a", 40.0, 100.0));
        a.0.insert(SPEND_24H, Some(vec![s(&[("key", "rig-a")], 36.9)]));
        let j = judge(&a);
        assert_eq!(ids(&j), ["projection rig-a"]);
        assert_eq!(
            j.active.values().next().unwrap(),
            "rig-a spent $3.10 in the last 24 hours, and at that rate reaches $100.45 of its $100.00 budget by 2026-12-25"
        );
        a.0.insert(SPEND_24H, Some(vec![s(&[("key", "rig-a")], 36.93)]));
        assert!(judge(&a).active.is_empty());
    }

    #[test]
    fn a_projection_reaching_exactly_the_budget_does_not_pass_it_and_a_past_date_carries_nothing() {
        // 4 a day for 19.5 days from 22: 100.
        let mut a = answers(key("rig-a", 22.0, 100.0));
        a.0.insert(SPEND_24H, Some(vec![s(&[("key", "rig-a")], 18.0)]));
        assert!(judge(&a).active.is_empty());
        let late = Config { projection: crate::config::Projection { until: "2026-12-01".into() }, ..cfg() };
        let mut a = answers(key("rig-a", 99.0, 100.0));
        a.0.insert(SPEND_24H, Some(vec![s(&[("key", "rig-a")], 0.0)]));
        let j = evaluate(&Input { cfg: &late, answers: &a, now: T0, stop_age: None, failed_runs: 0 });
        assert!(j.active.keys().all(|x| x.def.id != "projection"), "{:?}", ids(&j));
    }

    #[test]
    fn a_key_with_no_spend_a_day_ago_has_no_projection() {
        let mut a = answers(key("rig-a", 99.0, 100.0));
        a.0.insert(SPEND_24H, Some(vec![]));
        assert!(judge(&a).active.keys().all(|x| x.def.id != "projection"));
        a.0.insert(SPEND_24H, None);
        assert!(judge(&a).unknown.contains(&("projection", None)));
    }

    #[test]
    fn spend_outside_its_purpose_is_a_rise_past_the_limit_in_whole_cents_with_no_seat_running() {
        let mut a = answers(key("rig-a", 10.51, 100.0));
        a.0.insert(SPEND_15M, Some(vec![s(&[("key", "rig-a")], 10.0)]));
        let j = judge(&a);
        assert_eq!(ids(&j), ["outside-purpose rig-a"]);
        assert_eq!(j.active.values().next().unwrap(), "rig-a's spend rose $0.51 in 15 minutes while none of its seats ran");
        // 1.1 - 0.6 is a hair over 0.5 in floating point.
        assert!(1.1 - 0.6 > 0.5);
        let mut a = answers(key("rig-a", 1.1, 100.0));
        a.0.insert(SPEND_15M, Some(vec![s(&[("key", "rig-a")], 0.6)]));
        assert!(judge(&a).active.is_empty());
        let mut a = answers(key("rig-a", 10.51, 100.0));
        a.0.insert(SPEND_15M, Some(vec![s(&[("key", "rig-a")], 10.0)]));
        a.0.insert(RUN, Some(vec![s(&[("rig", "rig-a"), ("item", "day-05-part-1")], 1.0)]));
        assert!(judge(&a).active.is_empty());
        a.0.insert(RUN, Some(vec![s(&[("rig", "rig-a")], 0.0)]));
        assert_eq!(ids(&judge(&a)), ["outside-purpose rig-a"], "a run at 0 is not running");
        a.0.insert(RUN, None);
        assert_eq!(judge(&a).unknown, [("outside-purpose", None)]);
    }

    #[test]
    fn a_slow_run_is_past_the_factor_times_its_rigs_ninetieth_percentile() {
        let wall = vec![s(&[("rig", "rig-a"), ("quantile", "0.5")], 2000.0), s(&[("rig", "rig-a"), ("quantile", "0.9")], 900.0)];
        let mut a = answers(vec![(WALL, Some(wall)), (LIVE, Some(vec![s(&[("rig", "rig-a")], 1800.0)]))]);
        assert!(judge(&a).active.is_empty(), "the median is not the threshold");
        a.0.insert(LIVE, Some(vec![s(&[("rig", "rig-a")], 1801.0)]));
        let j = judge(&a);
        assert_eq!(ids(&j), ["slow-run rig-a"]);
        assert_eq!(j.active.values().next().unwrap(), "rig-a's run has taken 30 min, more than 2 times its 90th percentile of 15 min");
        a.0.insert(WALL, None);
        assert_eq!(judge(&a).unknown, [("slow-run", None)]);
    }

    #[test]
    fn a_backend_waits_while_its_lowest_count_over_fifteen_minutes_is_above_zero() {
        let a = answers(vec![(WAITING, Some(vec![s(&[("backend", "devai-vllm")], 1.0), s(&[("backend", "anthropic")], 0.0)]))]);
        let j = judge(&a);
        assert_eq!(ids(&j), ["backend-waiting devai-vllm"]);
        assert_eq!(j.active.values().next().unwrap(), "devai-vllm has had runs waiting on it for 15 minutes");
    }

    #[test]
    fn the_line_stops_on_dev_from_its_metric_and_on_hasami_from_its_file() {
        let a = answers(vec![(STOPPED, Some(vec![s(&[("host", "dev")], 1.0)]))]);
        assert_eq!(ids(&judge(&a)), ["line-stopped dev"]);
        let a = answers(vec![(STOPPED, Some(vec![s(&[("host", "dev")], 0.0)]))]);
        assert!(judge(&a).active.is_empty());
        let quiet = answers(vec![]);
        assert!(judge_with(&quiet, Some(599), 0).active.is_empty());
        let j = judge_with(&quiet, Some(600), 0);
        assert_eq!(ids(&j), ["line-stopped hasami"]);
        assert_eq!(j.active.values().next().unwrap(), "STOP has stood on hasami for 10 minutes");
    }

    #[test]
    fn a_failed_dev_query_leaves_only_devs_stopped_line_unknown() {
        let a = answers(vec![(STOPPED, None)]);
        let j = judge_with(&a, Some(3600), 0);
        assert_eq!(ids(&j), ["line-stopped hasami"]);
        assert_eq!(j.unknown, [("line-stopped", Some("dev"))]);
        assert!(j.is_unknown(&Alarm::new(&LINE_STOPPED, "dev")));
        assert!(!j.is_unknown(&Alarm::new(&LINE_STOPPED, "hasami")));
        assert!(!j.is_unknown(&Alarm::new(&BLIND, "dev")));
    }

    #[test]
    fn a_part_has_no_answer_below_accepted_when_it_existed_two_hours_ago_on_either_host() {
        assert_eq!(STATES[ACCEPTED_CODE as usize], "accepted");
        let p = |item: &str, host: &str, v: f64| s(&[("kind", "part"), ("item", item), ("instance", host)], v);
        let a = answers(vec![
            (CODE_MAX, Some(vec![p("day-05-part-1", "dev", 5.0), p("day-05-part-1", "hasami", 7.0), p("day-06-part-1", "dev", 6.0)])),
            (CODE_2H, Some(vec![p("day-05-part-1", "dev", 2.0), p("day-06-part-1", "dev", 2.0)])),
        ]);
        let j = judge(&a);
        assert_eq!(ids(&j), ["no-answer day-06-part-1"], "hasami's accepted counts over dev's gate");
        assert_eq!(
            j.active.values().next().unwrap(),
            "day-06-part-1 has no result at the gate two hours after its issue opened, and got as far as submitted"
        );
    }

    #[test]
    fn three_failed_runs_make_the_alarms_blind() {
        let quiet = answers(vec![]);
        assert!(judge_with(&quiet, None, 2).active.is_empty());
        let j = judge_with(&quiet, None, 3);
        assert_eq!(ids(&j), ["blind prometheus"]);
        assert_eq!(j.active.values().next().unwrap(), "Prometheus failed to answer on 3 runs in a row");
    }

    #[test]
    fn a_label_that_fails_the_rig_name_pattern_never_becomes_a_subject() {
        let a = answers(vec![(WAITING, Some(vec![s(&[("backend", "Devai VLLM")], 3.0), s(&[("other", "x")], 3.0)]))]);
        assert!(judge(&a).active.is_empty());
    }

    #[test]
    fn answers_know_a_failed_query_from_an_empty_one() {
        let mut a = answers(vec![]);
        assert!(!a.any_failed());
        assert_eq!(a.get(SPEND), Some(&[][..]));
        a.0.insert(SPEND, None);
        assert!(a.any_failed());
        assert_eq!(a.get(SPEND), None);
        assert_eq!(Answers::default().get(SPEND), None);
    }
}
