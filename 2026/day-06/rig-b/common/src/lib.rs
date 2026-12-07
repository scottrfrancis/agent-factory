//! Day 6: Obscured Airfield — find the middle light of a scrambled square grid graph.

use rustc_hash::FxHashMap;
use std::collections::VecDeque;

/// Undirected graph with dense node indices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Graph {
    /// `ids[i]` is the label of node `i`.
    pub ids: Vec<u32>,
    /// `adj[i]` is the sorted, deduplicated neighbour list of node `i`.
    pub adj: Vec<Vec<usize>>,
}

impl Graph {
    /// Dense index of a label, if present.
    pub fn index_of(&self, id: u32) -> Option<usize> {
        self.ids.iter().position(|&x| x == id)
    }

    /// Neighbour labels of a label, sorted ascending.
    pub fn neighbours(&self, id: u32) -> Option<Vec<u32>> {
        let i = self.index_of(id)?;
        let mut v: Vec<u32> = self.adj[i].iter().map(|&j| self.ids[j]).collect();
        v.sort_unstable();
        Some(v)
    }
}

/// Parse the instruction manual into an undirected graph.
pub fn parse(input: &str) -> Result<Graph, String> {
    let mut index: FxHashMap<u32, usize> = FxHashMap::default();
    let mut ids: Vec<u32> = Vec::new();
    let mut adj: Vec<Vec<usize>> = Vec::new();

    let mut node = |id: u32, ids: &mut Vec<u32>, adj: &mut Vec<Vec<usize>>| -> usize {
        *index.entry(id).or_insert_with(|| {
            ids.push(id);
            adj.push(Vec::new());
            ids.len() - 1
        })
    };

    for (lineno, raw) in input.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let bad = |what: &str| format!("line {}: {what}: {line:?}", lineno + 1);
        let (left, right) = line.split_once('-').ok_or_else(|| bad("missing '-'"))?;
        let a: u32 = left.trim().parse().map_err(|_| bad("bad light ID"))?;
        let ai = node(a, &mut ids, &mut adj);
        let right = right.trim();
        if right.is_empty() {
            continue;
        }
        for tok in right.split(',') {
            let b: u32 = tok.trim().parse().map_err(|_| bad("bad light ID"))?;
            if b == a {
                return Err(bad("light connected to itself"));
            }
            let bi = node(b, &mut ids, &mut adj);
            adj[ai].push(bi);
            adj[bi].push(ai);
        }
    }
    for list in &mut adj {
        list.sort_unstable();
        list.dedup();
    }
    Ok(Graph { ids, adj })
}

/// BFS hop distances from `start`; `u32::MAX` marks unreached nodes.
fn bfs(adj: &[Vec<usize>], start: usize) -> Vec<u32> {
    let mut dist = vec![u32::MAX; adj.len()];
    let mut queue = VecDeque::new();
    dist[start] = 0;
    queue.push_back(start);
    while let Some(u) = queue.pop_front() {
        let d = dist[u] + 1;
        for &v in &adj[u] {
            if dist[v] == u32::MAX {
                dist[v] = d;
                queue.push_back(v);
            }
        }
    }
    dist
}

/// Part 1: the ID of the light exactly in the middle of the square grid.
pub fn middle_light(input: &str) -> Result<u32, String> {
    let g = parse(input)?;
    let v = g.ids.len();
    match v {
        0 => return Err("no lights in the manual".into()),
        1 => return Ok(g.ids[0]),
        _ => {}
    }
    let n = v.isqrt();
    if n * n != v {
        return Err(format!("{v} lights do not form a square grid"));
    }
    if n % 2 == 0 {
        return Err(format!("{n}x{n} grid has no exact middle light"));
    }

    let corners: Vec<usize> = (0..v).filter(|&i| g.adj[i].len() == 2).collect();
    if corners.len() != 4 {
        return Err(format!("expected 4 corner lights, found {}", corners.len()));
    }
    let dists: Vec<Vec<u32>> = corners.iter().map(|&c| bfs(&g.adj, c)).collect();

    let ecc: Vec<u32> = (0..v)
        .map(|i| dists.iter().map(|d| d[i]).max().unwrap_or(u32::MAX))
        .collect();
    if ecc.contains(&u32::MAX) {
        return Err("the wiring is not connected".into());
    }
    let best = *ecc.iter().min().expect("v >= 2");
    let mut winners = (0..v).filter(|&i| ecc[i] == best);
    let mid = winners.next().expect("minimum is attained");
    if winners.next().is_some() {
        return Err("no unique middle light".into());
    }
    if best as usize != n - 1 {
        return Err(format!(
            "middle candidate is {best} wires from a corner, expected {}",
            n - 1
        ));
    }
    Ok(g.ids[mid])
}


// ---------------------------------------------------------------- part 2

/// Real puzzle anchors: light ID → required coordinates.
pub const ANCHORS: [(u32, (i64, i64)); 3] = [(1, (47, 30)), (2, (29, 59)), (3, (56, 35))];
/// Real puzzle target light.
pub const TARGET: u32 = 2026;

