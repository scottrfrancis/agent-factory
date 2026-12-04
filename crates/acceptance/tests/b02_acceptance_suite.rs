//! Acceptance tests for B-02: the acceptance suite, its runner and the
//! feedback bounds (docs/plan.md#acceptance-suite). Standard library only.
//! Unix only, since the tested binaries are shell scripts.
//!
//! The spec names no Rust items, so these tests fix the public API of the
//! `acceptance` crate:
//!
//! * `acceptance::Suite::load(part_dir: &Path) -> Result<Suite, E>` loads one
//!   part's directory: pairs `NN.input` / `NN.expected` plus `bounds.toml`.
//!   `E` implements `Debug`. A `.input` without its `.expected` (or the
//!   reverse), or a missing `bounds.toml`, is an error. Pub fields:
//!   `cases: Vec<Case>` sorted by name, where `Case` has pub `name: String`
//!   (the `NN` stem), `input: String`, `expected: String`; and
//!   `bounds: Bounds`.
//! * `acceptance::Bounds`, which derives `Debug`, `Default`, `PartialEq`:
//!   - `Bounds::parse(toml: &str) -> Result<Bounds, E>` and
//!     `render(&self) -> String` (TOML that `parse` reads back to an equal
//!     value). The TOML keys are string arrays `too_high`, `too_low` and
//!     `wrong`, each optional; unknown keys are rejected.
//!   - `record(&mut self, r: Rejection, answer: &str)` adds an answer AoC
//!     rejected. `acceptance::Rejection` is an enum with unit variants
//!     `TooHigh`, `TooLow`, `Wrong`.
//!   - `check(&self, answer: &str) -> Result<(), E>`: a numeric answer must be
//!     strictly below every too-high answer, strictly above every too-low
//!     answer and different from every rejected answer of any kind. A
//!     non-numeric answer gets only the last check.
//!   - `low(&self) -> Option<i64>` and `high(&self) -> Option<i64>`: the
//!     largest too-low answer and the smallest too-high answer (both
//!     exclusive limits of the range still possible).

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use acceptance::{Bounds, Rejection, Suite};

static N: AtomicU32 = AtomicU32::new(0);

fn tmp() -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "b02-acceptance-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    fs::create_dir_all(&d).unwrap();
    d
}

fn make_suite(pairs: &[(&str, &str, &str)], bounds: &str) -> PathBuf {
    let d = tmp();
    for (n, i, e) in pairs {
        fs::write(d.join(format!("{n}.input")), i).unwrap();
        fs::write(d.join(format!("{n}.expected")), e).unwrap();
    }
    fs::write(d.join("bounds.toml"), bounds).unwrap();
    d
}

// ---------- suite layout ----------

#[test]
fn suite_loads_pairs_in_name_order_with_bounds() {
    let d = make_suite(
        &[("02", "b in\n", "b out\n"), ("01", "a in\n", "a out\n")],
        "too_high = [\"100\"]\n",
    );
    let s = Suite::load(&d).unwrap();
    let names: Vec<&str> = s.cases.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["01", "02"]);
    assert_eq!(s.cases[0].input, "a in\n");
    assert_eq!(s.cases[0].expected, "a out\n");
    assert_eq!(s.cases[1].input, "b in\n");
    assert_eq!(s.bounds.high(), Some(100));
    assert_eq!(s.bounds.low(), None);
}

#[test]
fn suite_with_an_unpaired_file_is_rejected() {
    let d = make_suite(&[("01", "x", "y")], "");
    fs::write(d.join("02.input"), "orphan").unwrap();
    assert!(Suite::load(&d).is_err());
    let d = make_suite(&[("01", "x", "y")], "");
    fs::write(d.join("03.expected"), "orphan").unwrap();
    assert!(Suite::load(&d).is_err());
}

#[test]
fn suite_without_bounds_file_is_rejected() {
    let d = make_suite(&[("01", "x", "y")], "");
    fs::remove_file(d.join("bounds.toml")).unwrap();
    assert!(Suite::load(&d).is_err());
}

// ---------- bounds ----------

fn rec(b: &mut Bounds, r: Rejection, a: &str) {
    b.record(r, a);
}

#[test]
fn empty_bounds_accept_any_answer() {
    let b = Bounds::default();
    assert!(b.check("0").is_ok());
    assert!(b.check("-5").is_ok());
    assert!(b.check("123456789").is_ok());
    assert_eq!(b.low(), None);
    assert_eq!(b.high(), None);
}

