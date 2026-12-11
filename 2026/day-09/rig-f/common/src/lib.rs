use std::collections::VecDeque;

pub struct Solution {
    pub repaired: Vec<String>,
    pub total: u64,
}

#[derive(Debug)]
pub enum Error {
    Parse(String),
    Contradiction,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Parse(message) => write!(f, "parse error: {message}"),
            Error::Contradiction => write!(f, "the board has no consistent completion"),
        }
    }
}

impl std::error::Error for Error {}

const NORTH: u8 = 1;
const EAST: u8 = 2;
const SOUTH: u8 = 4;
const WEST: u8 = 8;

struct Shape {
    mask: u8,
    base: u64,
    glyph: char,
}

const SHAPES: [Shape; 6] = [
    Shape { mask: NORTH | SOUTH, base: 2, glyph: '|' },
    Shape { mask: EAST | WEST, base: 3, glyph: '-' },
    Shape { mask: SOUTH | EAST, base: 5, glyph: 'F' },
    Shape { mask: SOUTH | WEST, base: 7, glyph: '7' },
    Shape { mask: NORTH | EAST, base: 11, glyph: 'L' },
    Shape { mask: NORTH | WEST, base: 13, glyph: 'J' },
];

struct Direction {
    bit: u8,
    row_offset: i32,
    col_offset: i32,
    opposite: u8,
}

const DIRECTIONS: [Direction; 4] = [
    Direction { bit: NORTH, row_offset: -1, col_offset: 0, opposite: SOUTH },
    Direction { bit: EAST, row_offset: 0, col_offset: 1, opposite: WEST },
    Direction { bit: SOUTH, row_offset: 1, col_offset: 0, opposite: NORTH },
    Direction { bit: WEST, row_offset: 0, col_offset: -1, opposite: EAST },
];

const ROCK: u8 = 0xFF;
const ALL_SHAPES: u8 = 0x3F;

/// Solve one board given as text. Damaged cells that are forced to a single
/// shape are repaired; cells that stay ambiguous contribute nothing.
pub fn solve(input: &str) -> Result<Solution, Error> {
    let (rows, cols, mut candidates) = parse(input)?;
    propagate(rows, cols, &mut candidates)?;

    Ok(render_solution(rows, cols, &candidates))
}

/// Fully repair a board so that every trace belongs to one closed cycle.
pub fn solve_part2(input: &str) -> Result<Solution, Error> {
    let (rows, cols, mut candidates) = parse(input)?;
    propagate(rows, cols, &mut candidates)?;
    let candidates = search(rows, cols, &candidates)?;

    Ok(render_solution(rows, cols, &candidates))
}

fn render_solution(rows: usize, cols: usize, candidates: &[u8]) -> Solution {
    let mut total: u64 = 0;
    let mut repaired = Vec::with_capacity(rows);
    for row in 0..rows {
        let mut line = String::with_capacity(cols);
        for col in 0..cols {
            let mask = candidates[row * cols + col];
            if mask == ROCK {
                line.push('#');
            } else if mask.count_ones() == 1 {
                let shape = &SHAPES[mask.trailing_zeros() as usize];
                line.push(shape.glyph);
                total += shape.base * (1 + row as u64 + 1000 * col as u64);
            } else {
                line.push('.');
            }
        }
        repaired.push(line);
    }

    Solution { repaired, total }
}

fn parse(input: &str) -> Result<(usize, usize, Vec<u8>), Error> {
    let mut lines = input.lines();
    let first = lines
        .next()
        .ok_or_else(|| Error::Parse("empty board".to_string()))?;
    let cols = first.chars().count();
    if cols == 0 {
        return Err(Error::Parse("empty board".to_string()));
    }

    let mut rows = 1;
    let mut candidates = Vec::new();
    push_line(first, cols, &mut candidates)?;
    for line in lines {
        rows += 1;
        push_line(line, cols, &mut candidates)?;
    }

    Ok((rows, cols, candidates))
}

fn push_line(line: &str, cols: usize, candidates: &mut Vec<u8>) -> Result<(), Error> {
    let mut seen = 0;
    for glyph in line.chars() {
        seen += 1;
        let mask = match glyph {
            '#' => ROCK,
            '.' => ALL_SHAPES,
            '|' => 1 << 0,
            '-' => 1 << 1,
            'F' => 1 << 2,
            '7' => 1 << 3,
            'L' => 1 << 4,
            'J' => 1 << 5,
            other => return Err(Error::Parse(format!("invalid glyph {other:?}"))),
        };
        candidates.push(mask);
    }
    if seen != cols {
        return Err(Error::Parse("ragged board".to_string()));
    }
    Ok(())
}

