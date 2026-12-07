//! AoC 2026 day 5, part 1: fancy microwave reachable values.

use rustc_hash::FxHashSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Button {
    Append(u64),
    Mul(u64),
    Div(u64),
    Replace(String, String),
    Oct,
    Bksp,
}

pub fn parse(input: &str) -> Vec<Button> {
    input
        .split_ascii_whitespace()
        .map(|tok| {
            let inner = tok
                .strip_prefix('[')
                .and_then(|t| t.strip_suffix(']'))
                .expect("button token must be bracketed");
            if inner == "oct" {
                Button::Oct
            } else if inner == "bksp" {
                Button::Bksp
            } else if let Some(a) = inner.strip_prefix('*') {
                Button::Mul(a.parse().expect("multiplier"))
            } else if let Some(a) = inner.strip_prefix('/') {
                Button::Div(a.parse().expect("divisor"))
            } else if let Some((a, b)) = inner.split_once("->") {
                Button::Replace(a.to_string(), b.to_string())
            } else {
                Button::Append(inner.parse().expect("append digit(s)"))
            }
        })
        .collect()
}

pub fn apply(b: &Button, v: u64) -> u64 {
    match b {
        Button::Append(a) => {
            if v == 0 {
                *a
            } else {
                format!("{v}{a}").parse().expect("append")
            }
        }
        Button::Mul(a) => v * a,
        Button::Div(a) => {
            if *a == 0 { v } else { v / a }
        }
        Button::Replace(a, b) => v
            .to_string()
            .replace(a.as_str(), b)
            .parse()
            .expect("replace"),
        Button::Oct => format!("{v:o}").parse().expect("oct"),
        Button::Bksp => v / 10,
    }
}

pub fn reachable(buttons: &[Button], max_presses: u32) -> FxHashSet<u64> {
    let mut all: FxHashSet<u64> = FxHashSet::default();
    let mut frontier: FxHashSet<u64> = FxHashSet::default();
    all.insert(0);
    frontier.insert(0);
    for _ in 0..max_presses {
        let mut next: FxHashSet<u64> = FxHashSet::default();
        for &v in &frontier {
            for b in buttons {
                next.insert(apply(b, v));
            }
        }
        all.extend(next.iter().copied());
        frontier = next;
    }
    all
}

pub fn solve(input: &str, max_presses: u32) -> u64 {
    let buttons = parse(input);
    reachable(&buttons, max_presses).iter().sum()
}

/// Part 2: like `apply`, but a result with more than `max_digits` decimal
/// digits is a no-op — the value is left unchanged.
pub fn apply_bounded(b: &Button, v: u64, max_digits: u32) -> u64 {
    let cap = 10u64.pow(max_digits) - 1;
    let raw: Option<u64> = match b {
        Button::Append(a) => {
            if v == 0 { Some(*a) } else { format!("{v}{a}").parse().ok() }
        }
        Button::Mul(a) => v.checked_mul(*a),
        Button::Div(a) => Some(if *a == 0 { v } else { v / a }),
        Button::Replace(a, b) => v.to_string().replace(a.as_str(), b).parse().ok(),
        Button::Oct => format!("{v:o}").parse().ok(),
        Button::Bksp => Some(v / 10),
    };
    match raw {
        Some(n) if n <= cap => n,
        _ => v,
    }
}

/// Part 2: fixpoint closure of every value reachable from 0 under at most
/// `max_digits` displayed digits, in any number of button presses.
pub fn reachable_bounded(buttons: &[Button], max_digits: u32) -> FxHashSet<u64> {
    let mut visited: FxHashSet<u64> = FxHashSet::default();
    visited.insert(0);
    let mut stack = vec![0];
    while let Some(v) = stack.pop() {
        for b in buttons {
            let next = apply_bounded(b, v, max_digits);
            if visited.insert(next) {
                stack.push(next);
            }
        }
    }
    visited
}

pub fn solve_part2(input: &str, max_digits: u32) -> u64 {
    let buttons = parse(input);
    reachable_bounded(&buttons, max_digits).iter().sum()
}

