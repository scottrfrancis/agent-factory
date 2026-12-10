//! Deducing tile shapes: degree-two propagation, and the extra constraints that
//! make the traces one single closed circuit.
//!
//! The variables are the *adjacencies* between neighbouring non-blocked squares
//! (`Solver::state`), not the tiles: an adjacency is true when both squares
//! contact through the side they share. Every square then carries the constraint
//! "exactly two of my adjacencies are true", the drawn tiles contribute hard
//! yes/no adjacencies, and part 2 adds "the true adjacencies form one cycle".

use crate::board::{tile_base, tile_dirs, tile_of, Board};
use crate::Board as B;

const UNKNOWN: u8 = 0;
const YES: u8 = 1;
const NO: u8 = 2;

/// Direction order: up, right, down, left.
const DR: [i32; 4] = [-1, 0, 1, 0];
const DC: [i32; 4] = [0, 1, 0, -1];
const OPP: [usize; 4] = [2, 3, 0, 1];

/// Union-find over the squares holding only the true adjacencies, with the
/// rollback search needs: union by size and no path compression.
struct Dsu {
    parent: Vec<i32>,
    size: Vec<u32>,
    hist: Vec<(usize, usize, u32)>,
}

impl Dsu {
    fn new(n: usize) -> Dsu {
        Dsu { parent: (0..n).map(|i| i as i32).collect(), size: vec![1; n], hist: Vec::new() }
    }
    fn find(&self, x: usize) -> usize {
        let mut x = x;
        while self.parent[x] as usize != x {
            x = self.parent[x] as usize;
        }
        x
    }
    fn comp_size(&self, x: usize) -> usize {
        self.size[self.find(x)] as usize
    }
    /// False when the two squares are already connected, i.e. the adjacency
    /// between them would close a circuit.
    fn union(&mut self, u: usize, v: usize) -> bool {
        let (a, b) = (self.find(u), self.find(v));
        if a == b {
            return false;
        }
        let (p, c) = if self.size[a] >= self.size[b] { (a, b) } else { (b, a) };
        self.hist.push((c, p, self.size[p]));
        self.parent[c] = p as i32;
        self.size[p] += self.size[c];
        true
    }
    fn mark(&self) -> usize {
        self.hist.len()
    }
    fn rollback(&mut self, to: usize) {
        while self.hist.len() > to {
            let (c, p, parent_size_before) = self.hist.pop().unwrap();
            self.parent[c] = c as i32;
            self.size[p] = parent_size_before;
        }
    }
}

/// C(k, need) for the tiny values that occur here (need <= 2).
fn choices(k: usize, need: usize) -> usize {
    match need {
        0 => 1,
        1 => k,
        2 => k * (k - 1) / 2,
        _ => 0,
    }
}

pub struct Solver {
    w: usize,
    cell_pos: Vec<usize>, // square id -> index into the board text
    edge_of: Vec<[i32; 4]>,
    edges: Vec<[u32; 2]>,
    state: Vec<u8>,
    yes: Vec<u8>,
    open: Vec<u8>, // adjacencies still undecided
    dsu: Dsu,
    trail: Vec<(u32, u8)>,
    queue: Vec<u32>,
    inq: Vec<bool>,
    conflict: bool,
    loop_rule: bool,
    guesses: usize,
}

impl Solver {
    pub fn new(b: &B, loop_rule: bool) -> Solver {
        let mut cell_of = vec![-1i32; b.cells()];
        let mut cell_pos: Vec<usize> = Vec::new();
        for i in 0..b.cells() {
            if b.ch[i] != '#' {
                cell_of[i] = cell_pos.len() as i32;
                cell_pos.push(i);
            }
        }
        let n = cell_pos.len();
        let mut nbr = vec![[-1i32; 4]; n];
        let mut edge_of = vec![[-1i32; 4]; n];
        for u in 0..n {
            let idx = cell_pos[u];
            let (r, c) = (idx / b.width, idx % b.width);
            for d in 0..4 {
                let (nr, nc) = (r as i32 + DR[d], c as i32 + DC[d]);
                if nr < 0 || nc < 0 || nr >= b.height as i32 || nc >= b.width as i32 {
                    continue;
                }
                nbr[u][d] = cell_of[nr as usize * b.width + nc as usize];
            }
        }
        let mut edges: Vec<[u32; 2]> = Vec::new();
        for u in 0..n {
            for d in [1usize, 2] {
                let v = nbr[u][d];
                if v < 0 {
                    continue;
                }
                let e = edges.len() as u32;
                edges.push([u as u32, v as u32]);
                edge_of[u][d] = e as i32;
                edge_of[v as usize][OPP[d]] = e as i32;
            }
        }
        let open: Vec<u8> = (0..n)
            .map(|u| (0..4).filter(|&d| edge_of[u][d] >= 0).count() as u8)
            .collect();
        let mut s = Solver {
            w: b.width,
            cell_pos,
            edge_of,
            state: vec![UNKNOWN; edges.len()],
            edges,
            yes: vec![0; n],
            open,
            dsu: Dsu::new(n),
            trail: Vec::new(),
            queue: Vec::new(),
            inq: vec![false; n],
            conflict: false,
            loop_rule,
            guesses: 0,
        };
        // the tiles already drawn fix their own two adjacencies
        for u in 0..n {
            let ch = b.ch[s.cell_pos[u]];
            let Some(dirs) = tile_dirs(ch) else { continue };
            for d in 0..4 {
                let e = s.edge_of[u][d];
                if dirs[d] {
                    if e < 0 {
                        s.conflict = true; // contacts a blocked square or the outside
                    } else {
                        s.assign(e as usize, YES);
                    }
                } else if e >= 0 {
                    s.assign(e as usize, NO);
                }
            }
        }
        for u in 0..n {
            s.push(u as u32);
        }
        s
    }

