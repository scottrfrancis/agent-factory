use regex::Regex;

#[derive(Debug)]
pub enum Op {
    AddAcc(i64),       // acc = acc + X
    SubAcc(i64),       // acc = X - acc
}

#[derive(Debug)]
pub enum Cond {
    LessThan(i64),
    GreaterThan(i64),
}

#[derive(Debug)]
pub struct Instruction {
    pub op: Op,
    pub cond: Option<Cond>,
}

pub fn parse_program(input: &str) -> Vec<Instruction> {
    let re_add = Regex::new(
        r"^acc = acc \+ (-?\d+)(?:\s+if\s+acc\s*([<>])\s*(-?\d+))?$",
    )
    .unwrap();
    let re_sub = Regex::new(
        r"^acc = (-?\d+) - acc(?:\s+if\s+acc\s*([<>])\s*(-?\d+))?$",
    )
    .unwrap();

    let mut instructions = Vec::new();
    for line in input.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(c) = re_add.captures(line) {
            let val: i64 = c.get(1).unwrap().as_str().parse().unwrap();
            let cond = parse_cond(&c);
            instructions.push(Instruction {
                op: Op::AddAcc(val),
                cond,
            });
        } else if let Some(c) = re_sub.captures(line) {
            let val: i64 = c.get(1).unwrap().as_str().parse().unwrap();
            let cond = parse_cond(&c);
            instructions.push(Instruction {
                op: Op::SubAcc(val),
                cond,
            });
        }
    }
    instructions
}

fn parse_cond(captures: &regex::Captures) -> Option<Cond> {
    if captures.get(2).is_none() {
        return None;
    }
    let op = captures.get(2).unwrap().as_str();
    let val: i64 = captures.get(3).unwrap().as_str().parse().unwrap();
    if op == "<" {
        Some(Cond::LessThan(val))
    } else {
        Some(Cond::GreaterThan(val))
    }
}

pub fn run(program: &[Instruction], start: i64) -> i64 {
    let mut acc = start;
    for instr in program {
        let should_run = match &instr.cond {
            None => true,
            Some(Cond::LessThan(y)) => acc < *y,
            Some(Cond::GreaterThan(y)) => acc > *y,
        };
        if !should_run {
            continue;
        }
        match &instr.op {
            Op::AddAcc(x) => acc = acc + x,
            Op::SubAcc(x) => acc = *x - acc,
        }
    }
    acc
}

/// A sorted, non-overlapping union of inclusive intervals [lo, hi] on i128.
#[derive(Debug, Clone)]
pub struct IntervalSet {
    intervals: Vec<(i128, i128)>,
}

impl IntervalSet {
    pub fn new() -> Self {
        IntervalSet {
            intervals: Vec::new(),
        }
    }

    pub fn singleton(v: i128) -> Self {
        IntervalSet {
            intervals: vec![(v, v)],
        }
    }

    pub fn is_empty(&self) -> bool {
        self.intervals.is_empty()
    }

    /// Merge overlapping/adjacent intervals. Returns self.
    pub fn merge(&mut self) {
        if self.intervals.is_empty() {
            return;
        }
        self.intervals.sort_by_key(|&(lo, _)| lo);
        let mut merged = Vec::with_capacity(self.intervals.len());
        let (mut lo, mut hi) = self.intervals[0];
        for &(l, h) in &self.intervals[1..] {
            if l <= hi + 1 {
                // overlapping or adjacent
                if h > hi {
                    hi = h;
                }
            } else {
                merged.push((lo, hi));
                lo = l;
                hi = h;
            }
        }
        merged.push((lo, hi));
        self.intervals = merged;
    }

    /// Count of integers in the set.
    pub fn count(&self) -> i128 {
        let mut total: i128 = 0;
        for &(lo, hi) in &self.intervals {
            total += hi - lo + 1;
        }
        total
    }
}

