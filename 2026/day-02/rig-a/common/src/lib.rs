/// Index of a waypoint color in the repeating `roygbv` cycle.
pub fn color_index(c: char) -> Option<u8> {
    "roygbv".find(c).map(|i| i as u8)
}

/// Distance from color `from` to the next waypoint of color `to` (1..=6).
pub fn step(from: u8, to: u8) -> u64 {
    match (to as u64 + 6 - from as u64) % 6 {
        0 => 6,
        d => d,
    }
}

/// Total distance travelled by `program`, starting at a red waypoint.
pub fn total_distance(program: &str) -> u64 {
    let mut cur = 0u8;
    let mut total = 0u64;
    for ch in program.chars().filter(|c| !c.is_whitespace()) {
        let next = color_index(ch).unwrap_or_else(|| panic!("unexpected character {ch:?}"));
        total += step(cur, next);
        cur = next;
    }
    total
}

/// Part 2: total distance when the program's colors are rearranged greedily,
/// always taking the available color that moves the robot furthest.
pub fn greedy_distance(program: &str) -> u64 {
    let mut counts = [0u64; 6];
    for ch in program.chars().filter(|c| !c.is_whitespace()) {
        let i = color_index(ch).unwrap_or_else(|| panic!("unexpected character {ch:?}"));
        counts[i as usize] += 1;
    }
    let mut remaining: u64 = counts.iter().sum();
    let mut cur = 0u8;
    let mut total = 0u64;
    while remaining > 0 {
        // Preference: cur (6), cur-1 (5), ..., cur+1 (1).
        let next = (0..6u8)
            .map(|k| (cur + 6 - k) % 6)
            .find(|&t| counts[t as usize] > 0)
            .expect("some color remains");
        total += step(cur, next);
        counts[next as usize] -= 1;
        remaining -= 1;
        cur = next;
    }
    total
}