/// Grid position `(x, y)` of every dense node, correct up to a symmetry of the square.
pub fn grid_positions(g: &Graph) -> Result<Vec<(i64, i64)>, String> {
    let v = g.ids.len();
    match v {
        0 => return Err("no lights in the manual".into()),
        1 => return Ok(vec![(0, 0)]),
        _ => {}
    }
    let n = v.isqrt();
    if n * n != v {
        return Err(format!("{v} lights do not form a square grid"));
    }
    let side = (n - 1) as i64;

    let corners: Vec<usize> = (0..v).filter(|&i| g.adj[i].len() == 2).collect();
    if corners.len() != 4 {
        return Err(format!("expected 4 corner lights, found {}", corners.len()));
    }
    let a = corners[0];
    let da = bfs(&g.adj, a);
    let b = *corners[1..]
        .iter()
        .find(|&&c| da[c] as i64 == side)
        .ok_or("no corner shares a side with the first corner")?;
    let db = bfs(&g.adj, b);

    let mut pos = Vec::with_capacity(v);
    for i in 0..v {
        if da[i] == u32::MAX || db[i] == u32::MAX {
            return Err("the wiring is not connected".into());
        }
        let (da, db) = (da[i] as i64, db[i] as i64);
        let (xn, yn) = (da - db + side, da + db - side);
        if xn % 2 != 0 || yn % 2 != 0 {
            return Err(format!("light {} does not fit on the grid", g.ids[i]));
        }
        let (x, y) = (xn / 2, yn / 2);
        if !(0..=side).contains(&x) || !(0..=side).contains(&y) {
            return Err(format!("light {} falls outside the grid", g.ids[i]));
        }
        pos.push((x, y));
    }

    let mut taken = vec![false; v];
    for (i, &(x, y)) in pos.iter().enumerate() {
        let cell = &mut taken[y as usize * n + x as usize];
        if *cell {
            return Err(format!("light {} shares a grid point", g.ids[i]));
        }
        *cell = true;
    }
    for (i, list) in g.adj.iter().enumerate() {
        for &j in list {
            let d = (pos[i].0 - pos[j].0).abs() + (pos[i].1 - pos[j].1).abs();
            if d != 1 {
                return Err(format!(
                    "wire {}-{} does not join neighbouring grid points",
                    g.ids[i], g.ids[j]
                ));
            }
        }
    }
    Ok(pos)
}

/// The 8 symmetries of the square, `[[a, b], [c, d]]`: `(x, y) → (a·x + b·y, c·x + d·y)`.
const ORIENTATIONS: [[[i64; 2]; 2]; 8] = [
    [[1, 0], [0, 1]],   // identity
    [[0, -1], [1, 0]],  // rotate 90°
    [[-1, 0], [0, -1]], // rotate 180°
    [[0, 1], [-1, 0]],  // rotate 270°
    [[0, 1], [1, 0]],   // reflect: swap axes
    [[0, -1], [-1, 0]], // reflect: anti-diagonal
    [[-1, 0], [0, 1]],  // reflect: x → −x
    [[1, 0], [0, -1]],  // reflect: y → −y
];

fn apply(m: &[[i64; 2]; 2], (x, y): (i64, i64)) -> (i64, i64) {
    (m[0][0] * x + m[0][1] * y, m[1][0] * x + m[1][1] * y)
}

/// Coordinates of `target` once the grid is rotated/flipped and shifted so that
/// every anchor light sits at its given coordinates.
pub fn light_position(
    input: &str,
    anchors: &[(u32, (i64, i64))],
    target: u32,
) -> Result<(i64, i64), String> {
    let g = parse(input)?;
    let pos = grid_positions(&g)?;
    let at = |id: u32| -> Result<(i64, i64), String> {
        g.index_of(id)
            .map(|i| pos[i])
            .ok_or_else(|| format!("light {id} is not in the manual"))
    };
    let placed: Vec<((i64, i64), (i64, i64))> = anchors
        .iter()
        .map(|&(id, q)| at(id).map(|p| (p, q)))
        .collect::<Result<_, _>>()?;
    let target_pos = at(target)?;
    let &(p0, q0) = placed.first().ok_or("no anchor lights given")?;

    let mut answer: Option<(i64, i64)> = None;
    for m in &ORIENTATIONS {
        let mp0 = apply(m, p0);
        let t = (q0.0 - mp0.0, q0.1 - mp0.1);
        let image = |p| {
            let mp = apply(m, p);
            (mp.0 + t.0, mp.1 + t.1)
        };
        if placed.iter().all(|&(p, q)| image(p) == q) {
            let here = image(target_pos);
            match answer {
                None => answer = Some(here),
                Some(prev) if prev != here => {
                    return Err(format!(
                        "orientation is ambiguous: light {target} could be at {prev:?} or {here:?}"
                    ))
                }
                Some(_) => {}
            }
        }
    }
    answer.ok_or_else(|| "the anchors do not fit any rotation/flip of the grid".into())
}

/// Part 2: coordinates of light 2026 with the real puzzle's anchors.
pub fn oriented_position(input: &str) -> Result<(i64, i64), String> {
    light_position(input, &ANCHORS, TARGET)
}


