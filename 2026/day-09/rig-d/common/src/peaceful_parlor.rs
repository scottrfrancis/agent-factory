//! Day 9: a mainboard whose traces are partly lost.
//!
//! Every cell is either an obstruction or a trace with exactly two exits, and
//! two neighbouring traces may only be joined if both point at each other. That
//! is a binary constraint per pair of adjacent cells, so the shapes of the lost
//! traces fall out of arc consistency: repeatedly drop the shapes of a cell that
//! no neighbouring cell could answer, until nothing more can be dropped.
//! Whatever is pinned down at that point is the partially repaired board, and
//! the answer is its total print time.
//!
//! Part 2 adds that all the traces have to form one closed circuit, which turns
//! the rest into a Hamiltonian cycle over the cells that are not obstructions;
//! [`crate::circuit`] solves that and [`Board::full_circuit`] prices the result.

use std::fmt;

pub use crate::circuit::NoCircuit;

/// One of the four edge-adjacent directions.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Direction {
    North,
    East,
    South,
    West,
}

impl Direction {
    pub const ALL: [Direction; 4] = [
        Direction::North,
        Direction::East,
        Direction::South,
        Direction::West,
    ];

    /// The bit this direction occupies in an exit mask.
    pub fn bit(self) -> u8 {
        match self {
            Direction::North => 1,
            Direction::East => 2,
            Direction::South => 4,
            Direction::West => 8,
        }
    }

    /// The direction pointing back from a neighbour to this cell.
    pub fn opposite(self) -> Direction {
        match self {
            Direction::North => Direction::South,
            Direction::East => Direction::West,
            Direction::South => Direction::North,
            Direction::West => Direction::East,
        }
    }

    /// `(row, column)` step taken when moving one cell in this direction.
    pub fn step(self) -> (i64, i64) {
        match self {
            Direction::North => (-1, 0),
            Direction::East => (0, 1),
            Direction::South => (1, 0),
            Direction::West => (0, -1),
        }
    }
}

/// A trace tile: the six possible arrangements of exactly two exits.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Shape {
    NorthSouth,
    EastWest,
    SouthEast,
    SouthWest,
    NorthEast,
    NorthWest,
}

impl Shape {
    /// Fixed order; the domain bitmasks during propagation are indices into it.
    pub const ALL: [Shape; 6] = [
        Shape::NorthSouth,
        Shape::EastWest,
        Shape::SouthEast,
        Shape::SouthWest,
        Shape::NorthEast,
        Shape::NorthWest,
    ];

    /// The bit of this shape in a domain mask.
    pub fn bit(self) -> u8 {
        1 << self.index()
    }

    /// This shape's position in [`Shape::ALL`].
    fn index(self) -> usize {
        Shape::ALL
            .iter()
            .position(|other| *other == self)
            .expect("every shape is in ALL")
    }

    pub fn char(self) -> char {
        match self {
            Shape::NorthSouth => '|',
            Shape::EastWest => '-',
            Shape::SouthEast => 'F',
            Shape::SouthWest => '7',
            Shape::NorthEast => 'L',
            Shape::NorthWest => 'J',
        }
    }

    pub fn from_char(c: char) -> Option<Shape> {
        Shape::ALL.into_iter().find(|shape| shape.char() == c)
    }

    /// Bitmask of the directions this shape connects to.
    pub fn exits(self) -> u8 {
        use Direction::{East, North, South, West};
        let mut mask = 0;
        for direction in [North, East, South, West] {
            let connects = match (self, direction) {
                (Shape::NorthSouth, North | South)
                | (Shape::EastWest, East | West)
                | (Shape::SouthEast, South | East)
                | (Shape::SouthWest, South | West)
                | (Shape::NorthEast, North | East)
                | (Shape::NorthWest, North | West) => true,
                _ => false,
            };
            if connects {
                mask |= direction.bit();
            }
        }
        mask
    }

    pub fn exits_through(self, direction: Direction) -> bool {
        self.exits() & direction.bit() != 0
    }

    /// Base print cost, before the position factor.
    pub fn base_cost(self) -> u64 {
        match self {
            Shape::NorthSouth => 2,
            Shape::EastWest => 3,
            Shape::SouthEast => 5,
            Shape::SouthWest => 7,
            Shape::NorthEast => 11,
            Shape::NorthWest => 13,
        }
    }

