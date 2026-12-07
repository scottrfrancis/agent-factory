pub struct Grid {
    cells: Vec<Vec<bool>>,
}

impl Grid {
    pub fn parse(input: &str) -> Self {
        let cells = input
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(|l| l.bytes().map(|b| b == b'#').collect())
            .collect();
        Grid { cells }
    }

    pub fn get(&self, r: usize, c: usize) -> bool {
        self.cells.get(r).and_then(|row| row.get(c)).copied().unwrap_or(false)
    }

    pub fn get_i(&self, r: i64, c: i64) -> bool {
        r >= 0 && c >= 0 && self.get(r as usize, c as usize)
    }
}

pub fn count_squares(input: &str) -> u64 {
    let g = Grid::parse(input);
    let rows = g.cells.len();
    let width = g.cells.iter().map(Vec::len).max().unwrap_or(0);
    let mut count = 0u64;
    for r in 0..rows {
        for c in 0..width {
            if !g.get(r, c) {
                continue;
            }
            let mut d = 1;
            while r + d < rows && c + d < width {
                if g.get(r, c + d) && g.get(r + d, c) && g.get(r + d, c + d) {
                    count += 1;
                }
                d += 1;
            }
        }
    }
    count
}

pub fn count_rotated_squares(input: &str) -> u64 {
    let g = Grid::parse(input);
    let rows = g.cells.len() as i64;
    let width = g.cells.iter().map(Vec::len).max().unwrap_or(0) as i64;
    let mut count = 0u64;
    for r in 0..rows {
        for c in 0..width {
            if !g.get_i(r, c) {
                continue;
            }
            for dr in 0..rows {
                for dc in 1..width {
                    // corners: p, p+v, p+v+w, p+w with v=(dr,dc), w=(dc,-dr)
                    if g.get_i(r + dr, c + dc)
                        && g.get_i(r + dr + dc, c + dc - dr)
                        && g.get_i(r + dc, c - dr)
                    {
                        count += 1;
                    }
                }
            }
        }
    }
    count
}

