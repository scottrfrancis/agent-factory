//! Day 2: Fulminating Farmland — robot traveling along repeating `roygbv` waypoints.

/// A waypoint color as its index in the repeating `roygbv` pattern (0..=5).
pub type Color = u8;

/// Number of colors in the repeating waypoint pattern.
pub const PERIOD: u8 = 6;

/// Maps a color letter to its index in `roygbv`.
pub fn color_index(ch: char) -> Option<Color> {
    match ch {
        'r' => Some(0),
        'o' => Some(1),
        'y' => Some(2),
        'g' => Some(3),
        'b' => Some(4),
        'v' => Some(5),
        _ => None,
    }
}

/// Parses a program into color indices, trimming surrounding whitespace.
pub fn parse(input: &str) -> Result<Vec<Color>, String> {
    input
        .trim()
        .chars()
        .enumerate()
        .map(|(i, ch)| {
            color_index(ch).ok_or_else(|| format!("invalid color {ch:?} at offset {i}"))
        })
        .collect()
}

/// Distance from a waypoint of color `from` to the next waypoint of color `to` (1..=6).
pub fn step_distance(from: Color, to: Color) -> u64 {
    u64::from((to + PERIOD - 1 - from) % PERIOD) + 1
}

/// Total distance traveled by a program, starting at a red waypoint.
pub fn total_distance(program: &[Color]) -> u64 {
    program
        .iter()
        .fold((0u8, 0u64), |(cur, total), &t| (t, total + step_distance(cur, t)))
        .1
}

/// Parses and solves part 1.
pub fn solve(input: &str) -> Result<u64, String> {
    parse(input).map(|program| total_distance(&program))
}

/// Rearranges a program greedily so each move, starting at red, is as long as possible.
///
/// From color `c`, the distances to `c, c-1, c-2, ...` (mod 6) are `6, 5, 4, ...`,
/// so the best remaining instruction is the first one available in that order.
pub fn rearrange(program: &[Color]) -> Vec<Color> {
    let mut counts = [0usize; PERIOD as usize];
    for &c in program {
        counts[usize::from(c)] += 1;
    }
    let mut cur: Color = 0;
    let mut out = Vec::with_capacity(program.len());
    for _ in 0..program.len() {
        let next = (0..PERIOD)
            .map(|k| (cur + PERIOD - k) % PERIOD)
            .find(|&t| counts[usize::from(t)] > 0)
            .expect("an instruction remains while out is shorter than program");
        counts[usize::from(next)] -= 1;
        out.push(next);
        cur = next;
    }
    out
}

/// Parses and solves part 2: total distance of the greedily rearranged program.
pub fn solve_part2(input: &str) -> Result<u64, String> {
    parse(input).map(|program| total_distance(&rearrange(&program)))
}

