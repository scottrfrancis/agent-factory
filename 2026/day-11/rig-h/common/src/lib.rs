use std::fmt;

#[derive(Debug, Clone)]
pub enum Condition {
    LessThan(i128),
    GreaterThan(i128),
}

#[derive(Debug, Clone)]
pub enum Instruction {
    Add { value: i128, condition: Option<Condition> },
    Replace { value: i128, condition: Option<Condition> },
}

impl fmt::Display for Instruction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Instruction::Add { value, condition } => {
                write!(f, "acc = acc + {}", value)?;
                if let Some(cond) = condition {
                    match cond {
                        Condition::LessThan(y) => write!(f, " if acc < {}", y)?,
                        Condition::GreaterThan(y) => write!(f, " if acc > {}", y)?,
                    }
                }
                Ok(())
            }
            Instruction::Replace { value, condition } => {
                write!(f, "acc = {} - acc", value)?;
                if let Some(cond) = condition {
                    match cond {
                        Condition::LessThan(y) => write!(f, " if acc < {}", y)?,
                        Condition::GreaterThan(y) => write!(f, " if acc > {}", y)?,
                    }
                }
                Ok(())
            }
        }
    }
}

pub fn parse_input(input: &str) -> Vec<Instruction> {
    input
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|line| parse_instruction(line.trim()))
        .collect()
}

fn parse_instruction(line: &str) -> Instruction {
    // Parse: "acc = acc + N" or "acc = acc + N if acc < Y" or "acc = X - acc" or "acc = X - acc if acc < Y"
    if line.contains("acc +") {
        // acc = acc + N [if acc < Y | if acc > Y]
        let after_eq = line.strip_prefix("acc = acc + ").unwrap_or_else(|| {
            // Could be "acc = acc + -N"
            panic!("Failed to parse add instruction: {}", line)
        });
        let (value_str, condition) = if after_eq.contains("if acc <") {
            let parts: Vec<&str> = after_eq.splitn(2, "if acc <").collect();
            (parts[0].trim(), Some(Condition::LessThan(parts[1].trim().parse().unwrap())))
        } else if after_eq.contains("if acc >") {
            let parts: Vec<&str> = after_eq.splitn(2, "if acc >").collect();
            (parts[0].trim(), Some(Condition::GreaterThan(parts[1].trim().parse().unwrap())))
        } else {
            (after_eq, None)
        };
        let value: i128 = value_str.parse().unwrap();
        Instruction::Add { value, condition }
    } else {
        // acc = X - acc [if acc < Y | if acc > Y]
        let after_eq = line.strip_prefix("acc = ").unwrap_or_else(|| {
            panic!("Failed to parse replace instruction: {}", line)
        });
        let (value_str, condition) = if after_eq.contains("if acc <") {
            let parts: Vec<&str> = after_eq.splitn(2, "if acc <").collect();
            (parts[0].trim().strip_suffix(" - acc").unwrap().trim(), Some(Condition::LessThan(parts[1].trim().parse().unwrap())))
        } else if after_eq.contains("if acc >") {
            let parts: Vec<&str> = after_eq.splitn(2, "if acc >").collect();
            (parts[0].trim().strip_suffix(" - acc").unwrap().trim(), Some(Condition::GreaterThan(parts[1].trim().parse().unwrap())))
        } else {
            let val = after_eq.strip_suffix(" - acc").unwrap().trim();
            (val, None)
        };
        let value: i128 = value_str.parse().unwrap();
        Instruction::Replace { value, condition }
    }
}

pub fn run_program(program: &[Instruction], start: i128) -> i128 {
    let mut acc = start;
    for instr in program {
        match instr {
            Instruction::Add { value, condition } => {
                let should_run = match condition {
                    Some(Condition::LessThan(y)) => acc < *y,
                    Some(Condition::GreaterThan(y)) => acc > *y,
                    None => true,
                };
                if should_run {
                    acc += value;
                }
            }
            Instruction::Replace { value, condition } => {
                let should_run = match condition {
                    Some(Condition::LessThan(y)) => acc < *y,
                    Some(Condition::GreaterThan(y)) => acc > *y,
                    None => true,
                };
                if should_run {
                    acc = *value - acc;
                }
            }
        }
    }
    acc
}

/// Interval representing a contiguous range of integers [lo, hi].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Interval {
    lo: i128,
    hi: i128,
}

impl Interval {
    fn new(lo: i128, hi: i128) -> Option<Interval> {
        if lo <= hi {
            Some(Interval { lo, hi })
        } else {
            None
        }
    }

    fn count(&self) -> i128 {
        self.hi - self.lo + 1
    }

}

