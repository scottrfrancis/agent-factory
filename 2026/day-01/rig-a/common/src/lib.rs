use std::collections::HashMap;

pub fn parse(input: &str) -> Vec<u64> {
    input
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| l.parse().expect("invalid ID"))
        .collect()
}

pub fn counts(ids: &[u64]) -> HashMap<u64, usize> {
    let mut m = HashMap::new();
    for &id in ids {
        *m.entry(id).or_insert(0) += 1;
    }
    m
}

pub fn top_k(counts: &HashMap<u64, usize>, k: usize) -> Vec<u64> {
    let mut pairs: Vec<(u64, usize)> = counts.iter().map(|(&id, &c)| (id, c)).collect();
    pairs.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    pairs.into_iter().take(k).map(|(id, _)| id).collect()
}

pub fn solve_part1(input: &str) -> u64 {
    top_k(&counts(&parse(input)), 3).iter().product()
}

pub fn bottom_k(counts: &HashMap<u64, usize>, k: usize) -> Vec<u64> {
    let mut pairs: Vec<(u64, usize)> = counts.iter().map(|(&id, &c)| (id, c)).collect();
    pairs.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
    pairs.into_iter().take(k).map(|(id, _)| id).collect()
}

pub fn solve_part2(input: &str) -> u64 {
    bottom_k(&counts(&parse(input)), 3).iter().product()
}

