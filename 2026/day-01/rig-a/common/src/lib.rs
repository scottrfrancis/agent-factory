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

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLE: &str = "57\n57\n55\n57\n76\n78\n57\n45\n43\n78\n43\n76\n43\n78\n57\n45\n57\n76\n43\n43\n76\n";

    #[test]
    fn example_part1() {
        let c = counts(&parse(EXAMPLE));
        assert_eq!(c[&57], 6);
        assert_eq!(c[&43], 5);
        assert_eq!(c[&76], 4);
        assert_eq!(c[&78], 3);
        assert_eq!(top_k(&c, 3), vec![57, 43, 76]);
        assert_eq!(solve_part1(EXAMPLE), 186276);
    }

    #[test]
    fn parse_skips_blanks() {
        assert_eq!(parse("1\n\n2\n"), vec![1, 2]);
    }

    #[test]
    fn top_k_tie_break() {
        assert_eq!(top_k(&counts(&[5, 5, 3, 3, 9]), 2), vec![3, 5]);
    }

    #[test]
    fn example_part2() {
        let c = counts(&parse(EXAMPLE));
        assert_eq!(bottom_k(&c, 3), vec![55, 45, 78]);
        assert_eq!(solve_part2(EXAMPLE), 193050);
    }

    #[test]
    fn bottom_k_tie_break() {
        assert_eq!(bottom_k(&counts(&[5, 3, 9, 9]), 2), vec![3, 5]);
    }
}
