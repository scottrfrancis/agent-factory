//! Shared library for the PCB trace deduction puzzle.

pub mod part2;

/// Column weight inside the position factor.
pub const COL_STRIDE: u64 = 1000;

/// Direction bit flags.
pub const UP: u8 = 0b0001;
pub const RIGHT: u8 = 0b0010;
pub const DOWN: u8 = 0b0100;
pub const LEFT: u8 = 0b1000;

/// The six trace segment shapes, each connecting in exactly two directions.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape {
    Vertical,
    Horizontal,
    F,
    Seven,
    L,
    J,
}

impl Shape {
    pub const ALL: [Shape; 6] = [
        Shape::Vertical,
        Shape::Horizontal,
        Shape::F,
        Shape::Seven,
        Shape::L,
        Shape::J,
    ];

    /// Bitmask of the two directions this shape connects in.
    pub fn dirs(self) -> u8 {
        match self {
            Shape::Vertical => UP | DOWN,
            Shape::Horizontal => LEFT | RIGHT,
            Shape::F => DOWN | RIGHT,
            Shape::Seven => DOWN | LEFT,
            Shape::L => UP | RIGHT,
            Shape::J => UP | LEFT,
        }
    }

    /// Base print time in microseconds.
    pub fn base_time(self) -> u64 {
        match self {
            Shape::Vertical => 2,
            Shape::Horizontal => 3,
            Shape::F => 5,
            Shape::Seven => 7,
            Shape::L => 11,
            Shape::J => 13,
        }
    }

    pub fn to_char(self) -> char {
        match self {
            Shape::Vertical => '|',
            Shape::Horizontal => '-',
            Shape::F => 'F',
            Shape::Seven => '7',
            Shape::L => 'L',
            Shape::J => 'J',
        }
    }

    fn from_char(c: char) -> Option<Shape> {
        Some(match c {
            '|' => Shape::Vertical,
            '-' => Shape::Horizontal,
            'F' => Shape::F,
            '7' => Shape::Seven,
            'L' => Shape::L,
            'J' => Shape::J,
            _ => return None,
        })
    }
}

/// One board cell: blocked, or a trace whose shape may still be unknown.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cell {
    Blocked,
    Open { shape: Option<Shape> },
}

pub struct Grid {
    pub cells: Vec<Vec<Cell>>,
    pub height: usize,
    pub width: usize,
}

/// Parse the textual board. Errors on unknown glyphs or ragged rows.
pub fn parse(input: &str) -> Result<Grid, String> {
    let mut cells: Vec<Vec<Cell>> = Vec::new();
    for line in input.lines() {
        if line.is_empty() {
            continue;
        }
        let mut row = Vec::with_capacity(line.len());
        for c in line.chars() {
            row.push(match c {
                '#' => Cell::Blocked,
                '.' => Cell::Open { shape: None },
                other => match Shape::from_char(other) {
                    Some(s) => Cell::Open { shape: Some(s) },
                    None => return Err(format!("unknown glyph {other:?}")),
                },
            });
        }
        cells.push(row);
    }
    let height = cells.len();
    if height == 0 {
        return Err("empty board".to_string());
    }
    let width = cells[0].len();
    if width == 0 || cells.iter().any(|r| r.len() != width) {
        return Err("ragged board".to_string());
    }
    Ok(Grid { cells, height, width })
}

