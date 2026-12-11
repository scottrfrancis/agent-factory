//! Advent of Code 2026 day 9, part 2: complete the mainboard into one circuit.
//!
//! Every non-obstruction cell has to carry a trace, every trace joins the circuit in
//! exactly two places, and all of them together have to be one closed loop. Read as a
//! graph — open cells as vertices, edge-adjacent open cells as edges — that is a
//! Hamiltonian cycle that agrees with the tiles the input already fixes.
//!
//! The state is the shape domains of part 1: one six-bit mask per cell, so "exactly two
//! exits" and "agrees with the neighbour" are both already encoded. Those domains are
//! brought to an arc-consistent fixpoint with a queue — so that a single assumption can
//! be propagated and taken back — two global invariants kill dead branches, and a
//! chronological search over the most constrained cell supplies the rest.

use std::collections::VecDeque;
use std::fmt;

use crate::peaceful_parlor::{Direction, Shape, Tile};

/// A board whose traces cannot be joined into a single circuit.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct NoCircuit;

impl fmt::Display for NoCircuit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the traces on this board cannot be joined into a single circuit"
        )
    }
}

impl std::error::Error for NoCircuit {}

/// Every shape is still possible here.
const ALL_SHAPES: u8 = 0b0011_1111;
/// Nothing can ever connect in this direction: the board edge or an obstruction.
const NONE: i32 = -1;
/// The tables are indexed by domain mask, plus one extra row standing for `NONE`.
const MASKS: usize = 64;
const NO_NEIGHBOUR: usize = MASKS;

/// Look-up tables over the 64 possible domain masks.
struct Tables {
    /// For a direction and a neighbour mask, the shapes at this cell that the neighbour
    /// could still answer: an exit where this shape has one, a non-exit where it does not.
    keep: [[u8; MASKS + 1]; 4],
    /// The edges some shape left in the mask could use.
    possible: [u8; MASKS],
    /// The edges every shape left in the mask would use.
    forced: [u8; MASKS],
}

fn build_tables() -> Tables {
    let mut tables = Tables {
        keep: [[0u8; MASKS + 1]; 4],
        possible: [0u8; MASKS],
        forced: [0u8; MASKS],
    };
    for index in 0..MASKS {
        let mask = index as u8;
        let mut union = 0;
        let mut intersection = 0b1111;
        for shape in Shape::ALL {
            if mask & shape.bit() == 0 {
                continue;
            }
            union |= shape.exits();
            intersection &= shape.exits();
        }
        tables.possible[index] = union;
        // An empty domain never reaches this table; give it a defined value anyway.
        tables.forced[index] = if mask == 0 { 0 } else { intersection };
    }
    for (d, direction) in Direction::ALL.into_iter().enumerate() {
        let back = direction.opposite();
        for mask in 0..=NO_NEIGHBOUR {
            let mut supported = 0;
            for shape in Shape::ALL {
                let answers = if mask == NO_NEIGHBOUR {
                    // Nothing on that side ever connects back.
                    !shape.exits_through(direction)
                } else if shape.exits_through(direction) {
                    Shape::mask_exits(mask as u8, back)
                } else {
                    Shape::mask_holds(mask as u8, back)
                };
                if answers {
                    supported |= shape.bit();
                }
            }
            tables.keep[d][mask] = supported;
        }
    }
    tables
}

/// The board, its domains and the search state, all in flat row-major arrays.
struct Circuit {
    height: usize,
    width: usize,
    open: Vec<bool>,
    open_count: usize,
    neighbour: Vec<[i32; 4]>,
    domain: Vec<u8>,
    trail: Vec<(usize, u8)>,
    tables: Tables,
    // Scratch space for the invariant checks, sized once and reused at every node.
    parent: Vec<usize>,
    degree: Vec<u8>,
    cells_in: Vec<u32>,
    ends_in: Vec<u32>,
    touched: Vec<usize>,
    roots: Vec<usize>,
    visited: Vec<u32>,
    stamp: u32,
    /// Branches visited; read by `search` and `count_circuits` for reporting only.
    nodes: u64,
}

