//! Shared solver library for the Advent of Code 2026 puzzles.

use rustc_hash::FxHashMap;

/// Counts the IDs in `input` and returns the product of the three IDs at the
/// requested end of the frequency ranking. With `descending = true` the three
/// most common IDs are selected (part 1); with `descending = false` the three
/// least common IDs are selected (part 2). Ties are broken by ascending ID.
/// Returns `None` if the input has fewer than three distinct IDs.
fn product_of_extreme(input: &str, descending: bool) -> Option<u64> {
    let mut counts: FxHashMap<u32, u64> = FxHashMap::default();
    for line in input.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let id: u32 = line.parse().ok()?;
        *counts.entry(id).or_insert(0) += 1;
    }

    let mut pairs: Vec<(u32, u64)> = counts.into_iter().collect();
    pairs.sort_by(|a, b| {
        if descending {
            b.1.cmp(&a.1).then(a.0.cmp(&b.0))
        } else {
            a.1.cmp(&b.1).then(a.0.cmp(&b.0))
        }
    });
    if pairs.len() < 3 {
        return None;
    }

    let first = pairs[0].0 as u64;
    let second = pairs[1].0 as u64;
    let third = pairs[2].0 as u64;
    first.checked_mul(second)?.checked_mul(third)
}

/// Counts the IDs in `input`, selects the three most common ones (ties broken
/// by ascending ID) and returns their product, or `None` if the input has
/// fewer than three distinct IDs.
pub fn solve(input: &str) -> Option<u64> {
    product_of_extreme(input, true)
}

/// Part 2: counts the IDs in `input`, selects the three least common ones
/// (ties broken by ascending ID) and returns their product, or `None` if the
/// input has fewer than three distinct IDs.
pub fn solve_least_common(input: &str) -> Option<u64> {
    product_of_extreme(input, false)
}

