//! Shared helpers for Advent of Code 2026, day 2 (Fulminating Farmland).
//!
//! The waypoint line `roygbvroygbv...` has period 6, so a position is fully
//! described by its colour index in `roygbv`; the robot's every move is the
//! smallest strictly positive offset that carries it to the requested colour.

/// A byte in the program that is not one of the six waypoint colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParseError {
    /// Offset of the offending byte within the trimmed program.
    pub offset: usize,
    /// The offending byte.
    pub byte: u8,
}

/// Length of the repeating colour cycle.
pub const PERIOD: usize = 6;

pub const RED: u8 = 0;
pub const ORANGE: u8 = 1;
pub const YELLOW: u8 = 2;
pub const GREEN: u8 = 3;
pub const BLUE: u8 = 4;
pub const VIOLET: u8 = 5;

/// Parse a program into one colour index per instruction.
///
/// Surrounding whitespace is not part of the program; any other byte outside
/// `roygbv` is an error rather than something to skip.
pub fn parse(input: &str) -> Result<Vec<u8>, ParseError> {
    let program = input.trim();
    let mut instructions = Vec::with_capacity(program.len());
    for (offset, byte) in program.bytes().enumerate() {
        instructions.push(match byte {
            b'r' => RED,
            b'o' => ORANGE,
            b'y' => YELLOW,
            b'g' => GREEN,
            b'b' => BLUE,
            b'v' => VIOLET,
            _ => return Err(ParseError { offset, byte }),
        });
    }
    Ok(instructions)
}

/// Distance from a waypoint of colour `from` to the very next waypoint of
/// colour `to`: the smallest `d >= 1` with `from + d == to (mod PERIOD)`.
pub fn distance(from: u8, to: u8) -> usize {
    let from = from as usize % PERIOD;
    let to = to as usize % PERIOD;
    (to + PERIOD - from - 1) % PERIOD + 1
}

/// Total distance the robot travels following `program`, starting on a red
/// waypoint: a left-to-right fold carrying the current colour.
pub fn travel(program: &[u8]) -> usize {
    let mut here = RED;
    let mut total = 0;
    for &to in program {
        total += distance(here, to);
        here = to;
    }
    total
}

/// How many instructions of each colour the program holds, indexed by colour.
///
/// Part 2 discards the program's order and keeps only this tally, which is the
/// full state of what the Elves can still type.
pub fn counts(program: &[u8]) -> [usize; PERIOD] {
    let mut tally = [0usize; PERIOD];
    for &colour in program {
        tally[colour as usize % PERIOD] += 1;
    }
    tally
}

/// The available colour that moves the robot furthest from `here`, or `None`
/// when no instruction is left.
///
/// `distance(here, _)` is a bijection onto `1..=PERIOD`, so the winner is
/// unique; walking backwards from `here` visits the colours in strictly
/// decreasing distance, `colour (here - k) mod PERIOD` costing exactly
/// `PERIOD - k`. The first colour with instructions left is therefore the
/// best, with no comparisons and no tie-break.
pub fn best_from(here: u8, counts: &[usize; PERIOD]) -> Option<u8> {
    let here = here as usize % PERIOD;
    (0..PERIOD)
        .map(|k| (here + PERIOD - k) % PERIOD)
        .find(|&colour| counts[colour] > 0)
        .map(|colour| colour as u8)
}

/// The Elves' trick: rearrange the program so every instruction moves the robot
/// as far as possible, returning the rearranged program.
///
/// Each step spends one instruction of `best_from`'s colour, so the result is a
/// permutation of the input's multiset.
pub fn rearrange(program: &[u8]) -> Vec<u8> {
    let mut left = counts(program);
    let mut here = RED;
    let mut arranged = Vec::with_capacity(program.len());
    while let Some(to) = best_from(here, &left) {
        left[to as usize] -= 1;
        arranged.push(to);
        here = to;
    }
    arranged
}

/// Total distance travelled by the rearranged program: part 1's fold over the
/// arrangement the trick produces.
pub fn rearranged_total(program: &[u8]) -> usize {
    travel(&rearrange(program))
}
