//! Day 4: minimum repeating instruction list for barcodes with wildcards.

/// Parse the barcode list into byte vectors (`b'?'` = illegible).
///
/// Blank lines are skipped and `\r` is stripped. Any byte outside `roygbv?` is an error.
pub fn parse(input: &str) -> Result<Vec<Vec<u8>>, String> {
    input
        .lines()
        .enumerate()
        .map(|(n, line)| (n, line.trim()))
        .filter(|(_, line)| !line.is_empty())
        .map(|(n, line)| {
            match line.bytes().find(|b| !b"roygbv?".contains(b)) {
                Some(bad) => Err(format!(
                    "line {}: unexpected character {:?}",
                    n + 1,
                    bad as char
                )),
                None => Ok(line.as_bytes().to_vec()),
            }
        })
        .collect()
}

/// Whether an instruction list of length `p` can print `code`.
///
/// Every residue class `i mod p` must hold at most one distinct known colour.
/// Wildcard compatibility is not transitive, so each class is checked as a whole.
pub fn fits_period(code: &[u8], p: usize) -> bool {
    if p == 0 {
        return code.is_empty();
    }
    let mut slot: Vec<Option<u8>> = vec![None; p];
    for (i, &c) in code.iter().enumerate() {
        if c == b'?' {
            continue;
        }
        match slot[i % p] {
            None => slot[i % p] = Some(c),
            Some(fixed) if fixed != c => return false,
            Some(_) => {}
        }
    }
    true
}

/// Fewest instructions needed to print `code`.
pub fn min_instructions(code: &[u8]) -> usize {
    (1..=code.len())
        .find(|&p| fits_period(code, p))
        .unwrap_or(0)
}

/// Total instructions over all barcodes in `input`.
pub fn solve(input: &str) -> Result<usize, String> {
    Ok(parse(input)?.iter().map(|c| min_instructions(c)).sum())
}

/// Part 2: the whole document as one barcode (newlines removed).
///
/// Reuses `parse`, so validation, `\r` and blank-line handling match part 1.
pub fn join_barcode(input: &str) -> Result<Vec<u8>, String> {
    Ok(parse(input)?.concat())
}

/// `bad[d]` is true when two known positions at distance `d` hold different colours.
///
/// Period `p` is invalid exactly when some marked `d` is a multiple of `p`.
pub fn conflict_distances(code: &[u8]) -> Vec<bool> {
    let known: Vec<(usize, u8)> = code
        .iter()
        .enumerate()
        .filter(|&(_, &c)| c != b'?')
        .map(|(i, &c)| (i, c))
        .collect();
    let mut bad = vec![false; code.len()];
    for (a, &(i, ci)) in known.iter().enumerate() {
        for &(j, cj) in &known[a + 1..] {
            if ci != cj {
                bad[j - i] = true;
            }
        }
    }
    bad
}

/// Smallest period, via divisors of conflicting-pair distances.
pub fn min_instructions_fast(code: &[u8]) -> usize {
    let n = code.len();
    let bad = conflict_distances(code);
    (1..=n)
        .find(|&p| (p..n).step_by(p).all(|d| !bad[d]))
        .unwrap_or(0)
}

/// Part 2 answer: fewest instructions for the single joined barcode.
pub fn solve_part2(input: &str) -> Result<usize, String> {
    Ok(min_instructions_fast(&join_barcode(input)?))
}

