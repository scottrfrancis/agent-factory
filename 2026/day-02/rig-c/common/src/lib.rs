//! Advent of Code 2026, Day 2: Fulminating Farmland.

/// Error hit while turning a program into instructions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParseError {
    /// The offending byte.
    pub byte: u8,
    /// Its offset in the program (after whitespace stripping).
    pub offset: usize,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "invalid instruction {:?} at offset {}",
            self.byte as char, self.offset
        )
    }
}

impl std::error::Error for ParseError {}

/// Length of the repeating waypoint pattern `roygbv`.
const PERIOD: usize = 6;

/// Colour index of an instruction byte in the period `roygbv`, or `None`.
fn colour_index(byte: u8) -> Option<u8> {
    match byte {
        b'r' => Some(0),
        b'o' => Some(1),
        b'y' => Some(2),
        b'g' => Some(3),
        b'b' => Some(4),
        b'v' => Some(5),
        _ => None,
    }
}

/// Total distance the robot travels starting on a red waypoint, following
/// `program` over the infinitely repeating waypoint strip `roygbvroygbv...`.
pub fn travel_distance(program: &str) -> Result<u64, ParseError> {
    let mut total: u64 = 0;
    let mut colour: u8 = 0; // the robot starts on a red waypoint

    for (offset, byte) in program
        .bytes()
        .filter(|byte| !byte.is_ascii_whitespace())
        .enumerate()
    {
        let target = colour_index(byte).ok_or(ParseError { byte, offset })?;
        // Distance to the next waypoint of `target`: the forward gap in the
        // period, or a whole period when it is the colour we stand on.
        let step = (target + 6 - colour) % 6;
        total += u64::from(if step == 0 { 6 } else { step });
        colour = target;
    }

    Ok(total)
}

/// The letter of a colour index in the period `roygbv`.
fn colour_letter(colour: u8) -> char {
    [b'r', b'o', b'y', b'g', b'b', b'v'][usize::from(colour)] as char
}

/// Rearrange `program` so that, at every move, the robot gets the instruction
/// that carries it furthest among the instructions still unused. Starting from
/// a red waypoint, the result is a permutation of `program`.
pub fn rearrange(program: &str) -> Result<String, ParseError> {
    // Only the multiset of colours can be rearranged, so counts are all we track.
    let mut counts = [0u32; PERIOD];
    let mut length = 0usize;
    for (offset, byte) in program
        .bytes()
        .filter(|byte| !byte.is_ascii_whitespace())
        .enumerate()
    {
        counts[usize::from(colour_index(byte).ok_or(ParseError { byte, offset })?)] += 1;
        length += 1;
    }

    let mut colour: u8 = 0; // the robot starts on a red waypoint
    let mut rearranged = String::with_capacity(length);
    for _ in 0..length {
        // A move of `step` lands on colour `(colour + step) % 6`, so scanning the
        // step sizes from 6 down to 1 visits the six colours in order of how far
        // they would carry the robot. The map step -> colour is a bijection, so
        // there is never a tie to break, and while instructions remain at least
        // one step size has a non-empty target colour.
        let step = (1u8..=PERIOD as u8)
            .rev()
            .find(|step| counts[usize::from((colour + step) % PERIOD as u8)] > 0)
            .expect("an instruction is still unused");
        let target = (colour + step) % PERIOD as u8;
        counts[usize::from(target)] -= 1;
        rearranged.push(colour_letter(target));
        colour = target;
    }

    Ok(rearranged)
}

/// Distance travelled by the best rearrangement of `program` (part 2): score the
/// greedily rearranged program with the part 1 walk.
pub fn rearranged_distance(program: &str) -> Result<u64, ParseError> {
    travel_distance(&rearrange(program)?)
}

