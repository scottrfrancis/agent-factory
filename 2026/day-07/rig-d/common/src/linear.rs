//! Part 2: read the instruction set as a *system of linear equations* and solve it.
//!
//! Part 1's resolver (`crate::resolve`) walks instructions forward from the target and
//! stops at `is at` absolutes; it cannot reach `X`, whose chain dies on names that are
//! never defined and on definitions that only close up when solving *for* an operand is
//! allowed. Here every instruction becomes an equation
//!
//! * `A is at x,y`           ->  `A = x`             (per axis)
//! * `A is d from B`         ->  `A - B = d`
//! * `A is between B and C`  ->  `2A - B - C = 0`
//!
//! and the system is reduced to row-reduced echelon form over the exact rationals. A
//! location's coordinates are known exactly iff its RREF row is the singleton
//! `name = value`; see `PLAN.md` ("Part 2").

use rustc_hash::{FxHashMap, FxHashSet};

use crate::{Def, Point, SolveError};

/// An exact rational number, lowest terms, `den > 0`. A zero denominator or an
/// `i128` overflow is [`SolveError::Overflow`] ("this could not be represented
/// exactly"), never a silently rounded number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rat {
    num: i128,
    den: i128,
}

/// `gcd` for `i128` (Euclid on absolute values).
fn gcd(a: i128, b: i128) -> i128 {
    let (mut a, mut b) = (a.abs(), b.abs());
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a
}

impl Rat {
    /// `num / den`, normalised; `Err(Overflow)` on a zero denominator or overflow.
    pub fn new(num: i128, den: i128) -> Result<Self, SolveError> {
        if den == 0 {
            return Err(SolveError::Overflow);
        }
        let (mut num, mut den) = (num, den);
        if den < 0 {
            num = -num;
            den = -den;
        }
        if num == 0 {
            return Ok(Rat { num: 0, den: 1 });
        }
        let g = gcd(num, den);
        Ok(Rat {
            num: num / g,
            den: den / g,
        })
    }

    /// An integer value.
    pub fn int(value: i64) -> Self {
        Rat {
            num: i128::from(value),
            den: 1,
        }
    }

    /// Zero.
    pub fn zero() -> Self {
        Rat { num: 0, den: 1 }
    }

    /// `self == 0`.
    pub fn is_zero(&self) -> bool {
        self.num == 0
    }

    /// Whether the value is an integer (the puzzle's coordinates always are).
    pub fn is_integer(&self) -> bool {
        self.den == 1
    }

    /// The value as an `i64`, if it is an integer that fits.
    pub fn as_i64(&self) -> Option<i64> {
        self.is_integer().then(|| i64::try_from(self.num).ok()).flatten()
    }
}

impl std::ops::Add for Rat {
    type Output = Result<Rat, SolveError>;
    fn add(self, rhs: Self) -> Self::Output {
        let num = self
            .num
            .checked_mul(rhs.den)
            .and_then(|a| rhs.num.checked_mul(self.den).and_then(|b| a.checked_add(b)))
            .ok_or(SolveError::Overflow)?;
        let den = self.den.checked_mul(rhs.den).ok_or(SolveError::Overflow)?;
        Rat::new(num, den)
    }
}

impl std::ops::Sub for Rat {
    type Output = Result<Rat, SolveError>;
    fn sub(self, rhs: Self) -> Self::Output {
        let num = self
            .num
            .checked_mul(rhs.den)
            .and_then(|a| rhs.num.checked_mul(self.den).and_then(|b| a.checked_sub(b)))
            .ok_or(SolveError::Overflow)?;
        let den = self.den.checked_mul(rhs.den).ok_or(SolveError::Overflow)?;
        Rat::new(num, den)
    }
}

impl std::ops::Mul for Rat {
    type Output = Result<Rat, SolveError>;
    fn mul(self, rhs: Self) -> Self::Output {
        let num = self.num.checked_mul(rhs.num).ok_or(SolveError::Overflow)?;
        let den = self.den.checked_mul(rhs.den).ok_or(SolveError::Overflow)?;
        Rat::new(num, den)
    }
}

