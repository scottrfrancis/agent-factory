//! Interpreter for the Day 11 "Sprawling Warehouse" logistics software.
//!
//! The program is a flat list of instructions over a single signed 64-bit
//! accumulator, executed top to bottom exactly once. Every instruction is an
//! affine map of slope ±1 — `acc ↦ acc + k` (translation) or `acc ↦ k − acc`
//! (reflection) — optionally preceded by a strict guard on the *current*
//! accumulator; a rejected guard is a complete no-op.

/// Guard comparator on the accumulator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cmp {
    /// `if acc < T` — fires iff `acc < T` (strict).
    Less,
    /// `if acc > T` — fires iff `acc > T` (strict).
    Greater,
}

/// The two instruction shapes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    /// `acc = acc + k`
    Add { k: i64 },
    /// `acc = k - acc` (constant first; not `acc - k`)
    Reflect { k: i64 },
}

/// One instruction: an op with an optional guard, tested on the accumulator
/// before the arithmetic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instr {
    pub op: Op,
    pub guard: Option<(Cmp, i64)>,
}

/// Fatal parse failure; `line` is the 1-based offending line number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub line: usize,
    pub message: String,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for ParseError {}

/// Parse a whole program, in source order. Any line that is not one of the
/// four legal shapes is fatal; the error carries the 1-based line number.
///
/// Legal shapes (single spaces, possibly a missing trailing newline, possibly
/// trailing whitespace):
/// - `acc = acc + k`
/// - `acc = k - acc`
/// - either of the above extended by ` if acc < T` or ` if acc > T`
pub fn parse(text: &str) -> Result<Vec<Instr>, ParseError> {
    let mut program = Vec::new();
    for (idx, line) in text.lines().enumerate() {
        let line_no = idx + 1;
        program.push(parse_line(line, line_no)?);
    }
    if program.is_empty() {
        return Err(ParseError {
            line: 1,
            message: "empty program".to_string(),
        });
    }
    Ok(program)
}

/// Parse one line into an `Instr`.
fn parse_line(line: &str, line_no: usize) -> Result<Instr, ParseError> {
    let t: Vec<&str> = line.split_whitespace().collect();
    let bad = |message: &str| ParseError {
        line: line_no,
        message: format!("{message} on line {line_no}: {line:?}"),
    };
    if t.is_empty() {
        return Err(bad("empty line"));
    }
    if t.len() != 5 && t.len() != 9 {
        return Err(bad("expected 5 or 9 tokens"));
    }
    if t[0] != "acc" || t[1] != "=" {
        return Err(bad("line must start with `acc =`"));
    }
    let op = if t[2] == "acc" && t[3] == "+" {
        Op::Add { k: parse_int(t[4], line_no)? }
    } else if t[3] == "-" && t[4] == "acc" {
        Op::Reflect { k: parse_int(t[2], line_no)? }
    } else {
        return Err(bad("unknown instruction shape"));
    };
    let guard = if t.len() == 9 {
        if t[5] != "if" || t[6] != "acc" {
            return Err(bad("guard must be `if acc < T` or `if acc > T`"));
        }
        let cmp = match t[7] {
            "<" => Cmp::Less,
            ">" => Cmp::Greater,
            _ => return Err(bad("guard comparator must be `<` or `>`")),
        };
        Some((cmp, parse_int(t[8], line_no)?))
    } else {
        None
    };
    Ok(Instr { op, guard })
}

/// Strict signed decimal integer: an optional leading `-` glued to at least one
/// digit, no `+`, no underscores, must fit in `i64`.
fn parse_int(tok: &str, line_no: usize) -> Result<i64, ParseError> {
    let (neg, digits) = match tok.strip_prefix('-') {
        Some(d) => (true, d),
        None => (false, tok),
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ParseError {
            line: line_no,
            message: format!("bad number {tok:?} on line {line_no}"),
        });
    }
    let mut v: i128 = 0;
    for b in digits.bytes() {
        v = v * 10 + i128::from(b - b'0');
    }
    if neg {
        v = -v;
    }
    i64::try_from(v).map_err(|_| ParseError {
        line: line_no,
        message: format!("number out of i64 range: {tok:?} on line {line_no}"),
    })
}

/// Execute `program` once, top to bottom, starting with `acc = seed`.
/// Pure: the same program and seed always give the same answer.
pub fn run(program: &[Instr], seed: i64) -> i64 {
    run_traced(program, seed).0
}

/// Same as [`run`], additionally returning one flag per instruction: `true` if
/// the instruction executed, `false` if its guard rejected it.
///
/// The guard is evaluated exactly once, against the accumulator *before* the
/// arithmetic, with a strict comparison; a rejected guard leaves the
/// accumulator untouched. Plain `i64` arithmetic is exact here: magnitudes
/// grow at most additively and the input stays far below the 64-bit bound.
pub fn run_traced(program: &[Instr], seed: i64) -> (i64, Vec<bool>) {
    let mut acc = seed;
    let mut trace = Vec::with_capacity(program.len());
    for instr in program {
        if let Some((cmp, threshold)) = instr.guard {
            let fired = match cmp {
                Cmp::Less => acc < threshold,
                Cmp::Greater => acc > threshold,
            };
            if !fired {
                trace.push(false);
                continue;
            }
        }
        trace.push(true);
        acc = match instr.op {
            Op::Add { k } => acc + k,
            Op::Reflect { k } => k - acc,
        };
    }
    (acc, trace)
}

