pub fn travel_distance(program: &str) -> u64 {
    let mut current = 0u8;
    let mut total = 0;

    for color in program.bytes() {
        let target = match color {
            b'r' => 0,
            b'o' => 1,
            b'y' => 2,
            b'g' => 3,
            b'b' => 4,
            b'v' => 5,
            _ => panic!("invalid waypoint color"),
        };
        let step = (i16::from(target) - i16::from(current)).rem_euclid(6);
        let step = if step == 0 { 6 } else { step };
        total += step as u64;
        current = target;
    }

    total
}

pub fn rearranged_travel_distance(program: &str) -> u64 {
    let mut counts = [0usize; 6];
    for color in program.bytes() {
        let target = match color {
            b'r' => 0,
            b'o' => 1,
            b'y' => 2,
            b'g' => 3,
            b'b' => 4,
            b'v' => 5,
            _ => panic!("invalid waypoint color"),
        };
        counts[target as usize] += 1;
    }

    let mut remaining = program.len();
    let mut current = 0u8;
    let mut total = 0u64;

    while remaining > 0 {
        let mut best_target = 0u8;
        let mut best_step = 0;
        for target in 0..6u8 {
            if counts[target as usize] == 0 {
                continue;
            }
            let step = (i16::from(target) - i16::from(current)).rem_euclid(6);
            let step = if step == 0 { 6 } else { step };
            if step > best_step {
                best_target = target;
                best_step = step;
            }
        }

        total += best_step as u64;
        counts[best_target as usize] -= 1;
        current = best_target;
        remaining -= 1;
    }

    total
}
