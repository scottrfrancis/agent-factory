//! Day 8: Word Pass — reverse-copy string extension.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Params {
    pub seed: Vec<u8>,
    pub start: usize,
    pub len: usize,
}

pub fn parse(input: &str) -> Result<Params, String> {
    let mut seed = None;
    let mut start = None;
    let mut len = None;
    for line in input.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let (key, value) = line
            .split_once(':')
            .ok_or_else(|| format!("missing ':' in {line:?}"))?;
        let value = value.trim();
        match key.trim() {
            "Seed" => seed = Some(value.as_bytes().to_vec()),
            "Password start" => start = Some(value.parse().map_err(|e| format!("{e}"))?),
            "Password length" => len = Some(value.parse().map_err(|e| format!("{e}"))?),
            _ => return Err(format!("unknown key {key:?}")),
        }
    }
    Ok(Params {
        seed: seed.ok_or("missing seed")?,
        start: start.ok_or("missing start")?,
        len: len.ok_or("missing length")?,
    })
}

/// Step `n` (1-based): append the `n` letters starting at the `n`th letter, reversed.
pub fn step(s: &mut Vec<u8>, n: usize) -> Result<(), String> {
    if n == 0 {
        return Err("steps are numbered from 1".into());
    }
    let old = s.len();
    if old < 2 * n - 1 {
        return Err(format!(
            "step {n} needs {} letters but the string has only {old}",
            2 * n - 1
        ));
    }
    s.extend_from_within(n - 1..2 * n - 1);
    s[old..].reverse();
    Ok(())
}

/// Apply steps `1..=steps` to the seed.
pub fn extend_steps(seed: &[u8], steps: usize) -> Result<Vec<u8>, String> {
    let mut s = seed.to_vec();
    for n in 1..=steps {
        step(&mut s, n)?;
    }
    Ok(s)
}

/// Extend until the string has at least `min_len` letters.
pub fn extend_to(seed: &[u8], min_len: usize) -> Result<Vec<u8>, String> {
    let mut s = seed.to_vec();
    let mut n = 1;
    while s.len() < min_len {
        step(&mut s, n)?;
        n += 1;
    }
    Ok(s)
}

/// The `len` letters starting at the 1-based `start`th letter.
pub fn password(seed: &[u8], start: usize, len: usize) -> Result<String, String> {
    if start == 0 {
        return Err("password start is 1-based; got 0".into());
    }
    let end = start - 1 + len;
    let s = extend_to(seed, end)?;
    Ok(String::from_utf8_lossy(&s[start - 1..end]).into_owned())
}

pub fn solve(input: &str) -> Result<String, String> {
    let p = parse(input)?;
    password(&p.seed, p.start, p.len)
}

// ---------------------------------------------------------------- part 2

/// Part 2 adds this to the password start.
pub const OFFSET: u64 = 100_000_000_000_000;

/// `T(k) = k(k+1)/2`, exact in `u128` for every `u64` k.
fn tri(k: u64) -> u128 {
    let k = k as u128;
    k * (k + 1) / 2
}

/// Smallest `k` with `k(k+1)/2 > q`.
pub fn tri_root(q: u64) -> u64 {
    let q128 = q as u128;
    // Estimate from the quadratic formula, then fix up exactly.
    let mut k = (((8 * q128 + 1).isqrt() - 1) / 2) as u64;
    while tri(k) <= q128 {
        k += 1;
    }
    while k > 0 && tri(k - 1) > q128 {
        k -= 1;
    }
    k
}

/// The letter at 0-based position `pos` of the infinitely extended string,
/// found by tracing the position back through the reverse copies.
pub fn letter_at(seed: &[u8], pos: u64) -> Result<u8, String> {
    let l = seed.len() as u64;
    if l == 0 {
        return Err("empty seed".into());
    }
    let mut p = pos;
    while p >= l {
        let q = p - l;
        let k = tri_root(q); // step whose appended block holds p
        let before = tri(k - 1); // letters appended by steps 1..k
        // Step k needs 2k-1 letters to exist before it runs.
        if (l as u128) + before < 2 * (k as u128) - 1 {
            return Err(format!(
                "step {k} cannot run: needs {} letters, string has {}",
                2 * k - 1,
                (l as u128) + before
            ));
        }
        let j = q - before as u64; // offset within the block, 0..k
        p = 2 * k - 2 - j;
    }
    Ok(seed[p as usize])
}

/// The `len` letters starting at the 1-based `start`th letter, for any `u64` start.
pub fn password_far(seed: &[u8], start: u64, len: u64) -> Result<String, String> {
    if start == 0 {
        return Err("password start is 1-based; got 0".into());
    }
    let first = start - 1;
    first
        .checked_add(len)
        .ok_or("password runs past the end of u64 positions")?;
    let bytes = (0..len)
        .map(|i| letter_at(seed, first + i))
        .collect::<Result<Vec<u8>, String>>()?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Parse, add `offset` to the password start, and read the password.
pub fn solve_with_offset(input: &str, offset: u64) -> Result<String, String> {
    let p = parse(input)?;
    let start = (p.start as u64)
        .checked_add(offset)
        .ok_or("password start + offset overflows u64")?;
    password_far(&p.seed, start, p.len as u64)
}

pub fn solve_part2(input: &str) -> Result<String, String> {
    solve_with_offset(input, OFFSET)
}


