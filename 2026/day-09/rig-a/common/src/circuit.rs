//! Part 2: repair the board into one closed loop (a Hamiltonian cycle over
//! the trace cells) by edge propagation plus backtracking with a trail.
use std::collections::VecDeque;

const UNK: u8 = 0;
const ON: u8 = 1;
const OFF: u8 = 2;
/// Direction bits N, E, S, W, matching the shape table in lib.rs.
const DBITS: [u8; 4] = [1, 2, 4, 8];

enum Change {
    Edge(usize, u8),
    Partner(usize, usize),
    OnCount(usize),
}

struct Solver {
    w: usize,
    /// For each cell and direction N/E/S/W: (edge id, neighbour cell) if both are traces.
    adj: Vec<[Option<(usize, usize)>; 4]>,
    trace: Vec<bool>,
    ncells: usize,
    edge: Vec<u8>,
    partner: Vec<usize>,
    on_count: usize,
    trail: Vec<Change>,
    queue: VecDeque<usize>,
    solutions: Vec<Vec<u8>>,
}

impl Solver {
    fn set_edge(&mut self, e: usize, v: u8) {
        self.trail.push(Change::Edge(e, self.edge[e]));
        self.edge[e] = v;
    }
    fn set_partner(&mut self, c: usize, p: usize) {
        self.trail.push(Change::Partner(c, self.partner[c]));
        self.partner[c] = p;
    }
    fn undo(&mut self, mark: usize) {
        while self.trail.len() > mark {
            match self.trail.pop().unwrap() {
                Change::Edge(e, v) => self.edge[e] = v,
                Change::Partner(c, p) => self.partner[c] = p,
                Change::OnCount(n) => self.on_count = n,
            }
        }
    }
    fn counts(&self, c: usize) -> (usize, usize) {
        let (mut on, mut unk) = (0, 0);
        for &(e, _) in self.adj[c].iter().flatten() {
            match self.edge[e] {
                ON => on += 1,
                UNK => unk += 1,
                _ => {}
            }
        }
        (on, unk)
    }
    fn set_on(&mut self, e: usize, a: usize, b: usize) -> bool {
        match self.edge[e] {
            ON => return true,
            OFF => return false,
            _ => {}
        }
        if self.counts(a).0 >= 2 || self.counts(b).0 >= 2 {
            return false;
        }
        let (pa, pb) = (self.partner[a], self.partner[b]);
        self.set_edge(e, ON);
        self.trail.push(Change::OnCount(self.on_count));
        self.on_count += 1;
        if pa == b {
            if self.on_count != self.ncells {
                return false;
            }
        } else {
            self.set_partner(pa, pb);
            self.set_partner(pb, pa);
            self.queue.extend([pa, pb]);
        }
        self.queue.extend([a, b]);
        true
    }
    fn set_off(&mut self, e: usize, a: usize, b: usize) -> bool {
        match self.edge[e] {
            OFF => return true,
            ON => return false,
            _ => {}
        }
        self.set_edge(e, OFF);
        self.queue.extend([a, b]);
        true
    }
    fn process(&mut self, c: usize) -> bool {
        let (on, unk) = self.counts(c);
        if on > 2 || on + unk < 2 {
            return false;
        }
        if unk == 0 {
            return true;
        }
        for (e, n) in self.adj[c].into_iter().flatten() {
            if self.edge[e] != UNK {
                continue;
            }
            let ok = if on == 2 {
                self.set_off(e, c, n)
            } else if on + unk == 2 {
                self.set_on(e, c, n)
            } else if on == 1 && self.partner[c] == n && self.on_count + 1 < self.ncells {
                self.set_off(e, c, n)
            } else {
                true
            };
            if !ok {
                return false;
            }
        }
        true
    }
    fn propagate(&mut self) -> bool {
        while let Some(c) = self.queue.pop_front() {
            if !self.process(c) {
                self.queue.clear();
                return false;
            }
        }
        true
    }
    /// Pick an unknown edge to branch on: prefer cells with one on edge and two candidates.
    fn choose(&self) -> Option<(usize, usize, usize)> {
        let mut best: Option<((usize, usize), usize)> = None;
        for c in 0..self.trace.len() {
            if !self.trace[c] {
                continue;
            }
            let (on, unk) = self.counts(c);
            if unk == 0 {
                continue;
            }
            let key = (2 - on, unk);
            if best.is_none_or(|(k, _)| key < k) {
                best = Some((key, c));
            }
        }
        let (_, c) = best?;
        self.adj[c].iter().flatten().find(|&&(e, _)| self.edge[e] == UNK).map(|&(e, n)| (e, c, n))
    }
    fn search(&mut self) {
        if self.solutions.len() >= 2 {
            return;
        }
        let Some((e, a, b)) = self.choose() else {
            if self.on_count == self.ncells {
                self.solutions.push(self.edge.clone());
            }
            return;
        };
        for v in [ON, OFF] {
            let mark = self.trail.len();
            let ok = if v == ON { self.set_on(e, a, b) } else { self.set_off(e, a, b) };
            if ok && self.propagate() {
                self.search();
            }
            self.queue.clear();
            self.undo(mark);
        }
    }
}

