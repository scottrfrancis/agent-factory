//! Advent of Code 2026, day 11 — "Sprawling Warehouse", part 1.
//!
//! The warehouse-logistics program is a single-pass instruction list over one
//! register, the accumulator:
//!
//! ```text
//! acc = acc + X              acc := acc + X
//! acc = X - acc              acc := X - acc
//! <any instruction> if acc < Y    execute only when the *current* acc is < Y
//! <any instruction> if acc > Y    execute only when the *current* acc is > Y
//! ```
//!
//! A failing guard makes the instruction a no-op; execution always continues
//! with the next line. There is no branching, no looping and no other state.

/// The two instructions of the language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    /// `acc = acc + X`
    Add(i128),
    /// `acc = X - acc`
    SubtractFrom(i128),
}

/// The two guard forms, carrying the compared constant `Y`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cond {
    /// `if acc < Y`
    Lt(i128),
    /// `if acc > Y`
    Gt(i128),
}

impl Cond {
    /// Whether this guard holds for the accumulator value `acc`.
    fn holds(&self, acc: i128) -> bool {
        match *self {
            Cond::Lt(y) => acc < y,
            Cond::Gt(y) => acc > y,
        }
    }
}

/// One instruction, optionally modified by a guard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Instr {
    pub op: Op,
    pub cond: Option<Cond>,
}

impl Instr {
    fn apply(&self, acc: i128) -> i128 {
        let computed = match self.op {
            Op::Add(x) => acc.checked_add(x),
            Op::SubtractFrom(x) => x.checked_sub(acc),
        };
        match computed {
            Some(next) => next,
            // A wrong interpretation of the language could grow acc past i128;
            // fail loudly instead of wrapping silently.
            None => panic!("accumulator overflow on instruction {self:?} (acc = {acc})"),
        }
    }
}

/// A program line that does not match the language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    Line {
        /// 1-based line number of the offending line.
        n: usize,
        /// The offending line, as written.
        line: String,
        reason: &'static str,
    },
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ParseError::Line { n, line, reason } => {
                write!(f, "line {n}: {reason}: {line:?}")
            }
        }
    }
}

impl std::error::Error for ParseError {}

/// Separator between an instruction and its guard, e.g. `... if acc < 100`.
const GUARD_SEP: &str = " if acc ";

/// Parse a whole program. Blank lines are skipped; anything that is not one of
/// the six accepted instruction shapes is a [`ParseError`].
pub fn parse(source: &str) -> Result<Vec<Instr>, ParseError> {
    let mut program = Vec::new();
    for (index, raw) in source.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        program.push(parse_instr(line, index + 1)?);
    }
    Ok(program)
}

/// Parse a single (already trimmed, non-empty) program line.
fn parse_instr(line: &str, n: usize) -> Result<Instr, ParseError> {
    let reject = |reason| ParseError::Line {
        n,
        line: line.to_string(),
        reason,
    };

    // Split body / guard on the first guard separator, so a second `if acc`
    // makes the remainder unparseable rather than silently accepted.
    let (body, guard) = match line.find(GUARD_SEP) {
        Some(pos) => (&line[..pos], Some(&line[pos + GUARD_SEP.len()..])),
        None => (line, None),
    };

    let op = parse_op(body)
        .ok_or_else(|| reject("expected `acc = acc + X` or `acc = X - acc`"))?;
    let cond = match guard {
        None => None,
        Some(text) => Some(
            parse_cond(text)
                .ok_or_else(|| reject("expected guard `acc < Y` or `acc > Y`"))?,
        ),
    };

    Ok(Instr { op, cond })
}

/// Parse the instruction body: `acc = acc + X` or `acc = X - acc`.
fn parse_op(body: &str) -> Option<Op> {
    if let Some(x) = body.strip_prefix("acc = acc + ") {
        return Some(Op::Add(parse_x(x)?));
    }
    let x = body.strip_prefix("acc = ")?.strip_suffix(" - acc")?;
    Some(Op::SubtractFrom(parse_x(x)?))
}

/// Parse a guard body: `< Y` or `> Y`.
fn parse_cond(guard: &str) -> Option<Cond> {
    if let Some(y) = guard.strip_prefix("< ") {
        return Some(Cond::Lt(parse_x(y)?));
    }
    Some(Cond::Gt(parse_x(guard.strip_prefix("> ")?)?))
}

/// Parse a signed constant, rejecting empties, spaces and junk suffixes.
fn parse_x(text: &str) -> Option<i128> {
    if text.is_empty() || text.contains(char::is_whitespace) {
        return None;
    }
    text.parse::<i128>().ok()
}

