use std::collections::{BTreeSet, HashSet, VecDeque};

use crate::buttons::{parse_buttons, Button, ParseError};

pub const MAX_DIGITS: usize = 4;

pub fn press(display: &str, button: &Button) -> String {
    match button {
        Button::Append(digits) => {
            if display == "0" {
                digits.clone()
            } else {
                format!("{display}{digits}")
            }
        }
        Button::Multiply(factor) => (value(display) * factor).to_string(),
        Button::Divide(divisor) => (value(display) / divisor).to_string(),
        Button::Replace(from, to) => display.replace(from.as_str(), to),
        Button::Octal => octal_digits(value(display)),
        Button::Backspace => match display.len() {
            0 | 1 => "0".to_string(),
            _ => display[..display.len() - 1].to_string(),
        },
    }
}

pub fn press_capped(display: &str, button: &Button, max_digits: usize) -> Option<String> {
    let pressed = press(display, button);
    let canonical = canonical_digits(&pressed);
    if canonical.len() > max_digits {
        None
    } else {
        Some(canonical)
    }
}

pub fn reachable_values(buttons: &[Button], max_presses: usize) -> BTreeSet<u64> {
    let mut visited: HashSet<String> = HashSet::new();
    let mut frontier: Vec<String> = vec![String::from("0")];
    visited.insert(String::from("0"));
    let mut values = BTreeSet::new();
    values.insert(0);
    for _ in 0..max_presses {
        let mut next_frontier = Vec::new();
        for display in &frontier {
            for button in buttons {
                let successor = press(display, button);
                if visited.insert(successor.clone()) {
                    values.insert(value(&successor));
                    next_frontier.push(successor);
                }
            }
        }
        if next_frontier.is_empty() {
            break;
        }
        frontier = next_frontier;
    }
    values
}

pub fn reachable_values_capped(buttons: &[Button], max_digits: usize) -> BTreeSet<u64> {
    let mut visited: HashSet<String> = HashSet::new();
    let mut queue: VecDeque<String> = VecDeque::new();
    let mut values = BTreeSet::new();
    let start = String::from("0");
    visited.insert(start.clone());
    values.insert(0);
    queue.push_back(start);
    while let Some(display) = queue.pop_front() {
        for button in buttons {
            if let Some(successor) = press_capped(&display, button, max_digits) {
                if visited.insert(successor.clone()) {
                    values.insert(value(&successor));
                    queue.push_back(successor);
                }
            }
        }
    }
    values
}

pub fn sum_reachable(buttons: &[Button], max_presses: usize) -> u64 {
    reachable_values(buttons, max_presses)
        .iter()
        .sum()
}

pub fn sum_reachable_capped(buttons: &[Button], max_digits: usize) -> u64 {
    reachable_values_capped(buttons, max_digits)
        .iter()
        .sum()
}

pub fn solve(input: &str, max_presses: usize) -> Result<u64, ParseError> {
    let buttons = parse_buttons(input)?;
    Ok(sum_reachable(&buttons, max_presses))
}

pub fn solve_capped(input: &str, max_digits: usize) -> Result<u64, ParseError> {
    let buttons = parse_buttons(input)?;
    Ok(sum_reachable_capped(&buttons, max_digits))
}

fn canonical_digits(display: &str) -> String {
    let trimmed = display.trim_start_matches('0');
    if trimmed.is_empty() {
        String::from("0")
    } else {
        trimmed.to_string()
    }
}

fn value(display: &str) -> u64 {
    display.parse().unwrap_or(0)
}

fn octal_digits(mut value: u64) -> String {
    if value == 0 {
        return "0".to_string();
    }
    let mut digits = Vec::new();
    while value > 0 {
        digits.push(b'0' + (value % 8) as u8);
        value /= 8;
    }
    digits.iter().rev().map(|&byte| byte as char).collect()
}