impl std::ops::Div for Rat {
    type Output = Result<Rat, SolveError>;
    fn div(self, rhs: Self) -> Self::Output {
        if rhs.num == 0 {
            return Err(SolveError::Overflow);
        }
        let num = self.num.checked_mul(rhs.den).ok_or(SolveError::Overflow)?;
        let den = self.den.checked_mul(rhs.num).ok_or(SolveError::Overflow)?;
        Rat::new(num, den)
    }
}

/// One linear equation: `sum(coeff * var) = rhs` for the chosen axis.
#[derive(Debug, Clone)]
pub struct Equation {
    /// `(variable index, integer coefficient)` pairs; coefficients stay in `-2..=2`.
    pub terms: Vec<(usize, i64)>,
    /// Right-hand side for the `x` and the `y` axis.
    pub rhs: (i64, i64),
}

/// Which axis of the system is being eliminated (the coefficient matrix is shared).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
}

/// One working row of the elimination.
#[derive(Debug, Clone)]
struct Row {
    coeffs: FxHashMap<usize, Rat>,
    rhs: Rat,
}

impl Row {
    fn is_empty(&self) -> bool {
        self.coeffs.is_empty()
    }
}

/// The instruction set as a linear system: one equation per instruction, every name a
/// variable (including names that are only ever *used* as operands).
#[derive(Debug)]
pub struct System<'a> {
    names: Vec<&'a str>,
    index: FxHashMap<&'a str, usize>,
    equations: Vec<Equation>,
}

impl<'a> System<'a> {
    /// Build the system from parsed instructions, keeping *every* instruction: the
    /// redundant restatements are the extra constraints part 2 needs.
    pub fn from_defs(defs: &'a [(String, Def)]) -> Self {
        let mut system = System {
            names: Vec::new(),
            index: FxHashMap::default(),
            equations: Vec::with_capacity(defs.len()),
        };
        for (name, def) in defs {
            let defined = system.var_of(name);
            let terms = match def {
                Def::At(_) => vec![(defined, 1)],
                Def::From(_, base) => vec![(defined, 1), (system.var_of(base), -1)],
                Def::Between(left, right) => vec![
                    (defined, 2),
                    (system.var_of(left), -1),
                    (system.var_of(right), -1),
                ],
            };
            let rhs = match def {
                Def::At(point) => (point.x, point.y),
                Def::From(offset, _) => (offset.x, offset.y),
                Def::Between(_, _) => (0, 0),
            };
            system.equations.push(Equation {
                terms: merge_terms(terms),
                rhs,
            });
        }
        system
    }

    /// Number of equations (= instructions).
    pub fn equation_count(&self) -> usize {
        self.equations.len()
    }

    /// Number of variables (= distinct names mentioned).
    pub fn name_count(&self) -> usize {
        self.names.len()
    }

    /// Variable index of a name, if the system mentions it.
    fn var(&self, name: &str) -> Option<usize> {
        self.index.get(name).copied()
    }

    /// Intern `name` as a variable.
    fn var_of(&mut self, name: &'a str) -> usize {
        if let Some(&index) = self.index.get(name) {
            return index;
        }
        let index = self.names.len();
        self.names.push(name);
        self.index.insert(name, index);
        index
    }

    /// Reduce the system for both axes.
    pub fn solve(&self) -> Result<Solution<'_>, SolveError> {
        Ok(Solution {
            system: self,
            x: reduce(self, Axis::X)?,
            y: reduce(self, Axis::Y)?,
        })
    }
}

/// Add up the coefficients of repeated variables within one equation, so that
/// self-referential instructions (`A is between A and B`) reduce honestly.
fn merge_terms(terms: Vec<(usize, i64)>) -> Vec<(usize, i64)> {
    let mut merged: Vec<(usize, i64)> = Vec::with_capacity(terms.len());
    for (var, coeff) in terms {
        if let Some(entry) = merged.iter_mut().find(|(v, _)| *v == var) {
            entry.1 += coeff;
        } else {
            merged.push((var, coeff));
        }
    }
    merged.retain(|&(_, coeff)| coeff != 0);
    merged
}

