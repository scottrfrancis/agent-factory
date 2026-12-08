#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Def {
    At(i64, i64),
    Offset(i64, i64, String),
    Between(String, String),
}

use rustc_hash::FxHashMap;

fn pair(s: &str) -> Result<(i64, i64), String> {
    let (a, b) = s.split_once(',').ok_or_else(|| format!("bad pair {s:?}"))?;
    let p = |t: &str| t.parse::<i64>().map_err(|e| format!("bad number {t:?}: {e}"));
    Ok((p(a)?, p(b)?))
}

pub fn parse_line(line: &str) -> Result<(String, Def), String> {
    let w: Vec<&str> = line.split_whitespace().collect();
    let def = match w.as_slice() {
        [_, "is", "at", xy] => {
            let (x, y) = pair(xy)?;
            Def::At(x, y)
        }
        [_, "is", d, "from", r] => {
            let (dx, dy) = pair(d)?;
            Def::Offset(dx, dy, r.to_string())
        }
        [_, "is", "between", a, "and", b] => Def::Between(a.to_string(), b.to_string()),
        _ => return Err(format!("unrecognised line {line:?}")),
    };
    Ok((w[0].to_string(), def))
}

pub fn parse(input: &str) -> Result<Vec<(String, Def)>, String> {
    input
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(parse_line)
        .collect()
}

/// Fixpoint propagation: apply every definition whose inputs are known until
/// nothing changes; duplicate definitions must agree.
pub fn propagate(defs: &[(String, Def)]) -> Result<FxHashMap<String, (i64, i64)>, String> {
    let mut known: FxHashMap<String, (i64, i64)> = FxHashMap::default();
    loop {
        let mut changed = false;
        for (name, def) in defs {
            let p = match def {
                Def::At(x, y) => Some((*x, *y)),
                Def::Offset(dx, dy, r) => known.get(r).map(|&(x, y)| (x + dx, y + dy)),
                Def::Between(a, b) => match (known.get(a), known.get(b)) {
                    (Some(&(ax, ay)), Some(&(bx, by))) => {
                        if (ax + bx) % 2 != 0 || (ay + by) % 2 != 0 {
                            return Err(format!("{name} is not on an integer midpoint"));
                        }
                        Some(((ax + bx) / 2, (ay + by) / 2))
                    }
                    _ => None,
                },
            };
            if let Some(p) = p {
                match known.get(name) {
                    None => {
                        known.insert(name.clone(), p);
                        changed = true;
                    }
                    Some(&q) if q != p => {
                        return Err(format!("conflicting positions for {name}: {q:?} vs {p:?}"));
                    }
                    Some(_) => {}
                }
            }
        }
        if !changed {
            return Ok(known);
        }
    }
}

pub fn resolve_all(input: &str, name: &str) -> Result<(i64, i64), String> {
    let known = propagate(&parse(input)?)?;
    known
        .get(name)
        .copied()
        .ok_or_else(|| format!("{name} cannot be resolved"))
}

pub fn solve(input: &str) -> Result<String, String> {
    let (x, y) = resolve_all(input, "SHOVEL")?;
    Ok(format!("{x},{y}"))
}

fn pow_mod(mut b: i128, mut e: i128, p: i128) -> i128 {
    let mut r = 1;
    b = b.rem_euclid(p);
    while e > 0 {
        if e & 1 == 1 {
            r = r * b % p;
        }
        b = b * b % p;
        e >>= 1;
    }
    r
}

/// Gauss-Jordan over Z/p on the whole instruction system; returns the signed
/// residues of `name`'s x and y if they are determined.
fn solve_mod<'a>(defs: &'a [(String, Def)], name: &str, p: i128) -> Result<(i128, i128), String> {
    let mut id: FxHashMap<&'a str, usize> = FxHashMap::default();
    let mut col = |s: &'a str| -> usize {
        let n = id.len();
        *id.entry(s).or_insert(n)
    };
    let mut rows: Vec<(Vec<(usize, i128)>, i128, i128)> = Vec::with_capacity(defs.len());
    for (n, d) in defs {
        let ni = col(n);
        rows.push(match d {
            Def::At(x, y) => (vec![(ni, 1)], *x as i128, *y as i128),
            Def::Offset(dx, dy, r) => (vec![(ni, 1), (col(r), -1)], *dx as i128, *dy as i128),
            Def::Between(a, b) => (vec![(ni, 2), (col(a), -1), (col(b), -1)], 0, 0),
        });
    }
    let target = *id.get(name).ok_or_else(|| format!("{name} is never mentioned"))?;
    let nv = id.len();
    let w = nv + 2;
    let mut m: Vec<Vec<i128>> = rows
        .iter()
        .map(|(terms, x, y)| {
            let mut r = vec![0i128; w];
            for &(i, c) in terms {
                r[i] = (r[i] + c).rem_euclid(p);
            }
            r[nv] = x.rem_euclid(p);
            r[nv + 1] = y.rem_euclid(p);
            r
        })
        .collect();
    let mut pivot_row = vec![usize::MAX; nv];
    let mut rank = 0;
    for c in 0..nv {
        let Some(s) = (rank..m.len()).find(|&r| m[r][c] != 0) else {
            continue;
        };
        m.swap(rank, s);
        let iv = pow_mod(m[rank][c], p - 2, p);
        for v in m[rank].iter_mut() {
            *v = *v * iv % p;
        }
        let prow = m[rank].clone();
        for (r, row) in m.iter_mut().enumerate() {
            if r != rank && row[c] != 0 {
                let f = row[c];
                for k in c..w {
                    if prow[k] != 0 {
                        row[k] = (row[k] - f * prow[k]).rem_euclid(p);
                    }
                }
            }
        }
        pivot_row[c] = rank;
        rank += 1;
    }
    if m[rank..].iter().any(|r| r[nv] != 0 || r[nv + 1] != 0) {
        return Err("instructions are inconsistent".into());
    }
    let r = pivot_row[target];
    if r == usize::MAX || (0..nv).any(|k| k != target && m[r][k] != 0) {
        return Err(format!("{name} is not determined"));
    }
    let signed = |v: i128| if v > p / 2 { v - p } else { v };
    Ok((signed(m[r][nv]), signed(m[r][nv + 1])))
}

/// Solve the whole system of instructions as linear equations and return the
/// integer coordinates of `name`, checked with two primes.
pub fn linear_solve(input: &str, name: &str) -> Result<(i64, i64), String> {
    let defs = parse(input)?;
    let a = solve_mod(&defs, name, (1i128 << 61) - 1)?;
    let b = solve_mod(&defs, name, (1i128 << 31) - 1)?;
    let lim = 1i128 << 29;
    if a != b || a.0.abs() >= lim || a.1.abs() >= lim {
        return Err(format!("{name} is not at integer coordinates"));
    }
    Ok((a.0 as i64, a.1 as i64))
}

pub fn solve_part2(input: &str) -> Result<String, String> {
    let (x, y) = linear_solve(input, "X")?;
    Ok(format!("{x},{y}"))
}

