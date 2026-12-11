//! Day 9: deduce damaged traces on a grid mainboard and total their print time.
//!
//! A trace is a 4-bit mask of the two sides it links (N=1, E=2, S=4, W=8).
//! Deduction is local propagation to a fixpoint: an unknown cell becomes
//! fixed once two of its sides are known to link (on) or two are known not
//! to link (off).

use std::collections::VecDeque;

pub const N: u8 = 1;
pub const E: u8 = 2;
pub const S: u8 = 4;
pub const W: u8 = 8;

const DIRS: [u8; 4] = [N, E, S, W];

/// (character, mask, base print time in microseconds)
const SHAPES: [(u8, u8, u64); 6] = [
    (b'|', N | S, 2),
    (b'-', E | W, 3),
    (b'F', E | S, 5),
    (b'7', S | W, 7),
    (b'L', N | E, 11),
    (b'J', N | W, 13),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    Obstruction,
    Unknown,
    Trace(u8),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grid {
    pub width: usize,
    pub height: usize,
    pub cells: Vec<Cell>,
}

/// Mask for a trace character, if it is one.
pub fn shape_mask(ch: u8) -> Option<u8> {
    SHAPES.iter().find(|s| s.0 == ch).map(|s| s.1)
}

/// Character for a trace mask.
pub fn shape_char(mask: u8) -> char {
    SHAPES
        .iter()
        .find(|s| s.1 == mask)
        .map(|s| s.0 as char)
        .unwrap_or('?')
}

fn base_time(mask: u8) -> u64 {
    SHAPES.iter().find(|s| s.1 == mask).map(|s| s.2).unwrap_or(0)
}

fn opposite(d: u8) -> u8 {
    match d {
        N => S,
        S => N,
        E => W,
        W => E,
        _ => unreachable!("not a direction"),
    }
}

pub fn parse(input: &str) -> Result<Grid, String> {
    let mut cells = Vec::new();
    let mut width = 0;
    let mut height = 0;
    for line in input.lines() {
        let line = line.trim_end_matches('\r');
        if line.is_empty() {
            continue;
        }
        if height == 0 {
            width = line.len();
        } else if line.len() != width {
            return Err(format!("row {height} has width {}, expected {width}", line.len()));
        }
        for &b in line.as_bytes() {
            cells.push(match b {
                b'#' => Cell::Obstruction,
                b'.' => Cell::Unknown,
                _ => Cell::Trace(
                    shape_mask(b).ok_or_else(|| format!("bad character {:?}", b as char))?,
                ),
            });
        }
        height += 1;
    }
    if height == 0 {
        return Err("empty input".into());
    }
    Ok(Grid { width, height, cells })
}

impl Grid {
    pub fn render(&self) -> String {
        let mut out = String::with_capacity((self.width + 1) * self.height);
        for r in 0..self.height {
            if r > 0 {
                out.push('\n');
            }
            for c in 0..self.width {
                out.push(match self.cells[r * self.width + c] {
                    Cell::Obstruction => '#',
                    Cell::Unknown => '.',
                    Cell::Trace(m) => shape_char(m),
                });
            }
        }
        out
    }

    /// Index of the neighbour of `idx` in direction `d`, if on the board.
    fn neighbour(&self, idx: usize, d: u8) -> Option<usize> {
        let (r, c) = (idx / self.width, idx % self.width);
        match d {
            N if r > 0 => Some(idx - self.width),
            S if r + 1 < self.height => Some(idx + self.width),
            W if c > 0 => Some(idx - 1),
            E if c + 1 < self.width => Some(idx + 1),
            _ => None,
        }
    }
}

/// Fix every unknown cell whose shape is forced, propagating to a fixpoint.
pub fn deduce(grid: &mut Grid) -> Result<(), String> {
    let mut queue: VecDeque<usize> = (0..grid.cells.len())
        .filter(|&i| grid.cells[i] == Cell::Unknown)
        .collect();
    while let Some(idx) = queue.pop_front() {
        if grid.cells[idx] != Cell::Unknown {
            continue;
        }
        let (mut on, mut off) = (0u8, 0u8);
        for d in DIRS {
            match grid.neighbour(idx, d).map(|n| grid.cells[n]) {
                None | Some(Cell::Obstruction) => off |= d,
                Some(Cell::Trace(m)) if m & opposite(d) != 0 => on |= d,
                Some(Cell::Trace(_)) => off |= d,
                Some(Cell::Unknown) => {}
            }
        }
        if on.count_ones() > 2 || off.count_ones() > 2 {
            return Err(format!(
                "contradiction at row {}, column {}",
                idx / grid.width,
                idx % grid.width
            ));
        }
        let shape = if on.count_ones() == 2 {
            on
        } else if off.count_ones() == 2 {
            0b1111 & !off
        } else {
            continue;
        };
        grid.cells[idx] = Cell::Trace(shape);
        for d in DIRS {
            if let Some(n) = grid.neighbour(idx, d) {
                if grid.cells[n] == Cell::Unknown {
                    queue.push_back(n);
                }
            }
        }
    }
    Ok(())
}

pub fn position_factor(row: usize, col: usize) -> u64 {
    1 + row as u64 + 1000 * col as u64
}

pub fn tile_time(mask: u8, row: usize, col: usize) -> u64 {
    base_time(mask) * position_factor(row, col)
}

pub fn print_time(grid: &Grid) -> u64 {
    grid.cells
        .iter()
        .enumerate()
        .map(|(i, cell)| match *cell {
            Cell::Trace(m) => tile_time(m, i / grid.width, i % grid.width),
            _ => 0,
        })
        .sum()
}

pub fn solve(input: &str) -> Result<u64, String> {
    let mut grid = parse(input)?;
    deduce(&mut grid)?;
    Ok(print_time(&grid))
}

// ---------------------------------------------------------------- part 2
//
// Every trace cell must lie on one closed loop: a Hamiltonian cycle on the
// grid graph of trace cells. Edges are Unknown / On / Off. Propagation uses
// the degree rule (exactly two On sides per cell) and the subtour rule (a
// path's two ends may only be joined by the very last edge). A DFS over
// cloned states branches on edges, pruned by a connectivity and
// articulation-point check, and stops after two solutions so that an
// ambiguous board is reported rather than guessed.

const UNK: u8 = 0;
const ON: u8 = 1;
const OFF: u8 = 2;

/// The immutable part of a part-2 search.
struct Board<'a> {
    grid: &'a Grid,
    is_trace: Vec<bool>,
    total: usize,
}