#[derive(Debug)]
struct AxisSolved {
    rows: Vec<Row>,
    /// variable index -> the index of that variable's pivot row
    pivot_of: FxHashMap<usize, usize>,
}

impl AxisSolved {
    /// The exact value of `var` when the system pins it; `None` when `var` is free.
    ///
    /// In RREF every pivot variable has been eliminated out of every other row, so a
    /// pivot row that holds nothing but its own variable *is* the answer, and a pivot
    /// row that still holds other variables holds genuinely free ones.
    fn value_of(&self, var: usize) -> Option<Rat> {
        let row = &self.rows[*self.pivot_of.get(&var)?];
        (row.coeffs.len() == 1 && row.coeffs.contains_key(&var)).then_some(row.rhs)
    }

    fn pinned_count(&self) -> usize {
        self.pivot_of.keys().filter(|&&var| self.value_of(var).is_some()).count()
    }
}

/// Sparse Gauss-Jordan elimination of one axis, over the exact rationals.
fn reduce(system: &System<'_>, axis: Axis) -> Result<AxisSolved, SolveError> {
    let mut rows: Vec<Row> = Vec::with_capacity(system.equations.len());
    for equation in &system.equations {
        let mut coeffs: FxHashMap<usize, Rat> = FxHashMap::default();
        for &(var, coeff) in &equation.terms {
            coeffs.insert(var, Rat::int(coeff));
        }
        let rhs = match axis {
            Axis::X => equation.rhs.0,
            Axis::Y => equation.rhs.1,
        };
        rows.push(Row { coeffs, rhs: Rat::int(rhs) });
    }

    // Rows with fewest terms first, and inside a row the variable living in the fewest
    // other rows: that order is what keeps fill-in (and with it the coefficient sizes)
    // tiny on this near-forest structure.
    let mut order: Vec<usize> = (0..rows.len()).filter(|&i| !rows[i].is_empty()).collect();
    order.sort_by_key(|&i| rows[i].coeffs.len());

    let mut pivot_of: FxHashMap<usize, usize> = FxHashMap::default();
    for j in order {
        if rows[j].is_empty() {
            continue; // emptied by an earlier elimination
        }
        let mut candidates: Vec<usize> = rows[j].coeffs.keys().copied().collect();
        candidates.sort_unstable();
        let pivot = *candidates
            .iter()
            .min_by_key(|var| occurrences(&rows, **var, j))
            .unwrap();

        // Normalise the pivot coefficient to 1.
        let inverse = rows[j].coeffs[&pivot];
        let mut next = FxHashMap::default();
        for (&var, &coeff) in &rows[j].coeffs {
            next.insert(var, (coeff / inverse)?);
        }
        rows[j].coeffs = next;
        rows[j].rhs = (rows[j].rhs / inverse)?;

        // Eliminate the pivot variable from *every* other row, which is what makes the
        // result row-reduced rather than merely triangular.
        let pivot_row = rows[j].clone();
        for i in 0..rows.len() {
            if i == j {
                continue;
            }
            let Some(scale) = rows[i].coeffs.get(&pivot).copied() else {
                continue;
            };
            for (&var, &coeff) in &pivot_row.coeffs {
                let current = rows[i].coeffs.get(&var).copied().unwrap_or_else(Rat::zero);
                let value = (current - (scale * coeff)?)?;
                if value.is_zero() {
                    rows[i].coeffs.remove(&var);
                } else {
                    rows[i].coeffs.insert(var, value);
                }
            }
            rows[i].rhs = (rows[i].rhs - (scale * pivot_row.rhs)?)?;
        }
        pivot_of.insert(pivot, j);
    }

    // A row reduced to `0 = nonzero` is a contradiction between instructions.
    if rows.iter().any(|row| row.is_empty() && !row.rhs.is_zero()) {
        return Err(SolveError::Inconsistent);
    }
    Ok(AxisSolved { rows, pivot_of })
}

/// How many rows besides `skip` still contain `var`.
fn occurrences(rows: &[Row], var: usize, skip: usize) -> usize {
    rows.iter()
        .enumerate()
        .filter(|&(i, row)| i != skip && row.coeffs.contains_key(&var))
        .count()
}

