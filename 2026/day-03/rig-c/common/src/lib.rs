//! Day 3: Foggy Forest — count squares of trees, grid-aligned (part 1) and at
//! any rotation (part 2).

/// One map row as a bitset over columns: column `c` is bit `c % 64` of word `c / 64`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowBits {
    words: Vec<u64>,
}

/// The parsed map: `height` rows of `width` columns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grid {
    pub width: usize,
    pub height: usize,
    rows: Vec<RowBits>,
}

impl RowBits {
    pub(crate) fn new(words: usize) -> Self {
        RowBits {
            words: vec![0; words],
        }
    }

    pub(crate) fn set(&mut self, col: usize) {
        self.words[col / 64] |= 1u64 << (col % 64);
    }

    pub(crate) fn get(&self, col: usize) -> bool {
        let (w, b) = (col / 64, col % 64);
        w < self.words.len() && (self.words[w] >> b) & 1 == 1
    }

    pub(crate) fn word(&self, i: usize) -> u64 {
        self.words[i]
    }
}

impl Grid {
    pub fn is_tree(&self, row: usize, col: usize) -> bool {
        self.rows[row].get(col)
    }
}

/// Parse a map of `#` (tree) and anything else (ground).
///
/// Trailing whitespace on each line is ignored, trailing blank lines are
/// dropped, and rows shorter than the widest row are ground beyond their end.
pub fn parse(input: &str) -> Grid {
    let mut lines: Vec<&str> = input
        .lines()
        .map(|line| line.trim_end_matches([' ', '\t', '\r']))
        .collect();
    while lines.last() == Some(&"") {
        lines.pop();
    }

    let width = lines.iter().map(|line| line.chars().count()).max();
    let height = lines.len();
    let Some(width) = width.filter(|_| height > 0) else {
        return Grid {
            width: 0,
            height: 0,
            rows: Vec::new(),
        };
    };

    let words = width.div_ceil(64);
    let mut rows = Vec::with_capacity(height);
    for line in lines {
        let mut row = RowBits::new(words);
        for (col, ch) in line.chars().enumerate() {
            if col < width && ch == '#' {
                row.set(col);
            }
        }
        rows.push(row);
    }

    Grid {
        width,
        height,
        rows,
    }
}

/// Count the grid-aligned squares whose four corners are all trees.
///
/// For every pair of rows `d` apart, the columns that hold a tree in both rows
/// are the intersection of their bitsets; a square of side `d` with its left
/// edge in column `c` exists exactly when that intersection also has bit `c + d`
/// set, i.e. `popcount(inter & (inter >> d))` squares for this row pair.
pub fn count_squares(grid: &Grid) -> u64 {
    let (h, w) = (grid.height, grid.width);
    let words = w.div_ceil(64);
    if h < 2 || w < 2 {
        return 0;
    }
    // Scratch space: word i of `row[r1] & row[r2]` for i < words, then a tail of
    // permanent zeros so the shift below can read past the end without bounds
    // checks on every word.
    let mut buf = vec![0u64; 2 * words + 2];
    let pad = 64 * words - w; // padding bits in the last word, 0..=63

    let mut total: u64 = 0;
    for d in 1..h.min(w) {
        // A square's side `d` is at most min(h, w) - 1.
        let (word_shift, bit_shift) = (d / 64, d % 64);
        for r1 in 0..h - d {
            let (top, bottom) = (&grid.rows[r1], &grid.rows[r1 + d]);
            for i in 0..words {
                buf[i] = top.word(i) & bottom.word(i);
            }
            if pad > 0 {
                buf[words - 1] &= !0u64 >> pad;
            }

            for i in 0..words {
                // Bit c of `paired` is set iff column c + d also has a tree in
                // both rows, so `buf[i] & paired` has one bit per square whose
                // left edge sits in this word.
                let paired = if bit_shift == 0 {
                    buf[i + word_shift]
                } else {
                    (buf[i + word_shift] >> bit_shift)
                        | (buf[i + word_shift + 1] << (64 - bit_shift))
                };
                total += (buf[i] & paired).count_ones() as u64;
            }
        }
    }
    total
}

/// Count the squares of any rotation whose four corners are all trees.
///
/// Every square is determined by one of its diagonals, and the other diagonal
/// is forced: for opposite corners `A`, `C` it is the midpoint plus and minus
/// the vector `C - A` rotated by 90° and halved. So enumerating the unordered
/// pairs of trees and testing the two implied corners finds every square —
/// grid-aligned ones included — exactly twice, once per diagonal.
pub fn count_all_squares(grid: &Grid) -> u64 {
    let (h, w) = (grid.height, grid.width);
    if h < 2 || w < 2 {
        return 0;
    }

    // The map as one flat row-major bitset (row `r` starts at word `r * words`),
    // so a corner test is one load/shift/test with the whole map in L1; plus the
    // tree positions in row-major order, for the pair enumeration below.
    let words = w.div_ceil(64);
    let mut bits = vec![0u64; h * words];
    let mut trees: Vec<(u32, u32)> = Vec::new();
    for r in 0..h {
        for c in 0..w {
            if grid.is_tree(r, c) {
                bits[r * words + c / 64] |= 1u64 << (c % 64);
                trees.push((r as u32, c as u32));
            }
        }
    }

    let has_tree = |row: i64, col: i64| -> bool {
        if row < 0 || col < 0 || row as usize >= h || col as usize >= w {
            return false;
        }
        let col = col as usize;
        (bits[row as usize * words + col / 64] >> (col % 64)) & 1 == 1
    };

    let mut total: u64 = 0;
    for i in 0..trees.len() {
        let (ar, ac) = (trees[i].0 as i64, trees[i].1 as i64);
        for &(cr, cc) in &trees[i + 1..] {
            let (cr, cc) = (cr as i64, cc as i64);
            let (dr, dc) = (cr - ar, cc - ac);
            // The implied corners are lattice points only when the diagonal's
            // deltas share a parity — and every real lattice-square diagonal
            // (side `(a, b)` gives diagonal `(a + b, b - a)`) does, so this test
            // only discards pairs that cannot be a diagonal at all.
            if (dr - dc) & 1 != 0 {
                continue;
            }
            // The other diagonal: midpoint +/- the half-rotated diagonal. The
            // halves are exact, so integer division cannot round a candidate in.
            let (br, bc) = ((ar + cr - dc) / 2, (ac + cc + dr) / 2);
            let (er, ec) = ((ar + cr + dc) / 2, (ac + cc - dr) / 2);
            if has_tree(br, bc) && has_tree(er, ec) {
                total += 1;
            }
        }
    }
    total / 2
}
