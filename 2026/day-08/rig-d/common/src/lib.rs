//! Day 8 "Word Pass": anticryptographic seed extension.

use regex::Regex;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Params {
    pub seed: String,
    pub start: usize,
    pub len: usize,
}

/// Parse the three labelled parameter lines into [`Params`].
///
/// Panics if any of the three labels is missing or a number is malformed.
pub fn parse(input: &str) -> Params {
    let re = Regex::new(
        r"(?s)Seed:\s*(?<seed>[a-z]+).*?Password start:\s*(?<start>\d+).*?Password length:\s*(?<len>\d+)",
    )
    .expect("valid pattern");
    let caps = re
        .captures(input)
        .expect("input with Seed / Password start / Password length lines");
    Params {
        seed: caps["seed"].to_owned(),
        start: caps["start"].parse().expect("numeric password start"),
        len: caps["len"].parse().expect("numeric password length"),
    }
}

/// Extend `seed` with the step rule until it holds at least `needed` letters.
///
/// Step `N` (1-based) reads the `N` letters starting at 0-based index `N - 1` of the
/// string as it stands at the start of the step, and appends them in reverse order.
pub fn extend(seed: &str, needed: usize) -> String {
    let mut s: Vec<char> = seed.chars().collect();
    let mut n = 1usize;
    while s.len() < needed {
        // Step N copies s[n-1 .. n-1+n], reversed, onto the end. The window must
        // already exist in the pre-step string.
        debug_assert!(s.len() >= n - 1 + n, "step {n} window runs past the string end");
        let block: Vec<char> = s[n - 1..n - 1 + n].iter().rev().copied().collect();
        s.extend(block);
        n += 1;
    }
    s.into_iter().collect()
}

/// The password: `len` letters of the extended string starting at the 1-based index `start`.
pub fn password(seed: &str, start: usize, len: usize) -> String {
    let needed = start + len - 1;
    let s: Vec<char> = extend(seed, needed).chars().collect();
    s[start - 1..start - 1 + len].iter().collect()
}

/// Part 2: the amount added to the parsed "Password start".
pub const PART2_OFFSET: u64 = 100_000_000_000_000;

/// Length of the extended string after `steps` steps from a `seed_len`-letter seed:
/// `seed_len + steps * (steps + 1) / 2`, since step `N` appends `N` letters.
///
/// Computed in `u128` so the doubling probe in [`step_of`] cannot overflow.
pub fn length_after(seed_len: u64, steps: u64) -> u128 {
    seed_len as u128 + (steps as u128 * (steps as u128 + 1)) / 2
}

/// The step that writes the 0-based position `pos`: the smallest `N` with
/// `length_after(seed_len, N) > pos`, found by doubling then binary search.
pub fn step_of(seed_len: u64, pos: u64) -> u64 {
    let pos = u128::from(pos);
    let mut hi = 1u64;
    while length_after(seed_len, hi) <= pos {
        hi *= 2;
    }
    let mut lo = hi / 2;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if length_after(seed_len, mid) > pos {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    lo
}

/// The 0-based `pos`-th letter of the infinitely extended string.
///
/// Step `N` writes the half-open range `[L(N-1), L(N))` from the reversed block
/// `s[N-1 .. N-1+N]`, so offset `i = pos - L(N-1)` came from index `2N - 2 - i`.
/// That source index is always smaller than `pos`, so following it lands in the seed.
pub fn char_at(seed: &str, pos: u64) -> char {
    let letters: Vec<char> = seed.chars().collect();
    let seed_len = letters.len() as u64;
    assert!(seed_len >= 2, "a seed shorter than 2 letters never extends");
    let mut p = pos;
    while p >= seed_len {
        let n = step_of(seed_len, p);
        let offset = p - length_after(seed_len, n - 1) as u64;
        let q = 2 * n - 2 - offset;
        debug_assert!(q < p, "position {p} made no progress via step {n}");
        p = q;
    }
    letters[p as usize]
}

/// The password read straight out of the limit string: `len` letters starting at the
/// 1-based index `start`, without ever materialising the string.
pub fn password_at(seed: &str, start: u64, len: usize) -> String {
    (0..len)
        .map(|k| char_at(seed, start - 1 + k as u64))
        .collect()
}

