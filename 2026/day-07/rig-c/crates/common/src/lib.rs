//! Day 7 — Lava Flows: resolve location instructions into coordinates.
//!
//! Every instruction line names one location and defines it from constants and/or other
//! named locations. Part 1 reads the document forward from the anchors — fixed-point
//! relaxation, which is dependency-ordered evaluation that does not care about the order the
//! instructions were written in, and which leaves the "extra unrelated instructions" unknown.
//! Part 2 needs more: the location `X` is defined from names that are never anchored, and its
//! coordinates only fall out of the equations as a whole (see `solve_system`), so the document
//! is also solved as a linear system over the exact rationals.

use std::collections::HashMap;
use std::fmt;

/// A coordinate or coefficient carried exactly as `num / den`, `den > 0`, reduced. Never a
/// float. Values alone need only dyadic denominators, but elimination divides by pivot
/// coefficients, so the denominators of *coefficients* are arbitrary.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Frac {
    pub num: i128,
    pub den: i128,
}

fn gcd(a: i128, b: i128) -> i128 {
    let (mut a, mut b) = (a.abs(), b.abs());
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a
}

impl Frac {
    /// A whole number.
    pub fn int(v: i64) -> Frac {
        Frac { num: v as i128, den: 1 }
    }

    /// `num / den`, reduced; `den` must be positive.
    fn new(num: i128, den: i128) -> Frac {
        debug_assert!(den > 0);
        let g = gcd(num, den).max(1);
        Frac { num: num / g, den: den / g }
    }

    /// `self / 2`, the `between` primitive.
    fn half(self) -> Frac {
        Frac::new(self.num, self.den * 2)
    }

    /// `self + other`, exact.
    fn add(self, other: Frac) -> Frac {
        Frac::new(self.num * other.den + other.num * self.den, self.den * other.den)
    }

    fn neg(self) -> Frac {
        Frac { num: -self.num, den: self.den }
    }

    fn sub(self, other: Frac) -> Frac {
        self.add(other.neg())
    }

    fn scale(self, other: Frac) -> Frac {
        Frac::new(self.num * other.num, self.den * other.den)
    }

    /// `self / other`; `other` must not be zero.
    fn div(self, other: Frac) -> Frac {
        debug_assert!(other.num != 0);
        if other.num < 0 {
            Frac::new(self.num * -other.den, self.den * -other.num)
        } else {
            Frac::new(self.num * other.den, self.den * other.num)
        }
    }

    fn is_zero(self) -> bool {
        self.num == 0
    }

    /// The exact decimal expansion when one terminates, else the fraction itself.
    fn decimal(self) -> String {
        if self.den == 1 {
            return self.num.to_string();
        }
        // A terminating expansion needs den | 10^k, i.e. den = 2^a * 5^b; then
        // num/den = num * (10^k / den) / 10^k, exact with k digits after the point.
        let (mut d, mut a, mut b) = (self.den, 0u32, 0u32);
        while d % 2 == 0 {
            d /= 2;
            a += 1;
        }
        while d % 5 == 0 {
            d /= 5;
            b += 1;
        }
        if d != 1 {
            return format!("{}/{}", self.num, self.den);
        }
        let k = a.max(b);
        // num/den = num * (10^k / den) / 10^k, and 10^k / den = 2^(k-a) * 5^(k-b).
        let scaled = self.num * 2i128.pow(k - a) * 5i128.pow(k - b);
        let sign = if scaled < 0 { "-" } else { "" };
        let scaled = scaled.unsigned_abs();
        let whole = scaled / 10u128.pow(k);
        let frac = scaled % 10u128.pow(k);
        format!("{sign}{whole}.{frac:0width$}", width = k as usize)
    }
}

impl fmt::Display for Frac {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.decimal())
    }
}

/// A location's coordinates.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Point {
    pub x: Frac,
    pub y: Frac,
}

