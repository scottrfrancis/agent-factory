//! Each alarm's lifecycle, kept in `~/af/state/alarms.json` (the State pattern, with the states
//! as data). An alarm is normal until its condition holds. It then becomes active and posts its
//! raise once; a `high` one posts again each time the repeat interval passes from its last post.
//! When its condition no longer holds it posts its clear and returns to normal. An alarm the
//! run could not judge, because a query failed, stays as it was. A post that fails leaves the
//! state as it was, so the next run tries it again.

use std::collections::BTreeMap;

use factory_core::thread::is_rig_name;
use serde_json::{Value, json};

use crate::alarm::{Alarm, Priority, def};
use crate::rules::Judged;

/// An active alarm: when it raised, and when it last posted, `None` until a post goes out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    pub since: u64,
    pub posted: Option<u64>,
}

/// The helper's state between runs.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    /// Runs in a row on which a query failed.
    pub failed_runs: u32,
    pub alarms: BTreeMap<Alarm, Entry>,
}

/// What a post announces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Raise,
    Repeat,
    Clear,
}

/// One message due to `#factory-talk`.
#[derive(Debug, Clone, PartialEq)]
pub struct Post {
    pub alarm: Alarm,
    pub kind: Kind,
    pub text: String,
}

impl State {
    /// Reads the state file's text. An entry whose alarm is unknown or whose subject fails the
    /// rig-name pattern is dropped; text that is not the state's JSON is `None`.
    pub fn from_json(text: &str) -> Option<State> {
        let v: Value = serde_json::from_str(text).ok()?;
        let failed_runs = u32::try_from(v.get("failed_runs")?.as_u64()?).ok()?;
        let mut alarms = BTreeMap::new();
        for e in v.get("alarms")?.as_array()? {
            let (Some(d), Some(subject), Some(since)) = (
                e["alarm"].as_str().and_then(def),
                e["subject"].as_str().filter(|s| is_rig_name(s)),
                e["since"].as_u64(),
            ) else {
                continue;
            };
            alarms.insert(Alarm::new(d, subject), Entry { since, posted: e["posted"].as_u64() });
        }
        Some(State { failed_runs, alarms })
    }

    /// The state file's text.
    pub fn to_json(&self) -> String {
        let alarms: Vec<Value> = self
            .alarms
            .iter()
            .map(|(a, e)| json!({"alarm": a.def.id, "subject": a.subject, "since": e.since, "posted": e.posted}))
            .collect();
        let mut s = json!({"failed_runs": self.failed_runs, "alarms": alarms}).to_string();
        s.push('\n');
        s
    }

    /// Counts the run in the failed runs in a row, or ends the count.
    pub fn count_run(&mut self, failed: bool) {
        self.failed_runs = if failed { self.failed_runs.saturating_add(1) } else { 0 };
    }

    /// Folds a run's judgement in and returns the posts due, at `now`, with `repeat` seconds
    /// between the posts of a `high` alarm that holds. A new alarm becomes active unless an
    /// alarm it yields to holds on the same subject; an active one whose condition went, and
    /// that the run could judge, posts its clear, or leaves at once if it never posted.
    pub fn step(&mut self, judged: &Judged, now: u64, repeat: u64) -> Vec<Post> {
        let mut posts = Vec::new();
        for (alarm, detail) in &judged.active {
            let raise = Post { alarm: alarm.clone(), kind: Kind::Raise, text: alarm.raise_text(detail) };
            match self.alarms.get(alarm) {
                None => {
                    let yields =
                        alarm.def.yields_to.iter().any(|id| def(id).is_some_and(|d| judged.active.contains_key(&Alarm::new(d, &alarm.subject))));
                    if !yields {
                        self.alarms.insert(alarm.clone(), Entry { since: now, posted: None });
                        posts.push(raise);
                    }
                }
                Some(Entry { posted: None, .. }) => posts.push(raise),
                Some(Entry { posted: Some(t), .. }) => {
                    if alarm.def.priority == Priority::High && now >= t.saturating_add(repeat) {
                        posts.push(Post { alarm: alarm.clone(), kind: Kind::Repeat, text: alarm.repeat_text(detail) });
                    }
                }
            }
        }
        let gone: Vec<Alarm> =
            self.alarms.keys().filter(|a| !judged.active.contains_key(*a) && !judged.is_unknown(a)).cloned().collect();
        for a in gone {
            if self.alarms.get(&a).is_some_and(|e| e.posted.is_some()) {
                posts.push(Post { text: a.clear_text(), alarm: a, kind: Kind::Clear });
            } else {
                self.alarms.remove(&a);
            }
        }
        posts
    }

