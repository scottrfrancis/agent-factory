//! Advent of Code 2026, day 4 (Perilous Pier), parts 1 and 2.
//!
//! Printing `p` instructions produces the length-`L` truncation of the infinite
//! repetition of a pattern of length `p`, so a barcode of length `L` can be printed
//! with `p` instructions exactly when some pattern of length `p` agrees with every
//! legible (`!= '?'`) character of the barcode. Pattern position `j` is constrained
//! by the residue class `j, j + p, j + 2 * p, ...` of the barcode: the class may fix
//! at most one colour, since `?` positions may be printed as anything.
//!
//! Part 1 sums the fewest instructions over the lines of the document
//! ([`total_instructions`]); part 2 deletes the whitespace to expose one long barcode
//! and asks the same question once ([`giant_instructions`]). At that length the
//! residue-class scan of [`min_instructions`] is replaced by a word-parallel
//! difference set: `p` is infeasible exactly when it divides the distance between two
//! legible positions of different colours.

/// Fewest printer instructions needed to reprint one barcode.
///
/// Returns the smallest period `p` in `1..=len` whose residue classes never hold two
/// different legible colours. `p = len` always works, so the answer exists; the empty
/// barcode needs no instructions at all and yields `0`.
pub fn min_instructions(barcode: &str) -> usize {
    let s = barcode.as_bytes();
    let len = s.len();
    if len == 0 {
        return 0;
    }

    // `seen[j]` is the colour residue class `j` of the current period demands.
    let mut seen: Vec<Option<u8>> = vec![None; len];

    for p in 1..=len {
        for slot in &mut seen[..p] {
            *slot = None;
        }

        let mut feasible = true;
        for (i, &ch) in s.iter().enumerate() {
            if ch == b'?' {
                continue; // illegible: any colour will do here
            }
            match seen[i % p] {
                None => seen[i % p] = Some(ch),
                Some(fixed) if fixed == ch => {}
                Some(_) => {
                    feasible = false; // this class demands two colours
                    break;
                }
            }
        }

        if feasible {
            return p;
        }
    }

    len // unreachable: period `len` has one position per class
}

/// Sum of [`min_instructions`] over the non-empty trimmed lines of `text`.
pub fn total_instructions(text: &str) -> usize {
    text.lines()
        .map(|line| min_instructions(line.trim()))
        .sum()
}

// ---------------------------------------------------------------------------
// Part 2: the document is one barcode.
// ---------------------------------------------------------------------------

