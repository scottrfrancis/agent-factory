/// Smallest number of printer instructions that reproduce `s` (`?` = any color).
pub fn min_period(s: &[u8]) -> usize {
    let n = s.len();
    let mut slot = vec![b'?'; n];
    'p: for p in 1..=n {
        slot[..p].fill(b'?');
        for (i, &c) in s.iter().enumerate() {
            if c == b'?' {
                continue;
            }
            let r = &mut slot[i % p];
            if *r == b'?' {
                *r = c;
            } else if *r != c {
                continue 'p;
            }
        }
        return p;
    }
    0
}

pub fn part1(input: &str) -> usize {
    input
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| min_period(l.as_bytes()))
        .sum()
}

pub fn part2(input: &str) -> usize {
    let s: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    min_period(&s)
}

