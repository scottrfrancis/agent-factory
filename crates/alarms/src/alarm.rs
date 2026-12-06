//! The alarms (docs/plan.md#control-tower, B-53): each one's id, priority and the response it
//! asks of Scott, and the messages that announce it. Following IEC 62682, an alarm without a
//! response is not an alarm, so every definition holds one.
//!
//! A message is built only from a fixed template, an alarm's id, a subject that passed the
//! rig-name pattern and numbers, so no free text from Prometheus reaches Slack.

use std::cmp::Ordering;

/// How soon an alarm asks for Scott: `High` for action at his next sitting, posting again
/// while it holds, and `Low` for review, posting once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Priority {
    Low,
    High,
}

impl Priority {
    /// The word of the `priority` label.
    pub fn word(self) -> &'static str {
        match self {
            Priority::Low => "low",
            Priority::High => "high",
        }
    }

    /// The tag a raise message starts with.
    pub fn tag(self) -> &'static str {
        match self {
            Priority::Low => "[LOW]",
            Priority::High => "[HIGH]",
        }
    }
}

/// One alarm's definition.
#[derive(Debug, PartialEq, Eq)]
pub struct Def {
    pub id: &'static str,
    pub priority: Priority,
    /// What the raise asks of Scott, after `Response:`.
    pub response: &'static str,
    /// The alarms that hold back this one's raise while they hold on the same subject: a key at
    /// 80% raises the critical budget alarm and not the warning too. One already raised stays
    /// until its own condition goes.
    pub yields_to: &'static [&'static str],
}

const TOP_UP: &str = "top up the key, or accept that its seats sit out while the other lines carry on";

pub const BUDGET_WARNING: Def = Def {
    id: "budget-warning",
    priority: Priority::Low,
    response: TOP_UP,
    yields_to: &["budget-critical", "budget-spent"],
};
pub const BUDGET_CRITICAL: Def =
    Def { id: "budget-critical", priority: Priority::High, response: TOP_UP, yields_to: &["budget-spent"] };
pub const BUDGET_SPENT: Def = Def { id: "budget-spent", priority: Priority::High, response: TOP_UP, yields_to: &[] };
pub const PROJECTION: Def = Def {
    id: "projection",
    priority: Priority::Low,
    response: "review the key's budget, and top it up or accept that its seats will sit out once it is spent",
    yields_to: &["budget-critical", "budget-spent"],
};
pub const OUTSIDE_PURPOSE: Def =
    Def { id: "outside-purpose", priority: Priority::High, response: "find what is using the key", yields_to: &[] };
pub const SLOW_RUN: Def = Def {
    id: "slow-run",
    priority: Priority::Low,
    response: "review the run, and let it finish or stop its container",
    yields_to: &[],
};
pub const BACKEND_WAITING: Def = Def {
    id: "backend-waiting",
    priority: Priority::Low,
    response: "review the backend, and check that it is up and serving its model",
    yields_to: &[],
};
pub const LINE_STOPPED: Def = Def {
    id: "line-stopped",
    priority: Priority::High,
    response: "read the reason in STOP, then remove the file or leave it",
    yields_to: &[],
};
pub const NO_ANSWER: Def = Def {
    id: "no-answer",
    priority: Priority::High,
    response: "find where the part stopped: its issue thread, the controller's log and the gate's log",
    yields_to: &[],
};
pub const BLIND: Def = Def {
    id: "blind",
    priority: Priority::High,
    response: "alarms blind: check Prometheus on mini and PROMETHEUS_URL in hasami's env file, since no rule over \
               Prometheus is judged until it answers",
    yields_to: &[],
};

/// Every alarm, in the order of `factory_core::status::ALARMS`.
pub const DEFS: [&Def; 10] = [
    &BUDGET_WARNING,
    &BUDGET_CRITICAL,
    &BUDGET_SPENT,
    &PROJECTION,
    &OUTSIDE_PURPOSE,
    &SLOW_RUN,
    &BACKEND_WAITING,
    &LINE_STOPPED,
    &NO_ANSWER,
    &BLIND,
];

