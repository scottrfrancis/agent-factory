//! Board parsing, tile tables and print times.

/// A parsed mainboard: `width` x `height` characters, row major.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Board {
    pub width: usize,
    pub height: usize,
    pub ch: Vec<char>,
}

impl Board {
    pub fn get(&self, r: usize, c: usize) -> char {
        self.ch[r * self.width + c]
    }
    pub fn blocked(&self, r: usize, c: usize) -> bool {
        self.get(r, c) == '#'
    }
    pub fn cells(&self) -> usize {
        self.width * self.height
    }
}

/// Parse a board: one row per non-empty line, every row the same length.
pub fn parse(text: &str) -> Option<Board> {
    let rows: Vec<Vec<char>> = text
        .lines()
        .map(|l| l.trim().chars().collect::<Vec<char>>())
        .filter(|l| !l.is_empty())
        .collect();
    if rows.is_empty() {
        return None;
    }
    let width = rows[0].len();
    let mut ch = Vec::with_capacity(width * rows.len());
    for row in &rows {
        if row.len() != width {
            return None;
        }
        for &c in row {
            match c {
                '#' | '.' | '|' | '-' | 'F' | '7' | 'L' | 'J' => ch.push(c),
                _ => return None,
            }
        }
    }
    Some(Board { width, height: rows.len(), ch })
}

/// The two sides a tile contacts through, as `[up, right, down, left]`.
pub fn tile_dirs(ch: char) -> Option<[bool; 4]> {
    match ch {
        '|' => Some([true, false, true, false]),
        '-' => Some([false, true, false, true]),
        'F' => Some([false, true, true, false]),
        '7' => Some([false, false, true, true]),
        'L' => Some([true, true, false, false]),
        'J' => Some([true, false, false, true]),
        _ => None,
    }
}

/// Base print time of a tile.
pub fn tile_base(ch: char) -> Option<u64> {
    match ch {
        '|' => Some(2),
        '-' => Some(3),
        'F' => Some(5),
        '7' => Some(7),
        'L' => Some(11),
        'J' => Some(13),
        _ => None,
    }
}

/// The tile contacted through exactly these sides, `[up, right, down, left]`.
pub fn tile_of(dirs: [bool; 4]) -> Option<char> {
    if dirs.iter().filter(|&&d| d).count() != 2 {
        return None;
    }
    let [u, r, d, l] = dirs;
    Some(if u && d {
        '|'
    } else if r && l {
        '-'
    } else if d && r {
        'F'
    } else if d && l {
        '7'
    } else if u && r {
        'L'
    } else {
        'J'
    })
}

/// Position factor: `1 + row + 1000 * col`, both counted from zero.
pub fn position_factor(r: usize, c: usize) -> u64 {
    1 + r as u64 + 1000 * c as u64
}

/// Print time of one tile at one position.
pub fn tile_cost(ch: char, r: usize, c: usize) -> u64 {
    match tile_base(ch) {
        Some(base) => base * position_factor(r, c),
        None => 0,
    }
}

/// Sum of the print times of the known tiles in a (possibly partial) board;
/// `None` entries and obstructions contribute nothing.
pub fn cost_of_pieces(b: &Board, pieces: &[Option<char>]) -> u64 {
    let mut total = 0u64;
    for r in 0..b.height {
        for c in 0..b.width {
            if let Some(ch) = pieces[b.idx(r, c)] {
                total += tile_cost(ch, r, c);
            }
        }
    }
    total
}

impl Board {
    pub fn idx(&self, r: usize, c: usize) -> usize {
        r * self.width + c
    }
    /// Render a (possibly partial) set of shapes back to text, using `.` for
    /// shapes that are not known.
    pub fn render(&self, pieces: &[Option<char>]) -> String {
        let mut out = String::new();
        for r in 0..self.height {
            for c in 0..self.width {
                let i = self.idx(r, c);
                out.push(match self.ch[i] {
                    '#' => '#',
                    _ => pieces[i].unwrap_or('.'),
                });
            }
            out.push('\n');
        }
        out
    }
}
