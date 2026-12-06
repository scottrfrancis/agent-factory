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

#[cfg(test)]
mod tests {
    use super::{bottom_k_ids, bottom_k_product, parse_ids, top_k_ids, top_k_product};

    const EXAMPLE: &str = "57\n57\n55\n57\n76\n78\n57\n45\n43\n78\n43\n76\n43\n78\n57\n45\n57\n76\n43\n43\n76\n";

    const MESSY_EXAMPLE: &str =
        "  57  57\n\n55\r\n57 76\t78\n57\n\n45 43 78\n43\n76\r\n43\n78\n57\n45\n57\n76\n43  43\n76\n\n";

    // ---- Part 1: the three most common IDs. ----

    #[test]
    fn example_from_puzzle() {
        assert_eq!(top_k_product(&parse_ids(EXAMPLE), 3), Some(186_276));
    }

    #[test]
    fn top_k_ordering_is_count_then_id() {
        assert_eq!(top_k_ids(&parse_ids(EXAMPLE), 3), vec![57, 43, 76]);
    }

    #[test]
    fn parameterized_k_one() {
        assert_eq!(top_k_product(&parse_ids("5\n5\n7\n"), 1), Some(5));
    }

    #[test]
    fn parameterized_k_two() {
        assert_eq!(
            top_k_product(&parse_ids("12\n7\n12\n7\n7\n"), 2),
            Some(84)
        );
    }

    #[test]
    fn tie_break_prefers_smaller_id() {
        assert_eq!(top_k_ids(&parse_ids("3\n3\n5\n5\n"), 2), vec![3, 5]);
        assert_eq!(top_k_product(&parse_ids("3\n3\n5\n5\n"), 2), Some(15));
    }

    #[test]
    fn fewer_distinct_ids_than_k() {
        assert_eq!(top_k_product(&parse_ids("7\n7\n7\n"), 3), None);
        assert_eq!(top_k_product(&parse_ids("7\n7\n7\n"), 0), None);
    }

    #[test]
    fn whitespace_tolerant_parsing() {
        let ids = parse_ids(MESSY_EXAMPLE);
        assert_eq!(ids.len(), 21);
        assert_eq!(top_k_product(&ids, 3), Some(186_276));
    }

    // ---- Part 2: the three least common IDs. ----

    #[test]
    fn example_from_puzzle_bottom() {
        assert_eq!(bottom_k_product(&parse_ids(EXAMPLE), 3), Some(193_050));
    }

    #[test]
    fn bottom_ordering_is_count_then_id() {
        assert_eq!(
            bottom_k_ids(&parse_ids(EXAMPLE), 3),
            vec![55, 45, 78],
            "counts 1, 2, 3 - ascending, unlike top_k_ids"
        );
    }

    #[test]
    fn bottom_parameterized_k_one() {
        assert_eq!(bottom_k_product(&parse_ids("5\n5\n7\n"), 1), Some(7));
        assert_eq!(bottom_k_ids(&parse_ids("5\n5\n7\n"), 1), vec![7]);
    }

    #[test]
    fn bottom_parameterized_k_two() {
        assert_eq!(
            bottom_k_product(&parse_ids("12\n7\n12\n7\n7\n"), 2),
            Some(84)
        );
    }

    #[test]
    fn bottom_tie_break_at_the_cut() {
        // counts: 4 -> 2, 6 -> 2, 9 -> 3; the rank-2 cut straddles a tie.
        let ids = parse_ids("4\n4\n6\n6\n9\n9\n9\n");
        assert_eq!(bottom_k_ids(&ids, 2), vec![4, 6]);
        assert_eq!(bottom_k_product(&ids, 2), Some(24));
    }

    #[test]
    fn bottom_picks_rarest_not_smallest() {
        // counts: 1 -> 2, 2 -> 1, 3 -> 1; the smallest ID is the most frequent.
        let ids = parse_ids("1\n1\n2\n3\n");
        assert_eq!(bottom_k_ids(&ids, 2), vec![2, 3]);
        assert_eq!(bottom_k_product(&ids, 2), Some(6));
        assert_eq!(top_k_ids(&ids, 1), vec![1]);
    }

    #[test]
    fn bottom_fewer_distinct_ids_than_k() {
        assert_eq!(bottom_k_product(&parse_ids("7\n7\n7\n"), 3), None);
        assert_eq!(bottom_k_product(&parse_ids("7\n7\n7\n"), 0), None);
    }

    #[test]
    fn top_and_bottom_coincide_when_distinct_equals_k() {
        let ids = parse_ids("1\n2\n2\n3\n3\n3\n");
        assert_eq!(top_k_product(&ids, 3), Some(6));
        assert_eq!(bottom_k_product(&ids, 3), Some(6));
        let mut from_top = top_k_ids(&ids, 3);
        let mut from_bottom = bottom_k_ids(&ids, 3);
        from_top.sort_unstable();
        from_bottom.sort_unstable();
        assert_eq!(from_top, from_bottom);
    }

    #[test]
    fn top_and_bottom_disjoint_when_counts_are_distinct() {
        // id 1 once, id 2 twice, ..., id 5 five times.
        let ids: Vec<u64> = (1..=5u64)
            .flat_map(|id| std::iter::repeat(id).take(id as usize))
            .collect();
        assert_eq!(ids.len(), 15);
        assert_eq!(bottom_k_ids(&ids, 2), vec![1, 2]);
        assert_eq!(top_k_ids(&ids, 2), vec![5, 4]);
    }

    #[test]
    fn whitespace_tolerant_parsing_bottom() {
        let ids = parse_ids(MESSY_EXAMPLE);
        assert_eq!(ids.len(), 21);
        assert_eq!(bottom_k_product(&ids, 3), Some(193_050));
    }
}
