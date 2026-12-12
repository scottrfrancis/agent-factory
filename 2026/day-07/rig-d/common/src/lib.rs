//! Shared library for Advent of Code 2026, Day 7 ("Lava Flows").
//!
//! See `PLAN.md` at the workspace root for the design.

use std::fmt;

use itertools::Itertools;
use rustc_hash::{FxHashMap, FxHashSet};

pub mod linear;

/// A 2D location in the instruction set's coordinate space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Point {
    pub x: i64,
    pub y: i64,
}

impl fmt::Display for Point {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{},{}", self.x, self.y)
    }
}

/// How one location is defined, as parsed from a single instruction line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Def {
    /// `NAME is at x,y`
    At(Point),
    /// `NAME is dx,dy from BASE`
    From(Point, String),
    /// `NAME is between A and B`
    Between(String, String),
}

/// A line that matches none of the three instruction grammars.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError(pub String);

/// Why a set of instructions cannot yield a location.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SolveError {
    /// A line could not be parsed.
    Parse(ParseError),
    /// An instruction references a name that is never defined.
    Unknown(String),
    /// A definition (transitively) depends on itself.
    Cycle(String),
    /// A `between` midpoint is not an exact integer coordinate.
    Half(String),
    /// Part 2: the instructions contradict each other (an empty row with a non-zero
    /// right-hand side after elimination).
    Inconsistent,
    /// Part 2: the instructions do not determine this location uniquely.
    Unpinned(String),
    /// Part 2: the location is determined uniquely, but at a fractional coordinate.
    NotInteger(String),
    /// Part 2: exact rational arithmetic could not represent a value (overflow, or a
    /// zero denominator).
    Overflow,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unparsable instruction: {}", self.0)
    }
}

impl fmt::Display for SolveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SolveError::Parse(e) => write!(f, "{e}"),
            SolveError::Unknown(n) => write!(f, "location `{n}` is never defined"),
            SolveError::Cycle(n) => write!(f, "cyclic definition at `{n}`"),
            SolveError::Half(n) => write!(f, "midpoint for `{n}` is not exact"),
            SolveError::Inconsistent => write!(f, "the instructions contradict each other"),
            SolveError::Unpinned(n) => {
                write!(f, "the instructions do not determine `{n}` uniquely")
            }
            SolveError::NotInteger(n) => {
                write!(f, "`{n}` is determined, but not at an integer coordinate")
            }
            SolveError::Overflow => write!(f, "exact arithmetic overflowed"),
        }
    }
}

impl std::error::Error for SolveError {}

impl From<ParseError> for SolveError {
    fn from(e: ParseError) -> Self {
        SolveError::Parse(e)
    }
}

/// The three instruction grammars in one anchored pattern.
///
/// Capture 1 is the defined name; then either captures 2-3 (absolute coordinates),
/// captures 4-6 (offset plus base name) or captures 7-8 (midpoint endpoints). Offsets
/// are written `+77,-4` or with the leading plus omitted, so both signs are optional.
fn instruction_re() -> &'static regex::Regex {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| {
        regex::Regex::new(concat!(
            r"^([A-Z]+) is ",
            r"(?:at ([-+]?\d+),([-+]?\d+)",
            r"|([-+]?\d+),([-+]?\d+) from ([A-Z]+)",
            r"|between ([A-Z]+) and ([A-Z]+))$",
        ))
        .expect("valid pattern")
    })
}

fn coord(text: &str) -> i64 {
    text.parse::<i64>()
        .unwrap_or_else(|e| panic!("non-numeric coordinate `{text}`: {e}"))
}

/// Parse one instruction line; `Ok(None)` for blank lines.
pub fn parse_line(line: &str) -> Result<Option<(String, Def)>, ParseError> {
    let line = line.trim();
    if line.is_empty() {
        return Ok(None);
    }
    let caps = instruction_re()
        .captures(line)
        .ok_or_else(|| ParseError(line.to_owned()))?;
    let name = caps[1].to_owned();
    let def = match (caps.get(2), caps.get(4), caps.get(7)) {
        (Some(x), None, None) => Def::At(Point {
            x: coord(&x.as_str()),
            y: coord(&caps[3]),
        }),
        (None, Some(dx), None) => Def::From(
            Point {
                x: coord(dx.as_str()),
                y: coord(&caps[5]),
            },
            caps[6].to_owned(),
        ),
        (None, None, Some(a)) => Def::Between(a.as_str().to_owned(), caps[8].to_owned()),
        _ => return Err(ParseError(line.to_owned())),
    };
    Ok(Some((name, def)))
}

/// Parse a whole instruction document, skipping blank lines.
pub fn parse_input(text: &str) -> Result<Vec<(String, Def)>, ParseError> {
    let mut defs = Vec::new();
    for line in text.lines() {
        if let Some(def) = parse_line(line)? {
            defs.push(def);
        }
    }
    Ok(defs)
}

/// Name -> definition, keeping the *first* definition of a repeated name.
fn def_map<'a>(defs: &'a [(String, Def)]) -> FxHashMap<&'a str, &'a Def> {
    let mut map = FxHashMap::with_capacity_and_hasher(defs.len(), Default::default());
    for (name, def) in defs {
        map.entry(name.as_str()).or_insert(def);
    }
    map
}