impl Point {
    const ZERO: Point = Point { x: Frac { num: 0, den: 1 }, y: Frac { num: 0, den: 1 } };

    fn add(self, o: Point) -> Point {
        Point { x: self.x.add(o.x), y: self.y.add(o.y) }
    }

    fn neg(self) -> Point {
        Point { x: self.x.neg(), y: self.y.neg() }
    }

    fn sub(self, o: Point) -> Point {
        self.add(o.neg())
    }

    /// Both coordinates multiplied by a scalar — the arithmetic of a linear system, whose
    /// coefficients are scalars and whose right-hand sides are vectors.
    fn scale(self, k: Frac) -> Point {
        Point { x: self.x.scale(k), y: self.y.scale(k) }
    }

    fn is_zero(self) -> bool {
        self.x.is_zero() && self.y.is_zero()
    }
}

impl fmt::Display for Point {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{},{}", self.x, self.y)
    }
}

/// The three instruction shapes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `X is at 123,456`
    At { x: i64, y: i64 },
    /// `Y is -2,+8 from X`
    Offset { dx: i64, dy: i64, from: usize },
    /// `Z is between X and Y`
    Between { a: usize, b: usize },
}

/// One instruction: the location it defines and what it is defined from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rule {
    pub name: usize,
    pub kind: Kind,
}

/// The whole document: interned names, every rule in input order, and `SHOVEL`'s index.
#[derive(Clone, Debug)]
pub struct Instructions {
    pub names: Vec<String>,
    pub rules: Vec<Rule>,
    pub shovel: usize,
}

/// A pair of rules that define the same location differently.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Conflict {
    pub name: usize,
    pub kept: Point,
    pub other: Point,
}

/// The partial solution: a value per name, the rule that produced it, and any conflicts.
#[derive(Clone, Debug)]
pub struct Resolution {
    pub values: Vec<Option<Point>>,
    pub used: Vec<Option<usize>>,
    pub conflicts: Vec<Conflict>,
}

impl Instructions {
    /// Parse a document of instruction lines.
    pub fn parse(text: &str) -> Instructions {
        let mut doc = Instructions { names: Vec::new(), rules: Vec::new(), shovel: usize::MAX };
        let mut index: HashMap<String, usize> = HashMap::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let tok: Vec<&str> = line.split_whitespace().collect();
            if tok.len() < 4 || tok[1] != "is" {
                panic!("unparsable instruction: {line}");
            }
            let name = doc.intern(&mut index, tok[0]);
            let kind = match tok[2] {
                "at" => {
                    if tok.len() != 4 {
                        panic!("unparsable instruction: {line}");
                    }
                    let (x, y) = pair(tok[3], line);
                    Kind::At { x, y }
                }
                "between" => {
                    if tok.len() != 6 || tok[4] != "and" {
                        panic!("unparsable instruction: {line}");
                    }
                    Kind::Between {
                        a: doc.intern(&mut index, tok[3]),
                        b: doc.intern(&mut index, tok[5]),
                    }
                }
                _ => {
                    if tok.len() != 5 || tok[3] != "from" {
                        panic!("unparsable instruction: {line}");
                    }
                    let (dx, dy) = pair(tok[2], line);
                    Kind::Offset { dx, dy, from: doc.intern(&mut index, tok[4]) }
                }
            };
            doc.rules.push(Rule { name, kind });
            if tok[0] == "SHOVEL" {
                doc.shovel = name;
            }
        }
        doc
    }

    fn intern(&mut self, index: &mut HashMap<String, usize>, name: &str) -> usize {
        if let Some(&i) = index.get(name) {
            return i;
        }
        let i = self.names.len();
        self.names.push(name.to_string());
        index.insert(name.to_string(), i);
        i
    }

    /// Evaluate one rule against the values known so far, if its dependencies are known.
    fn eval(&self, rule: &Rule, values: &[Option<Point>]) -> Option<Point> {
        match rule.kind {
            Kind::At { x, y } => Some(Point { x: Frac::int(x), y: Frac::int(y) }),
            Kind::Offset { dx, dy, from } => {
                let p = values[from]?;
                Some(Point {
                    x: p.x.add(Frac::int(dx)),
                    y: p.y.add(Frac::int(dy)),
                })
            }
            Kind::Between { a, b } => {
                let (p, q) = (values[a]?, values[b]?);
                Some(Point {
                    x: p.x.add(q.x).half(),
                    y: p.y.add(q.y).half(),
                })
            }
        }
    }

    /// Grow the solution by sweeps until nothing new can be derived.
    pub fn resolve(&self) -> Resolution {
        let mut values = vec![None; self.names.len()];
        let mut used = vec![None; self.names.len()];
        loop {
            let mut progress = false;
            for (ri, rule) in self.rules.iter().enumerate() {
                if values[rule.name].is_some() {
                    continue;
                }
                if let Some(p) = self.eval(rule, &values) {
                    values[rule.name] = Some(p);
                    used[rule.name] = Some(ri);
                    progress = true;
                }
            }
            if !progress {
                break;
            }
        }
        // A name may have several rules: report the ones that disagree with what was kept.
        let mut conflicts = Vec::new();
        for (ri, rule) in self.rules.iter().enumerate() {
            if let Some(kept) = values[rule.name] {
                if Some(ri) == used[rule.name] {
                    continue;
                }
                if let Some(other) = self.eval(rule, &values) {
                    if other != kept {
                        conflicts.push(Conflict { name: rule.name, kept, other });
                    }
                }
            }
        }
        Resolution { values, used, conflicts }
    }
}

