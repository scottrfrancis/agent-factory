//! Acceptance tests for B-57, the label pattern (docs/plan.md#control-tower): the controller's
//! label may end with ` · as of HH:MM`, a 24-hour time with two digits each, and a malformed time
//! fails. Uses only `factory_core::floor::is_station_label`, which exists.

use factory_core::floor::is_station_label;

#[test]
fn the_pattern_accepts_the_ending_on_each_label() {
    for l in [
        "Controller · dev · idle · as of 12:58",
        "Controller · dev · idle · as of 00:00",
        "Controller · dev · idle · as of 23:59",
        "Controller · dev · B-57 · as of 09:05",
        "Controller · dev · B-57, rerun 2 · as of 13:25",
    ] {
        assert!(is_station_label("controller", l), "{l}");
    }
}

#[test]
fn the_pattern_rejects_a_malformed_time() {
    for l in [
        "Controller · dev · idle · as of 25:61",
        "Controller · dev · idle · as of 9:5",
        "Controller · dev · idle · as of 9:05",
        "Controller · dev · idle · as of 09:5",
        "Controller · dev · idle · as of 24:00",
        "Controller · dev · idle · as of 12:60",
        "Controller · dev · idle · as of noon",
        "Controller · dev · idle · as of",
        "Controller · dev · B-57 · as of 25:61",
        "Controller · dev · B-57, rerun 2 · as of 12:5",
        "Controller · dev · idle · as of 12:58 pm",
    ] {
        assert!(!is_station_label("controller", l), "{l}");
    }
}
