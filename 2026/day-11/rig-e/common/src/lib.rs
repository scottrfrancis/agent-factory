//! Shared library for the Day 11 warehouse logistics program interpreter.
//!
//! The program is a straight-line sequence of instructions over a single
//! integer accumulator:
//!
//! ```text
//! acc = acc + X [if acc OP Y]
//! acc = X - acc [if acc OP Y]
//! ```

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    /// `acc = acc + X`
    Add(i64),
    /// `acc = X - acc`
    SubtractFrom(i64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Condition {
    LessThan(i64),
    GreaterThan(i64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Instruction {
    pub op: Op,
    pub condition: Option<Condition>,
}

/// Parse one instruction line (already trimmed, non-blank).
pub fn parse_line(line: &str) -> Result<Instruction, String> {
    let t: Vec<&str> = line.split_whitespace().collect();
    if t.len() != 5 && t.len() != 9 {
        return Err(format!("expected 5 or 9 tokens, got {}: {line:?}", t.len()));
    }
    if t[0] != "acc" || t[1] != "=" {
        return Err(format!("bad assignment: {line:?}"));
    }
    let operand = |s: &str| {
        s.parse::<i64>()
            .map_err(|e| format!("bad integer {s:?}: {e}"))
    };
    let op = if t[2] == "acc" && t[3] == "+" {
        Op::Add(operand(t[4])?)
    } else if t[3] == "-" && t[4] == "acc" {
        Op::SubtractFrom(operand(t[2])?)
    } else {
        return Err(format!("unknown instruction shape: {line:?}"));
    };
    let condition = if t.len() == 9 {
        if t[5] != "if" || t[6] != "acc" {
            return Err(format!("bad condition: {line:?}"));
        }
        let y = operand(t[8])?;
        Some(match t[7] {
            "<" => Condition::LessThan(y),
            ">" => Condition::GreaterThan(y),
            other => return Err(format!("unknown comparison {other:?}: {line:?}")),
        })
    } else {
        None
    };
    Ok(Instruction { op, condition })
}

/// Parse a whole program, ignoring blank lines.
pub fn parse_program(input: &str) -> Result<Vec<Instruction>, String> {
    input
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(parse_line)
        .collect()
}

/// Run the program starting from `initial_acc`, returning the final acc.
/// A guard compares the accumulator's value before its instruction applies.
pub fn run(initial_acc: i64, instructions: &[Instruction]) -> i64 {
    let mut acc = initial_acc;
    for instr in instructions {
        let applies = match instr.condition {
            None => true,
            Some(Condition::LessThan(y)) => acc < y,
            Some(Condition::GreaterThan(y)) => acc > y,
        };
        if applies {
            acc = match instr.op {
                Op::Add(x) => acc + x,
                Op::SubtractFrom(x) => x - acc,
            };
        }
    }
    acc
}

/// A set of integers, represented as sorted, disjoint, non-touching
/// inclusive intervals.
pub type Intervals = Vec<(i128, i128)>;

/// Stand-in bounds for the edges of the integer line. Every constant in a
/// puzzle program is around 1e14 and accumulated offsets stay trivially
/// small, so no genuine interval boundary or preimage can approach
/// ±2^120; an interval that *does* reach a sentinel therefore means the
/// true preimage set is unbounded (infinitely many location IDs), which
/// cannot be reported as a count.
const SENTINEL: i128 = 1 << 120;

/// Clamp every interval of `set` to `[lo, hi]`, dropping empties. The set
/// stays sorted and disjoint.
fn intersect_with(set: &Intervals, (lo, hi): (i128, i128)) -> Intervals {
    set.iter()
        .filter_map(|&(a, b)| {
            let (a2, b2) = (a.max(lo), b.min(hi));
            (a2 <= b2).then_some((a2, b2))
        })
        .collect()
}

/// Union of two sorted, disjoint sets, re-normalized so overlapping or
/// adjacent intervals merge.
fn union(a: &Intervals, b: &Intervals) -> Intervals {
    let mut all: Intervals = a.iter().chain(b.iter()).copied().collect();
    all.sort_unstable();
    let mut out: Intervals = Vec::with_capacity(all.len());
    for iv in all {
        match out.last_mut() {
            Some(l) if l.1 + 1 >= iv.0 => l.1 = l.1.max(iv.1),
            _ => out.push(iv),
        }
    }
    out
}

/// The accumulator values that land in `set` after `op` runs once.
/// `Add(x)` translates intervals by `-x`; `SubtractFrom(x)` reflects them
/// about `x/2` (which reverses their order, hence `.rev()`).
fn preimage_under_op(set: &Intervals, op: Op) -> Intervals {
    match op {
        Op::Add(x) => set.iter().map(|&(a, b)| (a - i128::from(x), b - i128::from(x))).collect(),
        Op::SubtractFrom(x) => set
            .iter()
            .rev()
            .map(|&(a, b)| (i128::from(x) - b, i128::from(x) - a))
            .collect(),
    }
}

/// Every integer whose run of the program ends at `target`, as a sorted
/// set of disjoint, non-touching intervals, or `None` when the preimage is
/// unbounded (infinitely many seeds).
///
/// The program is walked *backward*: starting from the singleton
/// `{target}`, each instruction is replaced by the exact set of
/// accumulator values that could have preceded it. A value reaches the set
/// either through the instruction itself, `op^{-1}(S) ∩ G`, or through the
/// guard's fallback, `S ∩ Gᶜ`, where `G` is the half-line on which the
/// (strict) guard holds. All of these are interval operations, so the set
/// stays a union of integer intervals throughout; consecutive seeds
/// coalesce into runs, so the preimage's total width can be enormous even
/// when the interval count stays modest.
pub fn preimage_intervals(target: i64, instructions: &[Instruction]) -> Option<Intervals> {
    let target = i128::from(target);
    let mut set: Intervals = vec![(target, target)];
    for instr in instructions.iter().rev() {
        let moved = preimage_under_op(&set, instr.op);
        set = match instr.condition {
            None => moved,
            Some(Condition::LessThan(y)) => {
                let y = i128::from(y);
                union(
                    &intersect_with(&moved, (-SENTINEL, y - 1)),
                    &intersect_with(&set, (y, SENTINEL)),
                )
            }
            Some(Condition::GreaterThan(y)) => {
                let y = i128::from(y);
                union(
                    &intersect_with(&moved, (y + 1, SENTINEL)),
                    &intersect_with(&set, (-SENTINEL, y)),
                )
            }
        };
    }
    if set.iter().any(|&(lo, hi)| lo == -SENTINEL || hi == SENTINEL) {
        return None;
    }
    Some(set)
}

/// The number of integers covered by an interval set.
pub fn interval_count(set: &Intervals) -> i128 {
    set.iter().map(|&(lo, hi)| hi - lo + 1).sum()
}
