//! Common library for Advent of Code 2026 day 8 ("Word Pass").

/// Parsed puzzle parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Params {
    pub seed: String,
    pub start: usize,
    pub length: usize,
}

/// Parse the three-line input (`Seed: ...`, `Password start: ...`,
/// `Password length: ...`).
pub fn parse(input: &str) -> Params {
    let mut values = input.lines().map(|line| {
        line.split_once(": ")
            .unwrap_or_else(|| panic!("no ': ' separator in line: {line:?}"))
            .1
            .to_string()
    });
    let (seed, start, length) = (
        values.next().expect("missing Seed line"),
        values.next().expect("missing Password start line"),
        values.next().expect("missing Password length line"),
    );
    Params {
        seed,
        start: start.parse().expect("Password start is not a number"),
        length: length.parse().expect("Password length is not a number"),
    }
}

/// One extension step: copy the `n` letters starting at the `n`th letter
/// (1-indexed) of the current string, reversed, to the end of the string.
pub fn extend_step(s: &mut Vec<u8>, n: usize) {
    // 1-indexed positions n..=2n-1, i.e. 0-indexed n-1..2n-1, reversed.
    for i in (n - 1..2 * n - 1).rev() {
        let c = s[i];
        s.push(c);
    }
}

/// Extend `seed` by exactly `steps` steps and return the resulting string.
pub fn extend_n(seed: &str, steps: usize) -> String {
    let mut s: Vec<u8> = seed.bytes().collect();
    for n in 1..=steps {
        extend_step(&mut s, n);
    }
    String::from_utf8(s).expect("extension keeps ASCII letters")
}

/// Extend `seed` until it is long enough, then read the password of `length`
/// letters starting at the `start`-th letter (1-indexed).
pub fn solve(seed: &str, start: usize, length: usize) -> String {
    let needed = start + length - 1;
    let mut s: Vec<u8> = seed.bytes().collect();
    let mut n = 1;
    while s.len() < needed {
        extend_step(&mut s, n);
        n += 1;
    }
    String::from_utf8(s[start - 1..start - 1 + length].to_vec())
        .expect("extension keeps ASCII letters")
}

/// String length after step `n`: seed length plus a triangular number.
fn len_after(seed_len: u64, n: u64) -> u64 {
    seed_len + n * (n + 1) / 2
}

/// The step that appends 1-indexed position `p` (requires `p > seed_len`):
/// the smallest `n` with `len_after(seed_len, n) >= p`.
fn step_of(seed_len: u64, p: u64) -> u64 {
    debug_assert!(p > seed_len);
    let target = p - seed_len; // need smallest n with n*(n+1)/2 >= target >= 1
    let mut hi = 1u64;
    while hi * (hi + 1) / 2 < target {
        hi *= 2;
    }
    let mut lo = 1u64;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if mid * (mid + 1) / 2 >= target {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    lo
}

/// The letter at 1-indexed position `p` of the extension of `seed`, computed
/// by recursive position reduction (no simulation).
pub fn letter_at(seed: &str, p: u64) -> u8 {
    let seed_len = seed.len() as u64;
    let mut p = p;
    assert!(p >= 1, "positions are 1-indexed");
    while p > seed_len {
        let n = step_of(seed_len, p);
        // Position p was appended in step n as the reversed copy of position
        // p' = 2n + L(n-1) - p, which is strictly smaller than p.
        p = 2 * n + len_after(seed_len, n - 1) - p;
    }
    seed.as_bytes()[(p - 1) as usize]
}

/// Part 2: read `length` letters starting at 1-indexed `start`, which can be
/// astronomically large, by reducing each position instead of simulating.
pub fn solve_part2(seed: &str, start: u64, length: u64) -> String {
    (start..start + length)
        .map(|p| letter_at(seed, p) as char)
        .collect()
}

