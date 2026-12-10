//! Part 2: repair every damaged trace so all traces form a single closed loop.
//!
//! The completed board must be a Hamiltonian cycle of the grid graph of open
//! cells, respecting the originally known shapes: every open cell gets one of
//! the six two-direction shapes, adjacent cells agree on their shared edge, and
//! the resulting graph is one cycle covering every open cell.
//!
//! The solver is depth-first search over per-cell candidate masks driven by
//! arc-consistency propagation (a shape survives only while every direction it
//! uses or avoids stays compatible with the neighbour's remaining candidates)
//! and subtour elimination (a closed cycle among fully decided cells that does
//! not cover the whole board can never extend into a solution).

use crate::{Cell, Grid, Shape, DOWN, LEFT, RIGHT, UP};
use std::collections::VecDeque;

/// Sentinel mask for blocked cells (open cells always stay within `0x01..=0x3F`).
const BLOCKED: u8 = 0xFF;
/// All six shape bits set: a fully damaged cell.
const FULL: u8 = 0x3F;

/// The four orthogonal directions as (row delta, col delta, bit, opposite bit).
const DIRS: [(isize, isize, u8, u8); 4] = [
    (-1, 0, UP, DOWN),
    (0, 1, RIGHT, LEFT),
    (1, 0, DOWN, UP),
    (0, -1, LEFT, RIGHT),
];

/// Direction masks of the six shapes, indexed by shape bit position.
fn shape_dirs() -> [u8; 6] {
    let mut out = [0u8; 6];
    for (i, s) in Shape::ALL.into_iter().enumerate() {
        out[i] = s.dirs();
    }
    out
}

/// Per-cell bitmasks over the six shapes; `BLOCKED` marks obstruction cells.
struct Masks {
    m: Vec<Vec<u8>>,
    height: usize,
    width: usize,
    dirs: [u8; 6],
}

impl Masks {
    fn from_grid(grid: &Grid) -> Masks {
        let m = grid
            .cells
            .iter()
            .map(|row| {
                row.iter()
                    .map(|c| match c {
                        Cell::Blocked => BLOCKED,
                        Cell::Open { shape: None } => FULL,
                        Cell::Open { shape: Some(s) } => {
                            1 << Shape::ALL.iter().position(|x| x == s).unwrap()
                        }
                    })
                    .collect()
            })
            .collect();
        Masks {
            m,
            height: grid.height,
            width: grid.width,
            dirs: shape_dirs(),
        }
    }

    fn open_count(&self) -> usize {
        self.m
            .iter()
            .flatten()
            .filter(|&&c| c != BLOCKED)
            .count()
    }

    fn is_open(&self, r: usize, c: usize) -> bool {
        self.m[r][c] != BLOCKED
    }

    /// Does any shape in `mask` connect in direction `bit`?
    fn offers(&self, mask: u8, bit: u8) -> bool {
        (0..6).any(|i| mask & (1 << i) != 0 && self.dirs[i] & bit != 0)
    }

    /// Does any shape in `mask` avoid connecting in direction `bit`?
    fn avoids(&self, mask: u8, bit: u8) -> bool {
        (0..6).any(|i| mask & (1 << i) != 0 && self.dirs[i] & bit == 0)
    }

