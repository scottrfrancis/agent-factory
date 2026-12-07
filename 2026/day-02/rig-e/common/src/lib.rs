/// Parse a program string into target color indices (r=0, o=1, y=2, g=3, b=4, v=5).
/// Surrounding whitespace is ignored; any other byte panics.
pub fn parse(input: &str) -> Vec<u8> {
    input
        .trim()
        .bytes()
        .map(|b| match b {
            b'r' => 0,
            b'o' => 1,
            b'y' => 2,
            b'g' => 3,
            b'b' => 4,
            b'v' => 5,
            _ => panic!("invalid waypoint color: {:?}", b as char),
        })
        .collect()
}

/// Total distance traveled starting at position 0 (a red waypoint),
/// following each instruction to the very next waypoint of that color.
/// Waypoint colors repeat with period 6: position i has color index i % 6.
pub fn solve(colors: &[u8]) -> u64 {
    let mut pos: u64 = 0;
    let mut total: u64 = 0;
    for &t in colors {
        let t = u64::from(t);
        // Distance forward to the next position whose color matches. A 0
        // residue means the current waypoint already has that color, so the
        // *next* one is a full period away.
        let delta = match (t + 6 - pos % 6) % 6 {
            0 => 6,
            d => d,
        };
        pos += delta;
        total += delta;
    }
    total
}

/// Part 2: freely rearrange the instructions; at every move the robot
/// greedily uses a remaining instruction whose color takes it furthest.
/// From current color `c`, color `(c - k) mod 6` is worth `6 - k` steps
/// (with `k = 0` worth 6), so distances over distinct colors never tie and
/// the greedy pick is unique.
pub fn solve_part2(colors: &[u8]) -> u64 {
    let mut count = [0u64; 6];
    for &t in colors {
        count[usize::from(t)] += 1;
    }
    let mut c: u64 = 0; // current color, i.e. pos % 6 (starts on red)
    let mut total: u64 = 0;
    loop {
        // Probe colors in decreasing step length: k = 0 is the current
        // color itself (distance 6), k = 1 is the color one step behind in
        // the cycle (distance 5), down to k = 5 (distance 1).
        let pick = (0..6u64)
            .map(|k| ((c + 6 - k) % 6, if k == 0 { 6 } else { 6 - k }))
            .find(|&(t, _)| count[t as usize] > 0);
        match pick {
            None => break,          // no instructions left
            Some((t, d)) => {
                count[t as usize] -= 1;
                c = t; // landing on a color-t waypoint
                total += d;
            }
        }
    }
    total
}