/// Run a program top to bottom starting from `start`, returning the final
/// accumulator value.
pub fn run(program: &[Instr], start: i128) -> i128 {
    let mut acc = start;
    for instr in program {
        if instr.cond.as_ref().is_some_and(|cond| !cond.holds(acc)) {
            continue; // guard failed: no-op, move on to the next line
        }
        acc = instr.apply(acc);
    }
    acc
}

// --- part 2: which location IDs produce a given item number ------------------
//
// Part 1 ran the program forward from one start value; part 2 needs *every*
// start value (location ID) that ends at `target`. Enumerating forwards does
// not scale here: composing the instructions into a piecewise-affine map of the
// input line (`forward_pieces` below, kept as an independent cross-check)
// doubles the piece count again and again, so it is only usable on short
// programs. The scaling trick is to run the relation *backwards*.
//
// An instruction maps values to values either by the identity (guard fails) or
// by one of two bijections of the integers, `a -> a + X` and `a -> X - a`,
// picked by a half-line guard on the value before the instruction. Each of those
// maps takes an integer interval to an integer interval, and clipping at a
// half-line keeps it an interval, so the preimage of one interval under one
// instruction is a union of at most two intervals: values reached through the
// instruction body (clipped to where the guard holds, on the *pre*-value side)
// and values that pass through untouched (clipped to where the guard fails).
//
// The location-ID set is therefore a union of integer intervals — a semilinear
// set — computed exactly by starting at the singleton `{target}` and walking the
// instructions from last to first, sorting and merging touching or overlapping
// intervals after each step. Merging is the whole point: the true answer for a
// real program is a handful of astronomically long runs, which as individual
// integers could never be held. Nothing here samples, bounds or guesses, so the
// count is exact.

/// An inclusive integer interval `[lo, hi]`, `lo <= hi`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    pub lo: i128,
    pub hi: i128,
}

impl Range {
    /// How many integers the interval holds.
    pub fn count(self) -> i128 {
        checked_sum(checked_diff(self.hi, self.lo), 1)
    }

    /// Whether `x` is one of them.
    pub fn contains(self, x: i128) -> bool {
        self.lo <= x && x <= self.hi
    }
}

/// Overflow in the inversion means the plan's `i128` assumption broke; fail
/// loudly instead of wrapping silently.
fn checked_sum(a: i128, b: i128) -> i128 {
    match a.checked_add(b) {
        Some(v) => v,
        None => panic!("overflow computing {a} + {b} while inverting the program"),
    }
}

fn checked_diff(a: i128, b: i128) -> i128 {
    match a.checked_sub(b) {
        Some(v) => v,
        None => panic!("overflow computing {a} - {b} while inverting the program"),
    }
}

/// `[lo, hi]` clipped to `x < y`; `None` when the interval misses it entirely.
fn below(lo: i128, hi: i128, y: i128) -> Option<Range> {
    let hi = hi.min(checked_diff(y, 1));
    (lo <= hi).then_some(Range { lo, hi })
}

/// `[lo, hi]` clipped to `x >= y`; `None` when the interval misses it entirely.
fn at_least(lo: i128, hi: i128, y: i128) -> Option<Range> {
    let lo = lo.max(y);
    (lo <= hi).then_some(Range { lo, hi })
}

/// The intervals this instruction maps *into* `range`, i.e. the accumulator
/// values just before it that leave the accumulator inside `range`.
fn preimages(instr: &Instr, range: Range, out: &mut Vec<Range>) {
    // Through the instruction body: both ops are bijections on the integers, so
    // the interval survives, reflected for `X - acc`. The guard is decided on
    // the value *before* the instruction, so it clips this preimage side.
    let body = match instr.op {
        Op::Add(x) => Range {
            lo: checked_diff(range.lo, x),
            hi: checked_diff(range.hi, x),
        },
        Op::SubtractFrom(x) => Range {
            lo: checked_diff(x, range.hi),
            hi: checked_diff(x, range.lo),
        },
    };
    match instr.cond {
        None => out.push(body),
        Some(Cond::Lt(y)) => out.extend(below(body.lo, body.hi, y)),
        Some(Cond::Gt(y)) => out.extend(at_least(body.lo, body.hi, checked_sum(y, 1))),
    }
    // Skipped because the guard failed: the accumulator is untouched, so only
    // values already in `range` count, and only those the guard rejects.
    match instr.cond {
        None => {}
        Some(Cond::Lt(y)) => out.extend(at_least(range.lo, range.hi, y)),
        Some(Cond::Gt(y)) => out.extend(below(range.lo, range.hi, checked_sum(y, 1))),
    }
}