impl Resolution {
    /// The value of `SHOVEL`, panicking if the document does not determine it.
    pub fn shovel(&self, doc: &Instructions) -> Point {
        self.values[doc.shovel]
            .unwrap_or_else(|| panic!("SHOVEL is not determined by the instructions"))
    }

    /// Names reachable from `SHOVEL` through the rules that were actually used.
    pub fn shovel_chain(&self, doc: &Instructions) -> Vec<bool> {
        let mut on_chain = vec![false; doc.names.len()];
        let mut stack = vec![doc.shovel];
        while let Some(i) = stack.pop() {
            if on_chain[i] {
                continue;
            }
            on_chain[i] = true;
            if let Some(ri) = self.used[i] {
                if let Kind::Offset { from, .. } = doc.rules[ri].kind {
                    stack.push(from);
                } else if let Kind::Between { a, b } = doc.rules[ri].kind {
                    stack.push(a);
                    stack.push(b);
                }
            }
        }
        on_chain
    }
}

// --- Part 2: the whole system of equations -------------------------------------------

/// One linear equation `Σ coeffs[i].1 · v_{name} = rhs`, `coeffs` sorted by name with no zero
/// coefficients, so the pivot variable is the last one.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub coeffs: Vec<(usize, Frac)>,
    pub rhs: Point,
    /// The rules this equation was built from — useful when an equation degenerates.
    pub src: Vec<usize>,
}

impl Row {
    fn coeff_of(&self, v: usize) -> Option<Frac> {
        self.coeffs.iter().find(|(w, _)| *w == v).map(|(_, c)| *c)
    }

    /// Add `k · term` to a row of at most three terms (used while building rows).
    fn push_term(&mut self, v: usize, k: Frac) {
        if let Some(e) = self.coeffs.iter_mut().find(|(w, _)| *w == v) {
            e.1 = e.1.add(k);
            return;
        }
        let at = self
            .coeffs
            .iter()
            .position(|(w, _)| *w > v)
            .unwrap_or(self.coeffs.len());
        self.coeffs.insert(at, (v, k));
    }

    fn prune(&mut self) {
        self.coeffs.retain(|(_, c)| !c.is_zero());
    }
}

