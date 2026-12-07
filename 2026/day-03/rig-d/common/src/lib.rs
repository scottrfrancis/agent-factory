//! Shared primitives for Advent of Code 2026, day 3 (see `PLAN.md`).

/// A map of trees (`#`) and ground (`.`): each row is a bitset of
/// `ceil(w / 64)` words with bit `c` set exactly when column `c` holds a tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grid {
    /// Number of rows.
    pub h: usize,
    /// Number of columns (the widest row; shorter rows are ground on the right).
    pub w: usize,
    /// One bitset per row.
    pub bits: Vec<Vec<u64>>,
}

impl Grid {
    /// Words per row bitset (at least one, so an empty map stays well formed).
    pub fn words(&self) -> usize {
        self.bits.first().map_or(1, |row| row.len())
    }

    /// True when `(r, c)` holds a tree; out-of-range coordinates are ground.
    pub fn tree(&self, r: usize, c: usize) -> bool {
        if r >= self.h || c >= self.w {
            return false;
        }
        self.bits[r][c / 64] >> (c % 64) & 1 == 1
    }

    /// How many trees a row holds.
    pub fn tree_count(&self, r: usize) -> usize {
        self.bits[r].iter().map(|word| word.count_ones() as usize).sum()
    }

    /// True when `(r, c)` holds a tree, with negative or out-of-map coordinates
    /// treated as ground. Lets the solvers test rotated corners, which often
    /// leave the map, without any bounds handling of their own.
    pub fn tree_at(&self, r: i64, c: i64) -> bool {
        if r < 0 || c < 0 || r >= self.h as i64 || c >= self.w as i64 {
            return false;
        }
        let (r, c) = (r as usize, c as usize);
        self.bits[r][c / 64] >> (c % 64) & 1 == 1
    }

    /// All trees as `(row, column)` pairs in row-major order.
    pub fn points(&self) -> Vec<(i64, i64)> {
        let mut points = Vec::new();
        for r in 0..self.h {
            for word in 0..self.words() {
                let mut bits = self.bits[r][word];
                while bits != 0 {
                    let step = bits.trailing_zeros();
                    points.push((r as i64, (word * 64 + step as usize) as i64));
                    bits &= bits - 1;
                }
            }
        }
        points
    }
}

/// Parse a map of `#` (tree) and `.` (ground). Blank lines and trailing
/// whitespace are ignored; anything that is not `#` counts as ground.
pub fn parse_grid(input: &str) -> Grid {
    let rows: Vec<&str> = input
        .lines()
        .map(|line| line.trim_end())
        .filter(|line| !line.is_empty())
        .collect();
    let w = rows.iter().map(|line| line.chars().count()).max().unwrap_or(0);
    let h = rows.len();
    let words = w.div_ceil(64).max(1);
    let mut bits = vec![vec![0u64; words]; h];
    for (r, line) in rows.iter().enumerate() {
        for (c, ch) in line.chars().enumerate() {
            if ch == '#' {
                bits[r][c / 64] |= 1u64 << (c % 64);
            }
        }
    }
    Grid { h, w, bits }
}

/// Count the quadruples of trees that sit on the four corners of a
/// grid-aligned square.
///
/// For each pair of rows `r1 < r2` the square's side is forced to
/// `d = r2 - r1`, and the usable corner columns are `I = bits[r1] & bits[r2]`;
/// the squares on that row pair are then the pairs of `I`'s set bits spaced `d`
/// apart, i.e. `popcount(I & (I >> d))`.
pub fn count_squares(grid: &Grid) -> u64 {
    let (h, w) = (grid.h, grid.w);
    let words = grid.words();
    let mut total: u64 = 0;
    for r1 in 0..h {
        for r2 in (r1 + 1)..h {
            let d = r2 - r1;
            if d >= w {
                continue; // no room for two columns `d` apart
            }
            let (top, bottom) = (&grid.bits[r1], &grid.bits[r2]);
            let inter = |k: usize| -> u64 {
                if k < words {
                    top[k] & bottom[k]
                } else {
                    0
                }
            };
            let (word_shift, bit_shift) = (d / 64, d % 64);
            for i in 0..words {
                let corners = inter(i);
                if corners == 0 {
                    continue;
                }
                let mut spaced = inter(i + word_shift) >> bit_shift;
                if bit_shift != 0 {
                    spaced |= inter(i + word_shift + 1) << (64 - bit_shift);
                }
                total += (corners & spaced).count_ones() as u64;
            }
        }
    }
    total
}

/// Count the quadruples of trees that sit on the four corners of a square at
/// any rotation (part 2).
///
/// Every unordered pair of trees `{P, Q}` is treated as one side of a square:
/// with `v = Q - P = (a, b)`, the remaining two corners are `P + r` and `Q + r`
/// for the perpendicular `r = (-b, a)` or its opposite `(b, -a)`, and the pair
/// contributes once for each rotation whose completion is all trees. A square
/// has four sides and lies on one side of each of them, so it is hit exactly
/// four times; the answer is `hits / 4`.
pub fn count_all_squares(grid: &Grid) -> u64 {
    let points = grid.points();
    let mut hits: u64 = 0;
    for i in 0..points.len() {
        let (r0, c0) = points[i];
        for &(r1, c1) in &points[i + 1..] {
            let (a, b) = (r1 - r0, c1 - c0); // (a, b) != (0, 0)
            if grid.tree_at(r1 - b, c1 + a) && grid.tree_at(r0 - b, c0 + a) {
                hits += 1;
            }
            if grid.tree_at(r1 + b, c1 - a) && grid.tree_at(r0 + b, c0 - a) {
                hits += 1;
            }
        }
    }
    hits / 4
}
