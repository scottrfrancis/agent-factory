//! Day 5: Rhythmic Factory — fancy microwave reachability.

use rustc_hash::FxHashSet;

/// One microwave button.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Button {
    Append(String),
    Mul(u128),
    Div(u128),
    Replace(String, String),
    Oct,
    Backspace,
}

fn is_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn parse_number(s: &str, token: &str) -> Result<u128, String> {
    if !is_digits(s) {
        return Err(format!("bad number in {token}"));
    }
    s.parse::<u128>()
        .map_err(|e| format!("bad number in {token}: {e}"))
}

fn parse_button(token: &str) -> Result<Button, String> {
    let inner = token
        .strip_prefix('[')
        .and_then(|t| t.strip_suffix(']'))
        .ok_or_else(|| format!("token without brackets: {token}"))?;
    if inner == "oct" {
        Ok(Button::Oct)
    } else if inner == "bksp" {
        Ok(Button::Backspace)
    } else if let Some(a) = inner.strip_prefix('*') {
        Ok(Button::Mul(parse_number(a, token)?))
    } else if let Some(a) = inner.strip_prefix('/') {
        match parse_number(a, token)? {
            0 => Err(format!("division by zero: {token}")),
            a => Ok(Button::Div(a)),
        }
    } else if let Some((a, b)) = inner.split_once("->") {
        if is_digits(a) && is_digits(b) {
            Ok(Button::Replace(a.to_string(), b.to_string()))
        } else {
            Err(format!("bad replace operands: {token}"))
        }
    } else if is_digits(inner) {
        Ok(Button::Append(inner.to_string()))
    } else {
        Err(format!("unknown button: {token}"))
    }
}

/// Parse the whitespace-separated `[...]` button tokens.
pub fn parse_buttons(input: &str) -> Result<Vec<Button>, String> {
    input.split_whitespace().map(parse_button).collect()
}

fn parse_display(s: &str) -> Option<u128> {
    s.parse::<u128>().ok()
}

/// Apply one button press; `None` if the result does not fit in `u128`.
pub fn try_press(value: u128, button: &Button) -> Option<u128> {
    match button {
        Button::Append(a) => {
            if value == 0 {
                parse_display(a)
            } else {
                parse_display(&format!("{value}{a}"))
            }
        }
        Button::Mul(a) => value.checked_mul(*a),
        Button::Div(a) => Some(value / a),
        Button::Replace(a, b) => parse_display(&value.to_string().replace(a.as_str(), b)),
        Button::Oct => parse_display(&format!("{value:o}")),
        Button::Backspace => Some(value / 10),
    }
}

/// Apply one button press to the displayed value (part 1: unbounded screen).
pub fn press(value: u128, button: &Button) -> u128 {
    try_press(value, button)
        .unwrap_or_else(|| panic!("overflow: {value} pressed {button:?}"))
}

/// Every value reachable from `0` in at most `presses` presses.
pub fn reachable(buttons: &[Button], presses: usize) -> FxHashSet<u128> {
    let mut seen: FxHashSet<u128> = FxHashSet::default();
    seen.insert(0);
    let mut frontier = vec![0u128];
    for _ in 0..presses {
        let mut next = Vec::new();
        for &v in &frontier {
            for b in buttons {
                let w = press(v, b);
                // A value already seen at a shallower level has its
                // successors covered within the remaining budget.
                if seen.insert(w) {
                    next.push(w);
                }
            }
        }
        frontier = next;
    }
    seen
}

/// Sum of distinct values reachable in at most `presses` presses.
pub fn solve(input: &str, presses: usize) -> u128 {
    let buttons = parse_buttons(input).unwrap_or_else(|e| panic!("{e}"));
    reachable(&buttons, presses).into_iter().sum()
}

/// Part 1: at most three presses.
pub fn solve_part1(input: &str) -> u128 {
    solve(input, 3)
}

/// Apply one press on a screen of `max_digits` digits: a press whose
/// result would not fit does nothing.
pub fn press_bounded(value: u128, button: &Button, max_digits: u32) -> u128 {
    let limit = 10u128.pow(max_digits) - 1;
    match try_press(value, button) {
        Some(w) if w <= limit => w,
        _ => value,
    }
}

/// Every value reachable from `0` with any number of presses on a
/// `max_digits`-digit screen.
pub fn reachable_bounded(buttons: &[Button], max_digits: u32) -> FxHashSet<u128> {
    let mut seen: FxHashSet<u128> = FxHashSet::default();
    seen.insert(0);
    let mut stack = vec![0u128];
    while let Some(v) = stack.pop() {
        for b in buttons {
            let w = press_bounded(v, b, max_digits);
            if seen.insert(w) {
                stack.push(w);
            }
        }
    }
    seen
}

/// Sum of distinct values reachable on a `max_digits`-digit screen.
pub fn solve_bounded(input: &str, max_digits: u32) -> u128 {
    let buttons = parse_buttons(input).unwrap_or_else(|e| panic!("{e}"));
    reachable_bounded(&buttons, max_digits).into_iter().sum()
}

/// Part 2: any number of presses, four-digit screen.
pub fn solve_part2(input: &str) -> u128 {
    solve_bounded(input, 4)
}