fn propagate(rows: usize, cols: usize, candidates: &mut [u8]) -> Result<(), Error> {
    let cell_count = rows * cols;
    let mut queue: VecDeque<usize> = VecDeque::new();
    let mut queued = vec![false; cell_count];
    for index in 0..cell_count {
        if candidates[index] != ROCK {
            queue.push_back(index);
            queued[index] = true;
        }
    }

    while let Some(index) = queue.pop_front() {
        queued[index] = false;
        if candidates[index] == ROCK {
            continue;
        }
        let row = (index / cols) as i32;
        let col = (index % cols) as i32;

        let mut required = 0u8;
        let mut forbidden = 0u8;
        for direction in DIRECTIONS.iter() {
            let neighbour_row = row + direction.row_offset;
            let neighbour_col = col + direction.col_offset;
            if neighbour_row < 0
                || neighbour_col < 0
                || neighbour_row >= rows as i32
                || neighbour_col >= cols as i32
            {
                forbidden |= direction.bit;
                continue;
            }
            let neighbour_index = neighbour_row as usize * cols + neighbour_col as usize;
            let neighbour = candidates[neighbour_index];
            if neighbour == ROCK {
                forbidden |= direction.bit;
                continue;
            }
            if neighbour == 0 {
                return Err(Error::Contradiction);
            }

            let mut union = 0u8;
            let mut intersection = 0x0Fu8;
            let mut bits = neighbour;
            while bits != 0 {
                let shape_index = bits.trailing_zeros() as usize;
                bits &= bits - 1;
                let mask = SHAPES[shape_index].mask;
                union |= mask;
                intersection &= mask;
            }
            if union & direction.opposite == 0 {
                forbidden |= direction.bit;
            } else if intersection & direction.opposite != 0 {
                required |= direction.bit;
            }
        }

        let old = candidates[index];
        let mut new_mask = 0u8;
        let mut bits = old;
        while bits != 0 {
            let shape_index = bits.trailing_zeros() as usize;
            bits &= bits - 1;
            let mask = SHAPES[shape_index].mask;
            if mask & required == required && mask & forbidden == 0 {
                new_mask |= 1 << shape_index;
            }
        }
        if new_mask == 0 {
            return Err(Error::Contradiction);
        }
        if new_mask != old {
            candidates[index] = new_mask;
            for direction in DIRECTIONS.iter() {
                let neighbour_row = row + direction.row_offset;
                let neighbour_col = col + direction.col_offset;
                if neighbour_row < 0
                    || neighbour_col < 0
                    || neighbour_row >= rows as i32
                    || neighbour_col >= cols as i32
                {
                    continue;
                }
                let neighbour_index = neighbour_row as usize * cols + neighbour_col as usize;
                if candidates[neighbour_index] != ROCK && !queued[neighbour_index] {
                    queue.push_back(neighbour_index);
                    queued[neighbour_index] = true;
                }
            }
        }
    }

    Ok(())
}

struct Connections {
    union: u8,
    intersection: u8,
}

fn shape_mask(candidate: u8) -> u8 {
    SHAPES[candidate.trailing_zeros() as usize].mask
}

fn possible_edge(
    first_connections: &Connections,
    second_connections: &Connections,
    direction: &Direction,
) -> bool {
    first_connections.union & direction.bit != 0
        && second_connections.union & direction.opposite != 0
}

fn definite_edge(
    first: u8,
    second: u8,
    first_connections: &Connections,
    second_connections: &Connections,
    direction: &Direction,
) -> bool {
    (first.count_ones() == 1
        && shape_mask(first) & direction.bit != 0
        && second_connections.intersection & direction.opposite != 0)
        || (second.count_ones() == 1
            && shape_mask(second) & direction.opposite != 0
            && first_connections.intersection & direction.bit != 0)
}