/// `a − k · b`, kept in sorted, zero-free form.
fn combine(a: &Row, b: &Row, k: Frac) -> Row {
    let mut coeffs: Vec<(usize, Frac)> = Vec::with_capacity(a.coeffs.len() + b.coeffs.len());
    let (mut i, mut j) = (0usize, 0usize);
    while i < a.coeffs.len() || j < b.coeffs.len() {
        let (v, c) = if j >= b.coeffs.len() || (i < a.coeffs.len() && a.coeffs[i].0 < b.coeffs[j].0) {
            let (v, c) = a.coeffs[i];
            i += 1;
            (v, c)
        } else if i >= a.coeffs.len() || b.coeffs[j].0 < a.coeffs[i].0 {
            let (v, c) = b.coeffs[j];
            j += 1;
            (v, c.scale(k).neg())
        } else {
            let (v, ac) = a.coeffs[i];
            let bc = b.coeffs[j].1;
            i += 1;
            j += 1;
            (v, ac.sub(bc.scale(k)))
        };
        if !c.is_zero() {
            coeffs.push((v, c));
        }
    }
    let mut src = a.src.clone();
    for r in &b.src {
        if !src.contains(r) {
            src.push(*r);
        }
    }
    Row { coeffs, rhs: a.rhs.sub(b.rhs.scale(k)), src }
}

/// Equations that turned out to say `0 = something else`, i.e. instructions that cannot all
/// be true at once. They are dropped from the system; leaving them in would let an
/// inconsistent set of distractors "determine" every location.
#[derive(Clone, Debug, PartialEq)]
pub struct Contradiction {
    /// The location whose instruction clashed with what the system already said.
    pub name: usize,
    /// Every instruction that had to be combined to see the clash.
    pub rules: Vec<usize>,
}

/// The solved system: the coordinates of every location the equations pin down, and the
/// contradictions that had to be dropped to get there.
#[derive(Clone, Debug)]
pub struct Solved {
    pub values: Vec<Option<Point>>,
    pub contradictions: Vec<Contradiction>,
    /// For each location whose value is determined, the instructions the value was built from
    /// — the chain to follow if the number is to be checked by hand.
    pub derivation: Vec<Option<Vec<usize>>>,
}

impl Instructions {
    /// The linear equation one instruction stands for. All three shapes are linear in the
    /// coordinates with small integer coefficients, and x and y never mix, so the x and y
    /// parts are carried together as one vector right-hand side:
    ///
    /// * `X is at a,b` → `v_X = (a,b)`
    /// * `Y is d,e from X` → `v_Y − v_X = (d,e)`
    /// * `Z is between X and Y` → `2·v_Z − v_X − v_Y = (0,0)`
    fn equation(&self, index: usize) -> Row {
        let rule = &self.rules[index];
        let mut row = Row { coeffs: Vec::new(), rhs: Point::ZERO, src: vec![index] };
        match rule.kind {
            Kind::At { x, y } => {
                row.push_term(rule.name, Frac::int(1));
                row.rhs = Point { x: Frac::int(x), y: Frac::int(y) };
            }
            Kind::Offset { dx, dy, from } => {
                row.push_term(rule.name, Frac::int(1));
                row.push_term(from, Frac::int(-1));
                row.rhs = Point { x: Frac::int(dx), y: Frac::int(dy) };
            }
            Kind::Between { a, b } => {
                row.push_term(rule.name, Frac::int(2));
                row.push_term(a, Frac::int(-1));
                row.push_term(b, Frac::int(-1));
            }
        }
        row.prune();
        row
    }