/// Result of re-verifying the pinned values against the original equations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckReport {
    /// Equations whose variables are all pinned and were therefore re-evaluated.
    pub checked: usize,
    /// Indices of instructions the solved values do *not* satisfy.
    pub violations: Vec<usize>,
}

/// A reduced system: for each axis, the pivot row of each pivot variable.
#[derive(Debug)]
pub struct Solution<'a> {
    system: &'a System<'a>,
    x: AxisSolved,
    y: AxisSolved,
}

impl<'a> Solution<'a> {
    fn value(&self, axis: Axis, var: usize) -> Option<Rat> {
        match axis {
            Axis::X => self.x.value_of(var),
            Axis::Y => self.y.value_of(var),
        }
    }

    /// Coordinates of `name`, or [`SolveError::Unpinned`] /
    /// [`SolveError::NotInteger`] when the system does not determine an integer
    /// location for it.
    pub fn point(&self, name: &str) -> Result<Point, SolveError> {
        let var = self.system.var(name).ok_or_else(|| SolveError::Unknown(name.to_owned()))?;
        let unpinned = || SolveError::Unpinned(name.to_owned());
        let x = self.value(Axis::X, var).ok_or_else(unpinned)?;
        let y = self.value(Axis::Y, var).ok_or_else(unpinned)?;
        match (x.as_i64(), y.as_i64()) {
            (Some(x), Some(y)) => Ok(Point { x, y }),
            _ => Err(SolveError::NotInteger(name.to_owned())),
        }
    }

    /// Whether both axes of `name` are uniquely determined.
    pub fn is_pinned(&self, name: &str) -> bool {
        self.system
            .var(name)
            .is_some_and(|var| self.value(Axis::X, var).is_some() && self.value(Axis::Y, var).is_some())
    }

    /// How many names are pinned on the `x` and the `y` axis respectively.
    pub fn pinned_counts(&self) -> (usize, usize) {
        (self.x.pinned_count(), self.y.pinned_count())
    }

    /// Substitute every pinned value back into every equation whose variables are all
    /// pinned: an exact, independent re-check of the elimination.
    pub fn check(&self) -> CheckReport {
        let mut report = CheckReport {
            checked: 0,
            violations: Vec::new(),
        };
        for (index, equation) in self.system.equations.iter().enumerate() {
            let mut verified = true;
            let mut violated = false;
            for axis in [Axis::X, Axis::Y] {
                let Some(total) = self.equation_total(equation, axis) else {
                    verified = false;
                    break;
                };
                let rhs = match axis {
                    Axis::X => equation.rhs.0,
                    Axis::Y => equation.rhs.1,
                };
                if total != Rat::int(rhs) {
                    violated = true;
                }
            }
            if !verified {
                continue;
            }
            report.checked += 1;
            if violated {
                report.violations.push(index);
            }
        }
        report
    }

    /// Exact left-hand side of `equation` on `axis`, or `None` when a variable is not
    /// pinned (or the arithmetic could not be represented exactly).
    fn equation_total(&self, equation: &Equation, axis: Axis) -> Option<Rat> {
        let mut total = Rat::zero();
        for &(var, coeff) in &equation.terms {
            let value = self.value(axis, var)?;
            let term = (Rat::int(coeff) * value).ok()?;
            total = (total + term).ok()?;
        }
        Some(total)
    }
}

/// The instructions with only the *first* definition of each repeated name kept (part
/// 1's view of the input); used to show that the restatements are what pin `X`.
pub fn dedup_first(defs: &[(String, Def)]) -> Vec<(String, Def)> {
    let mut seen = FxHashSet::default();
    defs.iter()
        .filter(|(name, _)| seen.insert(name.clone()))
        .cloned()
        .collect()
}

/// Solve the system built from `defs` and report the coordinates of `target`.
pub fn solve_defs(defs: &[(String, Def)], target: &str) -> Result<Point, SolveError> {
    System::from_defs(defs).solve()?.point(target)
}