#[test]
fn too_high_too_low_too_low_too_high_narrows_the_range() {
    let mut b = Bounds::default();
    rec(&mut b, Rejection::TooHigh, "1000");
    assert_eq!((b.low(), b.high()), (None, Some(1000)));
    assert!(b.check("999").is_ok());
    assert!(b.check("1000").is_err());
    assert!(b.check("1001").is_err());

    rec(&mut b, Rejection::TooLow, "10");
    assert_eq!((b.low(), b.high()), (Some(10), Some(1000)));
    assert!(b.check("10").is_err());
    assert!(b.check("11").is_ok());

    rec(&mut b, Rejection::TooLow, "50");
    assert_eq!((b.low(), b.high()), (Some(50), Some(1000)));
    assert!(b.check("49").is_err());
    assert!(b.check("11").is_err());
    assert!(b.check("51").is_ok());

    rec(&mut b, Rejection::TooHigh, "500");
    assert_eq!((b.low(), b.high()), (Some(50), Some(500)));
    assert!(b.check("500").is_err());
    assert!(b.check("999").is_err());
    assert!(b.check("50").is_err());
    assert!(b.check("51").is_ok());
    assert!(b.check("499").is_ok());
}

#[test]
fn a_looser_rejection_does_not_widen_the_range() {
    let mut b = Bounds::default();
    rec(&mut b, Rejection::TooHigh, "500");
    rec(&mut b, Rejection::TooHigh, "900");
    rec(&mut b, Rejection::TooLow, "50");
    rec(&mut b, Rejection::TooLow, "20");
    assert_eq!((b.low(), b.high()), (Some(50), Some(500)));
}

#[test]
fn a_wrong_answer_is_excluded_but_does_not_move_the_range() {
    let mut b = Bounds::default();
    rec(&mut b, Rejection::TooLow, "10");
    rec(&mut b, Rejection::TooHigh, "100");
    rec(&mut b, Rejection::Wrong, "42");
    assert_eq!((b.low(), b.high()), (Some(10), Some(100)));
    assert!(b.check("42").is_err());
    assert!(b.check("41").is_ok());
    assert!(b.check("43").is_ok());
}

#[test]
fn non_numeric_answer_only_has_to_differ_from_rejected_answers() {
    let mut b = Bounds::default();
    rec(&mut b, Rejection::TooLow, "10");
    rec(&mut b, Rejection::TooHigh, "100");
    rec(&mut b, Rejection::Wrong, "ABCD");
    assert!(b.check("EFGH").is_ok());
    assert!(b.check("1,2,3").is_ok());
    assert!(b.check("ABCD").is_err());
    rec(&mut b, Rejection::Wrong, "EFGH");
    assert!(b.check("EFGH").is_err());
    assert!(b.check("IJKL").is_ok());
}

#[test]
fn non_numeric_rejection_does_not_break_the_numeric_range() {
    let mut b = Bounds::default();
    rec(&mut b, Rejection::Wrong, "XYZ");
    rec(&mut b, Rejection::TooHigh, "20");
    assert_eq!(b.high(), Some(20));
    assert!(b.check("19").is_ok());
    assert!(b.check("XYZ").is_err());
}

#[test]
fn bounds_round_trip_through_toml() {
    let mut b = Bounds::default();
    rec(&mut b, Rejection::TooHigh, "1000");
    rec(&mut b, Rejection::TooLow, "50");
    rec(&mut b, Rejection::Wrong, "77");
    rec(&mut b, Rejection::Wrong, "ABCD");
    let text = b.render();
    let back = Bounds::parse(&text).expect("rendered bounds parse");
    assert_eq!(back, b);
    assert_eq!(back.low(), Some(50));
    assert!(back.check("77").is_err());
    assert!(back.check("ABCD").is_err());
}

#[test]
fn bounds_parse_the_documented_keys_and_reject_unknown_ones() {
    let b = Bounds::parse(
        "too_high = [\"90\", \"70\"]\ntoo_low = [\"5\", \"9\"]\nwrong = [\"33\"]\n",
    )
    .unwrap();
    assert_eq!((b.low(), b.high()), (Some(9), Some(70)));
    assert!(b.check("33").is_err());
    assert!(b.check("34").is_ok());
    assert!(Bounds::parse("").is_ok());
    assert!(Bounds::parse("too_big = [\"1\"]\n").is_err());
}

#[test]
fn suite_bounds_check_the_real_answer() {
    let d = make_suite(
        &[("01", "1", "1")],
        "too_high = [\"100\"]\ntoo_low = [\"10\"]\nwrong = [\"50\"]\n",
    );
    let s = Suite::load(&d).unwrap();
    assert!(s.bounds.check("51").is_ok());
    assert!(s.bounds.check("50").is_err());
    assert!(s.bounds.check("100").is_err());
    assert!(s.bounds.check("10").is_err());
}