/// The document with every whitespace character deleted: part 2's single barcode.
pub fn giant_barcode(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Index of a colour in `r`, `o`, `y`, `g`, `b`, `v`, or `None` for `?` (illegible).
fn colour_index(colour: u8) -> Option<usize> {
    match colour {
        b'r' => Some(0),
        b'o' => Some(1),
        b'y' => Some(2),
        b'g' => Some(3),
        b'b' => Some(4),
        b'v' => Some(5),
        _ => None,
    }
}

/// The `i`-th word of `src` shifted right by `distance = 64 * word_shift + bit_shift`
/// bits: the word whose bit `i` is `src`'s bit `i + distance`, zero past the end.
#[inline]
fn shifted_word(src: &[u64], i: usize, word_shift: usize, bit_shift: u32) -> u64 {
    let low = src.get(i + word_shift).copied().unwrap_or(0);
    if bit_shift == 0 {
        low // avoids a shift by 64
    } else {
        let high = src.get(i + word_shift + 1).copied().unwrap_or(0);
        (low >> bit_shift) | (high << (u64::BITS - bit_shift))
    }
}

/// The *conflict-distance set*: `conflict[d]` is set when some pair of positions `i`
/// and `i + d` are both legible and of different colours.
///
/// Computed word-parallel. Colour indices live in three bit planes and legibility in a
/// fourth bitset `A`, so positions `i` and `i + d` conflict exactly when both are in
/// `A` and differ in at least one plane:
/// `OR over planes b of ((P_b >> d) ^ P_b) & A & (A >> d)`. Illegible positions carry
/// index 0 and are masked out by `A`, so they can never create a conflict; bits past
/// the end of the barcode are 0 in `A`, so they cannot either.
fn conflict_distances(barcode: &[u8]) -> Vec<bool> {
    let len = barcode.len();
    let words = len.div_ceil(64);
    let mut legible = vec![0u64; words];
    let mut planes = [
        vec![0u64; words],
        vec![0u64; words],
        vec![0u64; words],
    ];

    for (i, &colour) in barcode.iter().enumerate() {
        if let Some(index) = colour_index(colour) {
            legible[i / 64] |= 1u64 << (i % 64);
            for (bit, plane) in planes.iter_mut().enumerate() {
                if (index >> bit) & 1 == 1 {
                    plane[i / 64] |= 1u64 << (i % 64);
                }
            }
        }
    }

    let mut conflict = vec![false; len];
    for distance in 1..len {
        let word_shift = distance / 64;
        let bit_shift = (distance % 64) as u32;
        for w in 0..words {
            let mut differ = 0u64;
            for plane in &planes {
                differ |= plane[w] ^ shifted_word(plane, w, word_shift, bit_shift);
            }
            let both_legible = legible[w] & shifted_word(&legible, w, word_shift, bit_shift);
            if differ & both_legible != 0 {
                conflict[distance] = true;
                break; // one witness word is enough for this distance
            }
        }
    }
    conflict
}

/// The smallest `p` in `1..=len` with no multiple inside `conflict`.
///
/// `p` is infeasible exactly when some residue class holds two different legible
/// colours, i.e. exactly when two such positions sit a multiple of `p` apart, so a
/// clean scan over the multiples proves `p` feasible. `p = len` has no multiple below
/// `len`, so the loop always returns.
fn period_from_conflicts(conflict: &[bool], len: usize) -> usize {
    for p in 1..=len {
        let mut feasible = true;
        let mut multiple = p;
        while multiple < len {
            if conflict[multiple] {
                feasible = false;
                break;
            }
            multiple += p;
        }
        if feasible {
            return p;
        }
    }
    len
}

/// Fewest printer instructions for one whole barcode, via the conflict sieve. Agrees
/// with [`min_instructions`] but its cost is word-parallel, which matters at the
/// part 2 barcode's length.
pub fn min_period(barcode: &[u8]) -> usize {
    if barcode.is_empty() {
        return 0;
    }
    let conflict = conflict_distances(barcode);
    period_from_conflicts(&conflict, barcode.len())
}

/// Fewest printer instructions for the single barcode hidden in `text` (part 2).
pub fn giant_instructions(text: &str) -> usize {
    min_period(giant_barcode(text).as_bytes())
}

/// A pattern of length `p` that prints `barcode` if any exists: the first legible
/// colour of each residue class, `r` where the class is unconstrained.
pub fn canonical_pattern(barcode: &str, p: usize) -> String {
    if p == 0 {
        return String::new();
    }
    let mut pattern = vec![b'r'; p];
    let mut fixed = vec![false; p];
    for (i, &colour) in barcode.as_bytes().iter().enumerate() {
        if colour == b'?' {
            continue;
        }
        let class = i % p;
        if !fixed[class] {
            pattern[class] = colour;
            fixed[class] = true;
        }
    }
    // SAFETY of the round trip: the bytes come from ASCII barcode text or `b'r'`.
    String::from_utf8(pattern).expect("pattern bytes are ASCII")
}

/// Whether repeating `pattern` (truncated to the barcode's length) matches every
/// legible character of `barcode`.
pub fn reproduces(pattern: &str, barcode: &str) -> bool {
    let pattern = pattern.as_bytes();
    if pattern.is_empty() {
        return barcode.is_empty();
    }
    barcode
        .as_bytes()
        .iter()
        .enumerate()
        .all(|(i, &colour)| colour == b'?' || pattern[i % pattern.len()] == colour)
}

