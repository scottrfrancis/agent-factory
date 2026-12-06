//! Day 1: Dusty Shed — multiply the three most (part 1) or least (part 2)
//! common IDs.

use rustc_hash::FxHashMap;
use std::cmp::Reverse;

/// Parse one ID per line, ignoring blank lines and surrounding whitespace.
pub fn parse_ids(input: &str) -> Result<Vec<u64>, String> {
    input
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|line| {
            line.parse::<u64>()
                .map_err(|e| format!("bad ID line {line:?}: {e}"))
        })
        .collect()
}

/// Count occurrences of each ID.
pub fn count_ids(ids: &[u64]) -> FxHashMap<u64, usize> {
    let mut counts = FxHashMap::default();
    for &id in ids {
        *counts.entry(id).or_insert(0) += 1;
    }
    counts
}

/// Which end of the frequency ranking to select from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CountOrder {
    MostCommon,
    LeastCommon,
}

/// The `k` IDs at the chosen end of the frequency ranking, in ranking order
/// (ties broken by smaller id). Only IDs present in `ids` are candidates.
///
/// Errors if there are fewer than `k` distinct IDs, or if the `k`-th and
/// `(k+1)`-th counts are equal, which makes the selection ambiguous.
pub fn select_by_count(ids: &[u64], k: usize, order: CountOrder) -> Result<Vec<u64>, String> {
    let mut ranked: Vec<(u64, usize)> = count_ids(ids).into_iter().collect();
    match order {
        CountOrder::MostCommon => ranked.sort_unstable_by_key(|&(id, count)| (Reverse(count), id)),
        CountOrder::LeastCommon => ranked.sort_unstable_by_key(|&(id, count)| (count, id)),
    }
    if ranked.len() < k {
        return Err(format!(
            "need {k} distinct IDs, found only {}",
            ranked.len()
        ));
    }
    if k > 0 && ranked.len() > k && ranked[k - 1].1 == ranked[k].1 {
        return Err(format!(
            "{order:?} {k} is ambiguous: IDs {} and {} both occur {} times",
            ranked[k - 1].0,
            ranked[k].0,
            ranked[k].1
        ));
    }
    Ok(ranked.iter().take(k).map(|&(id, _)| id).collect())
}

/// The `k` most common IDs, most common first (ties broken by smaller id).
pub fn top_k(ids: &[u64], k: usize) -> Result<Vec<u64>, String> {
    select_by_count(ids, k, CountOrder::MostCommon)
}

/// The `k` least common IDs, least common first (ties broken by smaller id).
pub fn bottom_k(ids: &[u64], k: usize) -> Result<Vec<u64>, String> {
    select_by_count(ids, k, CountOrder::LeastCommon)
}

/// Product of the three most common IDs.
pub fn solve_part1(input: &str) -> Result<u64, String> {
    let ids = parse_ids(input)?;
    Ok(top_k(&ids, 3)?.into_iter().product())
}

/// Product of the three least common IDs.
pub fn solve_part2(input: &str) -> Result<u64, String> {
    let ids = parse_ids(input)?;
    Ok(bottom_k(&ids, 3)?.into_iter().product())
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLE: &str = "57\n57\n55\n57\n76\n78\n57\n45\n43\n78\n43\n76\n43\n78\n57\n45\n57\n76\n43\n43\n76\n";

    #[test]
    fn example_part1() {
        assert_eq!(solve_part1(EXAMPLE), Ok(186276));
    }

    #[test]
    fn example_top_three() {
        let ids = parse_ids(EXAMPLE).unwrap();
        assert_eq!(top_k(&ids, 3), Ok(vec![57, 43, 76]));
    }

    #[test]
    fn example_counts() {
        let counts = count_ids(&parse_ids(EXAMPLE).unwrap());
        let mut pairs: Vec<(u64, usize)> = counts.into_iter().collect();
        pairs.sort_unstable();
        assert_eq!(pairs, vec![(43, 5), (45, 2), (55, 1), (57, 6), (76, 4), (78, 3)]);
    }

    #[test]
    fn parsing_is_robust() {
        assert_eq!(parse_ids("1\r\n2\n\n 3 \n"), Ok(vec![1, 2, 3]));
        assert!(parse_ids("1\nx\n").is_err());
    }

    #[test]
    fn tie_inside_top_three_is_fine() {
        let input = "5\n5\n7\n7\n9\n9\n9\n1\n";
        let ids = parse_ids(input).unwrap();
        assert_eq!(top_k(&ids, 3), Ok(vec![9, 5, 7]));
        assert_eq!(solve_part1(input), Ok(315));
    }

    #[test]
    fn ambiguous_tie_at_boundary_is_error() {
        let ids = parse_ids("1\n1\n2\n2\n3\n4\n").unwrap();
        assert!(top_k(&ids, 3).is_err());
    }

    #[test]
    fn too_few_distinct_ids_is_error() {
        assert!(solve_part1("1\n2\n").is_err());
    }

    #[test]
    fn example_part2() {
        assert_eq!(solve_part2(EXAMPLE), Ok(193050));
    }

    #[test]
    fn example_bottom_three() {
        let ids = parse_ids(EXAMPLE).unwrap();
        assert_eq!(bottom_k(&ids, 3), Ok(vec![55, 45, 78]));
    }

    #[test]
    fn tie_inside_bottom_three_is_fine() {
        let input = "1\n2\n3\n3\n4\n4\n4\n";
        let ids = parse_ids(input).unwrap();
        assert_eq!(bottom_k(&ids, 3), Ok(vec![1, 2, 3]));
        assert_eq!(solve_part2(input), Ok(6));
    }

    #[test]
    fn ambiguous_bottom_tie_at_boundary_is_error() {
        let ids = parse_ids("1\n2\n3\n3\n4\n4\n").unwrap();
        assert!(bottom_k(&ids, 3).is_err());
    }

    #[test]
    fn too_few_distinct_ids_is_error_part2() {
        assert!(solve_part2("1\n2\n").is_err());
    }
}