    /// Records a post that went out at `now`: a raise or a repeat as the alarm's last post, a
    /// clear by returning the alarm to normal.
    pub fn sent(&mut self, post: &Post, now: u64) {
        match post.kind {
            Kind::Raise | Kind::Repeat => {
                if let Some(e) = self.alarms.get_mut(&post.alarm) {
                    e.posted = Some(now);
                }
            }
            Kind::Clear => {
                self.alarms.remove(&post.alarm);
            }
        }
    }

    /// The active alarms as the labels of `af_alarm_active`: alarm, subject and priority.
    pub fn exported(&self) -> Vec<[(&'static str, String); 3]> {
        self.alarms
            .keys()
            .map(|a| {
                [
                    ("alarm", a.def.id.to_string()),
                    ("subject", a.subject.clone()),
                    ("priority", a.def.priority.word().to_string()),
                ]
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alarm::{BLIND, BUDGET_CRITICAL, BUDGET_SPENT, BUDGET_WARNING, LINE_STOPPED, PROJECTION, SLOW_RUN};

    const T0: u64 = 1_796_558_400;
    const H12: u64 = 12 * 3600;

    fn judged(active: &[(&'static crate::alarm::Def, &str)]) -> Judged {
        Judged { active: active.iter().map(|(d, s)| (Alarm::new(d, s), format!("{} holds", d.id))).collect(), unknown: vec![] }
    }

    fn kinds(posts: &[Post]) -> Vec<(Kind, String)> {
        posts.iter().map(|p| (p.kind, format!("{} {}", p.alarm.def.id, p.alarm.subject))).collect()
    }

    fn none() -> Vec<(Kind, String)> {
        Vec::new()
    }

    /// Steps and sends every post.
    fn run(s: &mut State, j: &Judged, now: u64) -> Vec<(Kind, String)> {
        let posts = s.step(j, now, H12);
        for p in &posts {
            s.sent(p, now);
        }
        kinds(&posts)
    }

    #[test]
    fn an_alarm_raises_once_holds_quietly_and_clears_once() {
        let mut s = State::default();
        let on = judged(&[(&SLOW_RUN, "rig-a")]);
        assert_eq!(run(&mut s, &on, T0), [(Kind::Raise, "slow-run rig-a".to_string())]);
        assert_eq!(s.alarms[&Alarm::new(&SLOW_RUN, "rig-a")], Entry { since: T0, posted: Some(T0) });
        assert_eq!(run(&mut s, &on, T0 + 3 * H12), none());
        assert_eq!(run(&mut s, &judged(&[]), T0 + 4 * H12), [(Kind::Clear, "slow-run rig-a".to_string())]);
        assert!(s.alarms.is_empty());
        assert_eq!(run(&mut s, &judged(&[]), T0 + 5 * H12), none());
    }

    #[test]
    fn a_high_alarm_repeats_when_the_interval_has_passed_since_its_last_post() {
        let mut s = State::default();
        let on = judged(&[(&BLIND, "prometheus")]);
        run(&mut s, &on, T0);
        assert_eq!(run(&mut s, &on, T0 + H12 - 1), none());
        let posts = s.step(&on, T0 + H12, H12);
        assert_eq!(kinds(&posts), [(Kind::Repeat, "blind prometheus".to_string())]);
        assert_eq!(posts[0].text, Alarm::new(&BLIND, "prometheus").repeat_text("blind holds"));
        s.sent(&posts[0], T0 + H12);
        assert_eq!(s.alarms[&Alarm::new(&BLIND, "prometheus")], Entry { since: T0, posted: Some(T0 + H12) });
        assert_eq!(run(&mut s, &on, T0 + 2 * H12 - 1), none());
    }

    #[test]
    fn a_post_that_failed_is_tried_again_on_the_next_run() {
        let mut s = State::default();
        let on = judged(&[(&SLOW_RUN, "rig-a")]);
        let posts = s.step(&on, T0, H12);
        assert_eq!(posts[0].text, Alarm::new(&SLOW_RUN, "rig-a").raise_text("slow-run holds"));
        // Not sent.
        assert_eq!(s.alarms[&Alarm::new(&SLOW_RUN, "rig-a")], Entry { since: T0, posted: None });
        assert_eq!(run(&mut s, &on, T0 + 300), [(Kind::Raise, "slow-run rig-a".to_string())]);
        let posts = s.step(&judged(&[]), T0 + 600, H12);
        assert_eq!(posts[0].text, "slow-run rig-a cleared: the condition no longer holds.");
        assert_eq!(s.alarms.len(), 1, "the clear has not gone out");
        assert_eq!(run(&mut s, &judged(&[]), T0 + 900), [(Kind::Clear, "slow-run rig-a".to_string())]);
        assert!(s.alarms.is_empty());
    }

    #[test]
    fn an_alarm_that_never_posted_leaves_without_a_clear() {
        let mut s = State::default();
        s.step(&judged(&[(&SLOW_RUN, "rig-a")]), T0, H12);
        assert_eq!(run(&mut s, &judged(&[]), T0 + 300), none());
        assert!(s.alarms.is_empty());
    }

    #[test]
    fn a_new_budget_alarm_yields_to_a_higher_one_on_the_same_key_but_one_already_raised_stays() {
        let mut s = State::default();
        let critical = judged(&[(&BUDGET_WARNING, "rig-a"), (&BUDGET_CRITICAL, "rig-a"), (&PROJECTION, "rig-a"), (&BUDGET_WARNING, "rig-b")]);
        assert_eq!(run(&mut s, &critical, T0), [(Kind::Raise, "budget-critical rig-a".to_string()), (Kind::Raise, "budget-warning rig-b".to_string())]);
        let mut s = State::default();
        run(&mut s, &judged(&[(&BUDGET_WARNING, "rig-a"), (&PROJECTION, "rig-a")]), T0);
        let spent = judged(&[(&BUDGET_WARNING, "rig-a"), (&BUDGET_CRITICAL, "rig-a"), (&BUDGET_SPENT, "rig-a"), (&PROJECTION, "rig-a")]);
        assert_eq!(run(&mut s, &spent, T0 + 300), [(Kind::Raise, "budget-spent rig-a".to_string())]);
        assert_eq!(s.alarms.len(), 3, "the warning and the projection stay: {:?}", s.alarms.keys().collect::<Vec<_>>());
    }

    #[test]
    fn an_alarm_out_of_sight_neither_clears_nor_repeats() {
        let mut s = State::default();
        run(&mut s, &judged(&[(&LINE_STOPPED, "dev"), (&LINE_STOPPED, "hasami")]), T0);
        let blind_dev = Judged { active: BTreeMap::new(), unknown: vec![("line-stopped", Some("dev"))] };
        assert_eq!(run(&mut s, &blind_dev, T0 + 2 * H12), [(Kind::Clear, "line-stopped hasami".to_string())]);
        assert_eq!(s.alarms.keys().map(|a| a.subject.as_str()).collect::<Vec<_>>(), ["dev"]);
    }

    #[test]
    fn the_failed_runs_count_in_a_row() {
        let mut s = State::default();
        s.count_run(true);
        s.count_run(true);
        assert_eq!(s.failed_runs, 2);
        s.count_run(false);
        assert_eq!(s.failed_runs, 0);
        s.failed_runs = u32::MAX;
        s.count_run(true);
        assert_eq!(s.failed_runs, u32::MAX);
    }

    #[test]
    fn the_state_reads_back_as_written_and_drops_what_fails_its_patterns() {
        let mut s = State { failed_runs: 2, alarms: BTreeMap::new() };
        s.alarms.insert(Alarm::new(&BUDGET_CRITICAL, "rig-a"), Entry { since: T0, posted: Some(T0 + 1) });
        s.alarms.insert(Alarm::new(&SLOW_RUN, "rig-b"), Entry { since: T0, posted: None });
        assert_eq!(State::from_json(&s.to_json()), Some(s.clone()));
        let text = r#"{"failed_runs":0,"alarms":[
            {"alarm":"made-up","subject":"rig-a","since":1},
            {"alarm":"blind","subject":"Rig A","since":1},
            {"alarm":"blind","subject":"prometheus"},
            {"alarm":"blind","subject":"prometheus","since":5,"posted":6}]}"#;
        let read = State::from_json(text).unwrap();
        assert_eq!(read.alarms.len(), 1);
        assert_eq!(read.alarms[&Alarm::new(&BLIND, "prometheus")], Entry { since: 5, posted: Some(6) });
        for bad in ["", "[]", r#"{"alarms":[]}"#, r#"{"failed_runs":1}"#, r#"{"failed_runs":-1,"alarms":[]}"#] {
            assert_eq!(State::from_json(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_active_alarms_are_exported_with_their_priority() {
        let mut s = State::default();
        run(&mut s, &judged(&[(&BUDGET_WARNING, "rig-a"), (&BLIND, "prometheus")]), T0);
        let e = s.exported();
        assert_eq!(e.len(), 2);
        assert_eq!(e[0], [("alarm", "blind".to_string()), ("subject", "prometheus".to_string()), ("priority", "high".to_string())]);
        assert_eq!(e[1][2], ("priority", "low".to_string()));
    }
}