/// Sort and merge into a canonical list: ascending, non-empty, pairwise
/// disjoint and not even touching (so a list is a unique description of the
/// integer set it holds, and counts cannot double-count a value).
fn normalize(mut ranges: Vec<Range>) -> Vec<Range> {
    ranges.sort_unstable_by_key(|r| (r.lo, r.hi));
    let mut merged: Vec<Range> = Vec::with_capacity(ranges.len());
    for range in ranges {
        match merged.last_mut() {
            Some(last) if range.lo <= checked_sum(last.hi, 1) => last.hi = last.hi.max(range.hi),
            _ => merged.push(range),
        }
    }
    merged
}

/// Every location ID whose item number is `target`, as ascending disjoint
/// intervals that together hold exactly those IDs.
pub fn location_ranges(program: &[Instr], target: i128) -> Vec<Range> {
    let mut set = vec![Range {
        lo: target,
        hi: target,
    }];
    for instr in program.iter().rev() {
        let mut out = Vec::with_capacity(set.len().saturating_mul(2));
        for &range in &set {
            preimages(instr, range, &mut out);
        }
        set = normalize(out);
    }
    set
}

/// How many location IDs produce the item number `target`.
pub fn location_count(program: &[Instr], target: i128) -> i128 {
    location_ranges(program, target)
        .into_iter()
        .fold(0, |sum, range| checked_sum(sum, range.count()))
}

/// More than this and listing the location IDs is pointless — the real program
/// answers in the hundreds of trillions.
pub const ENUMERATE_LIMIT: i128 = 1_000_000;

/// Every location ID whose item number is `target`, listed one by one, for
/// answers small enough to list. Panics rather than exhausting memory when the
/// answer is huge; `location_count` and `location_ranges` handle those.
pub fn locations(program: &[Instr], target: i128) -> Vec<i128> {
    let ranges = location_ranges(program, target);
    let total = location_count(program, target);
    if total > ENUMERATE_LIMIT {
        panic!("{total} location IDs produce {target}: too many to list, use location_count");
    }
    ranges.into_iter().flat_map(|r| r.lo..=r.hi).collect()
}

// --- independent cross-check: the program as a piecewise-affine map ----------
//
// The other way to see the program: compose the instructions forward into one
// piecewise-affine map F(x) = slope*x + off over a partition of the input line.
// Each piece then holds at most one solution, so the location IDs are read off
// directly. This is exact and matches `location_ranges` on every program tried,
// but the partition doubles again and again (hundreds of thousands of pieces
// within the first 55 instructions of the real input), so it serves as a
// second opinion on short programs, not as the solver.

/// The slope of one affine piece of the composed program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slope {
    /// `+1`
    Pos,
    /// `-1`
    Neg,
}

impl Slope {
    /// `acc = X - acc` mirrors the accumulator, which flips the slope.
    fn flipped(self) -> Slope {
        match self {
            Slope::Pos => Slope::Neg,
            Slope::Neg => Slope::Pos,
        }
    }
}

/// One interval of the input domain together with the affine map the program
/// performs on it: `F(x) = slope*x + off` for every `x` in `[lo, hi]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Piece {
    /// Inclusive lower bound; `None` is minus infinity.
    pub lo: Option<i128>,
    /// Inclusive upper bound; `None` is plus infinity.
    pub hi: Option<i128>,
    pub slope: Slope,
    pub off: i128,
}

impl Piece {
    /// Whether `x` belongs to this interval.
    fn contains(self, x: i128) -> bool {
        self.lo.is_none_or(|lo| x >= lo) && self.hi.is_none_or(|hi| x <= hi)
    }
}

/// A half-line of the input domain: the truth set of one guard on one piece.
#[derive(Debug, Clone, Copy)]
enum Half {
    /// The guard holds everywhere on the piece.
    All,
    /// The guard holds for `x <= t`.
    AtMost(i128),
    /// The guard holds for `x >= t`.
    AtLeast(i128),
}

/// `min(hi, t)` where `None` stands for plus infinity.
fn tighten_upper(hi: Option<i128>, t: i128) -> Option<i128> {
    Some(match hi {
        None => t,
        Some(v) => v.min(t),
    })
}

