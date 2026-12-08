use std::collections::HashMap;

/// An integer coordinate on the 2D map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Point {
    pub x: i64,
    pub y: i64,
}

/// One way of fixing a location's coordinates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Definition {
    /// `NAME is at x,y`
    At(Point),
    /// `NAME is dx,dy from OTHER`
    Offset { dx: i64, dy: i64, from: String },
    /// `NAME is between A and B`
    Midpoint(String, String),
}

/// A single parsed input line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instruction {
    pub name: String,
    pub definition: Definition,
}

/// A malformed input line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    /// 1-based number of the offending line.
    pub line_number: usize,
    /// The offending line, trimmed.
    pub line: String,
}

/// Parses the puzzle input, ignoring blank lines.
pub fn parse(input: &str) -> Result<Vec<Instruction>, ParseError> {
    let mut instructions = Vec::new();
    for (index, raw) in input.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        match parse_line(line) {
            Some(instruction) => instructions.push(instruction),
            None => {
                return Err(ParseError {
                    line_number: index + 1,
                    line: line.to_string(),
                })
            }
        }
    }
    Ok(instructions)
}

fn parse_line(line: &str) -> Option<Instruction> {
    let (name, rest) = line.split_once(" is ")?;
    if !is_name(name) {
        return None;
    }
    let definition = if let Some(coordinates) = rest.strip_prefix("at ") {
        let (x, y) = parse_pair(coordinates)?;
        Definition::At(Point { x, y })
    } else if let Some(endpoints) = rest.strip_prefix("between ") {
        let (a, b) = endpoints.split_once(" and ")?;
        if !is_name(a) || !is_name(b) {
            return None;
        }
        Definition::Midpoint(a.to_string(), b.to_string())
    } else {
        let (offset, from) = rest.split_once(" from ")?;
        let (dx, dy) = parse_pair(offset)?;
        if !is_name(from) {
            return None;
        }
        Definition::Offset {
            dx,
            dy,
            from: from.to_string(),
        }
    };
    Some(Instruction {
        name: name.to_string(),
        definition,
    })
}

fn parse_pair(text: &str) -> Option<(i64, i64)> {
    let (x, y) = text.split_once(',')?;
    Some((x.parse().ok()?, y.parse().ok()?))
}

fn is_name(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_uppercase())
}

/// Evaluates a definition once its referenced locations are known.
fn evaluate(definition: &Definition, known: &HashMap<String, Point>) -> Option<Point> {
    match definition {
        Definition::At(point) => Some(*point),
        Definition::Offset { dx, dy, from } => {
            let origin = known.get(from)?;
            Some(Point {
                x: origin.x + dx,
                y: origin.y + dy,
            })
        }
        Definition::Midpoint(a, b) => {
            let a = known.get(a)?;
            let b = known.get(b)?;
            if (a.x + b.x) % 2 != 0 || (a.y + b.y) % 2 != 0 {
                return None;
            }
            Some(Point {
                x: (a.x + b.x) / 2,
                y: (a.y + b.y) / 2,
            })
        }
    }
}

/// Resolves all locations reachable from the absolute anchors.
///
/// Locations mentioned only by unresolvable definitions stay absent from the
/// returned map.
pub fn resolve(instructions: &[Instruction]) -> HashMap<String, Point> {
    let mut known: HashMap<String, Point> = HashMap::new();
    for instruction in instructions {
        if let Definition::At(point) = instruction.definition {
            known.entry(instruction.name.clone()).or_insert(point);
        }
    }

    let mut changed = true;
    while changed {
        changed = false;
        for instruction in instructions {
            if known.contains_key(&instruction.name) {
                continue;
            }
            if let Some(point) = evaluate(&instruction.definition, &known) {
                known.insert(instruction.name.clone(), point);
                changed = true;
            }
        }
    }
    known
}

/// Returns the resolved coordinates of `SHOVEL`, if its chain resolves.
pub fn shovel(instructions: &[Instruction]) -> Option<Point> {
    resolve(instructions).get("SHOVEL").copied()
}

/// Parses the input and resolves `SHOVEL`.
///
/// Malformed input panics; use [`parse`] directly to handle that case.
pub fn solve(input: &str) -> Option<Point> {
    shovel(&parse(input).expect("puzzle input must be well-formed"))
}

/// A rational number in lowest terms with a positive denominator.
///
/// Arithmetic is exact and uses `i128` intermediates, so no intermediate value
/// can overflow; a result whose numerator or denominator does not fit in an
/// `i64` is reported as `None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Rational {
    num: i64,
    den: i64,
}