impl Circuit {
    /// Set up the domains from the tiles and propagate them to a fixpoint. `None` means
    /// the tiles that were given already contradict each other.
    fn start(tiles: &[Vec<Tile>]) -> Option<Self> {
        let height = tiles.len();
        let width = tiles.first().map_or(0, Vec::len);
        if height == 0 || width == 0 {
            return None;
        }
        let cells = height * width;
        let mut open = vec![false; cells];
        let mut domain = vec![0u8; cells];
        let mut open_count = 0;
        for (row, line) in tiles.iter().enumerate() {
            for (col, tile) in line.iter().enumerate() {
                let cell = row * width + col;
                let (is_open, mask) = match tile {
                    Tile::Blocked => (false, 0),
                    Tile::Damaged => (true, ALL_SHAPES),
                    Tile::Known(shape) => (true, shape.bit()),
                };
                open[cell] = is_open;
                domain[cell] = mask;
                if is_open {
                    open_count += 1;
                }
            }
        }
        let mut neighbour = vec![[NONE; 4]; cells];
        for row in 0..height {
            for col in 0..width {
                let cell = row * width + col;
                if !open[cell] {
                    continue;
                }
                for (d, direction) in Direction::ALL.into_iter().enumerate() {
                    let (down, right) = direction.step();
                    let (r, c) = (row as i64 + down, col as i64 + right);
                    if r < 0 || c < 0 || r >= height as i64 || c >= width as i64 {
                        continue;
                    }
                    let other = r as usize * width + c as usize;
                    if open[other] {
                        neighbour[cell][d] = other as i32;
                    }
                }
            }
        }
        let mut circuit = Circuit {
            height,
            width,
            open,
            open_count,
            neighbour,
            domain,
            trail: Vec::with_capacity(cells / 8),
            tables: build_tables(),
            parent: vec![0; cells],
            degree: vec![0; cells],
            cells_in: vec![0; cells],
            ends_in: vec![0; cells],
            touched: Vec::with_capacity(cells / 4),
            roots: Vec::with_capacity(cells / 8),
            visited: vec![0; cells],
            stamp: 0,
            nodes: 0,
        };
        let all: Vec<usize> = (0..cells).filter(|&cell| circuit.open[cell]).collect();
        if circuit.propagate(all.into_iter()) {
            Some(circuit)
        } else {
            None
        }
    }

    /// Revise arcs until nothing changes, queueing the neighbours of every cell whose
    /// domain shrinks. Shapes removed are recorded on the trail.
    fn propagate(&mut self, seed: impl Iterator<Item = usize>) -> bool {
        let mut queue: VecDeque<usize> = seed.collect();
        while let Some(cell) = queue.pop_front() {
            for (d, &other) in self.neighbour[cell].iter().enumerate() {
                let there = if other == NONE {
                    NO_NEIGHBOUR
                } else {
                    self.domain[other as usize] as usize
                };
                let kept = self.domain[cell] & self.tables.keep[d][there];
                if kept == self.domain[cell] {
                    continue;
                }
                if kept == 0 {
                    return false;
                }
                self.trail.push((cell, self.domain[cell]));
                self.domain[cell] = kept;
                for &neighbour in self.neighbour[cell].iter() {
                    if neighbour != NONE {
                        queue.push_back(neighbour as usize);
                    }
                }
            }
        }
        true
    }

    fn undo(&mut self, mark: usize) {
        while self.trail.len() > mark {
            let (cell, mask) = self.trail.pop().expect("the trail holds that entry");
            self.domain[cell] = mask;
        }
    }

    /// The invariants a single circuit imposes on a branch.
    fn consistent(&mut self) -> bool {
        self.no_early_ring() && self.connected()
    }

