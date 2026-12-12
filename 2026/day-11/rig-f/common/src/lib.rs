//! Interpreter for the warehouse locator's accumulator-machine program.

use std::cmp::Ordering;
use std::fmt;

/// An accumulator operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    /// `acc = acc + X`
    Add(i128),
    /// `acc = X - acc`
    SubFrom(i128),
}

/// A strict guard on the accumulator's current value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cond {
    /// `if acc < Y`
    Lt(i128),
    /// `if acc > Y`
    Gt(i128),
}

/// One source instruction: an operation and an optional guard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instr {
    pub op: Op,
    pub cond: Option<Cond>,
}

/// A failure to parse or evaluate the program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Parse(String),
    Overflow,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Parse(message) => write!(f, "parse error: {message}"),
            Error::Overflow => write!(f, "arithmetic overflow"),
        }
    }
}

impl std::error::Error for Error {}

/// A parsed straight-line program.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Program {
    pub instrs: Vec<Instr>,
}

impl Program {
    /// Parses a program, ignoring blank lines. Each remaining line must be one
    /// instruction in one of the two supported forms, optionally guarded.
    pub fn parse(text: &str) -> Result<Program, Error> {
        let mut instrs = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            instrs.push(parse_instr(line)?);
        }
        Ok(Program { instrs })
    }

    /// Runs the program from `initial`, applying each instruction whose guard
    /// (if any) holds against the accumulator's current value.
    pub fn run(&self, initial: i128) -> Result<i128, Error> {
        let mut acc = initial;
        for instr in &self.instrs {
            if let Some(cond) = &instr.cond {
                let holds = match cond {
                    Cond::Lt(y) => acc < *y,
                    Cond::Gt(y) => acc > *y,
                };
                if !holds {
                    continue;
                }
            }
            acc = match instr.op {
                Op::Add(x) => acc.checked_add(x).ok_or(Error::Overflow)?,
                Op::SubFrom(x) => x.checked_sub(acc).ok_or(Error::Overflow)?,
            };
        }
        Ok(acc)
    }
}

/// Parses `text` and runs it from `item`, returning the final accumulator.
pub fn location_id(text: &str, item: i128) -> Result<i128, Error> {
    Program::parse(text)?.run(item)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Interval {
    lo: i128,
    hi: i128,
}

/// A sorted set of disjoint, non-adjacent closed integer intervals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntervalSet {
    intervals: Vec<Interval>,
}

impl IntervalSet {
    fn new(mut intervals: Vec<Interval>) -> Self {
        intervals.sort_unstable_by_key(|interval| interval.lo);
        let mut merged: Vec<Interval> = Vec::with_capacity(intervals.len());
        for interval in intervals {
            if interval.lo > interval.hi {
                continue;
            }
            if let Some(last) = merged.last_mut() {
                let overlaps = interval.lo <= last.hi;
                let adjacent = last.hi < i128::MAX && interval.lo == last.hi + 1;
                if overlaps || adjacent {
                    last.hi = last.hi.max(interval.hi);
                    continue;
                }
            }
            merged.push(interval);
        }
        Self { intervals: merged }
    }

    fn singleton(value: i128) -> Self {
        Self {
            intervals: vec![Interval { lo: value, hi: value }],
        }
    }

    /// Iterates over the set's ranges in increasing order.
    pub fn intervals(&self) -> impl Iterator<Item = (i128, i128)> + '_ {
        self.intervals
            .iter()
            .map(|interval| (interval.lo, interval.hi))
    }

    /// Returns whether `value` belongs to the set.
    pub fn contains(&self, value: i128) -> bool {
        self.intervals
            .binary_search_by(|interval| {
                if value < interval.lo {
                    Ordering::Greater
                } else if value > interval.hi {
                    Ordering::Less
                } else {
                    Ordering::Equal
                }
            })
            .is_ok()
    }

    /// Returns the number of integers in the set.
    pub fn count(&self) -> Result<usize, Error> {
        let mut total = 0u128;
        for interval in &self.intervals {
            if interval.lo == i128::MIN && interval.hi == i128::MAX {
                return Err(Error::Overflow);
            }
            let width = (interval.hi as u128)
                .wrapping_sub(interval.lo as u128)
                .wrapping_add(1);
            total = total.checked_add(width).ok_or(Error::Overflow)?;
        }
        usize::try_from(total).map_err(|_| Error::Overflow)
    }
}

fn inverse_interval(interval: Interval, op: Op) -> Result<Interval, Error> {
    let value = match op {
        Op::Add(c) => Interval {
            lo: interval.lo.checked_sub(c).ok_or(Error::Overflow)?,
            hi: interval.hi.checked_sub(c).ok_or(Error::Overflow)?,
        },
        Op::SubFrom(c) => Interval {
            lo: c.checked_sub(interval.hi).ok_or(Error::Overflow)?,
            hi: c.checked_sub(interval.lo).ok_or(Error::Overflow)?,
        },
    };
    Ok(value)
}

