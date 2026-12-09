//! Advent of Code 2026, Day 8: Word Pass.
//!
//! The generator extends a seed string step by step: on step `n` the `n` letters
//! starting at the `n`-th letter (0-based index `n-1`) are copied, reversed, onto
//! the end of the string. The password is the `len` letters starting at 1-based
//! position `start` of the extended string.

/// Parsed puzzle input: the seed plus the two password parameters (`start` is
/// 1-based, exactly as written in the file).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Params {
    pub seed: String,
    pub start: usize,
    pub len: usize,
}

/// Part 2: the value added to the password start by the new security protocol.
pub const PART2_OFFSET: usize = 100_000_000_000_000;

/// Triangular numbers as `u128` so they never overflow a `u64` index space.
fn tri(k: u64) -> u128 {
    (k as u128) * (k as u128 + 1) / 2
}

/// Largest `k` with `tri(k) <= d`.
fn floor_tri(d: u64) -> u64 {
    let d = d as u128;
    let mut lo: u64 = 0;
    let mut hi: u64 = 1;
    while tri(hi) <= d {
        lo = hi;
        hi = hi.saturating_mul(2);
    }
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        if tri(mid) <= d {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo
}

/// Perform step `n` in place: reverse `s[n-1 .. n-1+n]` and append it.
///
/// The window is copied out before the append so the letters written at the end
/// can never be re-read as part of the same step.
fn step(s: &mut Vec<u8>, n: usize) {
    assert!(n >= 1, "steps start at 1");
    assert!(
        s.len() >= 2 * n - 1,
        "step {n} needs {need} letters, string has {}",
        s.len(),
        need = 2 * n - 1
    );
    let block: Vec<u8> = s[n - 1..n - 1 + n].iter().rev().copied().collect();
    s.extend_from_slice(&block);
}

/// The seed extended by `steps` steps of the algorithm (`steps = 0` is the seed).
pub fn extend(seed: &str, steps: usize) -> Vec<u8> {
    assert!(!seed.is_empty(), "seed must be non-empty");
    let mut s = seed.as_bytes().to_vec();
    for n in 1..=steps {
        step(&mut s, n);
    }
    debug_assert_eq!(s.len(), seed.len() + tri(steps as u64) as usize);
    s
}

/// The password: `len` letters starting at 1-based position `start`, generating
/// only as far as needed.
pub fn password(seed: &str, start: usize, len: usize) -> String {
    assert!(start >= 1, "start is 1-based");
    assert!(len >= 1, "password length is at least 1");
    let need = start + len - 1;
    let mut s = seed.as_bytes().to_vec();
    let mut n = 1;
    while s.len() < need {
        step(&mut s, n);
        n += 1;
    }
    String::from_utf8(s[start - 1..start - 1 + len].to_vec()).expect("seed is ASCII")
}

/// Letter at 0-based position `p` of the infinitely extended string, found by
/// walking the position backwards to the seed without building anything:
/// position `p` lands in step `n`'s appended block where
/// `seed_len + tri(n-1) <= p < seed_len + tri(n)`, at block offset
/// `k = p - (seed_len + tri(n-1))`, and that letter copied previous position
/// `2n - 2 - k`. Cost is `O(sqrt p)` hops, `O(1)` memory.
pub fn char_at(seed: &str, p: usize) -> u8 {
    let b = seed.as_bytes();
    assert!(!b.is_empty(), "seed must be non-empty");
    let mut p = p;
    while p >= b.len() {
        let n = 1 + floor_tri((p - b.len()) as u64);
        let d = (p - b.len()) as u128;
        debug_assert!(tri(n - 1) <= d && d < tri(n));
        let k = p - (b.len() + tri(n - 1) as usize);
        let next = 2 * n as usize - 2 - k;
        debug_assert!(
            next < b.len() + tri(n - 1) as usize,
            "step {n} source window must exist before the append"
        );
        assert!(next < p, "backtracking must decrease the position");
        p = next;
    }
    b[p]
}

/// Same as [`password`], but every letter comes from [`char_at`].
pub fn password_at(seed: &str, start: usize, len: usize) -> String {
    assert!(start >= 1, "start is 1-based");
    (start - 1..start - 1 + len)
        .map(|p| char_at(seed, p) as char)
        .collect()
}

/// Parse the three `Key: value` lines of the puzzle input.
pub fn parse(text: &str) -> Result<Params, String> {
    let mut seed: Option<String> = None;
    let mut start: Option<usize> = None;
    let mut len: Option<usize> = None;

    let number = |key: &str, v: &str| -> Result<usize, String> {
        v.trim()
            .parse::<usize>()
            .map_err(|e| format!("{key}: {e}"))
    };

    for line in text.lines() {
        let line = line.trim_end();
        if line.trim().is_empty() {
            continue;
        }
        if let Some(v) = line.strip_prefix("Seed:") {
            seed = Some(v.trim().to_string());
        } else if let Some(v) = line.strip_prefix("Password start:") {
            start = Some(number("Password start", v)?);
        } else if let Some(v) = line.strip_prefix("Password length:") {
            len = Some(number("Password length", v)?);
        } else {
            return Err(format!("unrecognised line {line:?}"));
        }
    }

    Ok(Params {
        seed: seed.ok_or_else(|| "missing Seed".to_string())?,
        start: start.ok_or_else(|| "missing Password start".to_string())?,
        len: len.ok_or_else(|| "missing Password length".to_string())?,
    })
}

/// The answer for the parsed input.
pub fn solve(p: &Params) -> String {
    password(&p.seed, p.start, p.len)
}

/// The answer for part 2: the start is shifted by [`PART2_OFFSET`], which puts the
/// password around position 1e14 — far past anything the simulation could hold
/// (1.4e7 steps, 1e14 bytes), so every letter is traced back to the seed.
pub fn solve_part2(p: &Params) -> String {
    password_at(&p.seed, p.start + PART2_OFFSET, p.len)
}
