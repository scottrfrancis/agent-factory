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

#[cfg(test)]
mod tests {
    use super::*;

    /// The puzzle's worked example: 21 IDs whose three most common are 76, 57, 43.
    fn example() -> Vec<u32> {
        "57 57 55 57 76 78 57 45 43 78 43 76 43 78 57 45 57 76 43 43 76"
            .split_whitespace()
            .map(|t| t.parse().unwrap())
            .collect()
    }

    #[test]
    fn puzzle_example_product_is_186276() {
        assert_eq!(top_product(&example(), 3), Some(186_276));
    }

    #[test]
    fn counts_every_id_in_the_example() {
        let counts = count_ids(&example());
        assert_eq!(counts.len(), 6);
        for (id, n) in [(57u32, 6u32), (43, 5), (76, 4), (78, 3), (45, 2), (55, 1)] {
            assert_eq!(counts.get(&id), Some(&n), "id {id}");
        }
    }

    #[test]
    fn top_ids_sorted_by_count_descending() {
        assert_eq!(top_ids(&example(), 3), Some(vec![57, 43, 76]));
    }

    #[test]
    fn ties_are_broken_by_larger_id_first() {
        let ids = [5, 9, 5, 9, 5, 9, 7, 7]; // 5 and 9 both appear 3 times, 7 twice
        assert_eq!(top_ids(&ids, 3), Some(vec![9, 5, 7]));
    }

    #[test]
    fn smaller_k_uses_the_largest_k_ids() {
        assert_eq!(top_product(&example(), 1), Some(57));
        assert_eq!(top_product(&example(), 2), Some(57 * 43));
    }

    #[test]
    fn not_enough_distinct_ids_yields_none() {
        assert_eq!(top_product(&[4, 4, 9], 3), None);
        assert_eq!(top_ids(&[4, 4, 9], 3), None);
    }

    #[test]
    fn single_repeated_id() {
        assert_eq!(top_product(&[7, 7, 7], 1), Some(7));
    }

    #[test]
    fn parses_one_id_per_line_tolerating_blank_and_trailing_newlines() {
        assert_eq!(parse_ids("57\n57\n55\n\n"), vec![57, 57, 55]);
        assert_eq!(parse_ids("  43 \r\n45\n"), vec![43, 45]);
    }

    #[test]
    #[should_panic]
    fn rejects_non_numeric_tokens() {
        parse_ids("57\nabc\n");
    }

    // ---- part 2: the three least common IDs ----

    #[test]
    fn puzzle_example_product_of_rarest_is_193050() {
        assert_eq!(bottom_product(&example(), 3), Some(193_050));
    }

    #[test]
    fn bottom_ids_sorted_by_count_ascending() {
        assert_eq!(bottom_ids(&example(), 3), Some(vec![55, 45, 78]));
    }

    #[test]
    fn bottom_ties_are_broken_by_larger_id_first() {
        let ids = [5, 9, 5, 9, 5, 9, 7, 7]; // 7 counts 2; 5 and 9 tie at 3
        assert_eq!(bottom_ids(&ids, 3), Some(vec![7, 9, 5]));
    }

    #[test]
    fn bottom_smaller_k_uses_the_rarest_k_ids() {
        assert_eq!(bottom_product(&example(), 1), Some(55));
        assert_eq!(bottom_product(&example(), 2), Some(2_475)); // 55 * 45
    }

    #[test]
    fn selecting_every_distinct_id_agrees_from_both_ends() {
        assert_eq!(bottom_product(&example(), 6), top_product(&example(), 6));
        assert_eq!(bottom_product(&example(), 6), Some(35_960_581_800));
    }

    #[test]
    fn bottom_degenerate_sizes() {
        assert_eq!(bottom_product(&[4, 4, 9], 3), None);
        assert_eq!(bottom_ids(&[4, 4, 9], 3), None);
        assert_eq!(bottom_ids(&example(), 0), None);
        assert_eq!(bottom_product(&[7, 7, 7], 1), Some(7));
    }
}