impl Board<'_> {
    /// Edge slot for side `d` of cell `i`, if that side faces another cell.
    fn slot(&self, i: usize, d: u8) -> Option<usize> {
        let n = self.grid.neighbour(i, d)?;
        Some(match d {
            E => 2 * i,
            S => 2 * i + 1,
            W => 2 * n,
            N => 2 * n + 1,
            _ => unreachable!("not a direction"),
        })
    }

    fn adjacent_dir(&self, a: usize, b: usize) -> Option<u8> {
        DIRS.into_iter().find(|&d| self.grid.neighbour(a, d) == Some(b))
    }
}

#[derive(Clone)]
struct LoopState {
    edges: Vec<u8>,
    deg: Vec<u8>,
    end: Vec<u32>,
    on_count: usize,
    work: Vec<usize>,
}

type Step = Result<(), String>;

fn dead(msg: &str) -> Step {
    Err(msg.to_string())
}

impl LoopState {
    fn new(b: &Board) -> Self {
        let cells = b.grid.cells.len();
        let mut edges = vec![OFF; 2 * cells];
        for i in 0..cells {
            if !b.is_trace[i] {
                continue;
            }
            for d in [E, S] {
                if let Some(n) = b.grid.neighbour(i, d) {
                    if b.is_trace[n] {
                        edges[b.slot(i, d).unwrap()] = UNK;
                    }
                }
            }
        }
        LoopState {
            edges,
            deg: vec![0; cells],
            end: (0..cells as u32).collect(),
            on_count: 0,
            work: Vec::new(),
        }
    }