    fn n(&self) -> usize {
        self.cell_pos.len()
    }

    fn push(&mut self, u: u32) {
        if !self.inq[u as usize] {
            self.inq[u as usize] = true;
            self.queue.push(u);
        }
    }

    fn assign(&mut self, e: usize, v: u8) {
        let cur = self.state[e];
        if cur == v {
            return;
        }
        if cur != UNKNOWN {
            self.conflict = true; // both true and false was derived
            return;
        }
        self.trail.push((e as u32, cur));
        self.state[e] = v;
        let [a, b] = self.edges[e];
        let (a, b) = (a as usize, b as usize);
        self.open[a] -= 1;
        self.open[b] -= 1;
        if v == YES {
            self.yes[a] += 1;
            self.yes[b] += 1;
            if self.loop_rule && !self.dsu.union(a, b) && self.dsu.comp_size(a) < self.n() {
                self.conflict = true; // a circuit that leaves squares out
            }
        }
        self.push(a as u32);
        self.push(b as u32);
    }

    fn rollback(&mut self, trail_to: usize, dsu_to: usize) {
        while self.trail.len() > trail_to {
            let (e, old) = self.trail.pop().unwrap();
            let e = e as usize;
            let cur = self.state[e];
            self.state[e] = old;
            let [a, b] = self.edges[e];
            let (a, b) = (a as usize, b as usize);
            self.open[a] += 1;
            self.open[b] += 1;
            if cur == YES {
                self.yes[a] -= 1;
                self.yes[b] -= 1;
            }
            self.push(a as u32);
            self.push(b as u32);
        }
        self.dsu.rollback(dsu_to);
        self.conflict = false;
    }

    /// True when making this adjacency true would close a circuit that leaves
    /// some square out.
    fn closes_short(&self, e: usize) -> bool {
        let [a, b] = self.edges[e];
        let (a, b) = (a as usize, b as usize);
        let ra = self.dsu.find(a);
        ra == self.dsu.find(b) && (self.dsu.size[ra] as usize) < self.n()
    }

    /// The degree rules, to a fixpoint. False means contradiction.
    fn propagate(&mut self) -> bool {
        while let Some(u) = self.queue.pop() {
            self.inq[u as usize] = false;
            if self.conflict {
                return false;
            }
            let u = u as usize;
            let yes = self.yes[u] as usize;
            if yes > 2 || yes + (self.open[u] as usize) < 2 {
                self.conflict = true;
                return false;
            }
            let need = 2 - yes;
            if self.open[u] as usize == need {
                // every remaining adjacency is needed; one that would close a
                // short circuit makes the board impossible
                for d in 0..4 {
                    let e = self.edge_of[u][d];
                    if e >= 0 && self.state[e as usize] == UNKNOWN {
                        if self.loop_rule && self.closes_short(e as usize) {
                            self.conflict = true;
                            return false;
                        }
                        self.assign(e as usize, YES);
                    }
                }
            } else if need == 0 {
                for d in 0..4 {
                    let e = self.edge_of[u][d];
                    if e >= 0 && self.state[e as usize] == UNKNOWN {
                        self.assign(e as usize, NO);
                    }
                }
            }
        }
        !self.conflict
    }

    /// Adjacencies that are not yet false, as adjacency ids per square.
    fn potential_adj(&self) -> Vec<Vec<u32>> {
        let mut adj = vec![Vec::new(); self.n()];
        for (e, st) in self.state.iter().enumerate() {
            if *st != NO {
                let [a, b] = self.edges[e];
                adj[a as usize].push(e as u32);
                adj[b as usize].push(e as u32);
            }
        }
        adj
    }

