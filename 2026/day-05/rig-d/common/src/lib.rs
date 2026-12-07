//! Advent of Code 2026, day 5 — Rhythmic Factory (parts 1 and 2).
//!
//! The fancy microwave is a deterministic state machine over a single screen value. Part 1 asks
//! for every value reachable from `0` by at most `depth` button presses; part 2 drops the press
//! budget and caps the screen at `MAX_DIGITS` digits, turning the question into a reachability
//! closure over the at-most-`10^MAX_DIGITS` screen values.

use regex::Regex;
use rustc_hash::FxHashSet;

/// One microwave button, as parsed from its label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    /// `[A]`: append the digit `A` (replacing a displayed `0`).
    Append { digit: u64 },
    /// `[*A]`: multiply by `A`.
    Mul { factor: u64 },
    /// `[/A]`: divide by `A`, rounding down.
    Div { divisor: u64 },
    /// `[A->B]`: replace every digit `A` in the display with `B`.
    Remap { from: u64, to: u64 },
    /// `[oct]`: show the digits of the octal representation.
    Oct,
    /// `[bksp]`: drop the rightmost digit.
    Backspace,
}

impl Button {
    /// The button's effect on a displayed value.
    pub fn apply(self, value: u64) -> u64 {
        match self {
            // Appending to `0` replaces it; otherwise the digit goes on the right.
            Button::Append { digit } => {
                if value == 0 { digit } else { value.saturating_mul(10).saturating_add(digit) }
            }
            // Saturating so that a part-2 press with an enormous factor still fails the
            // "fits on the screen?" test instead of wrapping around to a small value.
            Button::Mul { factor } => value.saturating_mul(factor),
            Button::Div { divisor } => value / divisor,
            // Rewritten over the decimal digits, simultaneously at every position. The value is
            // in canonical decimal form, so no leading zero can be minted.
            Button::Remap { from, to } => {
                let digits: String = value
                    .to_string()
                    .chars()
                    .map(|c| {
                        if (c as u64) - ('0' as u64) == from {
                            char::from(b'0' + to as u8)
                        } else {
                            c
                        }
                    })
                    .collect();
                digits.parse().unwrap_or(0)
            }
            // The octal digits, re-read as a decimal value.
            Button::Oct => format!("{value:o}").parse().unwrap_or(0),
            // Dropping the last digit of a single-digit value leaves 0, which `u64/10` gives.
            Button::Backspace => value / 10,
        }
    }

    /// A short name for the button kind, used by tests.
    pub fn kind(self) -> &'static str {
        match self {
            Button::Append { .. } => "append",
            Button::Mul { .. } => "mul",
            Button::Div { .. } => "div",
            Button::Remap { .. } => "remap",
            Button::Oct => "oct",
            Button::Backspace => "bksp",
        }
    }
}

/// Parse whitespace-separated button labels such as `[*8] [oct] [0->9] [bksp]`.
pub fn parse(text: &str) -> Vec<Button> {
    static LABELS: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = LABELS.get_or_init(|| {
        Regex::new(r"\[(oct|bksp|\d+->\d+|[*]\d+|[/]\d+|\d)\]").expect("label regex compiles")
    });
    re.captures_iter(text)
        .map(|cap| match &cap[1] {
            "oct" => Button::Oct,
            "bksp" => Button::Backspace,
            label => {
                if let Some((from, to)) = label.split_once("->") {
                    Button::Remap { from: digit(from), to: digit(to) }
                } else {
                    match label.as_bytes()[0] {
                        b'*' => Button::Mul { factor: number(&label[1..]) },
                        b'/' => Button::Div { divisor: number(&label[1..]) },
                        _ => Button::Append { digit: digit(label) },
                    }
                }
            }
        })
        .collect()
}

/// A single decimal digit.
fn digit(text: &str) -> u64 {
    assert!(
        text.len() == 1 && text.as_bytes()[0].is_ascii_digit(),
        "expected one digit, got {text:?}"
    );
    number(text)
}

/// A decimal number as written inside a button label.
fn number(text: &str) -> u64 {
    text.parse()
        .unwrap_or_else(|_| panic!("expected a number, got {text:?}"))
}