impl Rational {
    const ZERO: Rational = Rational { num: 0, den: 1 };
    const ONE: Rational = Rational { num: 1, den: 1 };

    fn new(num: i128, den: i128) -> Option<Rational> {
        if den == 0 {
            return None;
        }
        let (num, den) = if den < 0 { (-num, -den) } else { (num, den) };
        let divisor = gcd(num.unsigned_abs(), den.unsigned_abs());
        let divisor = i128::try_from(divisor).ok()?;
        let num = i64::try_from(num / divisor).ok()?;
        let den = i64::try_from(den / divisor).ok()?;
        Some(Rational { num, den })
    }

    fn integer(value: i64) -> Rational {
        Rational {
            num: value,
            den: 1,
        }
    }

    fn is_zero(self) -> bool {
        self.num == 0
    }

    fn negate(self) -> Rational {
        Rational {
            num: -self.num,
            den: self.den,
        }
    }

    fn add(self, other: Rational) -> Option<Rational> {
        let num = self.num as i128 * other.den as i128 + other.num as i128 * self.den as i128;
        let den = self.den as i128 * other.den as i128;
        Rational::new(num, den)
    }

    fn sub(self, other: Rational) -> Option<Rational> {
        self.add(other.negate())
    }

    fn mul(self, other: Rational) -> Option<Rational> {
        let num = self.num as i128 * other.num as i128;
        let den = self.den as i128 * other.den as i128;
        Rational::new(num, den)
    }

    fn div(self, other: Rational) -> Option<Rational> {
        let num = self.num as i128 * other.den as i128;
        let den = self.den as i128 * other.num as i128;
        Rational::new(num, den)
    }
}

fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        let remainder = a % b;
        a = b;
        b = remainder;
    }
    a
}

/// One linear equation over the coordinates of the named locations.
///
/// Coefficients are shared by the `x` and `y` coordinates; `rhs` holds the
/// constant term of each coordinate.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Equation {
    terms: Vec<(usize, i64)>,
    rhs: [i64; 2],
}

/// One row of the augmented matrix: a sparse coefficient list plus the `x` and
/// `y` constant columns.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Row {
    coef: Vec<(usize, Rational)>,
    rhs: [Rational; 2],
}

impl Row {
    fn empty() -> Row {
        Row {
            coef: Vec::new(),
            rhs: [Rational::ZERO, Rational::ZERO],
        }
    }

    fn coefficient(&self, variable: usize) -> Option<Rational> {
        self.coef
            .binary_search_by_key(&variable, |&(index, _)| index)
            .ok()
            .map(|position| self.coef[position].1)
    }

    /// Adds `value` to the coefficient of `variable`, dropping the entry when
    /// it cancels out.
    fn add(&mut self, variable: usize, value: Rational) -> Option<()> {
        match self
            .coef
            .binary_search_by_key(&variable, |&(index, _)| index)
        {
            Ok(position) => {
                let sum = self.coef[position].1.add(value)?;
                if sum.is_zero() {
                    self.coef.remove(position);
                } else {
                    self.coef[position].1 = sum;
                }
            }
            Err(position) => self.coef.insert(position, (variable, value)),
        }
        Some(())
    }

    fn scale(&mut self, factor: Rational) -> Option<()> {
        for entry in &mut self.coef {
            let scaled = entry.1.mul(factor)?;
            entry.1 = scaled;
        }
        for value in &mut self.rhs {
            let scaled = value.mul(factor)?;
            *value = scaled;
        }
        Some(())
    }

    /// Subtracts `factor` times `other` from this row.
    fn subtract_scaled(&mut self, other: &Row, factor: Rational) -> Option<()> {
        for &(variable, value) in &other.coef {
            let product = factor.mul(value)?;
            self.add(variable, product.negate())?;
        }
        for axis in 0..2 {
            let product = factor.mul(other.rhs[axis])?;
            self.rhs[axis] = self.rhs[axis].sub(product)?;
        }
        Some(())
    }
}

/// Assigns a dense index to every distinct location name.
#[derive(Debug, Default)]
struct Variables {
    names: Vec<String>,
    indices: HashMap<String, usize>,
}

impl Variables {
    fn index(&mut self, name: &str) -> usize {
        if let Some(&index) = self.indices.get(name) {
            return index;
        }
        let index = self.names.len();
        self.names.push(name.to_string());
        self.indices.insert(name.to_string(), index);
        index
    }

    fn get(&self, name: &str) -> Option<usize> {
        self.indices.get(name).copied()
    }