fn passes_cycle_pruning(
    rows: usize,
    cols: usize,
    candidates: &[u8],
) -> bool {
    let cell_count = rows * cols;
    let mut connections = Vec::with_capacity(cell_count);
    for &candidate in candidates {
        if candidate == ROCK {
            connections.push(Connections { union: 0, intersection: 0 });
            continue;
        }
        let mut union = 0;
        let mut intersection = 0x0F;
        let mut bits = candidate;
        while bits != 0 {
            let mask = shape_mask(bits);
            union |= mask;
            intersection &= mask;
            bits &= bits - 1;
        }
        connections.push(Connections { union, intersection });
    }

    let mut visited = vec![false; cell_count];
    let mut queue = VecDeque::new();
    let passable_count = candidates.iter().filter(|&&candidate| candidate != ROCK).count();
    if let Some(start) = candidates.iter().position(|&candidate| candidate != ROCK) {
        visited[start] = true;
        queue.push_back(start);
        let mut visited_count = 1;
        while let Some(index) = queue.pop_front() {
            let row = (index / cols) as i32;
            let col = (index % cols) as i32;
            for direction in DIRECTIONS.iter() {
                let neighbour = neighbour_index(row, col, rows, cols, direction);
                let Some(neighbour) = neighbour else {
                    continue;
                };
                if candidates[neighbour] == ROCK
                    || visited[neighbour]
                    || !possible_edge(
                        &connections[index],
                        &connections[neighbour],
                        direction,
                    )
                {
                    continue;
                }
                visited[neighbour] = true;
                visited_count += 1;
                queue.push_back(neighbour);
            }
        }
        if visited_count != passable_count {
            return false;
        }
    }

    let component = usize::MAX;
    let mut components = vec![component; cell_count];
    for start in 0..cell_count {
        if candidates[start] == ROCK || components[start] != component {
            continue;
        }
        let component_id = start;
        components[start] = component_id;
        queue.clear();
        queue.push_back(start);
        let mut members = Vec::new();
        while let Some(index) = queue.pop_front() {
            members.push(index);
            let row = (index / cols) as i32;
            let col = (index % cols) as i32;
            for direction in DIRECTIONS.iter() {
                let Some(neighbour) = neighbour_index(row, col, rows, cols, direction) else {
                    continue;
                };
                if candidates[neighbour] == ROCK
                    || components[neighbour] != component
                    || !definite_edge(
                        candidates[index],
                        candidates[neighbour],
                        &connections[index],
                        &connections[neighbour],
                        direction,
                    )
                {
                    continue;
                }
                components[neighbour] = component_id;
                queue.push_back(neighbour);
            }
        }

        let mut exits = 0;
        for &index in &members {
            let row = (index / cols) as i32;
            let col = (index % cols) as i32;
            for direction in DIRECTIONS.iter() {
                let Some(neighbour) = neighbour_index(row, col, rows, cols, direction) else {
                    continue;
                };
                if candidates[neighbour] != ROCK
                    && components[neighbour] != component_id
                    && possible_edge(
                        &connections[index],
                        &connections[neighbour],
                        direction,
                    )
                {
                    exits += 1;
                }
            }
        }
        if exits < 2 && members.len() != passable_count {
            return false;
        }
    }

    true
}

fn neighbour_index(
    row: i32,
    col: i32,
    rows: usize,
    cols: usize,
    direction: &Direction,
) -> Option<usize> {
    let neighbour_row = row + direction.row_offset;
    let neighbour_col = col + direction.col_offset;
    if neighbour_row < 0
        || neighbour_col < 0
        || neighbour_row >= rows as i32
        || neighbour_col >= cols as i32
    {
        return None;
    }
    Some(neighbour_row as usize * cols + neighbour_col as usize)
}

fn search(rows: usize, cols: usize, candidates: &[u8]) -> Result<Vec<u8>, Error> {
    if !passes_cycle_pruning(rows, cols, candidates) {
        return Err(Error::Contradiction);
    }

    let mut selected: Option<usize> = None;
    for (index, &candidate) in candidates.iter().enumerate() {
        if candidate == ROCK || candidate.count_ones() == 1 {
            continue;
        }
        let better = match selected {
            None => true,
            Some(selected_index) => {
                let selected_count = candidates[selected_index].count_ones();
                candidate.count_ones() < selected_count
                    || (candidate.count_ones() == selected_count
                        && resolved_neighbours(index, rows, cols, candidates)
                            > resolved_neighbours(selected_index, rows, cols, candidates))
            }
        };
        if better {
            selected = Some(index);
        }
    }
    let Some(selected) = selected else {
        return Ok(candidates.to_vec());
    };

    let mut bits = candidates[selected];
    while bits != 0 {
        let shape_index = bits.trailing_zeros() as usize;
        bits &= bits - 1;
        let mut branch = candidates.to_vec();
        branch[selected] = 1 << shape_index;
        if propagate(rows, cols, &mut branch).is_err() {
            continue;
        }
        if let Ok(solution) = search(rows, cols, &branch) {
            return Ok(solution);
        }
    }

    Err(Error::Contradiction)
}

fn resolved_neighbours(index: usize, rows: usize, cols: usize, candidates: &[u8]) -> usize {
    let row = (index / cols) as i32;
    let col = (index % cols) as i32;
    let mut count = 0;
    for direction in DIRECTIONS.iter() {
        if let Some(neighbour) = neighbour_index(row, col, rows, cols, direction) {
            if candidates[neighbour].count_ones() == 1 {
                count += 1;
            }
        }
    }
    count
}