/// Every distinct screen value reachable from `0` by at most `depth` presses.
///
/// Layer `i` holds the values reached by sequences of exactly `i` presses; `seen` is their
/// union, so a value produced by several sequences or at several depths is kept once.
pub fn reachable(buttons: &[Button], depth: usize) -> FxHashSet<u64> {
    let mut seen: FxHashSet<u64> = FxHashSet::from_iter([0]);
    let mut frontier: Vec<u64> = vec![0];
    for _ in 0..depth {
        let mut next: FxHashSet<u64> = FxHashSet::default();
        for &value in &frontier {
            for button in buttons {
                let pressed = button.apply(value);
                next.insert(pressed);
                seen.insert(pressed);
            }
        }
        frontier = next.into_iter().collect();
    }
    seen
}

/// Sum of every distinct value reachable from `0` by at most `depth` presses.
pub fn sum_reachable(buttons: &[Button], depth: usize) -> u64 {
    let total: u128 = reachable(buttons, depth).iter().map(|&v| u128::from(v)).sum();
    u64::try_from(total).expect("the sum of the reachable values fits in u64")
}

/// Solve for the button line `text` with a press budget of `depth`.
pub fn solve_with_depth(text: &str, depth: usize) -> u64 {
    sum_reachable(&parse(text), depth)
}

/// Part 1: at most three button presses.
pub fn solve(text: &str) -> u64 {
    solve_with_depth(text, 3)
}

// ---------------------------------------------------------------------------------------------
// Part 2: any number of presses, on a screen that displays at most `MAX_DIGITS` digits.
// ---------------------------------------------------------------------------------------------

/// How many digits part 2's screen displays at most.
pub const MAX_DIGITS: u32 = 4;

/// The largest value a screen of `digits` digits can display, i.e. `10^digits - 1`.
pub fn limit_for_digits(digits: u32) -> u64 {
    10u64.pow(digits) - 1
}

/// The largest value part 2's screen can display.
pub const MAX_DISPLAY: u64 = 9_999;

impl Button {
    /// The button's effect on `value` when the screen cannot display more than `limit`: a press
    /// whose result would not fit does nothing, leaving `value` on the display.
    ///
    /// Computing the ordinary effect and comparing it against the limit covers all six button
    /// kinds with one test, because "needs more digits than the screen has" is exactly
    /// "the result is larger than the largest displayable value".
    pub fn apply_capped(self, value: u64, limit: u64) -> u64 {
        let pressed = self.apply(value);
        if pressed > limit { value } else { pressed }
    }
}

/// Every distinct value reachable from `0` by any number of presses on a screen capped at
/// `limit`, as a reachability closure over the at-most-`limit + 1` screen values.
///
/// The cap makes the transition system finite, so "any number of presses" is the set of nodes
/// reachable from `0` in the graph `v -> apply_capped(b, v)`: a worklist that visits every value
/// once, with the blocked presses self-loops that the visited set absorbs.
pub fn reachable_within(buttons: &[Button], limit: u64) -> FxHashSet<u64> {
    let mut seen: FxHashSet<u64> = FxHashSet::from_iter([0]);
    let mut worklist: Vec<u64> = vec![0];
    while let Some(value) = worklist.pop() {
        for button in buttons {
            let pressed = button.apply_capped(value, limit);
            if seen.insert(pressed) {
                worklist.push(pressed);
            }
        }
    }
    seen
}

/// Sum of every distinct value reachable by any number of presses on a screen capped at `limit`.
pub fn sum_reachable_within(buttons: &[Button], limit: u64) -> u64 {
    let total: u128 = reachable_within(buttons, limit).iter().map(|&v| u128::from(v)).sum();
    u64::try_from(total).expect("the sum of the reachable values fits in u64")
}

/// Solve for the button line `text` with unlimited presses on a screen capped at `limit`.
pub fn solve_unbounded_with_limit(text: &str, limit: u64) -> u64 {
    sum_reachable_within(&parse(text), limit)
}

/// Part 2: any number of presses on the four-digit screen.
pub fn solve_unbounded(text: &str) -> u64 {
    solve_unbounded_with_limit(text, MAX_DISPLAY)
}

/// The real puzzle input, duplicated so the tests are self-contained.


