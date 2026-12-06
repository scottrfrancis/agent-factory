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

#[cfg(test)]
mod tests {
    use super::{solve, solve_least_common};

    const EXAMPLE: &str = "57
57
55
57
76
78
57
45
43
78
43
76
43
78
57
45
57
76
43
43
76
";

    #[test]
    fn puzzle_example_multiplies_three_most_common_ids() {
        assert_eq!(solve(EXAMPLE), Some(186276));
    }

    #[test]
    fn tie_between_second_and_third_is_deterministic() {
        let input = "10\n".repeat(5) + &"20\n".repeat(4) + &"30\n".repeat(4) + &"40\n".repeat(2);
        assert_eq!(solve(&input), Some(10 * 20 * 30));
    }

    #[test]
    fn fewer_than_three_distinct_ids_returns_none() {
        assert_eq!(solve("1\n1\n2\n"), None);
    }

    #[test]
    fn puzzle_example_multiplies_three_least_common_ids() {
        assert_eq!(solve_least_common(EXAMPLE), Some(193050));
    }

    #[test]
    fn boundary_tie_in_least_common_picks_smallest_id() {
        assert_eq!(solve_least_common("10\n20\n30\n30\n40\n40\n"), Some(6000));
    }

    #[test]
    fn least_common_fewer_than_three_distinct_ids_returns_none() {
        assert_eq!(solve_least_common("1\n1\n2\n"), None);
    }
}
