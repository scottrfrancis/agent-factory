use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grid {
    pub height: usize,
    pub width: usize,
    pub row_trees: Vec<Vec<usize>>,
    pub trees: Vec<(usize, usize)>,
    pub tree_set: HashSet<(usize, usize)>,
}

impl Grid {
    pub fn parse(text: &str) -> Grid {
        let mut row_trees: Vec<Vec<usize>> = Vec::new();
        let mut trees: Vec<(usize, usize)> = Vec::new();
        let mut tree_set: HashSet<(usize, usize)> = HashSet::new();
        let mut width = 0;
        for line in text.lines() {
            let line = line.trim_end();
            if line.is_empty() {
                continue;
            }
            let row = row_trees.len();
            let mut row_list = Vec::new();
            for (col, ch) in line.chars().enumerate() {
                if ch == '#' {
                    row_list.push(col);
                    trees.push((row, col));
                    tree_set.insert((row, col));
                }
            }
            width = width.max(line.chars().count());
            row_trees.push(row_list);
        }
        Grid {
            height: row_trees.len(),
            width,
            row_trees,
            trees,
            tree_set,
        }
    }

    pub fn count_squares(&self) -> u64 {
        let mut count = 0u64;
        for (row, trees) in self.row_trees.iter().enumerate() {
            for i in 0..trees.len() {
                for j in i + 1..trees.len() {
                    let d = trees[j] - trees[i];
                    if self.tree_set.contains(&(row + d, trees[i]))
                        && self.tree_set.contains(&(row + d, trees[j]))
                    {
                        count += 1;
                    }
                }
            }
        }
        count
    }

    /// Count squares whose four corners are trees, at any rotation.
    ///
    /// Every ordered pair of distinct trees is treated as a directed edge. The
    /// other two corners are the edge endpoints translated by the edge vector
    /// rotated a quarter turn, so each square is found once per directed edge,
    /// i.e. exactly four times.
    pub fn count_rotated_squares(&self) -> u64 {
        let mut raw = 0u64;
        for &(pr, pc) in &self.trees {
            for &(qr, qc) in &self.trees {
                if pr == qr && pc == qc {
                    continue;
                }
                let dr = qr as isize - pr as isize;
                let dc = qc as isize - pc as isize;
                let (sr, sc) = (dc, -dr);
                let a = (pr as isize + sr, pc as isize + sc);
                let b = (qr as isize + sr, qc as isize + sc);
                if self.has_tree(a.0, a.1) && self.has_tree(b.0, b.1) {
                    raw += 1;
                }
            }
        }
        assert_eq!(raw % 4, 0, "each square is found once per directed edge");
        raw / 4
    }

    /// Independent oracle: treat every unordered pair of trees as a diagonal.
    ///
    /// The other two corners are the midpoint plus and minus the perpendicular
    /// of the half diagonal; both must be integer points and trees. A square
    /// has exactly two diagonals, so the raw count is halved.
    pub fn count_rotated_squares_brute(&self) -> u64 {
        let mut raw = 0u64;
        for i in 0..self.trees.len() {
            let (pr, pc) = self.trees[i];
            for j in i + 1..self.trees.len() {
                let (qr, qc) = self.trees[j];
                let dr = qr as isize - pr as isize;
                let dc = qc as isize - pc as isize;
                let sum_r = pr as isize + qr as isize;
                let sum_c = pc as isize + qc as isize;
                let first = (sum_r - dc, sum_c + dr);
                let second = (sum_r + dc, sum_c - dr);
                if first.0 % 2 != 0
                    || first.1 % 2 != 0
                    || second.0 % 2 != 0
                    || second.1 % 2 != 0
                {
                    continue;
                }
                if self.has_tree(first.0 / 2, first.1 / 2)
                    && self.has_tree(second.0 / 2, second.1 / 2)
                {
                    raw += 1;
                }
            }
        }
        assert_eq!(raw % 2, 0, "each square has two diagonals");
        raw / 2
    }

    pub fn count_squares_brute(&self) -> u64 {
        let mut count = 0u64;
        for r1 in 0..self.height {
            for c1 in 0..self.width {
                let max_d = (self.height - 1 - r1).min(self.width - 1 - c1);
                for d in 1..=max_d {
                    let corners = [
                        (r1, c1),
                        (r1, c1 + d),
                        (r1 + d, c1),
                        (r1 + d, c1 + d),
                    ];
                    if corners.iter().all(|p| self.tree_set.contains(p)) {
                        count += 1;
                    }
                }
            }
        }
        count
    }

    fn has_tree(&self, row: isize, col: isize) -> bool {
        row >= 0 && col >= 0 && self.tree_set.contains(&(row as usize, col as usize))
    }
}
