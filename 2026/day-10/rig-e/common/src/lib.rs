//! Shared solution library for Advent of Code 2026, day 10, part 1.
//!
//! One text file holds several maze regions separated by blank lines. In each
//! region every robot (`@`) must reach its own shelter (`S`); a single-step move
//! costs one instruction. The answer is the product, over all regions, of the
//! minimum total instructions.
//!
//! Per region the minimum factors into (1) shortest grid distances from every
//! robot to every shelter (one BFS per robot over the passable cells, the
//! collision-free sum of route lengths being achievable by driving robots one at
//! a time) and (2) a minimum-cost robot-to-shelter assignment, solved with the
//! Hungarian algorithm.

use std::collections::VecDeque;

/// Sentinel cost for "this shelter is unreachable from this robot".
const INF: i64 = 1 << 60;

/// One parsed maze region.
pub struct Region {
    pub width: usize,
    pub height: usize,
    /// Row-major cells; each byte is one of `#` (wall), `.` (path), `@` (robot), `S` (shelter).
    pub cells: Vec<u8>,
    /// Row-major cell indices of robot starts, in row order.
    pub robots: Vec<usize>,
    /// Row-major cell indices of shelters, in row order.
    pub shelters: Vec<usize>,
}

/// Split the input into regions on blank-line boundaries and parse each block.
///
/// Blank lines (including runs of them and leading/trailing ones) only separate
/// blocks. Every block must be rectangular, contain at least one robot and at
/// least one shelter, and consist of `#`, `.`, `@`, `S` cells only.
pub fn parse_regions(input: &str) -> Result<Vec<Region>, String> {
    let mut regions = Vec::new();
    let mut rows: Vec<&str> = Vec::new();

    let mut flush = |rows: &mut Vec<&str>| -> Result<(), String> {
        if rows.is_empty() {
            return Ok(());
        }
        let width = rows[0].len();
        if rows.iter().any(|r| r.len() != width) {
            return Err("ragged region: rows of a maze differ in length".to_string());
        }
        let mut cells = Vec::with_capacity(width * rows.len());
        let mut robots = Vec::new();
        let mut shelters = Vec::new();
        for row in rows.iter() {
            for &b in row.as_bytes() {
                match b {
                    b'#' | b'.' | b'@' | b'S' => {}
                    other => return Err(format!("cell character '{}' is not one of # . @ S", other as char)),
                }
                let idx = cells.len();
                if b == b'@' {
                    robots.push(idx);
                } else if b == b'S' {
                    shelters.push(idx);
                }
                cells.push(b);
            }
        }
        if robots.is_empty() {
            return Err("region has no robots".to_string());
        }
        if shelters.is_empty() {
            return Err("region has no shelters".to_string());
        }
        regions.push(Region {
            width,
            height: rows.len(),
            cells,
            robots,
            shelters,
        });
        rows.clear();
        Ok(())
    };

    for line in input.lines() {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() {
            flush(&mut rows)?;
        } else {
            rows.push(line);
        }
    }
    flush(&mut rows)?;
    Ok(regions)
}

/// Shortest distances from `start` to every cell, over passable (non-`#`) cells;
/// unreachable cells keep the sentinel `u32::MAX`.
fn bfs(region: &Region, start: usize) -> Vec<u32> {
    let w = region.width;
    let total = region.cells.len();
    let mut dist = vec![u32::MAX; total];
    let mut queue = VecDeque::new();
    dist[start] = 0;
    queue.push_back(start);
    while let Some(i) = queue.pop_front() {
        let d = dist[i] + 1;
        let x = i % w;
        let push = |j: usize, dist: &mut Vec<u32>, queue: &mut VecDeque<usize>| {
            if region.cells[j] != b'#' && dist[j] > d {
                dist[j] = d;
                queue.push_back(j);
            }
        };
        if x > 0 {
            push(i - 1, &mut dist, &mut queue);
        }
        if x + 1 < w {
            push(i + 1, &mut dist, &mut queue);
        }
        if i >= w {
            push(i - w, &mut dist, &mut queue);
        }
        if i + w < total {
            push(i + w, &mut dist, &mut queue);
        }
    }
    dist
}

/// Minimum-cost assignment of every robot (row) to a distinct shelter (column)
/// on an `n × m` cost matrix with `n <= m`. Hungarian algorithm, `O(n * n * m)`.
/// Returns the minimum total cost, which includes `INF` per unreachable pairing.
fn hungarian(cost: &[Vec<i64>]) -> i64 {
    let n = cost.len();
    let m = cost[0].len();
    debug_assert!(n <= m);
    // 1-indexed: rows 1..=n, columns 1..=m.
    let mut u = vec![0i64; n + 1];
    let mut v = vec![0i64; m + 1];
    let mut p = vec![0usize; m + 1]; // p[j] = row matched to column j (0 = none)
    let mut way = vec![0usize; m + 1];
    for i in 1..=n {
        p[0] = i;
        let mut j0 = 0usize;
        let mut minv = vec![i64::MAX; m + 1];
        let mut used = vec![false; m + 1];
        loop {
            used[j0] = true;
            let i0 = p[j0];
            let mut delta = i64::MAX;
            let mut j1 = 0usize;
            for j in 1..=m {
                if !used[j] {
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
            }
            for j in 0..=m {
                if used[j] {
                    u[p[j]] += delta;
                    v[j] -= delta;
                } else if minv[j] != i64::MAX {
                    minv[j] -= delta;
                }
            }
            j0 = j1;
            if p[j0] == 0 {
                break;
            }
        }
        // Augment along the alternating path.
        loop {
            let j1 = way[j0];
            p[j0] = p[j1];
            j0 = j1;
            if j0 == 0 {
                break;
            }
        }
    }
    -v[0]
}

/// Minimum instructions to park all of `region`'s robots in distinct shelters:
/// BFS-shortest robot→shelter distances, then a minimum-cost perfect matching.
pub fn min_instructions(region: &Region) -> Result<u64, String> {
    let n = region.robots.len();
    let m = region.shelters.len();
    if n > m {
        return Err(format!("region has {n} robots but only {m} shelters"));
    }
    let mut cost = vec![vec![INF; m]; n];
    for (i, &start) in region.robots.iter().enumerate() {
        let dist = bfs(region, start);
        for (j, &shelter) in region.shelters.iter().enumerate() {
            if dist[shelter] != u32::MAX {
                cost[i][j] = i64::from(dist[shelter]);
            }
        }
    }
    let total = hungarian(&cost);
    if total >= INF / 2 {
        return Err("no way to give every robot its own shelter".to_string());
    }
    Ok(total as u64)
}

/// Parse the whole input and return the product of the per-region minima.
pub fn solve(input: &str) -> Result<u64, String> {
    let regions = parse_regions(input)?;
    if regions.is_empty() {
        return Err("no regions found in input".to_string());
    }
    let mut product = 1u64;
    for region in &regions {
        let per = min_instructions(region)?;
        product = product
            .checked_mul(per)
            .ok_or_else(|| "answer overflows u64".to_string())?;
    }
    Ok(product)
}
