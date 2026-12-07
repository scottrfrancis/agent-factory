//! Day 3: Foggy Forest — count axis-aligned squares whose four corners are trees.

/// A boolean map of trees. Rows may be ragged; missing cells are ground.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grid {
    pub cells: Vec<Vec<bool>>,
    pub height: usize,
    pub width: usize,
}

impl Grid {
    /// Is there a tree at `(r, c)`? Out-of-range positions are ground.
    pub fn tree(&self, r: usize, c: usize) -> bool {
        self.cells
            .get(r)
            .and_then(|row| row.get(c))
            .copied()
            .unwrap_or(false)
    }

    /// Is there a tree at signed position `(r, c)`? Anything off the grid is ground.
    pub fn tree_at(&self, r: i64, c: i64) -> bool {
        r >= 0 && c >= 0 && self.tree(r as usize, c as usize)
    }

    /// All tree positions `(row, col)` in row-major order.
    pub fn trees(&self) -> Vec<(i64, i64)> {
        self.cells
            .iter()
            .enumerate()
            .flat_map(|(r, row)| {
                row.iter()
                    .enumerate()
                    .filter(|&(_, &t)| t)
                    .map(move |(c, _)| (r as i64, c as i64))
            })
            .collect()
    }
}

/// Parse the map: one row per line, `#` = tree, anything else = ground.
pub fn parse(input: &str) -> Grid {
    let cells: Vec<Vec<bool>> = input
        .lines()
        .map(str::trim_end)
        .filter(|line| !line.is_empty())
        .map(|line| line.bytes().map(|b| b == b'#').collect())
        .collect();
    let height = cells.len();
    let width = cells.iter().map(Vec::len).max().unwrap_or(0);
    Grid {
        cells,
        height,
        width,
    }
}

/// Count squares (side >= 1) aligned with the grid whose four corners are trees.
pub fn count_squares(grid: &Grid) -> u64 {
    let mut count = 0;
    for r in 0..grid.height {
        for c in 0..grid.width {
            if !grid.tree(r, c) {
                continue;
            }
            // (r, c) is the top-left corner; try every side length that fits.
            let mut k = 1;
            while r + k < grid.height && c + k < grid.width {
                if grid.tree(r, c + k) && grid.tree(r + k, c) && grid.tree(r + k, c + k) {
                    count += 1;
                }
                k += 1;
            }
        }
    }
    count
}

/// Parse the input and count its squares.
pub fn solve(input: &str) -> u64 {
    count_squares(&parse(input))
}

/// Count squares at any rotation whose four corners are trees.
///
/// Each square is counted once, from the corner `p` whose outgoing edge
/// `d = q - p` lies in the quadrant `dr >= 0, dc >= 1`; the other two corners
/// are `p + rot(d)` and `q + rot(d)` with `rot(dr, dc) = (dc, -dr)`.
pub fn count_rotated_squares(grid: &Grid) -> u64 {
    let trees = grid.trees();
    let mut count = 0;
    for (i, &(pr, pc)) in trees.iter().enumerate() {
        // Row-major order guarantees dr >= 0 for every later tree.
        for &(qr, qc) in &trees[i + 1..] {
            let (dr, dc) = (qr - pr, qc - pc);
            if dc < 1 {
                continue;
            }
            let (er, ec) = (dc, -dr);
            if grid.tree_at(pr + er, pc + ec) && grid.tree_at(qr + er, qc + ec) {
                count += 1;
            }
        }
    }
    count
}

/// Parse the input and count its squares at any rotation (part 2).
pub fn solve_part2(input: &str) -> u64 {
    count_rotated_squares(&parse(input))
}