fn active_interval(interval: Interval, cond: Cond) -> Option<Interval> {
    match cond {
        Cond::Lt(y) => {
            if interval.lo >= y {
                None
            } else {
                Some(Interval {
                    lo: interval.lo,
                    hi: interval.hi.min(y - 1),
                })
            }
        }
        Cond::Gt(y) => {
            if interval.hi <= y {
                None
            } else {
                Some(Interval {
                    lo: interval.lo.max(y + 1),
                    hi: interval.hi,
                })
            }
        }
    }
}

fn inactive_interval(interval: Interval, cond: Cond) -> Option<Interval> {
    match cond {
        Cond::Lt(y) => {
            if interval.hi < y {
                None
            } else {
                Some(Interval {
                    lo: interval.lo.max(y),
                    hi: interval.hi,
                })
            }
        }
        Cond::Gt(y) => {
            if interval.lo > y {
                None
            } else {
                Some(Interval {
                    lo: interval.lo,
                    hi: interval.hi.min(y),
                })
            }
        }
    }
}

fn preimage_interval(interval: Interval, instr: &Instr) -> Result<Vec<Interval>, Error> {
    let Some(cond) = instr.cond else {
        return Ok(vec![inverse_interval(interval, instr.op)?]);
    };

    let mut result = Vec::with_capacity(2);
    if let Some(inactive) = inactive_interval(interval, cond) {
        result.push(inactive);
    }
    let transformed = inverse_interval(interval, instr.op)?;
    if let Some(active) = active_interval(transformed, cond) {
        result.push(active);
    }
    Ok(result)
}

impl Program {
    /// Computes every initial register value that produces `item` at the end.
    pub fn location_id_set(&self, item: i128) -> Result<IntervalSet, Error> {
        let mut values = IntervalSet::singleton(item);
        for instr in self.instrs.iter().rev() {
            let mut candidates = Vec::new();
            for interval in &values.intervals {
                candidates.extend(preimage_interval(*interval, instr)?);
            }
            values = IntervalSet::new(candidates);
        }
        Ok(values)
    }
}

/// Parses `text` and finds every location that produces `item`.
pub fn location_id_set(text: &str, item: i128) -> Result<IntervalSet, Error> {
    Program::parse(text)?.location_id_set(item)
}

fn expect_token(tokens: &[&str], index: usize, expected: &str) -> Result<(), Error> {
    match tokens.get(index) {
        Some(token) if *token == expected => Ok(()),
        Some(token) => Err(Error::Parse(format!(
            "expected `{expected}` at token {index}, found `{token}`"
        ))),
        None => Err(Error::Parse(format!(
            "expected `{expected}` at token {index}, found end of line"
        ))),
    }
}

fn parse_number(tokens: &[&str], index: usize) -> Result<i128, Error> {
    match tokens.get(index) {
        Some(token) => token.parse::<i128>().map_err(|_| {
            Error::Parse(format!("expected an integer at token {index}, found `{token}`"))
        }),
        None => Err(Error::Parse(format!(
            "expected an integer at token {index}, found end of line"
        ))),
    }
}

fn parse_instr(line: &str) -> Result<Instr, Error> {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    expect_token(&tokens, 0, "acc")?;
    expect_token(&tokens, 1, "=")?;

    let op;
    let next;
    if tokens.get(2) == Some(&"acc") {
        expect_token(&tokens, 3, "+")?;
        op = Op::Add(parse_number(&tokens, 4)?);
        next = 5;
    } else {
        let x = parse_number(&tokens, 2)?;
        expect_token(&tokens, 3, "-")?;
        expect_token(&tokens, 4, "acc")?;
        op = Op::SubFrom(x);
        next = 5;
    }

    let cond = if next == tokens.len() {
        None
    } else {
        expect_token(&tokens, next, "if")?;
        expect_token(&tokens, next + 1, "acc")?;
        let comparison = tokens.get(next + 2).copied().ok_or_else(|| {
            Error::Parse(format!("expected a comparison at token {}", next + 2))
        })?;
        let y = parse_number(&tokens, next + 3)?;
        if tokens.len() != next + 4 {
            return Err(Error::Parse(format!(
                "unexpected trailing tokens starting at token {}",
                next + 4
            )));
        }
        match comparison {
            "<" => Some(Cond::Lt(y)),
            ">" => Some(Cond::Gt(y)),
            other => {
                return Err(Error::Parse(format!(
                    "expected `<` or `>` at token {}, found `{other}`",
                    next + 2
                )))
            }
        }
    };

    Ok(Instr { op, cond })
}