    /// At a fixpoint: reject adjacencies that would close a short circuit, then
    /// require the squares still joined by a not-false adjacency to form one
    /// 2-edge-connected piece (a Hamiltonian cycle is, and adding adjacencies
    /// cannot create a cut). Returns -1 contradiction, 0 settled, 1 changed.
    fn global_check(&mut self) -> i32 {
        let trail_before = self.trail.len();
        for e in 0..self.edges.len() {
            if self.state[e] == UNKNOWN && self.closes_short(e) {
                self.assign(e, NO);
            }
        }
        if self.conflict {
            return -1;
        }
        if self.trail.len() > trail_before {
            return 1;
        }
        if self.n() < 2 {
            return if self.n() == 0 { -1 } else { 0 };
        }
        let adj = self.potential_adj();
        // one pass lowlink over the not-false graph
        let n = self.n();
        let mut disc = vec![0u32; n];
        let mut low = vec![0u32; n];
        let mut parent = vec![-1i32; n];
        let mut next = vec![0usize; n];
        let mut stack: Vec<usize> = Vec::with_capacity(n);
        let mut timer = 0u32;
        let mut seen = 0usize;
        for root in 0..n {
            if disc[root] != 0 {
                continue;
            }
            seen += 1;
            if seen > 1 {
                return -1; // squares that can no longer be joined into one circuit
            }
            timer += 1;
            disc[root] = timer;
            low[root] = timer;
            stack.push(root);
            while let Some(&v) = stack.last() {
                if next[v] < adj[v].len() {
                    let e = adj[v][next[v]] as usize;
                    next[v] += 1;
                    let [a, b] = self.edges[e];
                    let to = if a as usize == v { b as usize } else { a as usize };
                    if disc[to] == 0 {
                        parent[to] = v as i32;
                        timer += 1;
                        disc[to] = timer;
                        low[to] = timer;
                        stack.push(to);
                    } else if to != parent[v] as usize {
                        low[v] = low[v].min(disc[to]);
                    }
                } else {
                    stack.pop();
                    let p = parent[v];
                    if p >= 0 {
                        let p = p as usize;
                        low[p] = low[p].min(low[v]);
                        if low[v] > disc[p] {
                            return -1; // a bridge: no circuit can use every square
                        }
                    }
                }
            }
        }
        0
    }

    /// The square with several ways left to complete, preferring the one with
    /// the fewest ways; `None` when every square is settled.
    fn choose(&self) -> Option<usize> {
        let mut best: Option<(usize, usize, usize)> = None;
        for u in 0..self.n() {
            let k = self.open[u] as usize;
            if k == 0 {
                continue;
            }
            let need = 2 - self.yes[u] as usize;
            let ways = choices(k, need);
            if ways < 2 {
                continue;
            }
            match best {
                Some((bw, bk, _)) if (bw, bk) <= (ways, k) => {}
                _ => best = Some((ways, k, u)),
            }
        }
        best.map(|(_, _, u)| u)
    }

    /// Search for full repairs, stopping once `max` prices are collected.
    /// When a repair is found the state is left exactly as that repair.
    fn search(&mut self, out: &mut Vec<u64>, max: usize) {
        if self.conflict {
            return;
        }
        loop {
            if !self.propagate() {
                return;
            }
            if !self.loop_rule {
                break;
            }
            let g = self.global_check();
            if g < 0 {
                return;
            }
            if g == 0 {
                break;
            }
        }
        let u = match self.choose() {
            None => {
                if let Some(cost) = self.cost() {
                    out.push(cost);
                }
                return;
            }
            Some(u) => u,
        };
        let need = 2 - self.yes[u] as usize;
        let cand: Vec<usize> = (0..4)
            .filter_map(|d| {
                let e = self.edge_of[u][d];
                if e >= 0 && self.state[e as usize] == UNKNOWN {
                    Some(e as usize)
                } else {
                    None
                }
            })
            .collect();
        let (trail_to, dsu_to) = (self.trail.len(), self.dsu.mark());
        self.guesses += 1;
        // every way of picking `need` of the still-undecided adjacencies
        let combos: Vec<Vec<usize>> = if need == 1 {
            cand.iter().map(|&e| vec![e]).collect()
        } else {
            let mut v = Vec::new();
            for i in 0..cand.len() {
                for j in i + 1..cand.len() {
                    v.push(vec![cand[i], cand[j]]);
                }
            }
            v
        };
        for combo in combos {
            for e in &cand {
                let v = if combo.contains(e) { YES } else { NO };
                self.assign(*e, v);
            }
            self.search(out, max);
            if out.len() >= max {
                return; // keep the repair found
            }
            self.rollback(trail_to, dsu_to);
        }
    }

