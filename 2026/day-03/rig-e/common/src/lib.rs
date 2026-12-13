/// Parse the tree map: `grid[r][c]` is true iff cell (r, c) holds a tree `#`.
pub fn parse(input: &str) -> Vec<Vec<bool>> {
    input
        .lines()
        .map(|line| line.bytes().map(|b| b == b'#').collect())
        .collect()
}

/// Count axis-aligned squares whose four corners are all trees.
///
/// A square is fixed by its top-left corner `(r, c)` and side length `d`;
/// the other corners are `(r, c+d)`, `(r+d, c)`, `(r+d, c+d)`.
pub fn count_squares(grid: &[Vec<bool>]) -> u64 {
    let tree = |r: usize, c: usize| grid.get(r).and_then(|row| row.get(c)).copied().unwrap_or(false);
    let rows = grid.len();
    let mut count = 0u64;
    for r in 0..rows {
        for c in 0..grid[r].len() {
            if !grid[r][c] {
                continue;
            }
            let mut d = 1;
            while r + d < rows && c + d < grid[r].len() {
                if tree(r, c + d) && tree(r + d, c) && tree(r + d, c + d) {
                    count += 1;
                }
                d += 1;
            }
        }
    }
    count
}