/// `max(lo, t)` where `None` stands for minus infinity.
fn tighten_lower(lo: Option<i128>, t: i128) -> Option<i128> {
    Some(match lo {
        None => t,
        Some(v) => v.max(t),
    })
}

/// Where does `cond` hold, given the piece's current map `f(x) = s*x + c`?
/// Rearranging the strict inequality for each sign of the slope gives an integer
/// threshold; the boundary itself belongs to the false side.
fn truth_half(piece: Piece, cond: Cond) -> Half {
    let c = piece.off;
    match (piece.slope, cond) {
        (Slope::Pos, Cond::Lt(y)) => Half::AtMost(checked_diff(checked_diff(y, c), 1)),
        (Slope::Pos, Cond::Gt(y)) => Half::AtLeast(checked_sum(checked_diff(y, c), 1)),
        (Slope::Neg, Cond::Lt(y)) => Half::AtLeast(checked_sum(checked_diff(c, y), 1)),
        (Slope::Neg, Cond::Gt(y)) => Half::AtMost(checked_diff(checked_diff(c, y), 1)),
    }
}

/// The piece's map after the instruction `op` has been applied to it.
fn applied(piece: Piece, op: Op) -> Piece {
    match op {
        // (s*x + c) + X
        Op::Add(x) => Piece {
            off: checked_sum(piece.off, x),
            ..piece
        },
        // X - (s*x + c) = (-s)*x + (X - c)
        Op::SubtractFrom(x) => Piece {
            slope: piece.slope.flipped(),
            off: checked_diff(x, piece.off),
            ..piece
        },
    }
}

/// An interval `[lo, hi]` with `None` bounds treated as infinite.
fn is_empty(piece: Piece) -> bool {
    matches!((piece.lo, piece.hi), (Some(lo), Some(hi)) if lo > hi)
}

/// The piecewise-affine map the whole program computes, as an ordered list of
/// non-overlapping, adjacent pieces covering all of the integers.
pub fn forward_pieces(program: &[Instr]) -> Vec<Piece> {
    let mut pieces = vec![Piece {
        lo: None,
        hi: None,
        slope: Slope::Pos,
        off: 0,
    }];

    for instr in program {
        let mut next: Vec<Piece> = Vec::with_capacity(pieces.len());
        for piece in pieces {
            let half = match instr.cond {
                None => Half::All,
                Some(cond) => truth_half(piece, cond),
            };
            match half {
                Half::All => next.push(applied(piece, instr.op)),
                Half::AtMost(t) => {
                    let truth = Piece {
                        hi: tighten_upper(piece.hi, t),
                        ..piece
                    };
                    let rest = Piece {
                        lo: tighten_lower(piece.lo, checked_sum(t, 1)),
                        ..piece
                    };
                    if !is_empty(truth) {
                        next.push(applied(truth, instr.op));
                    }
                    if !is_empty(rest) {
                        next.push(rest);
                    }
                }
                Half::AtLeast(t) => {
                    let rest = Piece {
                        hi: tighten_upper(piece.hi, checked_diff(t, 1)),
                        ..piece
                    };
                    let truth = Piece {
                        lo: tighten_lower(piece.lo, t),
                        ..piece
                    };
                    if !is_empty(rest) {
                        next.push(rest);
                    }
                    if !is_empty(truth) {
                        next.push(applied(truth, instr.op));
                    }
                }
            }
        }
        pieces = merge_adjacent(next);
    }
    pieces
}

/// Merge neighbours performing the same affine map; they are adjacent by
/// construction, so a shared `(slope, off)` makes the union one piece again.
fn merge_adjacent(pieces: Vec<Piece>) -> Vec<Piece> {
    let mut merged: Vec<Piece> = Vec::with_capacity(pieces.len());
    for piece in pieces {
        match merged.last_mut() {
            Some(last) if last.slope == piece.slope && last.off == piece.off => last.hi = piece.hi,
            _ => merged.push(piece),
        }
    }
    merged
}

/// Location IDs found by inverting the piecewise-affine map: each piece holds at
/// most one solution. Cross-check for `locations` on short programs.
pub fn locations_by_pieces(program: &[Instr], target: i128) -> Vec<i128> {
    let mut found = Vec::new();
    for piece in forward_pieces(program) {
        let candidate = match piece.slope {
            Slope::Pos => checked_diff(target, piece.off), // x + off = target
            Slope::Neg => checked_diff(piece.off, target), // off - x = target
        };
        if piece.contains(candidate) {
            found.push(candidate);
        }
    }
    debug_assert!(found.is_sorted(), "pieces are visited in increasing order");
    found
}