    /// Whether some shape still in this domain mask exits in `direction`.
    pub fn mask_exits(mask: u8, direction: Direction) -> bool {
        Shape::ALL
            .into_iter()
            .any(|shape| mask & shape.bit() != 0 && shape.exits_through(direction))
    }

    /// Whether some shape still in this domain mask does not exit in `direction`.
    pub fn mask_holds(mask: u8, direction: Direction) -> bool {
        Shape::ALL
            .into_iter()
            .any(|shape| mask & shape.bit() != 0 && !shape.exits_through(direction))
    }
}

/// A cell of the mainboard.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Tile {
    /// Nothing passes through here.
    Blocked,
    /// A trace of unknown shape: it must become one of the six shapes.
    Damaged,
    /// A trace whose shape is given.
    Known(Shape),
}

/// Why an input could not be read as a mainboard.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum ParseError {
    /// No rows at all.
    Empty,
    /// A row of a different width than the first row.
    Ragged { row: usize, width: usize },
    /// A character that is not one of the eight tile characters.
    UnexpectedChar { row: usize, col: usize, ch: char },
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::Empty => write!(f, "no rows in the input"),
            ParseError::Ragged { row, width } => {
                write!(f, "row {row} is {width} characters wide, unlike the first row")
            }
            ParseError::UnexpectedChar { row, col, ch } => {
                write!(f, "character {ch:?} at row {row}, column {col} is not a tile")
            }
        }
    }
}

impl std::error::Error for ParseError {}

/// A parsed mainboard.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Board {
    rows: Vec<Vec<Tile>>,
}

/// A board whose tiles cannot all satisfy the neighbour constraint at once.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct Contradiction;

impl fmt::Display for Contradiction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "no consistent set of trace shapes exists")
    }
}

impl std::error::Error for Contradiction {}

/// Every shape is still possible.
const FULL_DOMAIN: u8 = 0b0011_1111;

impl Board {
    pub fn height(&self) -> usize {
        self.rows.len()
    }

    pub fn width(&self) -> usize {
        self.rows.first().map_or(0, Vec::len)
    }

    pub fn tile(&self, row: usize, col: usize) -> Tile {
        self.rows[row][col]
    }

    /// Part 2: fill in every remaining trace so that all the traces on the board form
    /// one closed circuit.
    ///
    /// Since a damaged cell has to become some trace, that circuit runs through every
    /// cell that is not an obstruction — a Hamiltonian cycle over those cells which
    /// agrees with the tiles the input already gave. Propagation alone does not always
    /// pin down which one, so [`crate::circuit`] searches for it behind the propagated
    /// domains.
    pub fn full_circuit(&self) -> Result<Repair, NoCircuit> {
        let shapes = crate::circuit::complete(&self.rows)?;
        let tiles = shapes
            .into_iter()
            .map(|line| {
                line.into_iter()
                    .map(|shape| match shape {
                        Some(shape) => Tile::Known(shape),
                        None => Tile::Blocked,
                    })
                    .collect()
            })
            .collect();
        Ok(Repair { tiles })
    }

    /// How many distinct circuits this board allows, counting at most `limit` of them.
    /// The machine needs one circuit, so a board with several is not really determined;
    /// this says whether the search found the only completion or merely a completion.
    pub fn count_circuits(&self, limit: usize) -> usize {
        crate::circuit::count_circuits(&self.rows, limit)
    }

    /// Propagate the neighbour constraint to a fixpoint.
    ///
    /// Each cell keeps a mask of the shapes it could still be; a shape is dropped
    /// as soon as some direction has no answer from the neighbour standing there.
    /// Sweeping repeats until a sweep drops nothing, which is arc consistency:
    /// every remaining shape has a neighbour-consistent continuation in each of
    /// its four directions.
    pub fn repair(&self) -> Result<Repair, Contradiction> {
        let (height, width) = (self.height(), self.width());
        let mut domains = vec![vec![0u8; width]; height];
        for (row, tiles) in self.rows.iter().enumerate() {
            for (col, tile) in tiles.iter().enumerate() {
                domains[row][col] = match tile {
                    // Unused for obstructions: those are recognised by tile kind,
                    // so a mask of zero only ever means "nothing fits any more".
                    Tile::Blocked => 0,
                    Tile::Damaged => FULL_DOMAIN,
                    Tile::Known(shape) => shape.bit(),
                };
            }
        }

        let mut changed = true;
        while changed {
            changed = false;
            for row in 0..height {
                for col in 0..width {
                    if self.tile(row, col) == Tile::Blocked || domains[row][col].count_ones() <= 1
                    {
                        continue;
                    }
                    let mut kept = 0;
                    for shape in Shape::ALL {
                        let bit = shape.bit();
                        if domains[row][col] & bit != 0 && self.shape_fits(&domains, row, col, shape)
                        {
                            kept |= bit;
                        }
                    }
                    if kept == 0 {
                        return Err(Contradiction);
                    }
                    if kept != domains[row][col] {
                        domains[row][col] = kept;
                        changed = true;
                    }
                }
            }
        }

        let mut tiles = vec![vec![Tile::Damaged; width]; height];
        for (row, cells) in tiles.iter_mut().enumerate() {
            for (col, tile) in cells.iter_mut().enumerate() {
                *tile = match self.tile(row, col) {
                    Tile::Blocked => Tile::Blocked,
                    _ => match single_shape(domains[row][col]) {
                        Some(shape) => Tile::Known(shape),
                        None => Tile::Damaged,
                    },
                };
            }
        }
        Ok(Repair { tiles })
    }

