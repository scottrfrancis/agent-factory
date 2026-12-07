//! Shared library for Advent of Code 2026 solutions.

use rustc_hash::FxHashMap;

/// Parse whitespace-separated decimal IDs (usually one per line).
///
/// Blank lines, CR line endings and a missing final newline are tolerated.
/// A token that is not a `u32` is a hard error: the input is guaranteed to be
/// bare integers, so skipping junk could only hide a malformed file.
pub fn parse_ids(text: &str) -> Vec<u32> {
    text.split_whitespace()
        .map(|token| {
            token
                .parse::<u32>()
                .unwrap_or_else(|e| panic!("invalid ID {token:?}: {e}"))
        })
        .collect()
}

/// Occurrence count of every distinct ID.
pub fn count_ids(ids: &[u32]) -> FxHashMap<u32, u32> {
    let mut counts: FxHashMap<u32, u32> = FxHashMap::default();
    for &id in ids {
        *counts.entry(id).or_insert(0) += 1;
    }
    counts
}

/// The `k` IDs selected from the frequency table.
///
/// `rarest_first == false` takes the `k` most common IDs (part 1), `rarest_first == true`
/// the `k` least common ones (part 2). Ordered by count in the requested direction, ties
/// broken by ID descending so the selection is deterministic. Returns `None` when there
/// are fewer than `k` distinct IDs, or when `k == 0`.
fn select_ids(ids: &[u32], k: usize, rarest_first: bool) -> Option<Vec<u32>> {
    let counts = count_ids(ids);
    if k == 0 || counts.len() < k {
        return None;
    }
    let mut ranked: Vec<(u32, u32)> = counts.into_iter().map(|(id, n)| (n, id)).collect();
    if rarest_first {
        ranked.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
    } else {
        ranked.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    }
    Some(ranked.into_iter().take(k).map(|(_, id)| id).collect())
}

/// The `k` most common IDs, by count descending, ties broken by ID descending.
///
/// Returns `None` when there are fewer than `k` distinct IDs (or `k == 0`).
pub fn top_ids(ids: &[u32], k: usize) -> Option<Vec<u32>> {
    select_ids(ids, k, false)
}

/// Product of the `k` most common IDs, as `u64`. `None` if not enough distinct IDs.
pub fn top_product(ids: &[u32], k: usize) -> Option<u64> {
    Some(
        top_ids(ids, k)?
            .into_iter()
            .fold(1u64, |acc, id| acc * u64::from(id)),
    )
}

/// The `k` least common IDs, by count ascending, ties broken by ID descending.
///
/// Returns `None` when there are fewer than `k` distinct IDs (or `k == 0`).
pub fn bottom_ids(ids: &[u32], k: usize) -> Option<Vec<u32>> {
    select_ids(ids, k, true)
}

/// Product of the `k` least common IDs, as `u64`. `None` if not enough distinct IDs.
pub fn bottom_product(ids: &[u32], k: usize) -> Option<u64> {
    Some(
        bottom_ids(ids, k)?
            .into_iter()
            .fold(1u64, |acc, id| acc * u64::from(id)),
    )
}