// ---------------------------------------------------------------------------
// Part 2: which starting values produce a given final value?
//
// Running the program forward maps a start value to an end value. Every
// instruction is injective on the branch it takes — a translation or a
// reflection, both bijections of the integers — so the set of starts that end
// at a given target is built exactly, one instruction at a time, by walking the
// program backwards. Each step is a preimage:
//
//   pre(Y) = (Y ∩ reject) ∪ (op⁻¹(Y) ∩ accept)
//
// where `accept`/`reject` are the two half-lines the guard splits the line
// into. The only freedom is which branch a value takes, and both branches are
// affine isometries, so a union of integer intervals maps to a union of integer
// intervals: the set stays a sorted, disjoint, non-adjacent interval list.
// ---------------------------------------------------------------------------

/// A closed integer interval `[lo, hi]`, inclusive on both ends; `lo > hi` is
/// the empty interval. `i128` end points, because a bound is reflected about
/// 15-digit constants, nudged by ±1 at a guard threshold and compared after a
/// `+ 1` when runs are fused — all safe, but only at double width.
pub type Range = (i128, i128);

/// A half-line, used to intersect an interval list with the set of values a
/// guard accepts (or rejects).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Half {
    /// Every value.
    All,
    /// No value.
    Empty,
    /// `v >= at`
    AtLeast(i128),
    /// `v <= at`
    AtMost(i128),
}

/// Intersect a sorted interval list with a half-line, keeping it sorted.
pub fn clip(ranges: &[Range], half: Half) -> Vec<Range> {
    match half {
        Half::All => ranges.to_vec(),
        Half::Empty => Vec::new(),
        Half::AtLeast(lo) => ranges
            .iter()
            .filter_map(|&(l, h)| (h >= lo).then(|| (l.max(lo), h)))
            .collect(),
        Half::AtMost(hi) => ranges
            .iter()
            .filter_map(|&(l, h)| (l <= hi).then(|| (l, h.min(hi))))
            .collect(),
    }
}

/// Inverse image of an interval list under one instruction's op. `acc + k` is
/// a shift (order preserved); `k - acc` is a reflection (order reversed).
pub fn invert_op(ranges: &[Range], op: Op) -> Vec<Range> {
    let mut out: Vec<Range> = ranges
        .iter()
        .map(|&(l, h)| match op {
            Op::Add { k } => (l - k as i128, h - k as i128),
            Op::Reflect { k } => (k as i128 - h, k as i128 - l),
        })
        .collect();
    if matches!(op, Op::Reflect { .. }) {
        out.reverse();
    }
    out
}

/// Merge two sorted interval lists into one sorted list of disjoint,
/// non-adjacent intervals. Touching runs (`l <= last.1 + 1`) are fused: a gap
/// of nothing between them means they are one run of integers.
fn merge_two(a: &[Range], b: &[Range]) -> Vec<Range> {
    let mut out: Vec<Range> = Vec::with_capacity(a.len() + b.len());
    let (mut i, mut j) = (0, 0);
    while i < a.len() || j < b.len() {
        let next = if j >= b.len() || (i < a.len() && a[i].0 <= b[j].0) {
            i += 1;
            a[i - 1]
        } else {
            j += 1;
            b[j - 1]
        };
        match out.last_mut() {
            Some(last) if next.0 <= last.1 + 1 => last.1 = last.1.max(next.1),
            _ => out.push(next),
        }
    }
    out
}

/// The set of start values that leave `target` in the accumulator after
/// `program`, as a sorted list of disjoint, non-adjacent [`Range`]s. Exact: no
/// widening, no over-approximation — every integer in the result runs to
/// `target`, and no integer outside it does.
pub fn preimage(program: &[Instr], target: i128) -> Vec<Range> {
    let mut ranges = vec![(target, target)];
    for instr in program.iter().rev() {
        // Skipped: the value passes through, so it must already be in the set
        // *and* be rejected by the guard. Fired: the value is the inverse image
        // under the op, and the guard must accept it.
        let skipped = clip(&ranges, reject_half(instr.guard));
        let fired = clip(&invert_op(&ranges, instr.op), accept_half(instr.guard));
        ranges = merge_two(&skipped, &fired);
    }
    ranges
}

/// How many start values produce `target`: the total width of [`preimage`].
/// Never negative; `0` when the target is unreachable.
pub fn count_preimage(program: &[Instr], target: i128) -> i128 {
    preimage(program, target)
        .iter()
        .map(|&(l, h)| h - l + 1)
        .sum()
}

/// The guard's accepting half-line: the values for which the instruction fires.
/// Comparisons are strict, so the threshold itself is never accepted.
fn accept_half(guard: Option<(Cmp, i64)>) -> Half {
    match guard {
        None => Half::All,
        Some((Cmp::Less, t)) => Half::AtMost(t as i128 - 1),
        Some((Cmp::Greater, t)) => Half::AtLeast(t as i128 + 1),
    }
}

/// The complement half-line: the values for which the instruction is skipped.
fn reject_half(guard: Option<(Cmp, i64)>) -> Half {
    match guard {
        None => Half::Empty,
        Some((Cmp::Less, t)) => Half::AtLeast(t as i128),
        Some((Cmp::Greater, t)) => Half::AtMost(t as i128),
    }
}

/// Membership test against a [`preimage`] result, for cross-checking the
/// interval answer against the forward interpreter.
pub fn contains(ranges: &[Range], value: i128) -> bool {
    ranges
        .binary_search_by(|&(l, h)| {
            if value < l {
                std::cmp::Ordering::Greater
            } else if value > h {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