/// Solve the loop; returns the board as rows of shape bits (0 for walls).
fn solve_bits(input: &str) -> Option<Vec<Vec<u8>>> {
    let rows: Vec<&str> = input.lines().map(str::trim_end).filter(|l| !l.is_empty()).collect();
    let h = rows.len();
    let w = rows.first()?.chars().count();
    let grid: Vec<Vec<char>> = rows.iter().map(|r| r.chars().collect()).collect();
    if grid.iter().any(|r| r.len() != w) {
        return None;
    }
    let n = w * h;
    let trace: Vec<bool> = (0..n).map(|i| grid[i / w][i % w] != '#').collect();
    let ncells = trace.iter().filter(|&&t| t).count();
    if ncells < 4 {
        return None;
    }
    let mut adj = vec![[None; 4]; n];
    for i in 0..n {
        if !trace[i] {
            continue;
        }
        let (r, c) = (i / w, i % w);
        let nbs = [
            (r > 0).then(|| (2 * (i - w) + 1, i - w)),
            (c + 1 < w).then(|| (2 * i, i + 1)),
            (r + 1 < h).then(|| (2 * i + 1, i + w)),
            (c > 0).then(|| (2 * (i - 1), i - 1)),
        ];
        for d in 0..4 {
            adj[i][d] = nbs[d].filter(|&(_, j)| trace[j]);
        }
    }
    let mut s = Solver {
        w,
        adj,
        trace,
        ncells,
        edge: vec![UNK; 2 * n],
        partner: (0..n).collect(),
        on_count: 0,
        trail: Vec::new(),
        queue: VecDeque::new(),
        solutions: Vec::new(),
    };
    for i in 0..n {
        let ch = grid[i / w][i % w];
        if ch == '#' || ch == '.' {
            continue;
        }
        let bits = crate::shape_bits(ch)?;
        for d in 0..4 {
            let want = bits & DBITS[d] != 0;
            match (s.adj[i][d], want) {
                (None, true) => return None,
                (None, false) => {}
                (Some((e, j)), true) => {
                    if !s.set_on(e, i, j) {
                        return None;
                    }
                }
                (Some((e, j)), false) => {
                    if !s.set_off(e, i, j) {
                        return None;
                    }
                }
            }
        }
    }
    s.queue.extend((0..n).filter(|&i| s.trace[i]));
    if !s.propagate() {
        return None;
    }
    s.search();
    if s.solutions.len() != 1 {
        return None;
    }
    let sol = &s.solutions[0];
    let _ = s.w;
    Some(
        (0..h)
            .map(|r| {
                (0..w)
                    .map(|c| {
                        let i = r * w + c;
                        let mut b = 0;
                        for d in 0..4 {
                            if let Some((e, _)) = s.adj[i][d] {
                                if sol[e] == ON {
                                    b |= DBITS[d];
                                }
                            }
                        }
                        b
                    })
                    .collect()
            })
            .collect(),
    )
}

pub fn repair(input: &str) -> Option<String> {
    let bits = solve_bits(input)?;
    Some(
        bits.iter()
            .map(|row| row.iter().map(|&b| if b == 0 { '#' } else { crate::shape_glyph(b) }).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

pub fn solve_loop(input: &str) -> Option<u64> {
    let bits = solve_bits(input)?;
    Some(
        bits.iter()
            .enumerate()
            .flat_map(|(r, row)| row.iter().enumerate().map(move |(c, &b)| if b == 0 { 0 } else { crate::tile_cost(crate::shape_glyph(b), r, c) }))
            .sum(),
    )
}