    /// Whether `shape` at `row`, `col` has an answer available in every
    /// direction, given the neighbours' current domains.
    fn shape_fits(&self, domains: &[Vec<u8>], row: usize, col: usize, shape: Shape) -> bool {
        for direction in Direction::ALL {
            let wants_exit = shape.exits_through(direction);
            let neighbour = self.neighbour_domain(domains, row, col, direction);
            let Some(domain) = neighbour else {
                // The board edge and an obstruction never connect back.
                if wants_exit {
                    return false;
                }
                continue;
            };
            let back = direction.opposite();
            let answered = if wants_exit {
                Shape::mask_exits(domain, back)
            } else {
                Shape::mask_holds(domain, back)
            };
            if !answered {
                return false;
            }
        }
        true
    }

    /// The domain of the cell in `direction`, or `None` where nothing can ever
    /// connect: outside the board, or an obstruction.
    fn neighbour_domain(&self, domains: &[Vec<u8>], row: usize, col: usize, direction: Direction) -> Option<u8> {
        let (down, right) = direction.step();
        let neighbour = (row as i64 + down, col as i64 + right);
        if neighbour.0 < 0
            || neighbour.1 < 0
            || neighbour.0 >= self.height() as i64
            || neighbour.1 >= self.width() as i64
        {
            return None;
        }
        let (row, col) = (neighbour.0 as usize, neighbour.1 as usize);
        match self.tile(row, col) {
            Tile::Blocked => None,
            _ => Some(domains[row][col]),
        }
    }
}

/// The one shape a domain mask has narrowed down to, if any.
fn single_shape(domain: u8) -> Option<Shape> {
    if domain.count_ones() == 1 {
        Shape::ALL.into_iter().find(|shape| shape.bit() == domain)
    } else {
        None
    }
}

/// The result of propagation: every tile that is known, and the ones that are
/// not.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Repair {
    tiles: Vec<Vec<Tile>>,
}

impl Repair {
    pub fn height(&self) -> usize {
        self.tiles.len()
    }

    pub fn width(&self) -> usize {
        self.tiles.first().map_or(0, Vec::len)
    }

    pub fn tile(&self, row: usize, col: usize) -> Tile {
        self.tiles[row][col]
    }

    /// The deduced shape of a cell, or `None` for an obstruction and for cells
    /// propagation could not pin down.
    pub fn shape(&self, row: usize, col: usize) -> Option<Shape> {
        match self.tile(row, col) {
            Tile::Known(shape) => Some(shape),
            _ => None,
        }
    }

    /// Cells that propagation could not pin down.
    pub fn ambiguous_count(&self) -> usize {
        self.tiles
            .iter()
            .flatten()
            .filter(|tile| **tile == Tile::Damaged)
            .count()
    }