    /// Solve every equation exactly by sparse Gaussian elimination, then read off the
    /// coordinates. Only variables whose reduced row mentions no free variable are determined;
    /// the rest stay `None`, which is the honest answer for the under-determined distractors.
    pub fn solve_system(&self) -> Solved {
        let n = self.names.len();
        let mut pivots: Vec<Option<Row>> = vec![None; n];
        let mut contradictions = Vec::new();

        // Forward elimination. A pivot row's pivot is its highest-numbered variable, and all
        // its other variables are lower, so reducing a row always lowers its highest variable
        // and must terminate.
        for index in 0..self.rules.len() {
            let rule = self.rules[index];
            let mut row = self.equation(index);
            loop {
                let Some(&(v, c)) = row.coeffs.last() else {
                    if !row.rhs.is_zero() {
                        contradictions.push(Contradiction {
                            name: rule.name,
                            rules: row.src.clone(),
                        });
                    }
                    break;
                };
                match pivots[v].clone() {
                    Some(p) => {
                        let reduced = combine(&row, &p, c);
                        row = reduced;
                    }
                    None => {
                        if c != Frac::int(1) {
                            for e in &mut row.coeffs {
                                e.1 = e.1.div(c);
                            }
                            row.rhs = row.rhs.scale(Frac::int(1).div(c));
                        }
                        pivots[v] = Some(row);
                        break;
                    }
                }
            }
        }

        // Back substitution, ascending: row `v` only mentions variables below `v`, and those
        // rows are already final, so eliminating `v` from every higher row leaves each pivot
        // row as `v = constant − Σ free`, which is what makes "determined" decidable: no free
        // variable in the row means the value cannot vary.
        for v in 0..n {
            let Some(prow) = pivots[v].clone() else { continue };
            for u in (v + 1)..n {
                let Some(row) = pivots[u].clone() else { continue };
                if let Some(c) = row.coeff_of(v) {
                    let reduced = combine(&row, &prow, c);
                    pivots[u] = Some(reduced);
                }
            }
        }

        let mut values = vec![None; n];
        let mut derivation: Vec<Option<Vec<usize>>> = vec![None; n];
        for (v, row) in pivots.iter().enumerate() {
            let Some(row) = row else { continue };
            debug_assert!(row
                .coeffs
                .iter()
                .all(|(w, _)| *w == v || pivots[*w].is_none()));
            // A lone coefficient means the row is `v = constant`: no free variable left in it,
            // so the coordinates cannot vary. Anything else depends on an under-determined
            // name and has no answer.
            if row.coeffs.len() == 1 {
                values[v] = Some(row.rhs);
                derivation[v] = Some(row.src.clone());
            }
        }
        Solved { values, contradictions, derivation }
    }

    /// The index of a name, if the document mentions it at all.
    pub fn index_of(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|n| n == name)
    }
}

/// The coordinates a document gives a named location, or `None` when the instructions do not
/// determine it.
pub fn named(text: &str, name: &str) -> Option<Point> {
    let doc = Instructions::parse(text);
    let i = doc.index_of(name)?;
    doc.solve_system().values[i]
}

/// The answer string `x,y` for a named location, panicking if it is not determined.
pub fn named_str(text: &str, name: &str) -> String {
    match named(text, name) {
        Some(p) => p.to_string(),
        None => panic!("{name} is not determined by the instructions"),
    }
}

/// Parse `"123,456"` or `"-2,+8"`.
fn pair(token: &str, line: &str) -> (i64, i64) {
    let (a, b) = token
        .split_once(',')
        .unwrap_or_else(|| panic!("expected a pair of numbers, got {token:?} in: {line}"));
    (number(a, line), number(b, line))
}

/// A signed decimal, which may carry an explicit `+`.
fn number(token: &str, line: &str) -> i64 {
    token
        .strip_prefix('+')
        .unwrap_or(token)
        .parse::<i64>()
        .unwrap_or_else(|_| panic!("expected a number, got {token:?} in: {line}"))
}

/// The coordinates `SHOVEL` ends up at.
pub fn solve(text: &str) -> Point {
    let doc = Instructions::parse(text);
    let res = doc.resolve();
    res.shovel(&doc)
}

/// The answer string, `x,y`.
pub fn solve_str(text: &str) -> String {
    solve(text).to_string()
}

