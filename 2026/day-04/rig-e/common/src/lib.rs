/// Minimum number of printer instructions needed to reprint one barcode.
///
/// The printer repeats an instruction word of length `k`, truncated to the
/// barcode's length `n`, so output position `i` shows `instr[i % k]`. A `?`
/// in the barcode matches any color, so a length `k` is feasible iff every
/// two known positions `i, j` with `i == j (mod k)` carry the same color.
/// Returns the smallest feasible `k` in `1..=n` (`n` always works).
pub fn min_instructions(barcode: &[u8]) -> usize {
    let n = barcode.len();
    debug_assert!(n > 0, "an empty barcode carries no information");
    'candidates: for k in 1..=n.max(1) {
        let mut classes: Vec<Option<u8>> = vec![None; k];
        for (i, &ch) in barcode.iter().enumerate() {
            if ch == b'?' {
                continue;
            }
            match classes[i % k] {
                None => classes[i % k] = Some(ch),
                Some(pinned) if pinned != ch => continue 'candidates,
                _ => {}
            }
        }
        return k;
    }
    unreachable!("k = n is always feasible")
}

/// Sum of `min_instructions` over every barcode line in `input`
/// (blank lines ignored).
pub fn total_instructions(input: &str) -> usize {
    input
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|line| min_instructions(line.as_bytes()))
        .sum()
}

/// Part 2: the document is one barcode with stray newlines. Concatenate the
/// trimmed, non-empty lines in file order into a single byte string.
pub fn join_lines(input: &str) -> Vec<u8> {
    let mut joined = Vec::new();
    for line in input.lines().map(str::trim).filter(|l| !l.is_empty()) {
        joined.extend_from_slice(line.as_bytes());
    }
    joined
}

/// Part 2: minimum instructions for the single giant barcode obtained by
/// removing every newline from `input`. An empty document means there is no
/// barcode to print, hence 0 instructions.
pub fn joined_min_instructions(input: &str) -> usize {
    let joined = join_lines(input);
    if joined.is_empty() {
        0
    } else {
        min_instructions(&joined)
    }
}

