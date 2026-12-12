use std::fmt;

/// Item number fed into the logistics software for part 1.
pub const PART1_START: i64 = 2026;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    /// `acc = acc + N`
    Add(i64),
    /// `acc = X - acc`
    Sub(i64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Guard {
    /// `if acc < Y`
    Lt(i64),
    /// `if acc > Y`
    Gt(i64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Instr {
    pub op: Op,
    pub guard: Option<Guard>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    /// 1-based line number in the input text.
    pub line: usize,
    pub text: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: cannot parse {:?}", self.line, self.text)
    }
}

impl std::error::Error for ParseError {}

pub fn parse(text: &str) -> Result<Vec<Instr>, ParseError> {
    let mut program = Vec::new();
    for (idx, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let instr = parse_line(line).ok_or_else(|| ParseError {
            line: idx + 1,
            text: line.to_string(),
        })?;
        program.push(instr);
    }
    Ok(program)
}

fn parse_line(line: &str) -> Option<Instr> {
    let (body, guard) = match line.split_once(" if acc ") {
        Some((body, cond)) => (body, Some(parse_guard(cond)?)),
        None => (line, None),
    };
    let rest = body.strip_prefix("acc = ")?;
    let op = match rest.strip_prefix("acc + ") {
        Some(n) => Op::Add(n.parse().ok()?),
        None => Op::Sub(rest.strip_suffix(" - acc")?.parse().ok()?),
    };
    Some(Instr { op, guard })
}

fn parse_guard(cond: &str) -> Option<Guard> {
    let (op, y) = cond.split_once(' ')?;
    let y: i64 = y.parse().ok()?;
    match op {
        "<" => Some(Guard::Lt(y)),
        ">" => Some(Guard::Gt(y)),
        _ => None,
    }
}

/// Runs the program once from `start`. Guards compare the accumulator as it
/// is before the instruction; comparisons are strict.
pub fn run(program: &[Instr], start: i64) -> i64 {
    let mut acc = start;
    for instr in program {
        let fires = match instr.guard {
            None => true,
            Some(Guard::Lt(y)) => acc < y,
            Some(Guard::Gt(y)) => acc > y,
        };
        if !fires {
            continue;
        }
        acc = match instr.op {
            Op::Add(n) => acc.checked_add(n).expect("accumulator overflow"),
            Op::Sub(x) => x.checked_sub(acc).expect("accumulator overflow"),
        };
    }
    acc
}

/// Item number whose location IDs part 2 counts.
pub const PART2_TARGET: i64 = 2026;

/// Inclusive integer interval `(lo, hi)` with `lo <= hi`.
type Interval = (i64, i64);

/// Start values for which the guard holds, i.e. the instruction fires.
fn fire_range(guard: Option<Guard>) -> Interval {
    match guard {
        None => (i64::MIN, i64::MAX),
        Some(Guard::Lt(y)) => (i64::MIN, y - 1),
        Some(Guard::Gt(y)) => (y + 1, i64::MAX),
    }
}

/// Values for which the guard fails, i.e. the instruction is skipped.
/// The bound `y` itself always belongs here (strict comparison).
fn pass_range(guard: Option<Guard>) -> Option<Interval> {
    match guard {
        None => None,
        Some(Guard::Lt(y)) => Some((y, i64::MAX)),
        Some(Guard::Gt(y)) => Some((i64::MIN, y)),
    }
}

fn intersect(a: Interval, b: Interval) -> Option<Interval> {
    let lo = a.0.max(b.0);
    let hi = a.1.min(b.1);
    (lo <= hi).then_some((lo, hi))
}

/// Sorts and merges overlapping or adjacent intervals in place.
fn normalise(set: &mut Vec<Interval>) {
    set.sort_unstable();
    set.dedup_by(|cur, prev| {
        if cur.0 <= prev.1 + 1 {
            prev.1 = prev.1.max(cur.1);
            true
        } else {
            false
        }
    });
}

/// All start values `s` with `run(program, s) == target`, as a normalised
/// interval set. Walks the program backwards, pulling the set back through
/// each instruction's pass piece (identity) and fire piece (inverse op,
/// then filtered by the guard on the inverted value).
pub fn preimage(program: &[Instr], target: i64) -> Vec<Interval> {
    let mut set = vec![(target, target)];
    let mut next = Vec::new();
    for instr in program.iter().rev() {
        let fire = fire_range(instr.guard);
        let pass = pass_range(instr.guard);
        next.clear();
        for &iv in &set {
            if let Some(p) = pass.and_then(|r| intersect(iv, r)) {
                next.push(p);
            }
            let inv = match instr.op {
                Op::Add(n) => (
                    iv.0.checked_sub(n).expect("preimage overflow"),
                    iv.1.checked_sub(n).expect("preimage overflow"),
                ),
                Op::Sub(x) => (
                    x.checked_sub(iv.1).expect("preimage overflow"),
                    x.checked_sub(iv.0).expect("preimage overflow"),
                ),
            };
            if let Some(f) = intersect(inv, fire) {
                next.push(f);
            }
            // Fire filter applied after inversion: the guard tests the pre-instruction value.
        }
        normalise(&mut next);
        std::mem::swap(&mut set, &mut next);
    }
    set
}

/// Number of start values `s` with `run(program, s) == target`.
pub fn count_preimage(program: &[Instr], target: i64) -> u64 {
    preimage(program, target)
        .iter()
        .map(|&(lo, hi)| (hi - lo) as u64 + 1)
        .sum()
}
