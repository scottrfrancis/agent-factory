//! Day 4: Perilous Pier — barcode printer instruction counts.
//!
//! An instruction list of length `p` prints `pattern[i mod p]` for `i` in `0..n`,
//! truncating the last repetition. Two positions must therefore hold the same colour
//! exactly when their distance is a multiple of `p`, so `p` is feasible iff it divides
//! the distance of no pair of positions carrying two different known colours.
//!
//! Part 1 applies that to each input line and sums; part 2 joins the whole document into
//! one 20 000-byte barcode (`parse_giant_barcode`) and reports its single minimum
//! (`giant_min_instructions`).

/// Byte standing for an illegible colour.
pub const UNKNOWN: u8 = b'?';

const COLOURS: &[u8] = b"roygbv";

fn known(byte: u8) -> bool {
    byte != UNKNOWN
}

/// Parse one barcode line into colour bytes (`?` = unknown).
///
/// Trailing whitespace (e.g. `\r`) is trimmed; any other byte outside
/// `roygbv?` is an error.
pub fn parse_barcode(line: &str) -> Vec<u8> {
    let trimmed = line.trim_end();
    let bytes = trimmed.as_bytes();
    assert!(
        bytes.iter().all(|&b| b == UNKNOWN || COLOURS.contains(&b)),
        "invalid barcode line: {line:?}"
    );
    bytes.to_vec()
}

/// Parse a whole input: one barcode per non-empty line, blank lines skipped.
pub fn parse_barcodes(text: &str) -> Vec<Vec<u8>> {
    text.lines()
        .map(str::trim_end)
        .filter(|line| !line.is_empty())
        .map(parse_barcode)
        .collect()
}

/// Fewest printer instructions that can reproduce `barcode`.
///
/// Returns the smallest `p` in `1..=n` such that every residue class mod `p` holds at
/// most one distinct known colour. `p == n` always works, so a non-empty barcode never
/// reports more than its own length; an empty one reports 0.
pub fn min_instructions(barcode: &str) -> usize {
    min_for(&parse_barcode(barcode))
}

/// [`min_instructions`] on an already-parsed barcode.
///
/// Reference implementation: builds the set of conflicting distances from all pairs of
/// known positions, `O(K²)` in the number `K` of known positions. Cheap for the short
/// lines of part 1, kept as the oracle the residue scan is cross-checked against.
pub fn min_for(barcode: &[u8]) -> usize {
    let n = barcode.len();
    if n == 0 {
        return 0;
    }

    // conflict_dist[d] is set when some pair of positions d apart holds two different
    // known colours; such a `d` rules out every divisor of itself.
    let positions: Vec<usize> = (0..n).filter(|&i| known(barcode[i])).collect();
    let mut conflict_dist = vec![false; n];
    for &i in &positions {
        for &j in &positions {
            if i < j && barcode[i] != barcode[j] {
                conflict_dist[j - i] = true;
            }
        }
    }

    'candidate: for p in 1..=n {
        let mut multiple = p;
        while multiple < n {
            if conflict_dist[multiple] {
                continue 'candidate;
            }
            multiple += p;
        }
        return p;
    }
    n
}

/// Sum of [`min_instructions`] over every line of `text`.
pub fn total_instructions(text: &str) -> u64 {
    parse_barcodes(text)
        .iter()
        .map(|barcode| min_for(barcode) as u64)
        .sum()
}

/// Part 2: the whole document as the single barcode it really is.
///
/// Every whitespace character (newlines, `\r`, spaces, tabs) is removed; the remaining
/// bytes must all be colours or `?`.
pub fn parse_giant_barcode(text: &str) -> Vec<u8> {
    let bytes: Vec<u8> = text
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    assert!(
        bytes.iter().all(|&b| b == UNKNOWN || COLOURS.contains(&b)),
        "invalid barcode document"
    );
    bytes
}

/// Part 2: fewest printer instructions for the one giant barcode `text` describes.
pub fn giant_min_instructions(text: &str) -> usize {
    min_for_scan(&parse_giant_barcode(text))
}

/// Fewest instructions, found by testing candidate periods one by one.
///
/// For each `p` in turn, walk every residue class mod `p` and require a single distinct
/// known colour in it, abandoning the candidate at the first clash. Written without the
/// divisor reasoning of [`min_for`], so the two serve as each other's oracle; it is also
/// the fast path, used for the giant barcode of part 2. `O(p* · n)` work in the worst
/// case (`p*` = answer), but a failing candidate usually costs a handful of probes.
pub fn min_for_scan(barcode: &[u8]) -> usize {
    let n = barcode.len();
    if n == 0 {
        return 0;
    }
    'period: for p in 1..=n {
        for r in 0..p {
            let mut seen: Option<u8> = None;
            let mut i = r;
            while i < n {
                if known(barcode[i]) {
                    match seen {
                        None => seen = Some(barcode[i]),
                        Some(c) if c == barcode[i] => {}
                        Some(_) => continue 'period,
                    }
                }
                i += p;
            }
        }
        return p;
    }
    n
}