    fn len(&self) -> usize {
        self.names.len()
    }
}

fn add_term(terms: &mut Vec<(usize, i64)>, index: usize, coefficient: i64) {
    match terms.iter().position(|&(existing, _)| existing == index) {
        Some(position) => terms[position].1 += coefficient,
        None => terms.push((index, coefficient)),
    }
}

fn equation_for(instruction: &Instruction, variables: &mut Variables) -> Equation {
    let name = variables.index(&instruction.name);
    let mut terms = Vec::new();
    let rhs;
    match &instruction.definition {
        Definition::At(point) => {
            add_term(&mut terms, name, 1);
            rhs = [point.x, point.y];
        }
        Definition::Offset { dx, dy, from } => {
            let from = variables.index(from);
            add_term(&mut terms, name, 1);
            add_term(&mut terms, from, -1);
            rhs = [*dx, *dy];
        }
        Definition::Midpoint(a, b) => {
            let a = variables.index(a);
            let b = variables.index(b);
            add_term(&mut terms, name, 2);
            add_term(&mut terms, a, -1);
            add_term(&mut terms, b, -1);
            rhs = [0, 0];
        }
    }
    terms.sort_unstable();
    terms.retain(|&(_, coefficient)| coefficient != 0);
    Equation { terms, rhs }
}

/// Reduces the augmented matrix to reduced row echelon form.
///
/// Returns the reduced rows and the pivot column of each row: `pivots[p]` is
/// the pivot column of `rows[p]`.
fn reduce_to_rref(mut rows: Vec<Row>, variable_count: usize) -> Option<(Vec<Row>, Vec<usize>)> {
    let mut pivots = Vec::new();
    let mut pivot_row = 0;
    for column in 0..variable_count {
        if pivot_row == rows.len() {
            break;
        }
        let Some(selected) = (pivot_row..rows.len()).find(|&row| rows[row].coefficient(column).is_some()) else {
            continue;
        };
        rows.swap(pivot_row, selected);
        let pivot = rows[pivot_row].coefficient(column)?;
        if pivot != Rational::ONE {
            let inverse = Rational::ONE.div(pivot)?;
            rows[pivot_row].scale(inverse)?;
        }
        pivots.push(column);
        let pivot_row_source = rows[pivot_row].clone();
        for row in 0..rows.len() {
            if row == pivot_row {
                continue;
            }
            if let Some(factor) = rows[row].coefficient(column) {
                rows[row].subtract_scaled(&pivot_row_source, factor)?;
            }
        }
        pivot_row += 1;
    }
    Some((rows, pivots))
}

fn as_integer(value: Rational) -> Option<i64> {
    (value.den == 1).then_some(value.num)
}

/// Solves the whole system of instructions exactly and returns the coordinates
/// of `name` when the instructions determine them uniquely.
///
/// Returns `None` when the equations contradict one another, when `name` is
/// free or depends on a free variable, or when its unique value is not an
/// integer point.
pub fn locate(instructions: &[Instruction], name: &str) -> Option<Point> {
    let mut variables = Variables::default();
    let equations: Vec<Equation> = instructions
        .iter()
        .map(|instruction| equation_for(instruction, &mut variables))
        .collect();
    let target = variables.get(name)?;

    let mut rows = Vec::with_capacity(equations.len());
    for equation in &equations {
        let mut row = Row::empty();
        for &(variable, coefficient) in &equation.terms {
            row.add(variable, Rational::integer(coefficient))?;
        }
        row.rhs = [
            Rational::integer(equation.rhs[0]),
            Rational::integer(equation.rhs[1]),
        ];
        rows.push(row);
    }

    let (rows, pivots) = reduce_to_rref(rows, variables.len())?;
    if rows
        .iter()
        .any(|row| row.coef.is_empty() && row.rhs.iter().any(|value| !value.is_zero()))
    {
        return None;
    }

    let position = pivots.iter().position(|&column| column == target)?;
    let row = &rows[position];
    if row.coef.len() != 1 {
        return None;
    }
    Some(Point {
        x: as_integer(row.rhs[0])?,
        y: as_integer(row.rhs[1])?,
    })
}

/// Returns the coordinates of the location named `X`, if the instructions
/// determine them uniquely.
pub fn x_location(instructions: &[Instruction]) -> Option<Point> {
    locate(instructions, "X")
}

/// Parses the input and locates `X`.
///
/// Malformed input panics; use [`parse`] and [`locate`] to handle that case.
pub fn solve_part2(input: &str) -> Option<Point> {
    x_location(&parse(input).expect("puzzle input must be well-formed"))
}

