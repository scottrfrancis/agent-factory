//! Shared solver library for the day 10 puzzle.
//!
//! The input is a list of rectangular maze regions separated by blank lines.
//! Each region holds robots (`@`) and shelters (`S`) on open cells; crystals
//! (`#`) are impassable. Robots move one cell per instruction and cannot share
//! a cell, so a region's cost is a minimum-cost assignment of robots to
//! distinct shelters, with BFS shortest-path distances as costs.

use std::collections::VecDeque;

/// Row and column of a cell.
pub type Pos = (usize, usize);

/// One parsed region of the input.
#[derive(Debug, Clone)]
pub struct Region {
    pub grid: Vec<Vec<char>>,
    pub robots: Vec<Pos>,
    pub shelters: Vec<Pos>,
}

/// Cost of a robot-shelter pair that is not connected by open cells.
const INF: i64 = 1 << 40;

/// Splits the input into regions on blank lines and parses each one.
///
/// Returns `None` when a region has rows of unequal length, uses a character
/// outside `#.@S`, or does not contain equally many robots and shelters.
pub fn parse_regions(text: &str) -> Option<Vec<Region>> {
    let mut regions = Vec::new();
    let mut lines: Vec<&str> = Vec::new();

    for line in text.lines() {
        if line.trim().is_empty() {
            if !lines.is_empty() {
                regions.push(parse_region(&lines)?);
                lines.clear();
            }
        } else {
            lines.push(line);
        }
    }
    if !lines.is_empty() {
        regions.push(parse_region(&lines)?);
    }
    Some(regions)
}

fn parse_region(lines: &[&str]) -> Option<Region> {
    let width = lines[0].len();
    let mut grid = Vec::with_capacity(lines.len());
    let mut robots = Vec::new();
    let mut shelters = Vec::new();

    for (row, line) in lines.iter().enumerate() {
        if line.len() != width {
            return None;
        }
        let mut cells = Vec::with_capacity(width);
        for (col, ch) in line.chars().enumerate() {
            match ch {
                '@' => robots.push((row, col)),
                'S' => shelters.push((row, col)),
                '#' | '.' => {}
                _ => return None,
            }
            cells.push(ch);
        }
        grid.push(cells);
    }

    if robots.len() != shelters.len() {
        return None;
    }
    Some(Region {
        grid,
        robots,
        shelters,
    })
}

/// Breadth-first distances from `start` over every open cell of `region`.
///
/// The result is a flat vector indexed by `row * cols + col`; unreachable
/// cells hold `-1`.
fn bfs_distances(region: &Region, start: Pos) -> Vec<i64> {
    let rows = region.grid.len();
    let cols = region.grid[0].len();
    let mut dist = vec![-1i64; rows * cols];
    let mut queue = VecDeque::new();

    let start_index = start.0 * cols + start.1;
    dist[start_index] = 0;
    queue.push_back(start_index);

    while let Some(index) = queue.pop_front() {
        let row = index / cols;
        let col = index % cols;
        let next_dist = dist[index] + 1;

        let mut visit = |neighbor: usize| {
            if dist[neighbor] == -1 && region.grid[neighbor / cols][neighbor % cols] != '#' {
                dist[neighbor] = next_dist;
                queue.push_back(neighbor);
            }
        };

        if row > 0 {
            visit(index - cols);
        }
        if row + 1 < rows {
            visit(index + cols);
        }
        if col > 0 {
            visit(index - 1);
        }
        if col + 1 < cols {
            visit(index + 1);
        }
    }
    dist
}

/// Minimum total cost of pairing every row of `cost` with a distinct column.
///
/// Rectangular Hungarian algorithm for `rows <= columns`; entries at or above
/// `INF` are treated as absent edges. Returns `None` when no finite perfect
/// assignment exists.
fn min_cost_assignment(cost: &[Vec<i64>]) -> Option<i64> {
    let n = cost.len();
    if n == 0 {
        return Some(0);
    }
    let m = cost[0].len();
    if n > m || cost.iter().any(|row| row.iter().all(|&c| c >= INF)) {
        return None;
    }

    let mut u = vec![0i64; n + 1];
    let mut v = vec![0i64; m + 1];
    let mut p = vec![0usize; m + 1];
    let mut way = vec![0usize; m + 1];

    for i in 1..=n {
        p[0] = i;
        let mut j0 = 0usize;
        let mut minv = vec![INF; m + 1];
        let mut used = vec![false; m + 1];

        loop {
            used[j0] = true;
            let i0 = p[j0];
            let mut delta = INF;
            let mut j1 = 0usize;

            for j in 1..=m {
                if used[j] {
                    continue;
                }
                let cur = cost[i0 - 1][j - 1] - u[i0] - v[j];
                if cur < minv[j] {
                    minv[j] = cur;
                    way[j] = j0;
                }
                if minv[j] < delta {
                    delta = minv[j];
                    j1 = j;
                }
            }

            if j1 == 0 {
                // No finite edge leaves the alternating tree: no finite
               // perfect assignment can be completed.
                return None;
            }

            for j in 0..=m {
                if used[j] {
                    u[p[j]] += delta;
                    v[j] -= delta;
                } else {
                    minv[j] -= delta;
                }
            }

            j0 = j1;
            if p[j0] == 0 {
                break;
            }
        }

        loop {
            let j1 = way[j0];
            p[j0] = p[j1];
            j0 = j1;
            if j0 == 0 {
                break;
            }
        }
    }

    let mut total = 0i64;
    for j in 1..=m {
        if p[j] != 0 {
            let c = cost[p[j] - 1][j - 1];
            if c >= INF {
                return None;
            }
            total += c;
        }
    }
    Some(total)
}

/// Minimum number of instructions needed to move every robot of one region
/// onto its own shelter, or `None` when no such assignment exists.
pub fn region_minimum_instructions(region: &Region) -> Option<u64> {
    let robot_count = region.robots.len();
    let shelter_count = region.shelters.len();
    if robot_count != shelter_count || region.grid.is_empty() || region.grid[0].is_empty() {
        return None;
    }
    if robot_count == 0 {
        return Some(0);
    }

    let cols = region.grid[0].len();
    let mut cost = vec![vec![INF; shelter_count]; robot_count];
    for (i, &robot) in region.robots.iter().enumerate() {
        let dist = bfs_distances(region, robot);
        for (j, &shelter) in region.shelters.iter().enumerate() {
            let distance = dist[shelter.0 * cols + shelter.1];
            if distance >= 0 {
                cost[i][j] = distance;
            }
        }
    }

    u64::try_from(min_cost_assignment(&cost)?).ok()
}

/// Product of the minimum instruction counts of every region in `text`.
pub fn product_of_region_minima(text: &str) -> Option<u64> {
    let regions = parse_regions(text)?;
    if regions.is_empty() {
        return None;
    }

    let mut product: u64 = 1;
    for region in &regions {
        product = product.checked_mul(region_minimum_instructions(region)?)?;
    }
    Some(product)
}