    /// Force edges are the ones every remaining shape at a cell agrees on; arc
    /// consistency makes them mutual, so they lay down disjoint paths and rings. A ring
    /// that leaves an open cell out can never grow into the one circuit asked for.
    fn no_early_ring(&mut self) -> bool {
        for cell in 0..self.parent.len() {
            self.parent[cell] = cell;
            self.degree[cell] = 0;
        }
        self.touched.clear();
        for cell in 0..self.domain.len() {
            if !self.open[cell] {
                continue;
            }
            let forced = self.tables.forced[self.domain[cell] as usize];
            let neighbours = self.neighbour[cell];
            for (d, &other) in neighbours.iter().enumerate() {
                if other == NONE || forced & Direction::ALL[d].bit() == 0 || cell >= other as usize {
                    continue; // every forced edge is handled from one side only
                }
                let other = other as usize;
                let back = Direction::ALL[d].opposite();
                if self.tables.forced[self.domain[other] as usize] & back.bit() == 0 {
                    // Forced edges are mutual at a fixpoint; anything else means the
                    // domains are not consistent, so nothing here can be trusted.
                    return false;
                }
                for end in [cell, other] {
                    if self.degree[end] == 0 {
                        self.touched.push(end);
                    }
                    self.degree[end] += 1;
                    if self.degree[end] > 2 {
                        return false;
                    }
                }
                self.union(cell, other);
            }
        }
        // Each component of the forced graph is counted once, at its root.
        self.roots.clear();
        for index in 0..self.touched.len() {
            let cell = self.touched[index];
            let root = self.find(cell);
            if self.cells_in[root] == 0 && self.ends_in[root] == 0 {
                self.roots.push(root);
            }
            self.cells_in[root] += 1;
            self.ends_in[root] += self.degree[cell] as u32;
        }
        let mut ringed = 0usize;
        for index in 0..self.roots.len() {
            let root = self.roots[index];
            // A component with as many edges as vertices is a closed ring, since every
            // cell in it has degree two.
            if self.ends_in[root] == 2 * self.cells_in[root] {
                ringed += self.cells_in[root] as usize;
            }
            self.cells_in[root] = 0;
            self.ends_in[root] = 0;
        }
        ringed == 0 || ringed == self.open_count
    }

    fn find(&mut self, mut cell: usize) -> usize {
        while self.parent[cell] != cell {
            self.parent[cell] = self.parent[self.parent[cell]];
            cell = self.parent[cell];
        }
        cell
    }

