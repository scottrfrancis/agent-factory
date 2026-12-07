use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq)]
pub enum Button {
    Append(String),
    Mul(u128),
    Div(u128),
    Replace(String, String),
    Oct,
    Bksp,
}

pub fn parse(input: &str) -> Vec<Button> {
    input
        .split_whitespace()
        .map(|tok| {
            let t = tok.trim_start_matches('[').trim_end_matches(']');
            if t == "oct" {
                Button::Oct
            } else if t == "bksp" {
                Button::Bksp
            } else if let Some(a) = t.strip_prefix('*') {
                Button::Mul(a.parse().expect("mul operand"))
            } else if let Some(a) = t.strip_prefix('/') {
                Button::Div(a.parse().expect("div operand"))
            } else if let Some((a, b)) = t.split_once("->") {
                Button::Replace(a.to_string(), b.to_string())
            } else {
                assert!(t.chars().all(|c| c.is_ascii_digit()), "bad button {tok}");
                Button::Append(t.to_string())
            }
        })
        .collect()
}

fn num(s: &str) -> u128 {
    s.parse().expect("numeric value")
}

pub fn apply(b: &Button, v: u128) -> u128 {
    match b {
        Button::Append(a) => {
            if v == 0 {
                num(a)
            } else {
                num(&format!("{v}{a}"))
            }
        }
        Button::Mul(a) => v * a,
        Button::Div(a) => v / a,
        Button::Replace(a, b) => num(&v.to_string().replace(a.as_str(), b)),
        Button::Oct => num(&format!("{v:o}")),
        Button::Bksp => v / 10,
    }
}

pub fn reachable_sum(buttons: &[Button], presses: usize) -> u128 {
    let mut seen: HashSet<u128> = HashSet::from([0]);
    let mut frontier = seen.clone();
    for _ in 0..presses {
        let next: HashSet<u128> = frontier
            .iter()
            .flat_map(|&v| buttons.iter().map(move |b| apply(b, v)))
            .collect();
        seen.extend(&next);
        frontier = next;
    }
    seen.iter().sum()
}

pub fn apply_capped(b: &Button, v: u128, max: u128) -> u128 {
    let r = apply(b, v);
    if r > max {
        v
    } else {
        r
    }
}

pub fn reachable_sum_capped(buttons: &[Button], max: u128) -> u128 {
    let mut seen = vec![false; max as usize + 1];
    seen[0] = true;
    let mut stack = vec![0u128];
    while let Some(v) = stack.pop() {
        for b in buttons {
            let r = apply_capped(b, v, max);
            if !seen[r as usize] {
                seen[r as usize] = true;
                stack.push(r);
            }
        }
    }
    seen.iter()
        .enumerate()
        .filter(|(_, &s)| s)
        .map(|(i, _)| i as u128)
        .sum()
}

