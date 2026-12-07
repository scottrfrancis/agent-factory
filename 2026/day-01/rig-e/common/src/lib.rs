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