/// Apply a function to every interval in the set.
fn map_intervals(f: impl Fn((i128, i128)) -> (i128, i128), s: &IntervalSet) -> IntervalSet {
    IntervalSet {
        intervals: s.intervals.iter().map(|&iv| f(iv)).collect(),
    }
}

/// Compute the preimage of `target` under the program, working backwards.
/// Returns the set of starting values that produce `target` as final accumulator.
pub fn count_preimages(program: &[Instruction], target: i128) -> i128 {
    let mut t = IntervalSet::singleton(target);

    // Process instructions in reverse order
    for instr in program.iter().rev() {
        let (cond_held, cond_not_held) = match &instr.cond {
            None => (None, None),
            Some(Cond::LessThan(y)) => {
                let y = *y as i128;
                (
                    Some(IntervalSet {
                        intervals: vec![(i128::MIN, y - 1)],
                    }),
                    Some(IntervalSet { intervals: vec![(y, i128::MAX)] }),
                )
            }
            Some(Cond::GreaterThan(y)) => {
                let y = *y as i128;
                (
                    Some(IntervalSet {
                        intervals: vec![(y + 1, i128::MAX)],
                    }),
                    Some(IntervalSet { intervals: vec![(i128::MIN, y)] }),
                )
            }
        };

        let preimage = match &instr.op {
            Op::AddAcc(x) => {
                let x = *x as i128;
                // Forward: acc = acc + x (if cond), else acc = acc (identity)
                // Reverse:
                // - If cond held: preimage = {y - x : y ∈ T}
                // - If cond not held: preimage = T ∩ {x : cond doesn't hold}
                let pre_cond = map_intervals(|(lo, hi)| (lo - x, hi - x), &t);
                let pre_cond = if let Some(ref cond_set) = cond_held {
                    intersect(&pre_cond, cond_set)
                } else {
                    // No condition: always applied, no identity branch
                    pre_cond
                };
                let pre_identity = if let Some(ref cond_set) = cond_not_held {
                    intersect(&t, cond_set)
                } else {
                    // No condition: no identity branch
                    IntervalSet::new()
                };
                union(&pre_cond, &pre_identity)
            }
            Op::SubAcc(x) => {
                let x = *x as i128;
                // Forward: acc = x - acc (if cond), else acc = acc (identity)
                // Reverse:
                // - If cond held: preimage = {x - y : y ∈ T} = [x - hi, x - lo]
                // - If cond not held: preimage = T ∩ {x : cond doesn't hold}
                let pre_cond = map_intervals(|(lo, hi)| (x - hi, x - lo), &t);
                let pre_cond = if let Some(ref cond_set) = cond_held {
                    intersect(&pre_cond, cond_set)
                } else {
                    // No condition: always applied, no identity branch
                    pre_cond
                };
                let pre_identity = if let Some(ref cond_set) = cond_not_held {
                    intersect(&t, cond_set)
                } else {
                    // No condition: no identity branch
                    IntervalSet::new()
                };
                union(&pre_cond, &pre_identity)
            }
        };

        t = preimage;
        t.merge();
    }

    t.count()
}

/// Merge two interval sets.
fn union(a: &IntervalSet, b: &IntervalSet) -> IntervalSet {
    let mut intervals = a.intervals.clone();
    intervals.extend(b.intervals.iter().cloned());
    IntervalSet { intervals }
}

/// Intersect two interval sets.
fn intersect(a: &IntervalSet, b: &IntervalSet) -> IntervalSet {
    let mut result = Vec::new();
    let mut i = 0usize;
    let mut j = 0usize;
    while i < a.intervals.len() && j < b.intervals.len() {
        let (alo, ahi) = a.intervals[i];
        let (blo, bhi) = b.intervals[j];
        let lo = alo.max(blo);
        let hi = ahi.min(bhi);
        if lo <= hi {
            result.push((lo, hi));
        }
        if ahi < bhi {
            i += 1;
        } else {
            j += 1;
        }
    }
    IntervalSet { intervals: result }
}