    /// Filter cell (r, c) to shapes still compatible with all four neighbours.
    /// Returns the new mask (0 = contradiction).
    fn filter(&self, r: usize, c: usize) -> u8 {
        let old = self.m[r][c];
        let mut new = 0u8;
        'shape: for i in 0..6 {
            if old & (1 << i) == 0 {
                continue;
            }
            let sd = self.dirs[i];
            for &(dr, dc, bit, back) in &DIRS {
                let nr = r as isize + dr;
                let nc = c as isize + dc;
                let in_bounds =
                    nr >= 0 && nc >= 0 && nr < self.height as isize && nc < self.width as isize;
                if !in_bounds {
                    if sd & bit != 0 {
                        continue 'shape;
                    }
                    continue;
                }
                let nbr = self.m[nr as usize][nc as usize];
                if nbr == BLOCKED {
                    if sd & bit != 0 {
                        continue 'shape;
                    }
                } else if sd & bit != 0 {
                    if !self.offers(nbr, back) {
                        continue 'shape;
                    }
                } else if !self.avoids(nbr, back) {
                    continue 'shape;
                }
            }
            new |= 1 << i;
        }
        new
    }

    /// Arc-consistency fixpoint. `seed = None` starts from every open cell;
    /// `seed = Some(cell)` starts from `cell`'s neighbours (used after pinning
    /// a cell at a branch point). Returns false on a contradiction.
    fn propagate(&mut self, seed: Option<(usize, usize)>) -> bool {
        let mut worklist: VecDeque<(usize, usize)> = VecDeque::new();
        let mut queued = vec![vec![false; self.width]; self.height];
        let push = |worklist: &mut VecDeque<(usize, usize)>,
                        queued: &mut Vec<Vec<bool>>,
                        r: usize,
                        c: usize| {
            if !queued[r][c] {
                queued[r][c] = true;
                worklist.push_back((r, c));
            }
        };
        match seed {
            None => {
                for r in 0..self.height {
                    for c in 0..self.width {
                        if self.is_open(r, c) {
                            push(&mut worklist, &mut queued, r, c);
                        }
                    }
                }
            }
            Some((r, c)) => {
                for &(dr, dc, _, _) in &DIRS {
                    let nr = r as isize + dr;
                    let nc = c as isize + dc;
                    if nr >= 0
                        && nc >= 0
                        && nr < self.height as isize
                        && nc < self.width as isize
                        && self.is_open(nr as usize, nc as usize)
                    {
                        push(&mut worklist, &mut queued, nr as usize, nc as usize);
                    }
                }
            }
        }

        while let Some((r, c)) = worklist.pop_front() {
            queued[r][c] = false;
            let new = self.filter(r, c);
            let old = self.m[r][c];
            if new == 0 {
                return false;
            }
            if new != old {
                self.m[r][c] = new;
                for &(dr, dc, _, _) in &DIRS {
                    let nr = r as isize + dr;
                    let nc = c as isize + dc;
                    if nr >= 0
                        && nc >= 0
                        && nr < self.height as isize
                        && nc < self.width as isize
                        && self.is_open(nr as usize, nc as usize)
                    {
                        push(&mut worklist, &mut queued, nr as usize, nc as usize);
                    }
                }
            }
        }
        true
    }

    /// The two neighbours a singleton cell connects to.
    /// Both are guaranteed in bounds and open after a successful fixpoint.
    fn links(&self, r: usize, c: usize) -> [(usize, usize); 2] {
        let sd = self.dirs[self.m[r][c].trailing_zeros() as usize];
        let mut out = [(usize::MAX, usize::MAX); 2];
        let mut k = 0;
        for &(dr, dc, bit, _) in &DIRS {
            if sd & bit != 0 {
                out[k] = ((r as isize + dr) as usize, (c as isize + dc) as usize);
                k += 1;
            }
        }
        out
    }

    fn all_singletons(&self) -> bool {
        self.m
            .iter()
            .flatten()
            .all(|&c| c == BLOCKED || c.count_ones() == 1)
    }

    /// Do the singleton masks form one cycle covering every open cell?
    /// Mutual agreement is guaranteed by the fixpoint.
    fn is_one_loop(&self) -> bool {
        self.walk_loop() == Some(self.open_count())
    }

    /// Follow the singleton connections from the first open cell back to it;
    /// returns the number of cells on that cycle, or None if the walk hits a
    /// non-singleton cell or a cell that does not connect back.
    fn walk_loop(&self) -> Option<usize> {
        let (mut sr, mut sc) = (usize::MAX, usize::MAX);
        'outer: for r in 0..self.height {
            for c in 0..self.width {
                if self.is_open(r, c) {
                    (sr, sc) = (r, c);
                    break 'outer;
                }
            }
        }
        if sr == usize::MAX || self.m[sr][sc].count_ones() != 1 {
            return None;
        }
        let mut prev: Option<(usize, usize)> = None;
        let (mut r, mut c) = (sr, sc);
        let mut steps = 0usize;
        loop {
            if self.m[r][c].count_ones() != 1 {
                return None;
            }
            steps += 1;
            let [n1, n2] = self.links(r, c);
            for n in [n1, n2] {
                // The neighbour must exist, be open and connect back.
                if !self.is_open(n.0, n.1) {
                    return None;
                }
                let nmask = self.m[n.0][n.1];
                if nmask.count_ones() != 1 {
                    return None;
                }
                let back = self.dirs[nmask.trailing_zeros() as usize];
                // Direction bit from n back to (r, c).
                let back_bit = match (r as isize - n.0 as isize, c as isize - n.1 as isize) {
                    (-1, 0) => UP,
                    (1, 0) => DOWN,
                    (0, -1) => LEFT,
                    (0, 1) => RIGHT,
                    _ => return None,
                };
                if back & back_bit == 0 {
                    return None;
                }
            }
            let (nr, nc) = if prev == Some(n1) { n2 } else { n1 };
            if (nr, nc) == (sr, sc) {
                return Some(steps);
            }
            prev = Some((r, c));
            r = nr;
            c = nc;
            if steps > self.open_count() {
                return None; // safety: never loop forever
            }
        }
    }

    /// Dead-end test: is there a cycle made only of required edges (cells with
    /// singleton masks) that is not the whole board? Such a cycle can never be
    /// extended into a solution. Caller has already handled the all-singletons
    /// case, so any singleton cycle found here is strictly smaller than the board.
    fn premature_loop(&self) -> bool {
        let mut visited = vec![vec![false; self.width]; self.height];
        let component_ends_path = |sr: usize, sc: usize, visited: &mut Vec<Vec<bool>>| -> bool {
            // Walk the required-edge chain from a singleton cell.
            // Returns true if it closes into a cycle, false if it ends at a
            // non-singleton cell (a still-growing path).
            let mut prev: Option<(usize, usize)> = None;
            let (mut r, mut c) = (sr, sc);
            loop {
                visited[r][c] = true;
                let [n1, n2] = self.links(r, c);
                let (nr, nc) = if prev == Some(n1) { n2 } else { n1 };
                if (nr, nc) == (sr, sc) && prev.is_some() {
                    return true;
                }
                if self.m[nr][nc].count_ones() != 1 {
                    return false;
                }
                prev = Some((r, c));
                r = nr;
                c = nc;
            }
        };
        for r in 0..self.height {
            for c in 0..self.width {
                if self.m[r][c] != BLOCKED
                    && self.m[r][c].count_ones() == 1
                    && !visited[r][c]
                    && component_ends_path(r, c, &mut visited)
                {
                    return true;
                }
            }
        }
        false
    }

    /// Undecided open cell with the fewest remaining candidates.
    fn branch_cell(&self) -> Option<(usize, usize)> {
        let mut best: Option<(usize, usize, u32)> = None;
        for r in 0..self.height {
            for c in 0..self.width {
                let mask = self.m[r][c];
                if mask != BLOCKED {
                    let n = mask.count_ones();
                    if n > 1 && best.is_none_or(|(_, _, b)| n < b) {
                        best = Some((r, c, n));
                    }
                }
            }
        }
        best.map(|(r, c, _)| (r, c))
    }

    /// Depth-first search; on success `self` holds the full single-loop solution.
    fn search(&mut self, seed: Option<(usize, usize)>) -> bool {
        if !self.propagate(seed) {
            return false;
        }
        if self.all_singletons() {
            return self.is_one_loop();
        }
        if self.premature_loop() {
            return false;
        }
        let (r, c) = self.branch_cell().expect("non-singleton branch cell exists");
        let mask = self.m[r][c];
        for i in 0..6 {
            if mask & (1 << i) != 0 {
                let saved = self.m.clone();
                self.m[r][c] = 1 << i;
                if self.search(Some((r, c))) {
                    return true;
                }
                self.m = saved;
            }
        }
        false
    }

    /// Count single-loop completions, stopping after `limit` are found.
    fn count(&mut self, seed: Option<(usize, usize)>, limit: usize) -> usize {
        if limit == 0 || !self.propagate(seed) {
            return 0;
        }
        if self.all_singletons() {
            return usize::from(self.is_one_loop());
        }
        if self.premature_loop() {
            return 0;
        }
        let (r, c) = self.branch_cell().expect("non-singleton branch cell exists");
        let mask = self.m[r][c];
        let mut total = 0;
        for i in 0..6 {
            if mask & (1 << i) != 0 {
                let saved = self.m.clone();
                self.m[r][c] = 1 << i;
                total += self.count(Some((r, c)), limit - total);
                self.m = saved;
                if total >= limit {
                    break;
                }
            }
        }
        total
    }
}

