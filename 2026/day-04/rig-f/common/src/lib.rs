//! Shared barcode-printing solver.

/// Color index for an illegible position (`?`).
const WILD: u8 = 6;

/// Parses a barcode into a color index per legible position, `WILD` for `?`.
fn parse(barcode: &str) -> Vec<u8> {
    barcode
        .bytes()
        .map(|byte| match byte {
            b'r' => 0,
            b'o' => 1,
            b'y' => 2,
            b'g' => 3,
            b'b' => 4,
            b'v' => 5,
            _ => WILD,
        })
        .collect()
}

/// Minimum number of printer instructions needed to reproduce `barcode`.
///
/// An instruction length `L` is feasible iff every residue class modulo `L` is
/// monochromatic: position `i` is printed with instruction `i mod L`, so two
/// legible positions with different colors can only both be satisfied when
/// they do not share a residue class, i.e. when `L` divides their difference.
/// `L = barcode.len()` is always feasible, so a minimum always exists.
pub fn min_instructions(barcode: &str) -> usize {
    fewest_instructions(&parse(barcode))
}

/// Minimum number of instructions for a parsed barcode; `WILD` marks a `?`.
fn fewest_instructions(colors: &[u8]) -> usize {
    (1..=colors.len())
        .find(|&length| residue_consistent(colors, length))
        .unwrap_or(0)
}

/// Whether every residue class modulo `length` holds at most one color.
fn residue_consistent(colors: &[u8], length: usize) -> bool {
    let mut first_color = vec![WILD; length];
    for (position, &color) in colors.iter().enumerate() {
        if color == WILD {
            continue;
        }
        let seen = &mut first_color[position % length];
        if *seen == WILD {
            *seen = color;
        } else if *seen != color {
            return false;
        }
    }
    true
}

/// Sum of `min_instructions` over every non-empty line of `input`.
pub fn total_instructions(input: &str) -> u64 {
    input
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| min_instructions(line) as u64)
        .sum()
}

/// Part 2: solves the single giant barcode hidden in `document`.
///
/// The document's newlines are spurious, so every whitespace character is
/// removed (including a trailing newline) and the remaining characters form
/// one barcode, solved with the same printer rules as Part 1.
pub fn joined_instructions(document: &str) -> usize {
    let mut barcode = String::with_capacity(document.len());
    for character in document.chars() {
        if !character.is_whitespace() {
            barcode.push(character);
        }
    }
    min_instructions(&barcode)
}

