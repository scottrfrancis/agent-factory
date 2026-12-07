//! Day 5: Rhythmic Factory — fancy microwave simulation.
//!
//! The screen is a single non-negative integer; each button is a pure function of that value,
//! so "values reachable in at most N presses" is the ball of radius N around `0` in the graph
//! whose nodes are screen values and whose edges are the buttons (part 1).
//!
//! Part 2 bounds the screen to four digits — a press that would need more digits does nothing —
//! which caps the graph at `10^4` nodes, so "values reachable by any number of presses" is the
//! reachability closure of `0`, computed by a worklist fixpoint over `0..=9999`.

use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Button {
    /// `[A]`: append the digit string A (replacing a displayed 0).
    Append(String),
    /// `[*A]`: multiply by A.
    Mul(u64),
    /// `[/A]`: integer divide by A (floor).
    Div(u64),
    /// `[A->B]`: replace every occurrence of A with B in the displayed digits.
    Replace { from: String, to: String },
    /// `[oct]`: show the octal digits of the value.
    Oct,
    /// `[bksp]`: drop the rightmost digit.
    Backspace,
}

#[derive(Debug, Clone)]
pub struct Microwave {
    pub buttons: Vec<Button>,
}

impl Microwave {
    /// Read every `[...]` token in `text` as one button row.
    pub fn parse(text: &str) -> Microwave {
        Microwave {
            buttons: scan_tokens(text)
                .iter()
                .map(|inside| parse_button(inside))
                .collect(),
        }
    }

    /// Value after pressing `button` on `value`; `None` if the result does not fit in `u64`.
    pub fn press(value: u64, button: &Button) -> Option<u64> {
        let digits = Self::display_after(value, button)?;
        digits.parse().ok()
    }

    /// The digits `button` would put on a screen showing `value`; `None` if they are not
    /// representable (only possible for a multiplication overflowing `u64`).
    fn display_after(value: u64, button: &Button) -> Option<String> {
        match button {
            // From 0 the digit string replaces the 0, otherwise it is appended.
            Button::Append(digits) => Some(if value == 0 {
                digits.clone()
            } else {
                format!("{value}{digits}")
            }),
            Button::Mul(a) => value.checked_mul(*a).map(|product| product.to_string()),
            Button::Div(d) => Some((value / d).to_string()),
            // A string operation on the canonical decimal digits; leading zeros it may produce
            // read back as the digits they display ("02" is 2).
            Button::Replace { from, to } => {
                let replaced = format!("{value}").replace(from.as_str(), to.as_str());
                Some(if replaced.is_empty() {
                    "0".to_string()
                } else {
                    replaced
                })
            }
            // The octal digits become the new decimal display: 123 -> 173 -> 255.
            Button::Oct => Some(format!("{value:o}")),
            Button::Backspace => Some((value / 10).to_string()),
        }
    }

    /// Value after pressing `button` on a screen that holds at most `max_digits` digits: the
    /// result, or `value` itself when the press would need more digits (the safety feature makes
    /// such a button do nothing). An unrepresentable result counts as too long as well.
    pub fn press_capped(value: u64, button: &Button, max_digits: usize) -> u64 {
        match Self::display_after(value, button) {
            Some(digits) if digits.len() <= max_digits => digits.parse().unwrap_or(value),
            _ => value,
        }
    }

    /// Every value reachable from 0 with at most `presses` button presses, sorted.
    pub fn reachable(&self, presses: u32) -> Vec<u64> {
        let mut seen: HashSet<u64> = HashSet::new();
        seen.insert(0);
        let mut frontier = vec![0u64];
        for _ in 0..presses {
            let mut next = Vec::new();
            for &value in &frontier {
                for button in &self.buttons {
                    if let Some(reached) = Self::press(value, button) {
                        // A value first seen at an earlier depth needs no re-expansion.
                        if seen.insert(reached) {
                            next.push(reached);
                        }
                    }
                }
            }
            frontier = next;
        }
        let mut values: Vec<u64> = seen.into_iter().collect();
        values.sort_unstable();
        values
    }

    pub fn sum_reachable(&self, presses: u32) -> u64 {
        self.reachable(presses).into_iter().sum()
    }

    /// Every value reachable from 0 by any number of presses on a screen holding at most
    /// `max_digits` digits, sorted: the reachability closure of 0 in the capped button graph.
    pub fn reachable_within(&self, max_digits: usize) -> Vec<u64> {
        // Worklist fixpoint: the state space has only 10^max_digits nodes, so growing the seen
        // set until nothing is left to expand terminates at the least closed set containing 0.
        let mut seen: HashSet<u64> = HashSet::new();
        seen.insert(0);
        let mut pending = vec![0u64];
        while let Some(value) = pending.pop() {
            for button in &self.buttons {
                // A press that overflows the display yields `value`, already seen: no-op, no loop.
                let reached = Self::press_capped(value, button, max_digits);
                if seen.insert(reached) {
                    pending.push(reached);
                }
            }
        }
        let mut values: Vec<u64> = seen.into_iter().collect();
        values.sort_unstable();
        values
    }

    pub fn sum_reachable_within(&self, max_digits: usize) -> u64 {
        self.reachable_within(max_digits).into_iter().sum()
    }
}

/// The bracketed insides of every `[...]` group in `text`.
fn scan_tokens(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current: Option<String> = None;
    for ch in text.chars() {
        if ch == '[' {
            current = Some(String::new());
        } else if ch == ']' {
            if let Some(inside) = current.take() {
                tokens.push(inside);
            }
        } else if let Some(inside) = current.as_mut() {
            if !ch.is_whitespace() {
                inside.push(ch);
            }
        }
    }
    tokens
}

fn parse_button(inside: &str) -> Button {
    let digits = |s: &str| -> Option<String> {
        if !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()) {
            Some(s.to_string())
        } else {
            None
        }
    };
    if inside == "oct" {
        return Button::Oct;
    }
    if inside == "bksp" {
        return Button::Backspace;
    }
    if let Some(rest) = inside.strip_prefix('*') {
        return Button::Mul(number(rest, inside));
    }
    if let Some(rest) = inside.strip_prefix('/') {
        let d = number(rest, inside);
        assert!(d > 0, "divide-by-zero button [{inside}]");
        return Button::Div(d);
    }
    if let Some((from, to)) = inside.split_once("->") {
        return Button::Replace {
            from: digits(from).unwrap_or_else(|| panic!("bad button [{inside}]")),
            to: digits(to).unwrap_or_else(|| panic!("bad button [{inside}]")),
        };
    }
    Button::Append(digits(inside).unwrap_or_else(|| panic!("bad button [{inside}]")))
}

fn number(rest: &str, inside: &str) -> u64 {
    rest.parse()
        .unwrap_or_else(|_| panic!("bad button [{inside}]"))
}