    /// A full repair: every square contacts exactly two sides and the whole
    /// board is one circuit. Returns the print time.
    fn cost(&self) -> Option<u64> {
        let n = self.n();
        if n == 0 {
            return None;
        }
        for u in 0..n {
            if self.open[u] != 0 || self.yes[u] != 2 {
                return None;
            }
        }
        // walk the circuit from square 0 and check it covers every square
        let yes_edges = |u: usize| -> Vec<usize> {
            (0..4)
                .filter_map(|d| {
                    let e = self.edge_of[u][d];
                    if e >= 0 && self.state[e as usize] == YES {
                        Some(e as usize)
                    } else {
                        None
                    }
                })
                .collect()
        };
        let mut visited = vec![false; n];
        let mut cur = 0usize;
        let mut came = None;
        let mut len = 0usize;
        loop {
            if visited[cur] {
                return None;
            }
            visited[cur] = true;
            len += 1;
            let edges_at = yes_edges(cur);
            if edges_at.len() != 2 {
                return None;
            }
            let next_e = if Some(edges_at[0]) == came {
                edges_at[1]
            } else {
                edges_at[0]
            };
            came = Some(next_e);
            let [a, b] = self.edges[next_e];
            let to = if a as usize == cur { b as usize } else { a as usize };
            if to == 0 {
                if len != n {
                    return None; // the circuit leaves squares out
                }
                break;
            }
            if len > n {
                return None;
            }
            cur = to;
        }
        if visited.iter().any(|&v| !v) {
            return None;
        }
        let mut total = 0u64;
        for u in 0..n {
            let piece = self.piece_of(u)?;
            let base = tile_base(piece)?;
            let idx = self.cell_pos[u];
            let (r, c) = (idx / self.w, idx % self.w);
            total += base * (1 + r as u64 + 1000 * c as u64);
        }
        Some(total)
    }

    /// The shape of a square whose two contacts are known.
    pub fn piece_of(&self, u: usize) -> Option<char> {
        if self.yes[u] != 2 {
            return None;
        }
        let mut dirs = [false; 4];
        for d in 0..4 {
            let e = self.edge_of[u][d];
            if e >= 0 && self.state[e as usize] == YES {
                dirs[d] = true;
            }
        }
        tile_of(dirs)
    }

    /// Shapes per square id, `None` where undetermined.
    fn shapes(&self) -> Vec<Option<char>> {
        let mut out = vec![None; self.n()];
        for u in 0..self.n() {
            out[u] = self.piece_of(u);
        }
        out
    }

    pub fn board_shapes(&self, b: &Board) -> Vec<Option<char>> {
        let s = self.shapes();
        let mut out = vec![None; b.cells()];
        for u in 0..self.n() {
            out[self.cell_pos[u]] = s[u];
        }
        out
    }
}

/// Run the solver on a roomy stack: the search recursion can nest as deeply as
/// the board is large.
fn on_big_stack<T, F>(f: F) -> T
where
    T: Send,
    F: FnOnce() -> T + Send,
{
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(1 << 28)
            .spawn_scoped(scope, f)
            .expect("spawn solver thread")
            .join()
            .expect("solver thread panicked")
    })
}

/// Shapes forced by the degree rules alone; `None` where still undetermined.
pub fn part1_board(b: &Board) -> Vec<Option<char>> {
    let mut s = Solver::new(b, false);
    s.propagate();
    s.board_shapes(b)
}

/// Total print time of the shapes forced by the degree rules alone.
pub fn part1_cost(b: &Board) -> u64 {
    crate::board::cost_of_pieces(b, &part1_board(b))
}

fn solve_shapes(b: &Board, max: usize) -> (Vec<u64>, Option<Vec<Option<char>>>) {
    on_big_stack(move || {
        let mut s = Solver::new(b, true);
        let mut out = Vec::new();
        s.search(&mut out, max);
        let shapes = if out.len() < max { None } else { Some(s.board_shapes(b)) };
        (out, shapes)
    })
}

/// A full repair of the board, or `None` when there is none.
pub fn solve_board(b: &Board) -> Option<Vec<char>> {
    let (_, shapes) = solve_shapes(b, 1);
    shapes.map(|shapes| {
        (0..b.cells())
            .map(|i| match shapes[i] {
                Some(ch) => ch,
                None => '#',
            })
            .collect()
    })
}

/// Print times of the distinct full repairs, at most `max` of them.
pub fn solve_up_to(b: &Board, max: usize) -> Vec<u64> {
    solve_shapes(b, max).0
}

/// Print time of a full repair of the board, or `None` when there is none.
pub fn solve_and_cost(b: &Board) -> Option<u64> {
    solve_up_to(b, 1).into_iter().next()
}

/// The price of a full repair together with the number of guesses the search
/// needed on the way there (zero when the deduction rules alone settled the
/// whole board).
pub fn solve_report(b: &Board) -> (Option<u64>, usize) {
    on_big_stack(move || {
        let mut s = Solver::new(b, true);
        let mut out = Vec::new();
        s.search(&mut out, 1);
        (out.into_iter().next(), s.guesses)
    })
}