/// `(a + b) / 2`, refusing to truncate: the puzzle promises exact midpoints.
fn exact_midpoint(a: i64, b: i64) -> Option<i64> {
    ((a + b) % 2 == 0).then_some((a + b) / 2)
}

/// Names currently on the resolution stack, so a cycle is an error, not a hang.
struct Resolver<'a> {
    defs: FxHashMap<&'a str, &'a Def>,
    memo: FxHashMap<&'a str, Point>,
    stack: FxHashSet<&'a str>,
}

impl<'a> Resolver<'a> {
    fn new(defs: &'a [(String, Def)]) -> Self {
        Self {
            defs: def_map(defs),
            memo: FxHashMap::default(),
            stack: FxHashSet::default(),
        }
    }

    /// Resolve `name`, recursing into the locations its definition depends on.
    fn resolve(&mut self, name: &'a str) -> Result<Point, SolveError> {
        if let Some(&point) = self.memo.get(name) {
            return Ok(point);
        }
        if !self.stack.insert(name) {
            return Err(SolveError::Cycle(name.to_owned()));
        }
        let result = self.evaluate(name);
        self.stack.remove(name);
        let point = result?;
        self.memo.insert(name, point);
        Ok(point)
    }

    fn evaluate(&mut self, name: &'a str) -> Result<Point, SolveError> {
        let def = *self
            .defs
            .get(name)
            .ok_or_else(|| SolveError::Unknown(name.to_owned()))?;
        match def {
            Def::At(point) => Ok(*point),
            Def::From(offset, base) => {
                let base = self.resolve(base.as_str())?;
                Ok(Point {
                    x: base.x + offset.x,
                    y: base.y + offset.y,
                })
            }
            Def::Between(left, right) => {
                let left = self.resolve(left.as_str())?;
                let right = self.resolve(right.as_str())?;
                match (exact_midpoint(left.x, right.x), exact_midpoint(left.y, right.y)) {
                    (Some(x), Some(y)) => Ok(Point { x, y }),
                    _ => Err(SolveError::Half(name.to_owned())),
                }
            }
        }
    }
}

/// Follow the instructions from `target` (here, `SHOVEL`) to its coordinates.
pub fn resolve(defs: &[(String, Def)], target: &str) -> Result<Point, SolveError> {
    Resolver::new(defs).resolve(target)
}

/// Parse `text` and find the coordinate of `SHOVEL`.
pub fn solve_shovel(text: &str) -> Result<Point, SolveError> {
    resolve(&parse_input(text)?, "SHOVEL")
}

/// Part 2: parse `text`, treat *every* instruction as a linear constraint, and report
/// the coordinates of `target` (here, `X`) if the whole system determines them.
///
/// Unlike [`solve_shovel`] this does not follow the instructions from the target: `X`'s
/// chain runs into locations that are never defined, and its coordinates are only
/// recoverable as a consequence of the redundant restatements elsewhere in the input.
pub fn solve_linear(text: &str, target: &str) -> Result<Point, SolveError> {
    linear::solve_defs(&parse_input(text)?, target)
}

/// Locations that are defined more than once, and whose definitions disagree once
/// resolved. Guards the "first definition wins" rule in [`def_map`]: the real input
/// restates some locations, and restatements must be redundant, not contradictory.
pub fn restatement_conflicts(defs: &[(String, Def)]) -> Vec<(String, Point, Point)> {
    // Coordinates for every location that can be resolved at all; junk that is
    // unresolvable (unrelated instructions with undefined operands) stays unknown.
    let mut resolver = Resolver::new(defs);
    let mut names: Vec<&str> = defs.iter().map(|(name, _)| name.as_str()).collect();
    names.sort_unstable();
    names.dedup();
    for name in &names {
        let _ = resolver.resolve(name);
    }
    let memo = &resolver.memo;

    let groups: FxHashMap<&str, Vec<&Def>> = defs
        .iter()
        .map(|(name, def)| (name.as_str(), def))
        .into_group_map()
        .into_iter()
        .collect();

    let mut conflicts = Vec::new();
    for &name in &names {
        let Some(defs) = groups.get(name) else { continue };
        if defs.len() < 2 {
            continue;
        }
        let Some(&known) = memo.get(name) else { continue };
        for def in defs.iter().skip(1) {
            if let Some(value) = evaluate_against(def, memo) {
                if value != known {
                    conflicts.push((name.to_string(), known, value));
                }
            }
        }
    }
    conflicts
}

/// Evaluate one definition purely from already-known coordinates (`None` when an
/// operand is unknown), for the restatement check in [`restatement_conflicts`].
fn evaluate_against(def: &Def, memo: &FxHashMap<&str, Point>) -> Option<Point> {
    match def {
        Def::At(point) => Some(*point),
        Def::From(offset, base) => memo.get(base.as_str()).map(|base| Point {
            x: base.x + offset.x,
            y: base.y + offset.y,
        }),
        Def::Between(left, right) => {
            let left = memo.get(left.as_str())?;
            let right = memo.get(right.as_str())?;
            Some(Point {
                x: exact_midpoint(left.x, right.x)?,
                y: exact_midpoint(left.y, right.y)?,
            })
        }
    }
}

