//! Day 9: deduce damaged traces by arc consistency, then sum print times.
use std::collections::VecDeque;

const N: u8 = 1;
const E: u8 = 2;
const S: u8 = 4;
const W: u8 = 8;
const DIRS: [(u8, isize, isize); 4] = [(N, -1, 0), (E, 0, 1), (S, 1, 0), (W, 0, -1)];

/// (glyph, connection bits, base cost)
const SHAPES: [(char, u8, u64); 6] = [
    ('|', N | S, 2),
    ('-', E | W, 3),
    ('F', S | E, 5),
    ('7', S | W, 7),
    ('L', N | E, 11),
    ('J', N | W, 13),
];
const FULL: u8 = 0b11_1111;

fn opposite(d: u8) -> u8 {
    match d { N => S, S => N, E => W, _ => E }
}

pub fn tile_cost(c: char, row: usize, col: usize) -> u64 {
    SHAPES.iter().find(|s| s.0 == c).map_or(0, |s| s.2 * (1 + row as u64 + 1000 * col as u64))
}

/// None = wall; Some(mask) = domain of shapes.
type Grid = Vec<Vec<Option<u8>>>;

fn parse(input: &str) -> Option<Grid> {
    input
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.is_empty())
        .map(|l| {
            l.chars()
                .map(|c| match c {
                    '#' => Some(None),
                    '.' => Some(Some(FULL)),
                    _ => SHAPES.iter().position(|s| s.0 == c).map(|i| Some(1u8 << i)),
                })
                .collect()
        })
        .collect()
}

/// Values of bit `d` across the domain: bit0 = "absent" possible, bit1 = "present" possible.
fn bit_values(mask: u8, d: u8) -> u8 {
    let mut v = 0;
    for (i, s) in SHAPES.iter().enumerate() {
        if mask & (1 << i) != 0 {
            v |= if s.1 & d != 0 { 2 } else { 1 };
        }
    }
    v
}

fn propagate(g: &mut Grid) -> Option<()> {
    let h = g.len();
    let mut q = VecDeque::new();
    let mut inq = vec![vec![false; 0]; h];
    for r in 0..h {
        inq[r] = vec![true; g[r].len()];
        for c in 0..g[r].len() {
            q.push_back((r, c));
        }
    }
    let at = |g: &Grid, r: isize, c: isize| -> Option<u8> {
        if r < 0 || c < 0 { return None; }
        g.get(r as usize).and_then(|row| row.get(c as usize)).copied().flatten()
    };
    while let Some((r, c)) = q.pop_front() {
        inq[r][c] = false;
        let Some(mut mask) = g[r][c] else { continue };
        let before = mask;
        for &(d, dr, dc) in &DIRS {
            let allowed = match at(g, r as isize + dr, c as isize + dc) {
                None => 1,
                Some(m) => bit_values(m, opposite(d)),
            };
            for (i, s) in SHAPES.iter().enumerate() {
                let v = if s.1 & d != 0 { 2 } else { 1 };
                if allowed & v == 0 {
                    mask &= !(1 << i);
                }
            }
        }
        if mask == 0 {
            return None;
        }
        if mask != before {
            g[r][c] = Some(mask);
            for &(_, dr, dc) in &DIRS {
                let (nr, nc) = (r as isize + dr, c as isize + dc);
                if at(g, nr, nc).is_some() && !inq[nr as usize][nc as usize] {
                    inq[nr as usize][nc as usize] = true;
                    q.push_back((nr as usize, nc as usize));
                }
            }
        }
    }
    Some(())
}

fn glyph(cell: Option<u8>) -> char {
    match cell {
        None => '#',
        Some(m) if m.count_ones() == 1 => SHAPES[m.trailing_zeros() as usize].0,
        Some(_) => '.',
    }
}

fn solved_grid(input: &str) -> Option<Grid> {
    let mut g = parse(input)?;
    if g.is_empty() {
        return None;
    }
    propagate(&mut g)?;
    Some(g)
}

/// The board after deduction, `.` for cells that remain ambiguous.
pub fn deduce(input: &str) -> Option<String> {
    let g = solved_grid(input)?;
    Some(g.iter().map(|row| row.iter().map(|&c| glyph(c)).collect::<String>()).collect::<Vec<_>>().join("\n"))
}

pub fn solve(input: &str) -> Option<u64> {
    let g = solved_grid(input)?;
    Some(
        g.iter()
            .enumerate()
            .flat_map(|(r, row)| row.iter().enumerate().map(move |(c, &cell)| tile_cost(glyph(cell), r, c)))
            .sum(),
    )
}

mod circuit;
pub use circuit::{repair, solve_loop};

fn shape_bits(c: char) -> Option<u8> {
    SHAPES.iter().find(|s| s.0 == c).map(|s| s.1)
}

fn shape_glyph(bits: u8) -> char {
    SHAPES.iter().find(|s| s.1 == bits).map_or('?', |s| s.0)
}
