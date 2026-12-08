//! Shared library for Advent of Code 2026 solutions.
//!
//! Day 7: resolve a dependency graph of named 2D locations and report the
//! coordinates of `SHOVEL`.

use rustc_hash::FxHashMap as HashMap;

/// One location definition as parsed from an instruction line.
#[derive(Debug, Clone, PartialEq)]
enum Defn {
    /// `X is at 123,456`
    At(i64, i64),
    /// `X is -2,+8 from Y`
    Offset(i64, i64, String),
    /// `X is between A and B`
    Between(String, String),
}

/// Parse the instructions and return the coordinates of `SHOVEL` as "x,y".
///
/// Part 1: forward evaluation of the dependency graph, memoised.
pub fn solve(input: &str) -> String {
    let defns = parse(input);
    let mut memo: HashMap<String, (i64, i64)> = HashMap::default();
    let (x, y) = resolve("SHOVEL", &defns, &mut memo);
    format!("{x},{y}")
}

/// Part 2: treat every instruction as a linear equation over the named
/// locations and solve the connected component containing `target`
/// exactly (rational arithmetic), returning "x,y".
///
/// Equations per axis: `N is at x,y` → [N] = const;
/// `N is dx,dy from M` → [N] - [M] = const;
/// `N is between A and B` → 2·[N] - [A] - [B] = 0.
pub fn solve_system(input: &str, target: &str) -> String {
    let eqs = parse_all(input);
    let component = component_eqs(&eqs, target);

    // Assign a variable index to every name the component mentions.
    let mut var_of: HashMap<&str, u32> = HashMap::default();
    for &i in &component {
        for name in mentions(&eqs[i]) {
            let next = var_of.len() as u32;
            var_of.entry(name).or_insert(next);
        }
    }
    let target_var = *var_of.get(target).expect("target has no instruction");

    // Linearise: each instruction becomes `coeffs . vars = (cx, cy)`.
    let mut rows: Vec<Row> = component
        .iter()
        .map(|&i| linearise(&eqs[i], &var_of))
        .collect();

    // Variable elimination. `solved[v]` holds pivot v's expression as an
    // affine combination of the still-free variables, kept fully reduced
    // (later pivots are substituted back into it).
    let mut solved: HashMap<u32, (HashMap<u32, Rat>, Rat, Rat)> = HashMap::default();
    while let Some(pos) = rows.iter().position(|r| !r.coeffs.is_empty()) {
        let mut row = rows.swap_remove(pos);
        let (&pivot, &pc) = row.coeffs.iter().next().expect("row has a pivot");
        row.coeffs.remove(&pivot);
        // pivot = (cx, cy)/pc - sum over u of (c_u/pc)·u.
        let mut expr: HashMap<u32, Rat> = HashMap::default();
        for (u, cu) in &row.coeffs {
            expr.insert(*u, Rat::zero().sub(cu.div(pc)));
        }
        let ex = row.cx.div(pc);
        let ey = row.cy.div(pc);
        // Substitution: k·pivot + Σ c_u·u = (cx,cy), and
        // pivot = (ex,ey) + Σ e_u·u, hence
        // Σ (c_u + k·e_u)·u = (cx,cy) − k·(ex,ey).
        for r in &mut rows {
            if let Some(k) = r.coeffs.remove(&pivot) {
                for (u, cu) in &expr {
                    add_term(&mut r.coeffs, *u, k.mul(*cu));
                }
                r.cx = r.cx.sub(k.mul(ex));
                r.cy = r.cy.sub(k.mul(ey));
            }
        }
        for s in solved.values_mut() {
            if let Some(k) = s.0.remove(&pivot) {
                for (u, cu) in &expr {
                    add_term(&mut s.0, *u, k.mul(*cu));
                }
                s.1 = s.1.add(k.mul(ex));
                s.2 = s.2.add(k.mul(ey));
            }
        }
        solved.insert(pivot, (expr, ex, ey));
    }

    // Leftover rows must be 0 = 0, else the instructions contradict.
    for (i, r) in rows.iter().enumerate() {
        assert!(
            r.cx.is_zero() && r.cy.is_zero(),
            "contradictory instruction in row {i}"
        );
    }

    let (expr, x, y) = solved
        .get(&target_var)
        .expect("target vanished from the system");
    assert!(
        expr.values().all(|c| c.is_zero()),
        "location {target:?} is underdetermined"
    );
    format!("{},{}", fmt_rat(*x), fmt_rat(*y))
}