/// Repair every damaged cell so all traces form a single closed loop.
/// Fails when no such completion exists.
pub fn repair(grid: &mut Grid) -> Result<(), String> {
    let mut masks = Masks::from_grid(grid);
    if !masks.search(None) {
        return Err("no single-loop repair exists".to_string());
    }
    for r in 0..grid.height {
        for c in 0..grid.width {
            if grid.cells[r][c] != Cell::Blocked {
                let shape = Shape::ALL[masks.m[r][c].trailing_zeros() as usize];
                grid.cells[r][c] = Cell::Open { shape: Some(shape) };
            }
        }
    }
    Ok(())
}

/// Count single-loop completions of the board, stopping after `limit` are
/// found (so `count_repairs(grid, 2) == 1` certifies uniqueness).
pub fn count_repairs(grid: &Grid, limit: usize) -> usize {
    let mut masks = Masks::from_grid(grid);
    masks.count(None, limit)
}

/// The arc-consistency fixpoint as per-cell decisions: `Some(shape)` where the
/// fixpoint forces a shape, `None` for blocked cells and cells with several
/// surviving candidates.
pub fn ac_decide(grid: &Grid) -> Vec<Vec<Option<Shape>>> {
    let mut masks = Masks::from_grid(grid);
    let _ = masks.propagate(None);
    masks
        .m
        .iter()
        .map(|row| {
            row.iter()
                .map(|&mask| {
                    if mask != BLOCKED && mask.count_ones() == 1 {
                        Some(Shape::ALL[mask.trailing_zeros() as usize])
                    } else {
                        None
                    }
                })
                .collect()
        })
        .collect()
}

/// Is every open cell decided and connected into one single closed loop?
pub fn is_single_loop(grid: &Grid) -> bool {
    let masks = Masks::from_grid(grid);
    masks.is_one_loop()
}