    fn union(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            self.parent[b] = a;
        }
    }

    /// The still-possible edges have to leave every open cell in one piece, or no single
    /// circuit can cover them all.
    fn connected(&mut self) -> bool {
        self.stamp += 1;
        let stamp = self.stamp;
        let Some(start) = (0..self.open.len()).find(|&cell| self.open[cell]) else {
            return false;
        };
        let mut stack = vec![start];
        self.visited[start] = stamp;
        let mut reached = 1;
        while let Some(cell) = stack.pop() {
            let possible = self.tables.possible[self.domain[cell] as usize];
            for (d, &other) in self.neighbour[cell].iter().enumerate() {
                if other == NONE || possible & Direction::ALL[d].bit() == 0 {
                    continue;
                }
                let other = other as usize;
                if self.visited[other] != stamp {
                    self.visited[other] = stamp;
                    reached += 1;
                    stack.push(other);
                }
            }
        }
        reached == self.open_count
    }

    /// The undecided cell with the fewest shapes left, fewest possible edges next, so the
    /// search finishes one cluster before moving on to the next.
    fn choose(&self) -> Option<usize> {
        let mut best: Option<(u32, u32, usize)> = None;
        for cell in 0..self.domain.len() {
            if !self.open[cell] {
                continue;
            }
            let shapes = self.domain[cell].count_ones();
            if shapes <= 1 {
                continue;
            }
            let edges = self.tables.possible[self.domain[cell] as usize].count_ones();
            let rank = (shapes, edges, cell);
            if best.map_or(true, |previous| rank < previous) {
                best = Some(rank);
            }
        }
        best.map(|(_, _, cell)| cell)
    }

    /// Whether every open cell is pinned down.
    fn settled(&self) -> bool {
        self.domain
            .iter()
            .enumerate()
            .all(|(cell, &mask)| !self.open[cell] || mask.count_ones() == 1)
    }

    /// Walk the loop from the first open cell: the pieces have to answer each other at
    /// every step and come back home only after passing through every open cell.
    fn verifies(&self) -> bool {
        self.walk_circuit().is_some()
    }

    fn walk_circuit(&self) -> Option<()> {
        if self.open_count < 4 {
            return None;
        }
        let shape_at = |cell: usize| -> Option<Shape> {
            Shape::ALL
                .into_iter()
                .find(|shape| shape.bit() == self.domain[cell])
        };
        let start = (0..self.open.len()).find(|&cell| self.open[cell])?;
        let mut previous = NONE as usize;
        let mut cell = start;
        for step in 0..self.open_count {
            let shape = shape_at(cell)?;
            let mut next = NONE as usize;
            let mut exits = 0;
            for (d, direction) in Direction::ALL.into_iter().enumerate() {
                if !shape.exits_through(direction) {
                    continue;
                }
                exits += 1;
                let other = self.neighbour[cell][d];
                if other == NONE {
                    return None; // an exit off the board
                }
                let other = other as usize;
                if !shape_at(other)?.exits_through(direction.opposite()) {
                    return None; // an exit nobody answers
                }
                if other != previous {
                    next = other;
                }
            }
            if exits != 2 || next == NONE as usize {
                return None;
            }
            if next == start {
                // Home: only any good if that was the whole board.
                return if step + 1 == self.open_count { Some(()) } else { None };
            }
            previous = cell;
            cell = next;
        }
        None
    }

    /// Depth-first search for one completion; leaves the winning domains in place.
    fn search(&mut self) -> bool {
        self.nodes += 1;
        if !self.consistent() {
            return false;
        }
        let Some(cell) = self.choose() else {
            return self.settled() && self.verifies();
        };
        let mark = self.trail.len();
        let mut options = self.domain[cell];
        while options != 0 {
            let bit = options & options.wrapping_neg();
            options ^= bit;
            self.trail.push((cell, self.domain[cell]));
            self.domain[cell] = bit;
            let neighbours = self
                .neighbour[cell]
                .into_iter()
                .filter(|&n| n != NONE)
                .map(|n| n as usize);
            if self.propagate(neighbours) && self.search() {
                return true;
            }
            self.undo(mark);
        }
        false
    }

    /// Every distinct completion, counting at most `limit` of them.
    fn count(&mut self, limit: usize) -> usize {
        if limit == 0 {
            return 0;
        }
        self.nodes += 1;
        if !self.consistent() {
            return 0;
        }
        let Some(cell) = self.choose() else {
            return usize::from(self.settled() && self.verifies());
        };
        let mark = self.trail.len();
        let mut options = self.domain[cell];
        let mut found = 0;
        while options != 0 && found < limit {
            let bit = options & options.wrapping_neg();
            options ^= bit;
            self.trail.push((cell, self.domain[cell]));
            self.domain[cell] = bit;
            let neighbours = self
                .neighbour[cell]
                .into_iter()
                .filter(|&n| n != NONE)
                .map(|n| n as usize);
            if self.propagate(neighbours) {
                found += self.count(limit - found);
            }
            self.undo(mark);
        }
        found
    }

    /// The one shape left at every open cell.
    fn solution(&self) -> Vec<Option<Shape>> {
        (0..self.domain.len())
            .map(|cell| {
                if !self.open[cell] {
                    return None;
                }
                Shape::ALL.into_iter().find(|shape| shape.bit() == self.domain[cell])
            })
            .collect()
    }
}

/// Repair a board into one circuit, row by row, or report that it cannot be done.
pub fn complete(tiles: &[Vec<Tile>]) -> Result<Vec<Vec<Option<Shape>>>, NoCircuit> {
    let mut circuit = Circuit::start(tiles).ok_or(NoCircuit)?;
    if !circuit.search() {
        return Err(NoCircuit);
    }
    let (_height, width) = (circuit.height, circuit.width);
    let flat = circuit.solution();
    Ok(flat.chunks(width).map(|line| line.to_vec()).collect())
}

/// How many distinct circuits a board allows, counting at most `limit`.
pub fn count_circuits(tiles: &[Vec<Tile>], limit: usize) -> usize {
    match Circuit::start(tiles) {
        Some(mut circuit) => circuit.count(limit),
        None => 0,
    }
}
