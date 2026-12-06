//! Acceptance tests for B-57, `factory-core` side (docs/plan.md#control-tower): the controller's
//! label ends with ` · as of HH:MM`, the time of the write in Pacific time. Standard library and
//! `factory-core`. The pattern is in `b57_controller_pattern.rs`.
//!
//! API fixed by these tests: `floor::floor_label_controller_at(item: Option<&str>, rerun: u32,
//! now: u64) -> String`, `now` in Unix seconds, builds `Controller · dev · idle · as of HH:MM`,
//! `Controller · dev · {item} · as of HH:MM` or `Controller · dev · {item}, rerun {n} · as of
//! HH:MM`, HH:MM in `America/Los_Angeles`, two digits each, 24 hours. `floor_label_controller`
//! keeps its signature.

use factory_core::floor::floor_label_controller_at;

/// 2027-01-15 21:25 UTC, which is 13:25 in Pacific standard time.
const WINTER: u64 = 1_800_048_300;
/// 2027-07-15 20:07 UTC, which is 13:07 in Pacific daylight time.
const SUMMER: u64 = 1_815_682_020;

#[test]
fn the_idle_label_ends_with_the_time_of_the_write() {
    assert_eq!(floor_label_controller_at(None, 0, WINTER), "Controller · dev · idle · as of 13:25");
}

#[test]
fn the_working_label_ends_with_the_time_of_the_write() {
    assert_eq!(floor_label_controller_at(Some("B-57"), 0, WINTER), "Controller · dev · B-57 · as of 13:25");
}

#[test]
fn the_rerun_label_ends_with_the_time_of_the_write() {
    assert_eq!(floor_label_controller_at(Some("day-07-part-1"), 2, SUMMER), "Controller · dev · day-07-part-1, rerun 2 · as of 13:07");
}