/// Render the board back to text (`#`, `.` or the shape letter per cell),
/// lines joined by '\n', no trailing newline.
pub fn render(grid: &Grid) -> String {
    grid.cells
        .iter()
        .map(|row| {
            row.iter()
                .map(|c| match c {
                    Cell::Blocked => '#',
                    Cell::Open { shape: None } => '.',
                    Cell::Open { shape: Some(s) } => s.to_char(),
                })
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The four orthogonal directions as (row delta, col delta, bit, opposite bit).
const DIRS: [(isize, isize, u8, u8); 4] = [
    (-1, 0, UP, DOWN),
    (0, 1, RIGHT, LEFT),
    (1, 0, DOWN, UP),
    (0, -1, LEFT, RIGHT),
];

/// Deduce the shape of every damaged cell that is forced, by local constraint
/// propagation to a fixpoint.
///
/// For a damaged cell, a direction is *required* when a decided neighbour
/// connects back into the cell, and *forbidden* when it leaves the board, hits
/// a blocked cell, or hits a decided neighbour that does not connect back.
/// The surviving candidate shapes contain every required and no forbidden
/// direction; a single survivor decides the cell, which prunes its damaged
/// neighbours in turn. Pruning is monotone, so the fixpoint is unique.
pub fn deduce(grid: &mut Grid) {
    use std::collections::VecDeque;

    let mut worklist: VecDeque<(usize, usize)> = VecDeque::new();
    let mut queued = vec![vec![false; grid.width]; grid.height];
    for r in 0..grid.height {
        for c in 0..grid.width {
            if grid.cells[r][c] == (Cell::Open { shape: None }) {
                worklist.push_back((r, c));
                queued[r][c] = true;
            }
        }
    }

    while let Some((r, c)) = worklist.pop_front() {
        queued[r][c] = false;
        if grid.cells[r][c] != (Cell::Open { shape: None }) {
            continue; // already decided
        }
        let mut required = 0u8;
        let mut forbidden = 0u8;
        for (dr, dc, bit, back) in DIRS {
            let nr = r as isize + dr;
            let nc = c as isize + dc;
            let in_bounds = nr >= 0 && nc >= 0 && nr < grid.height as isize && nc < grid.width as isize;
            match in_bounds.then(|| grid.cells[nr as usize][nc as usize]) {
                Some(Cell::Open { shape: Some(s) }) => {
                    if s.dirs() & back != 0 {
                        required |= bit;
                    } else {
                        forbidden |= bit;
                    }
                }
                Some(Cell::Open { shape: None }) => {}
                Some(Cell::Blocked) | None => forbidden |= bit,
            }
        }
        let candidates: Vec<Shape> = Shape::ALL
            .into_iter()
            .filter(|s| {
                let d = s.dirs();
                d & required == required && d & forbidden == 0
            })
            .collect();
        if let [only] = candidates[..] {
            grid.cells[r][c] = Cell::Open { shape: Some(only) };
            for (dr, dc, _, _) in DIRS {
                let nr = r as isize + dr;
                let nc = c as isize + dc;
                if nr >= 0
                    && nc >= 0
                    && nr < grid.height as isize
                    && nc < grid.width as isize
                    && grid.cells[nr as usize][nc as usize] == (Cell::Open { shape: None })
                    && !queued[nr as usize][nc as usize]
                {
                    worklist.push_back((nr as usize, nc as usize));
                    queued[nr as usize][nc as usize] = true;
                }
            }
        }
    }
}

/// Position factor of the cell at (`row`, `col`): 1, plus one per row of
/// distance from the top edge, plus [`COL_STRIDE`] per column of distance
/// from the left edge.
pub fn position_factor(row: usize, col: usize) -> u64 {
    1 + row as u64 + COL_STRIDE * col as u64
}

/// Total print time of all decided cells.
pub fn score(grid: &Grid) -> u64 {
    let mut total = 0u64;
    for (r, row) in grid.cells.iter().enumerate() {
        for (c, cell) in row.iter().enumerate() {
            if let Cell::Open { shape: Some(s) } = cell {
                total += s.base_time() * position_factor(r, c);
            }
        }
    }
    total
}

/// Parse, deduce, score.
pub fn solve(input: &str) -> Result<u64, String> {
    let mut grid = parse(input)?;
    deduce(&mut grid);
    Ok(score(&grid))
}

/// Parse, fully repair into a single closed loop, score the repaired board.
pub fn solve2(input: &str) -> Result<u64, String> {
    let mut grid = parse(input)?;
    part2::repair(&mut grid)?;
    Ok(score(&grid))
}