/// Find all pre-images of `target` under the program, returning the count.
/// Works backwards through the program, tracking sets of intervals.
pub fn find_preimage_count(program: &[Instruction], target: i128) -> i128 {
    // Start with a single interval containing just the target
    let mut intervals: Vec<Interval> = vec![Interval::new(target, target).unwrap()];

    for instr in program.iter().rev() {
        let mut next_intervals: Vec<Interval> = Vec::new();

        match instr {
            Instruction::Add { value, condition } => {
                for &iv in &intervals {
                    if let Some(cond) = condition {
                        match cond {
                            Condition::LessThan(y) => {
                                // Condition: x < y, where x is the pre-image
                                // If held: y_target = x + value, x = y_target - value, condition: x < Y
                                //   => y_target - value < Y => y_target < Y + value
                                // If not held: y_target = x, condition: x >= Y => y_target >= Y
                                // Split target interval at Y + value (for "held") and Y (for "not held")
                                let split_held = *y + value; // y_target < split_held means condition held
                                let split_identity = *y;    // y_target >= Y means condition didn't hold

                                // "Condition held" branch: x = y_target - value
                                // We need y_target < Y + value AND y_target >= iv.lo
                                let held_lo = iv.lo;
                                let held_hi = (iv.hi).min(split_held - 1);
                                if held_lo <= held_hi {
                                    if let Some(inv) = Interval::new(held_lo - value, held_hi - value) {
                                        next_intervals.push(inv);
                                    }
                                }
                                // "Condition didn't hold" branch: x = y_target
                                // We need y_target >= Y AND y_target <= iv.hi
                                let id_lo = iv.lo.max(split_identity);
                                let id_hi = iv.hi;
                                if id_lo <= id_hi {
                                    next_intervals.push(Interval { lo: id_lo, hi: id_hi });
                                }
                            }
                            Condition::GreaterThan(y) => {
                                // Condition: x > y
                                // If held: y_target = x + value, x = y_target - value, condition: x > Y
                                //   => y_target - value > Y => y_target > Y + value
                                // If not held: y_target = x, condition: x <= Y => y_target <= Y
                                let split_held = *y + value + 1; // y_target > split_held - 1
                                let split_identity = *y;

                                let held_lo = iv.lo.max(split_held);
                                let held_hi = iv.hi;
                                if held_lo <= held_hi {
                                    if let Some(inv) = Interval::new(held_lo - value, held_hi - value) {
                                        next_intervals.push(inv);
                                    }
                                }
                                let id_lo = iv.lo;
                                let id_hi = iv.hi.min(split_identity);
                                if id_lo <= id_hi {
                                    next_intervals.push(Interval { lo: id_lo, hi: id_hi });
                                }
                            }
                        }
                    } else {
                        // No condition: always applies, inverse is subtract
                        if let Some(inv) = Interval::new(iv.lo - value, iv.hi - value) {
                            next_intervals.push(inv);
                        }
                    }
                }
            }
            Instruction::Replace { value, condition } => {
                for &iv in &intervals {
                    if let Some(cond) = condition {
                        match cond {
                            Condition::LessThan(y) => {
                                // Condition: x < y
                                // If held: y_target = X - x, x = X - y_target, condition: x < Y
                                //   => X - y_target < Y => y_target > X - Y
                                // If not held: y_target = x, condition: x >= Y => y_target >= Y
                                let split_held = *value - *y + 1; // y_target > X - Y means condition held
                                let split_identity = *y;

                                // "Condition held" branch: x = X - y_target, x ∈ [X - iv.hi, X - iv.lo]
                                let held_lo = iv.lo.max(split_held);
                                let held_hi = iv.hi;
                                if held_lo <= held_hi {
                                    // x = X - y for y in [held_lo, held_hi], so x ∈ [X - held_hi, X - held_lo]
                                    if let Some(inv) = Interval::new(*value - held_hi, *value - held_lo) {
                                        next_intervals.push(inv);
                                    }
                                }
                                // "Condition didn't hold" branch: x = y_target
                                let id_lo = iv.lo.max(split_identity);
                                let id_hi = iv.hi;
                                if id_lo <= id_hi {
                                    next_intervals.push(Interval { lo: id_lo, hi: id_hi });
                                }
                            }
                            Condition::GreaterThan(y) => {
                                // Condition: x > y
                                // If held: y_target = X - x, x = X - y_target, condition: x > Y
                                //   => X - y_target > Y => y_target < X - Y
                                // If not held: y_target = x, condition: x <= Y => y_target <= Y
                                let split_held = *value - *y - 1; // y_target < X - Y means condition held
                                let split_identity = *y;

                                let held_lo = iv.lo;
                                let held_hi = iv.hi.min(split_held);
                                if held_lo <= held_hi {
                                    if let Some(inv) = Interval::new(*value - held_hi, *value - held_lo) {
                                        next_intervals.push(inv);
                                    }
                                }
                                let id_lo = iv.lo;
                                let id_hi = iv.hi.min(split_identity);
                                if id_lo <= id_hi {
                                    next_intervals.push(Interval { lo: id_lo, hi: id_hi });
                                }
                            }
                        }
                    } else {
                        // No condition: always applies, inverse is X - y
                        if let Some(inv) = Interval::new(*value - iv.hi, *value - iv.lo) {
                            next_intervals.push(inv);
                        }
                    }
                }
            }
        }

        // Merge overlapping intervals
        intervals = merge_intervals(next_intervals);
    }

    intervals.iter().map(|iv| iv.count()).sum()
}

fn merge_intervals(mut intervals: Vec<Interval>) -> Vec<Interval> {
    if intervals.is_empty() {
        return intervals;
    }
    intervals.sort_by_key(|iv| (iv.lo, iv.hi));
    let mut merged: Vec<Interval> = Vec::new();
    for iv in intervals {
        if let Some(last) = merged.last_mut() {
            if iv.lo <= last.hi + 1 {
                // Overlapping or adjacent intervals
                last.hi = last.hi.max(iv.hi);
            } else {
                merged.push(iv);
            }
        } else {
            merged.push(iv);
        }
    }
    merged
}