/// The definition of the alarm `id`.
pub fn def(id: &str) -> Option<&'static Def> {
    DEFS.into_iter().find(|d| d.id == id)
}

/// One alarm on one subject: a key, a rig, a backend, a host, a part's item or `prometheus`.
#[derive(Debug, Clone)]
pub struct Alarm {
    pub def: &'static Def,
    pub subject: String,
}

impl Alarm {
    pub fn new(def: &'static Def, subject: &str) -> Alarm {
        Alarm { def, subject: subject.to_string() }
    }

    fn key(&self) -> (&str, &str) {
        (self.def.id, &self.subject)
    }

    /// The raise message: the priority, the id, the subject, what holds and the response.
    pub fn raise_text(&self, detail: &str) -> String {
        format!("{} {} {}: {detail}. Response: {}.", self.def.priority.tag(), self.def.id, self.subject, self.def.response)
    }

    /// The message of a `high` alarm that still holds when its repeat falls due.
    pub fn repeat_text(&self, detail: &str) -> String {
        format!(
            "{} {} {}: still active. {detail}. Response: {}.",
            self.def.priority.tag(),
            self.def.id,
            self.subject,
            self.def.response
        )
    }

    /// The clear message.
    pub fn clear_text(&self) -> String {
        format!("{} {} cleared: the condition no longer holds.", self.def.id, self.subject)
    }
}

impl PartialEq for Alarm {
    fn eq(&self, other: &Self) -> bool {
        self.key() == other.key()
    }
}

impl Eq for Alarm {}

impl PartialOrd for Alarm {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Alarm {
    fn cmp(&self, other: &Self) -> Ordering {
        self.key().cmp(&other.key())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_definitions_are_the_writers_alarms_each_with_a_response() {
        let ids: Vec<&str> = DEFS.iter().map(|d| d.id).collect();
        assert_eq!(ids, factory_core::status::ALARMS);
        for d in DEFS {
            assert!(!d.response.is_empty(), "{}", d.id);
            assert!(d.yields_to.iter().all(|y| def(y).is_some()), "{}", d.id);
        }
    }

    #[test]
    fn an_alarm_is_found_by_its_id() {
        assert_eq!(def("slow-run"), Some(&SLOW_RUN));
        assert_eq!(def("blind"), Some(&BLIND));
        assert_eq!(def("made-up"), None);
    }

    #[test]
    fn the_priorities_have_their_words_and_tags() {
        assert_eq!((Priority::Low.word(), Priority::Low.tag()), ("low", "[LOW]"));
        assert_eq!((Priority::High.word(), Priority::High.tag()), ("high", "[HIGH]"));
    }

    #[test]
    fn the_messages_follow_their_templates() {
        let a = Alarm::new(&BUDGET_CRITICAL, "rig-a");
        assert_eq!(
            a.raise_text("rig-a has spent $8.00 of its $10.00 budget (80%)"),
            "[HIGH] budget-critical rig-a: rig-a has spent $8.00 of its $10.00 budget (80%). Response: top up the key, \
             or accept that its seats sit out while the other lines carry on."
        );
        assert_eq!(
            a.repeat_text("x"),
            "[HIGH] budget-critical rig-a: still active. x. Response: top up the key, or accept that its seats sit out \
             while the other lines carry on."
        );
        assert_eq!(a.clear_text(), "budget-critical rig-a cleared: the condition no longer holds.");
    }

    #[test]
    fn no_response_names_another_alarm_or_says_cleared() {
        for d in DEFS {
            for other in DEFS.iter().filter(|o| o.id != d.id) {
                assert!(!d.response.contains(other.id), "{} names {}", d.id, other.id);
            }
            assert!(!d.response.contains("cleared"), "{}", d.id);
        }
    }

    #[test]
    fn alarms_compare_by_id_and_then_subject() {
        let (a, b, c) = (Alarm::new(&BLIND, "x"), Alarm::new(&BUDGET_SPENT, "z"), Alarm::new(&BLIND, "y"));
        assert!(a < b && a < c && c < b);
        assert_eq!(a, Alarm::new(&BLIND, "x"));
        assert_ne!(a, c);
        assert_eq!(a.partial_cmp(&c), Some(Ordering::Less));
    }
}