    fn side(&self, b: &Board, i: usize, d: u8) -> u8 {
        b.slot(i, d).map_or(OFF, |s| self.edges[s])
    }

    fn set_off(&mut self, b: &Board, i: usize, d: u8) -> Step {
        let Some(s) = b.slot(i, d) else { return Ok(()) };
        match self.edges[s] {
            OFF => Ok(()),
            ON => dead("edge must be both on and off"),
            _ => {
                self.edges[s] = OFF;
                self.work.push(i);
                self.work.push(b.grid.neighbour(i, d).unwrap());
                Ok(())
            }
        }
    }

    fn set_on(&mut self, b: &Board, i: usize, d: u8) -> Step {
        let Some(s) = b.slot(i, d) else { return dead("trace leads off the board") };
        match self.edges[s] {
            ON => return Ok(()),
            OFF => return dead("trace leads into a blocked side"),
            _ => {}
        }
        let n = b.grid.neighbour(i, d).unwrap();
        if self.deg[i] >= 2 || self.deg[n] >= 2 {
            return dead("cell would have three links");
        }
        let (ea, eb) = (self.end[i] as usize, self.end[n] as usize);
        self.edges[s] = ON;
        self.deg[i] += 1;
        self.deg[n] += 1;
        self.on_count += 1;
        self.work.push(i);
        self.work.push(n);
        if ea == n {
            // Closing a cycle: only the very last edge may do that.
            if self.on_count != b.total {
                return dead("loop closes before covering every trace");
            }
            return Ok(());
        }
        self.end[ea] = eb as u32;
        self.end[eb] = ea as u32;
        // Subtour rule: the new path's ends must not be joined early.
        if self.on_count + 1 < b.total {
            if let Some(dd) = b.adjacent_dir(ea, eb) {
                if self.side(b, ea, dd) == UNK {
                    self.set_off(b, ea, dd)?;
                }
            }
        }
        Ok(())
    }

