//! Shared library for Advent of Code 2026, day 1 (part 1).
//!
//! Parses a list of container IDs and finds the product of the `k` most
//! frequent IDs.

/// Parse one ID per line into a `Vec<u64>`.
///
/// Lines are trimmed and empty lines are skipped.
pub fn parse_ids(input: &str) -> Vec<u64> {
    input
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|line| line.parse::<u64>().expect("ID line must be an integer"))
        .collect()
}

/// Count each ID in a frequency map.
fn count_by_id(ids: &[u64]) -> rustc_hash::FxHashMap<u64, u32> {
    let mut counts: rustc_hash::FxHashMap<u64, u32> = rustc_hash::FxHashMap::default();
    for &id in ids {
        *counts.entry(id).or_insert(0) += 1;
    }
    counts
}

/// Product of the `k` IDs with the highest occurrence counts.
///
/// Ties in count are broken by descending ID so the result is
/// deterministic. If there are fewer than `k` distinct IDs, all distinct
/// IDs are multiplied. The product of zero IDs is 1.
pub fn top_k_product(ids: &[u64], k: usize) -> u64 {
    let mut ranked: Vec<(u64, u32)> = count_by_id(ids).into_iter().collect();
    ranked.sort_unstable_by(|a, b| b.1.cmp(&a.1).then(b.0.cmp(&a.0)));

    ranked.iter().take(k).map(|&(id, _)| id).product()
}

/// Product of the `k` IDs with the lowest occurrence counts (part 2).
///
/// Ties in count are broken by ascending ID so the result is
/// deterministic. If there are fewer than `k` distinct IDs, all distinct
/// IDs are multiplied. The product of zero IDs is 1.
pub fn bottom_k_product(ids: &[u64], k: usize) -> u64 {
    let mut ranked: Vec<(u64, u32)> = count_by_id(ids).into_iter().collect();
    ranked.sort_unstable_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));

    ranked.iter().take(k).map(|&(id, _)| id).product()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The 21-line example list from the puzzle text.
    const EXAMPLE: &str = "\
57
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
    fn puzzle_example() {
        let ids = parse_ids(EXAMPLE);
        assert_eq!(top_k_product(&ids, 3), 186_276);
    }

    #[test]
    fn example_ids_directly() {
        let ids: Vec<u64> = vec![
            57, 57, 55, 57, 76, 78, 57, 45, 43, 78, 43, 76, 43, 78, 57, 45, 57, 76, 43, 43, 76,
        ];
        assert_eq!(top_k_product(&ids, 3), 186_276);
    }

    #[test]
    fn tie_break_is_higher_id() {
        // 10 and 20 tie at count 2; deterministic tie-break picks 20 first,
        // then 10; k=2 -> product 200.
        assert_eq!(top_k_product(&[10, 10, 20, 20, 30], 2), 200);
    }

    #[test]
    fn fewer_distinct_than_k() {
        assert_eq!(top_k_product(&[7, 7, 9], 3), 63);
    }

    #[test]
    fn empty_input_product_is_one() {
        assert_eq!(top_k_product(&[], 3), 1);
        assert_eq!(parse_ids("  \n\n"), Vec::<u64>::new());
    }

    #[test]
    fn parsing_skips_blanks_and_whitespace() {
        let ids = parse_ids("  57\n55\n\n76\n");
        assert_eq!(ids, vec![57, 55, 76]);
    }

    // --- Part 2 ---

    #[test]
    fn part2_puzzle_example() {
        let ids = parse_ids(EXAMPLE);
        assert_eq!(bottom_k_product(&ids, 3), 193_050);
    }

    #[test]
    fn part2_tie_break_lowest_id_first() {
        // All counts equal: lowest IDs are the least common.
        assert_eq!(bottom_k_product(&[10, 20, 30], 2), 200);
        // 10 (x1) is least; 20 and 30 tie at x2 -> lower ID (20) wins.
        assert_eq!(bottom_k_product(&[10, 20, 20, 30, 30], 2), 200);
    }

    #[test]
    fn part2_fewer_distinct_than_k() {
        assert_eq!(bottom_k_product(&[7, 7, 9], 3), 63);
    }

    #[test]
    fn part2_empty_input_product_is_one() {
        assert_eq!(bottom_k_product(&[], 3), 1);
    }
}
