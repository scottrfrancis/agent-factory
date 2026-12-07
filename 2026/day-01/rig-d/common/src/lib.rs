//! Shared helpers for Advent of Code 2026.

use std::cmp::Reverse;

use rustc_hash::FxHashMap;

/// Reads `input.txt` from the binary's working directory.
pub fn read_input() -> String {
    read_input_from("input.txt")
}

/// Reads the given file, panicking with a clear message if it is missing.
pub fn read_input_from(path: &str) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("could not read {path}: {e}"))
}

/// Parses whitespace-separated decimal IDs, one per line in practice; blank
/// lines and runs of spaces are ignored.
pub fn parse_ids(text: &str) -> Vec<u64> {
    text.split_whitespace()
        .map(|token| {
            token
                .parse::<u64>()
                .unwrap_or_else(|_| panic!("not a valid ID: {token:?}"))
        })
        .collect()
}

/// How many times each ID occurs.
fn tally(ids: &[u64]) -> FxHashMap<u64, usize> {
    let mut counts: FxHashMap<u64, usize> = FxHashMap::default();
    for &id in ids {
        *counts.entry(id).or_insert(0) += 1;
    }
    counts
}

/// The `k` IDs whose tally entries carry the largest `key`s, best-first.
///
/// `key` maps a tally entry `(id, count)` to an `Ord` ranking key, larger being
/// better; e.g. `(count, Reverse(id))` ranks by frequency descending with ties
/// going to the smaller ID, and its mirror `(Reverse(count), Reverse(id))`
/// ranks by frequency ascending with the same tie-break. Distinct entries
/// always get distinct keys (the ID breaks count ties), so this is a total
/// order: neither the selected set nor its order can depend on the hash map's
/// iteration order. Empty if `k == 0` or fewer than `k` IDs occur.
fn select_k_ids<K: Ord + Copy>(
    ids: &[u64],
    k: usize,
    key: impl Fn(u64, usize) -> K,
) -> Vec<u64> {
    if k == 0 {
        return Vec::new();
    }

    let counts = tally(ids);

    // Keep the best `k` seen so far, sorted best-first.
    let mut best: Vec<(K, u64)> = Vec::with_capacity(k);
    for (&id, &count) in &counts {
        let key = key(id, count);
        // Only worth comparing against the worst kept entry once `k` are held.
        if best.len() == k && key <= best[k - 1].0 {
            continue;
        }
        let at = best.partition_point(|&(okey, _)| okey > key);
        best.insert(at, (key, id));
        best.truncate(k);
    }

    if best.len() < k {
        return Vec::new();
    }
    best.into_iter().map(|(_, id)| id).collect()
}

/// Product of the `k` IDs `select_k_ids` picks, or `None` when it picks fewer
/// than `k` (which includes `k == 0`).
fn k_product<K: Ord + Copy>(
    ids: &[u64],
    k: usize,
    key: impl Fn(u64, usize) -> K,
) -> Option<u64> {
    if k == 0 {
        return None;
    }
    let chosen = select_k_ids(ids, k, key);
    (chosen.len() == k).then(|| chosen.into_iter().product())
}

/// Ranking key: most frequent first, ties to the smaller ID.
fn most_frequent(id: u64, count: usize) -> (usize, Reverse<u64>) {
    (count, Reverse(id))
}

/// Ranking key: least frequent first, ties to the smaller ID.
fn least_frequent(id: u64, count: usize) -> (Reverse<usize>, Reverse<u64>) {
    (Reverse(count), Reverse(id))
}

/// Tally `ids`, then return the `k` IDs with the highest counts, ordered by
/// count descending and ID ascending. Empty if fewer than `k` IDs occur.
pub fn top_k_ids(ids: &[u64], k: usize) -> Vec<u64> {
    select_k_ids(ids, k, most_frequent)
}

/// Product of the `k` most frequent IDs, or `None` if fewer than `k` distinct
/// IDs occur (or `k == 0`).
pub fn top_k_product(ids: &[u64], k: usize) -> Option<u64> {
    k_product(ids, k, most_frequent)
}

/// Tally `ids`, then return the `k` IDs with the lowest counts, ordered by
/// count ascending and ID ascending. Empty if fewer than `k` IDs occur.
pub fn bottom_k_ids(ids: &[u64], k: usize) -> Vec<u64> {
    select_k_ids(ids, k, least_frequent)
}

/// Product of the `k` least frequent IDs, or `None` if fewer than `k` distinct
/// IDs occur (or `k == 0`).
pub fn bottom_k_product(ids: &[u64], k: usize) -> Option<u64> {
    k_product(ids, k, least_frequent)
}

