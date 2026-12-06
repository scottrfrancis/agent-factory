//! `alarms`: the helper on hasami that raises alarms on spend and on run time
//! (docs/plan.md#control-tower, B-53).
//!
//! Every five minutes a systemd timer runs it once. It asks mini's Prometheus a fixed set of
//! questions, judges the rules in `config/alarms.toml` over the answers, and posts each alarm's
//! raise and clear to `#factory-talk`. The alarms follow IEC 62682 and EEMUA 191: each has a
//! condition, a threshold, a priority and the response it asks of Scott.
//!
//! - [`alarm`]: the alarms, their priorities and responses, and their messages.
//! - [`config`]: the thresholds.
//! - [`prom`]: the queries and the reading of Prometheus's answers.
//! - [`rules`]: the rules, pure functions from the answers to the alarms that hold.
//! - [`lifecycle`]: each alarm's state between runs, and the posts due.
//! - [`program`]: one run, wired to `curl`, `openclaw` and the files.

pub mod alarm;
pub mod config;
pub mod lifecycle;
pub mod program;
pub mod prom;
pub mod rules;