    /// Degree rule, run until no cell is waiting.
    fn propagate(&mut self, b: &Board) -> Step {
        while let Some(i) = self.work.pop() {
            if !b.is_trace[i] {
                continue;
            }
            let (mut on, mut unk) = (0, 0);
            for d in DIRS {
                match self.side(b, i, d) {
                    ON => on += 1,
                    UNK => unk += 1,
                    _ => {}
                }
            }
            if on > 2 || on + unk < 2 {
                return dead("cell cannot have exactly two links");
            }
            if unk == 0 {
                continue;
            }
            if on == 2 {
                for d in DIRS {
                    if self.side(b, i, d) == UNK {
                        self.set_off(b, i, d)?;
                    }
                }
            } else if on + unk == 2 {
                for d in DIRS {
                    if self.side(b, i, d) == UNK {
                        self.set_on(b, i, d)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// The non-Off graph must reach every trace cell and, from three cells
    /// up, have no articulation point (a Hamiltonian cycle is 2-connected).
    fn globally_feasible(&self, b: &Board) -> bool {
        let cells = b.grid.cells.len();
        let Some(root) = (0..cells).find(|&i| b.is_trace[i]) else { return false };
        const NONE: u32 = u32::MAX;
        let mut disc = vec![NONE; cells];
        let mut low = vec![0u32; cells];
        let mut time = 0u32;
        let mut seen = 0usize;
        let mut root_children = 0;
        // (vertex, parent, next direction index)
        let mut stack: Vec<(usize, usize, usize)> = vec![(root, usize::MAX, 0)];
        disc[root] = 0;
        low[root] = 0;
        time += 1;
        seen += 1;
        while let Some(top) = stack.last_mut() {
            let (v, parent, k) = *top;
            if k < 4 {
                top.2 += 1;
                let d = DIRS[k];
                if self.side(b, v, d) == OFF {
                    continue;
                }
                let u = b.grid.neighbour(v, d).unwrap();
                if u == parent {
                    continue;
                }
                if disc[u] == NONE {
                    disc[u] = time;
                    low[u] = time;
                    time += 1;
                    seen += 1;
                    if v == root {
                        root_children += 1;
                    }
                    stack.push((u, v, 0));
                } else {
                    low[v] = low[v].min(disc[u]);
                }
            } else {
                stack.pop();
                if parent != usize::MAX {
                    low[parent] = low[parent].min(low[v]);
                    if parent != root && low[v] >= disc[parent] && b.total >= 3 {
                        return false;
                    }
                }
            }
        }
        if seen != b.total {
            return false;
        }
        !(b.total >= 3 && root_children > 1)
    }

    /// An Unknown side to branch on: at a path end with the fewest choices
    /// if there is one, else at any cell with the fewest choices.
    fn branch_choice(&self, b: &Board) -> Option<(usize, u8)> {
        let mut best: Option<(u32, usize)> = None;
        for i in 0..b.grid.cells.len() {
            if !b.is_trace[i] || self.deg[i] >= 2 {
                continue;
            }
            let unk = DIRS.iter().filter(|&&d| self.side(b, i, d) == UNK).count() as u32;
            if unk == 0 {
                continue;
            }
            let key = if self.deg[i] == 1 { unk } else { 10 + unk };
            if best.is_none_or(|(k, _)| key < k) {
                best = Some((key, i));
            }
        }
        let (_, i) = best?;
        let d = DIRS.into_iter().find(|&d| self.side(b, i, d) == UNK)?;
        Some((i, d))
    }
}

/// Complete the board into a single closed loop through every trace cell.
/// Errors if no such loop exists or if more than one does.
pub fn complete_loop(grid: &Grid) -> Result<Grid, String> {
    let is_trace: Vec<bool> = grid.cells.iter().map(|c| *c != Cell::Obstruction).collect();
    let total = is_trace.iter().filter(|&&t| t).count();
    if total == 0 {
        return Err("no traces, so no circuit".into());
    }
    let b = Board { grid, is_trace, total };
    let mut st = LoopState::new(&b);
    for i in 0..grid.cells.len() {
        if let Cell::Trace(m) = grid.cells[i] {
            for d in DIRS {
                if m & d != 0 {
                    st.set_on(&b, i, d)?;
                } else {
                    st.set_off(&b, i, d)?;
                }
            }
        }
    }
    st.work.extend((0..grid.cells.len()).filter(|&i| b.is_trace[i]));
    st.propagate(&b)?;

    let mut solutions: Vec<LoopState> = Vec::new();
    let mut stack = vec![st];
    while let Some(mut st) = stack.pop() {
        if st.on_count == b.total {
            solutions.push(st);
            if solutions.len() > 1 {
                return Err("more than one loop completes the board".into());
            }
            continue;
        }
        if !st.globally_feasible(&b) {
            continue;
        }
        let Some((i, d)) = st.branch_choice(&b) else { continue };
        let mut on = st.clone();
        if st.set_off(&b, i, d).and_then(|_| st.propagate(&b)).is_ok() {
            stack.push(st);
        }
        if on.set_on(&b, i, d).and_then(|_| on.propagate(&b)).is_ok() {
            stack.push(on);
        }
    }
    let st = solutions.pop().ok_or("no single loop completes the board")?;
    let mut out = grid.clone();
    for i in 0..grid.cells.len() {
        if b.is_trace[i] {
            let mask = DIRS.into_iter().filter(|&d| st.side(&b, i, d) == ON).fold(0, |m, d| m | d);
            out.cells[i] = Cell::Trace(mask);
        }
    }
    Ok(out)
}

pub fn solve_part2(input: &str) -> Result<u64, String> {
    let grid = parse(input)?;
    Ok(print_time(&complete_loop(&grid)?))
}