/// Parse all instruction lines into a name → definition map.
/// Later duplicates overwrite earlier ones (part-1 semantics).
fn parse(input: &str) -> HashMap<String, Defn> {
    parse_all(input).into_iter().collect()
}

/// Parse all instruction lines, keeping duplicates, in file order.
fn parse_all(input: &str) -> Vec<(String, Defn)> {
    input
        .lines()
        .map(|line| line.trim_end_matches('\r'))
        .filter(|line| !line.is_empty())
        .map(parse_line)
        .collect()
}

/// All names an instruction mentions: the defined name plus references.
fn mentions((name, defn): &(String, Defn)) -> Vec<&str> {
    match defn {
        Defn::At(..) => vec![name],
        Defn::Offset(_, _, from) => vec![name, from],
        Defn::Between(a, b) => vec![name, a, b],
    }
}

/// Indices of the instructions in the connected component of `target`
/// (BFS over the bipartite names ↔ equations graph), in discovery order.
fn component_eqs(eqs: &[(String, Defn)], target: &str) -> Vec<usize> {
    let mut touched_by: HashMap<&str, Vec<usize>> = HashMap::default();
    for (i, eq) in eqs.iter().enumerate() {
        for name in mentions(eq) {
            touched_by.entry(name).or_default().push(i);
        }
    }
    let mut seen_eq: HashMap<usize, ()> = HashMap::default();
    let mut seen_name: HashMap<&str, ()> = HashMap::default();
    let mut stack = vec![target];
    let mut out = Vec::new();
    while let Some(nm) = stack.pop() {
        if seen_name.insert(nm, ()).is_some() {
            continue;
        }
        for &i in touched_by.get(nm).into_iter().flatten() {
            if seen_eq.insert(i, ()).is_some() {
                continue;
            }
            out.push(i);
            stack.extend(mentions(&eqs[i]));
        }
    }
    out
}

/// One linearised instruction: `coeffs . vars = (cx, cy)`.
struct Row {
    coeffs: HashMap<u32, Rat>,
    cx: Rat,
    cy: Rat,
}

/// Turn one instruction into its per-axis linear row.
fn linearise((name, defn): &(String, Defn), var_of: &HashMap<&str, u32>) -> Row {
    let v = |s: &str| var_of[s];
    let mut coeffs: HashMap<u32, Rat> = HashMap::default();
    let (cx, cy);
    match defn {
        Defn::At(x, y) => {
            coeffs.insert(v(name), Rat::int(1));
            cx = Rat::int(*x);
            cy = Rat::int(*y);
        }
        Defn::Offset(dx, dy, from) => {
            coeffs.insert(v(name), Rat::int(1));
            coeffs.insert(v(from), Rat::int(-1));
            cx = Rat::int(*dx);
            cy = Rat::int(*dy);
        }
        Defn::Between(a, b) => {
            coeffs.insert(v(name), Rat::int(2));
            coeffs.insert(v(a), Rat::int(-1));
            coeffs.insert(v(b), Rat::int(-1));
            cx = Rat::zero();
            cy = Rat::zero();
        }
    }
    Row { coeffs, cx, cy }
}

/// Add `coef · var` into a coefficient map, dropping exact zeros.
fn add_term(map: &mut HashMap<u32, Rat>, var: u32, coef: Rat) {
    let e = map.entry(var).or_insert_with(Rat::zero);
    *e = e.add(coef);
    if e.is_zero() {
        map.remove(&var);
    }
}