    /// Whether these traces form exactly one closed circuit that runs through every cell
    /// which is not an obstruction: an exit for an answer and an answer for an exit at
    /// every step, and a walk around it that visits every trace before it comes home.
    pub fn is_single_circuit(&self) -> bool {
        let (height, width) = (self.height(), self.width());
        let neighbour = |row: usize, col: usize, direction: Direction| -> Option<(usize, usize)> {
            let (down, right) = direction.step();
            let (row, col) = (row as i64 + down, col as i64 + right);
            if row < 0 || col < 0 || row >= height as i64 || col >= width as i64 {
                return None;
            }
            Some((row as usize, col as usize))
        };
        let shape_at = |row: usize, col: usize| -> Option<Shape> {
            match self.tile(row, col) {
                Tile::Known(shape) => Some(shape),
                _ => None,
            }
        };

        let mut on_circuit = 0;
        for row in 0..height {
            for col in 0..width {
                match self.tile(row, col) {
                    Tile::Damaged => return false, // not a repaired board at all
                    Tile::Blocked => {}
                    Tile::Known(shape) => {
                        on_circuit += 1;
                        for direction in Direction::ALL {
                            let answered = neighbour(row, col, direction)
                                .and_then(|(row, col)| shape_at(row, col))
                                .is_some_and(|other| other.exits_through(direction.opposite()));
                            if shape.exits_through(direction) != answered {
                                return false; // joined where a neighbour is not, or vice versa
                            }
                        }
                    }
                }
            }
        }
        if on_circuit < 4 {
            return false;
        }

        let Some(start) = (0..height)
            .flat_map(|row| (0..width).map(move |col| (row, col)))
            .find(|&(row, col)| shape_at(row, col).is_some())
        else {
            return false;
        };
        let mut walked = vec![false; height * width];
        let mut marked = 0;
        let mut previous: Option<(usize, usize)> = None;
        let mut at = start;
        loop {
            if walked[at.0 * width + at.1] {
                // Coming back is only allowed once, onto the start, and only after every
                // other trace has been walked: anything else is two circuits or a loop
                // that left traces out.
                return at == start && marked == on_circuit;
            }
            walked[at.0 * width + at.1] = true;
            marked += 1;
            let Some(shape) = shape_at(at.0, at.1) else {
                return false;
            };
            let mut next: Option<(usize, usize)> = None;
            for direction in Direction::ALL {
                if !shape.exits_through(direction) {
                    continue;
                }
                let Some(there) = neighbour(at.0, at.1, direction) else {
                    return false; // an exit off the board
                };
                if Some(there) != previous {
                    next = Some(there);
                }
            }
            // Both exits led back: nowhere left to go.
            let Some(there) = next else {
                return false;
            };
            previous = Some(at);
            at = there;
        }
    }

    /// The partially repaired board as text, `.` where the shape is unknown.
    pub fn render(&self) -> String {
        self.tiles
            .iter()
            .map(|row| {
                row.iter()
                    .map(|tile| match tile {
                        Tile::Blocked => '#',
                        Tile::Damaged => '.',
                        Tile::Known(shape) => shape.char(),
                    })
                    .collect::<String>()
            })
            .collect::<Vec<String>>()
            .join("\n")
    }

    /// Total print time of the known traces only: obstructions and unknown cells
    /// cost nothing.
    pub fn print_time(&self) -> u64 {
        let mut total = 0;
        for (row, cells) in self.tiles.iter().enumerate() {
            for (col, tile) in cells.iter().enumerate() {
                if let Tile::Known(shape) = *tile {
                    total += cell_time(shape, row, col);
                }
            }
        }
        total
    }
}

/// Parse a mainboard; empty, ragged or unknown-character input is an error.
/// Trailing blank lines are ignored.
pub fn parse(input: &str) -> Result<Board, ParseError> {
    let mut lines: Vec<&str> = input.lines().collect();
    while lines.last().is_some_and(|line| line.is_empty()) {
        lines.pop();
    }
    let width = match lines.first() {
        Some(first) => first.chars().count(),
        None => return Err(ParseError::Empty),
    };
    let mut rows = Vec::with_capacity(lines.len());
    for (row, line) in lines.iter().enumerate() {
        let cells: Vec<char> = line.chars().collect();
        if cells.len() != width {
            return Err(ParseError::Ragged { row, width: cells.len() });
        }
        let mut tiles = Vec::with_capacity(width);
        for (col, &ch) in cells.iter().enumerate() {
            tiles.push(match ch {
                '#' => Tile::Blocked,
                '.' => Tile::Damaged,
                other => match Shape::from_char(other) {
                    Some(shape) => Tile::Known(shape),
                    None => return Err(ParseError::UnexpectedChar { row, col, ch: other }),
                },
            });
        }
        rows.push(tiles);
    }
    Ok(Board { rows })
}

/// The print-time multiplier of a cell: one plus its row plus a thousand per
/// column.
pub fn position_factor(row: usize, col: usize) -> u64 {
    1 + row as u64 + 1_000 * col as u64
}

/// The print time of a single known trace.
pub fn cell_time(shape: Shape, row: usize, col: usize) -> u64 {
    shape.base_cost() * position_factor(row, col)
}
