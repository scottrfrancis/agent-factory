//! Day 7: Lava Flows — resolve location instructions to find the SHOVEL.

use rustc_hash::FxHashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Point {
    pub x: i64,
    pub y: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Instr {
    At(Point),
    Offset { delta: Point, from: String },
    Between(String, String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub target: String,
    pub instr: Instr,
}

/// Parse `X,Y` (each part may carry a leading `+` or `-`).
fn parse_point(s: &str) -> Result<Point, String> {
    let (a, b) = s
        .split_once(',')
        .ok_or_else(|| format!("bad coordinates {s:?}"))?;
    let num = |t: &str| {
        t.parse::<i64>()
            .map_err(|e| format!("bad number {t:?}: {e}"))
    };
    Ok(Point { x: num(a)?, y: num(b)? })
}

fn is_name(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_uppercase())
}

fn parse_line(line: &str) -> Result<Rule, String> {
    let w: Vec<&str> = line.split_whitespace().collect();
    let bad = || format!("unrecognised instruction {line:?}");
    if w.len() < 4 || w[1] != "is" || !is_name(w[0]) {
        return Err(bad());
    }
    let name = |s: &str| {
        if is_name(s) {
            Ok(s.to_string())
        } else {
            Err(bad())
        }
    };
    let instr = match (w.len(), w[2]) {
        (4, "at") => Instr::At(parse_point(w[3])?),
        (6, "between") if w[4] == "and" => Instr::Between(name(w[3])?, name(w[5])?),
        (5, _) if w[3] == "from" => Instr::Offset {
            delta: parse_point(w[2])?,
            from: name(w[4])?,
        },
        _ => return Err(bad()),
    };
    Ok(Rule {
        target: w[0].to_string(),
        instr,
    })
}

/// Parse every non-blank line into a [`Rule`].
pub fn parse(input: &str) -> Result<Vec<Rule>, String> {
    input
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(parse_line)
        .collect()
}

#[derive(Clone, Copy)]
enum IKind {
    At(Point),
    Offset(Point, usize),
    Between(usize, usize),
}

/// Propagate known positions forward through the rules (Kahn-style worklist)
/// and return every location that can be resolved.
pub fn resolve(rules: &[Rule]) -> Result<FxHashMap<String, Point>, String> {
    // Intern names to dense ids.
    let mut ids: FxHashMap<&str, usize> = FxHashMap::default();
    let mut names: Vec<&str> = Vec::new();
    let mut intern = |s| -> usize {
        *ids.entry(s).or_insert_with(|| {
            names.push(s);
            names.len() - 1
        })
    };
    let mut targets = Vec::with_capacity(rules.len());
    let mut kinds = Vec::with_capacity(rules.len());
    for r in rules {
        targets.push(intern(&r.target));
        kinds.push(match &r.instr {
            Instr::At(p) => IKind::At(*p),
            Instr::Offset { delta, from } => IKind::Offset(*delta, intern(from)),
            Instr::Between(a, b) => {
                let a = intern(a);
                IKind::Between(a, intern(b))
            }
        });
    }
    let n = names.len();

    // Dependency bookkeeping.
    let mut dependents: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut missing: Vec<u8> = vec![0; rules.len()];
    let mut queue = std::collections::VecDeque::new();
    for (ri, k) in kinds.iter().enumerate() {
        let deps: &[usize] = match k {
            IKind::At(_) => &[],
            IKind::Offset(_, a) => std::slice::from_ref(a),
            IKind::Between(a, b) => &[*a, *b],
        };
        // A rule reading the same name twice is listed twice, keeping counts exact.
        for &d in deps {
            dependents[d].push(ri);
        }
        missing[ri] = deps.len() as u8;
        if deps.is_empty() {
            queue.push_back(ri);
        }
    }

    let mut pos: Vec<Option<Point>> = vec![None; n];
    while let Some(ri) = queue.pop_front() {
        let t = targets[ri];
        let value = match kinds[ri] {
            IKind::At(p) => p,
            IKind::Offset(d, a) => {
                let p = pos[a].expect("dependency known");
                Point { x: p.x + d.x, y: p.y + d.y }
            }
            IKind::Between(a, b) => {
                let (p, q) = (pos[a].expect("known"), pos[b].expect("known"));
                let (sx, sy) = (p.x + q.x, p.y + q.y);
                if sx % 2 != 0 || sy % 2 != 0 {
                    return Err(format!(
                        "{} is between {} and {}, which is not a lattice point",
                        names[t], names[a], names[b]
                    ));
                }
                Point { x: sx / 2, y: sy / 2 }
            }
        };
        match pos[t] {
            Some(old) if old == value => {}
            Some(old) => {
                return Err(format!(
                    "conflicting definitions for {}: {old:?} vs {value:?}",
                    names[t]
                ))
            }
            None => {
                pos[t] = Some(value);
                for &dr in &dependents[t] {
                    missing[dr] -= 1;
                    if missing[dr] == 0 {
                        queue.push_back(dr);
                    }
                }
            }
        }
    }

    Ok(names
        .iter()
        .zip(&pos)
        .filter_map(|(name, p)| p.map(|p| (name.to_string(), p)))
        .collect())
}

/// Coordinates of `name` after following the instructions in `input`.
pub fn locate(input: &str, name: &str) -> Result<Point, String> {
    let rules = parse(input)?;
    let known = resolve(&rules)?;
    known
        .get(name)
        .copied()
        .ok_or_else(|| format!("{name} cannot be resolved"))
}

/// The puzzle answer: the SHOVEL's coordinates as `x,y`.
pub fn solve(input: &str) -> Result<String, String> {
    let p = locate(input, "SHOVEL")?;
    Ok(format!("{},{}", p.x, p.y))
}

// ---------------------------------------------------------------------------
// Part 2: the instructions as a linear system, solved by Gauss–Jordan elimination.

/// One linear equation `sum(coef * var) = rhs`, shared by the x and y systems.
/// Invariants: terms sorted by variable id, no zero coefficients, content
/// primitive (gcd 1), first-chosen pivot coefficient kept positive.
#[derive(Debug, Clone)]
struct Row {
    terms: Vec<(usize, i128)>,
    rhs: [i128; 2],
}

const OVERFLOW: &str = "arithmetic overflow during elimination";

fn gcd(mut a: i128, mut b: i128) -> i128 {
    a = a.abs();
    b = b.abs();
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

impl Row {
    /// Build a row from possibly repeated, possibly cancelling terms.
    fn new(mut terms: Vec<(usize, i128)>, rhs: [i128; 2]) -> Row {
        terms.sort_unstable_by_key(|&(v, _)| v);
        let mut merged: Vec<(usize, i128)> = Vec::with_capacity(terms.len());
        for (v, c) in terms {
            match merged.last_mut() {
                Some((lv, lc)) if *lv == v => *lc += c,
                _ => merged.push((v, c)),
            }
        }
        merged.retain(|&(_, c)| c != 0);
        let mut row = Row { terms: merged, rhs };
        row.make_primitive();
        row
    }

    fn coef(&self, var: usize) -> Option<i128> {
        self.terms
            .binary_search_by_key(&var, |&(v, _)| v)
            .ok()
            .map(|i| self.terms[i].1)
    }

    fn make_primitive(&mut self) {
        let g = self
            .terms
            .iter()
            .map(|&(_, c)| c)
            .chain(self.rhs)
            .fold(0, gcd);
        if g > 1 {
            for t in &mut self.terms {
                t.1 /= g;
            }
            self.rhs = self.rhs.map(|x| x / g);
        }
    }

    /// `self <- b*self - a*pivot`, where `a`, `b` are `var`'s coefficients in
    /// `self` and `pivot`; removes `var` from `self`.
    fn eliminate(&mut self, pivot: &Row, var: usize) -> Result<(), String> {
        let a = self.coef(var).expect("var present in row");
        let b = pivot.coef(var).expect("var present in pivot");
        let mul = |x: i128, y: i128| x.checked_mul(y).ok_or(OVERFLOW);
        let lin = |x: i128, y: i128| -> Result<i128, String> {
            Ok(mul(b, x)?.checked_sub(mul(a, y)?).ok_or(OVERFLOW)?)
        };
        let (s, p) = (&self.terms, &pivot.terms);
        let mut out = Vec::with_capacity(s.len() + p.len());
        let (mut i, mut j) = (0, 0);
        while i < s.len() || j < p.len() {
            let (v, c) = match (s.get(i), p.get(j)) {
                (Some(&(sv, sc)), Some(&(pv, pc))) if sv == pv => {
                    i += 1;
                    j += 1;
                    (sv, lin(sc, pc)?)
                }
                (Some(&(sv, sc)), Some(&(pv, _))) if sv < pv => {
                    i += 1;
                    (sv, lin(sc, 0)?)
                }
                (Some(&(sv, sc)), None) => {
                    i += 1;
                    (sv, lin(sc, 0)?)
                }
                (_, Some(&(pv, pc))) => {
                    j += 1;
                    (pv, lin(0, pc)?)
                }
                (None, None) => unreachable!(),
            };
            if c != 0 {
                out.push((v, c));
            }
        }
        debug_assert!(out.iter().all(|&(v, _)| v != var));
        self.terms = out;
        self.rhs = [lin(self.rhs[0], pivot.rhs[0])?, lin(self.rhs[1], pivot.rhs[1])?];
        self.make_primitive();
        Ok(())
    }
}

/// The instructions as a linear system in reduced row echelon form.
pub struct System {
    ids: FxHashMap<String, usize>,
    rows: Vec<Row>,
    pivot_of: Vec<Option<usize>>,
}

impl System {
    /// The value of `name`, if the system determines it and it is a lattice point.
    pub fn value(&self, name: &str) -> Result<Point, String> {
        let undetermined = || format!("{name} is not determined by the instructions");
        let &id = self.ids.get(name).ok_or_else(undetermined)?;
        let row = &self.rows[self.pivot_of[id].ok_or_else(undetermined)?];
        if row.terms.len() != 1 {
            return Err(undetermined());
        }
        let c = row.terms[0].1;
        let [bx, by] = row.rhs;
        if bx % c != 0 || by % c != 0 {
            return Err(format!("{name} is at ({bx}/{c}, {by}/{c}), not a lattice point"));
        }
        let conv = |v: i128| i64::try_from(v / c).map_err(|_| format!("{name} out of range"));
        Ok(Point { x: conv(bx)?, y: conv(by)? })
    }
}

/// Turn every rule into an equation and run incremental Gauss–Jordan elimination.
pub fn build_system(rules: &[Rule]) -> Result<System, String> {
    let mut ids: FxHashMap<String, usize> = FxHashMap::default();
    fn intern(ids: &mut FxHashMap<String, usize>, s: &str) -> usize {
        let n = ids.len();
        *ids.entry(s.to_string()).or_insert(n)
    }
    let mut rows: Vec<Row> = Vec::new();
    let mut pivot_of: Vec<Option<usize>> = Vec::new();

    for rule in rules {
        let t = intern(&mut ids, &rule.target);
        let pt = |p: &Point| [p.x as i128, p.y as i128];
        let mut r = match &rule.instr {
            Instr::At(p) => Row::new(vec![(t, 1)], pt(p)),
            Instr::Offset { delta, from } => Row::new(vec![(t, 1), (intern(&mut ids, from), -1)], pt(delta)),
            Instr::Between(a, b) => {
                let (a, b) = (intern(&mut ids, a), intern(&mut ids, b));
                Row::new(vec![(t, 2), (a, -1), (b, -1)], [0, 0])
            }
        };
        pivot_of.resize(ids.len(), None);

        // Reduce by existing pivots. Pivot rows contain no other pivot
        // variable, so each elimination only adds free variables.
        let pivots_in_r: Vec<usize> = r
            .terms
            .iter()
            .map(|&(v, _)| v)
            .filter(|&v| pivot_of[v].is_some())
            .collect();
        for v in pivots_in_r {
            r.eliminate(&rows[pivot_of[v].unwrap()], v)?;
        }

        if r.terms.is_empty() {
            if r.rhs != [0, 0] {
                return Err(format!("inconsistent instructions at {:?}", rule.target));
            }
            continue; // redundant
        }

        // Smallest |coefficient|, then lowest id.
        let &(pv, pc) = r
            .terms
            .iter()
            .min_by_key(|&&(v, c)| (c.abs(), v))
            .unwrap();
        if pc < 0 {
            for term in &mut r.terms {
                term.1 = -term.1;
            }
            r.rhs = r.rhs.map(|x| -x);
        }
        for row in rows.iter_mut() {
            if row.coef(pv).is_some() {
                row.eliminate(&r, pv)?;
            }
        }
        pivot_of[pv] = Some(rows.len());
        rows.push(r);
    }

    Ok(System { ids, rows, pivot_of })
}

/// Coordinates of `name` if the instructions, read as linear equations, fix it.
pub fn locate_exact(input: &str, name: &str) -> Result<Point, String> {
    build_system(&parse(input)?)?.value(name)
}

/// The part 2 answer: the coordinates of `X` as `x,y`.
pub fn solve_part2(input: &str) -> Result<String, String> {
    let p = locate_exact(input, "X")?;
    Ok(format!("{},{}", p.x, p.y))
}