/// Format a rational: bare integer when possible, else "n/d".
fn fmt_rat(r: Rat) -> String {
    if r.d == 1 {
        format!("{}", r.n)
    } else {
        format!("{}/{}", r.n, r.d)
    }
}

/// Exact rational number, normalised: `d > 0` and `gcd(|n|, d) == 1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Rat {
    n: i64,
    d: i64,
}

const fn gcd(a: u64, b: u64) -> u64 {
    if b == 0 { a } else { gcd(b, a % b) }
}

impl Rat {
    fn new(n: i64, d: i64) -> Rat {
        assert!(d != 0, "zero denominator");
        let (n, d) = if d < 0 { (-n, -d) } else { (n, d) };
        let g = gcd(n.unsigned_abs(), d as u64) as i64;
        Rat { n: n / g, d: d / g }
    }

    fn int(n: i64) -> Rat {
        Rat { n, d: 1 }
    }

    fn zero() -> Rat {
        Rat::int(0)
    }

    fn is_zero(self) -> bool {
        self.n == 0
    }

    fn add(self, o: Rat) -> Rat {
        Rat::new(self.n * o.d + o.n * self.d, self.d * o.d)
    }

    fn sub(self, o: Rat) -> Rat {
        self.add(Rat { n: -o.n, d: o.d })
    }

    fn mul(self, o: Rat) -> Rat {
        Rat::new(self.n * o.n, self.d * o.d)
    }

    fn div(self, o: Rat) -> Rat {
        assert!(o.n != 0, "division by zero");
        Rat::new(self.n * o.d, self.d * o.n)
    }
}

/// Parse a single instruction line.
fn parse_line(line: &str) -> (String, Defn) {
    let (name, rest) = line
        .split_once(" is ")
        .unwrap_or_else(|| panic!("bad instruction: {line:?}"));
    let defn = if let Some(coords) = rest.strip_prefix("at ") {
        let (x, y) = parse_pair(coords);
        Defn::At(x, y)
    } else if let (Some(pair), Some(from)) =
        (rest.split_once(" from ").map(|(p, _)| p), rest.split_once(" from ").map(|(_, f)| f))
    {
        let (dx, dy) = parse_pair(pair);
        Defn::Offset(dx, dy, from.to_string())
    } else if let Some(middle) = rest.strip_prefix("between ") {
        let (a, b) = middle
            .split_once(" and ")
            .unwrap_or_else(|| panic!("bad between: {line:?}"));
        Defn::Between(a.to_string(), b.to_string())
    } else {
        panic!("bad instruction: {line:?}");
    };
    (name.to_string(), defn)
}

/// Parse "123,456" or "-2,+8" into a pair of integers. Signs are optional.
fn parse_pair(s: &str) -> (i64, i64) {
    let (a, b) = s
        .split_once(',')
        .unwrap_or_else(|| panic!("bad coordinate pair: {s:?}"));
    (a.parse().expect("bad integer"), b.parse().expect("bad integer"))
}

/// Resolve a location's coordinates, memoizing every result.
fn resolve(
    name: &str,
    defns: &HashMap<String, Defn>,
    memo: &mut HashMap<String, (i64, i64)>,
) -> (i64, i64) {
    if let Some(&hit) = memo.get(name) {
        return hit;
    }
    let defn = defns
        .get(name)
        .unwrap_or_else(|| panic!("location {name:?} has no instruction"));
    let coords = match defn {
        Defn::At(x, y) => (*x, *y),
        Defn::Offset(dx, dy, from) => {
            let (fx, fy) = resolve(from, defns, memo);
            (fx + dx, fy + dy)
        }
        Defn::Between(a, b) => {
            let (ax, ay) = resolve(a, defns, memo);
            let (bx, by) = resolve(b, defns, memo);
            ((ax + bx) / 2, (ay + by) / 2)
        }
    };
    memo.insert(name.to_string(), coords);
    coords
}

