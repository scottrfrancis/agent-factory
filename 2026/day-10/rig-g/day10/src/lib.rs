use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Debug, Clone)]
pub struct Region {
    pub rows: Vec<String>,
    pub robots: Vec<(usize, usize)>,
    pub shelters: Vec<(usize, usize)>,
}

pub fn parse_regions(input: &str) -> Vec<Region> {
    let mut regions = Vec::new();
    let blocks: Vec<&str> = input.split("\n\n").collect();

    for block in blocks {
        let lines: Vec<&str> = block.lines().collect();
        if lines.is_empty() {
            continue;
        }

        let rows: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
        let height = rows.len();
        let width = rows[0].len();

        let mut robots = Vec::new();
        let mut shelters = Vec::new();

        for r in 0..height {
            for c in 0..width {
                let ch = rows[r].as_bytes()[c] as char;
                match ch {
                    '@' => robots.push((r, c)),
                    'S' => shelters.push((r, c)),
                    _ => {}
                }
            }
        }

        regions.push(Region {
            rows,
            robots,
            shelters,
        });
    }

    regions
}

fn bfs_distance(
    grid: &Vec<String>,
    start: (usize, usize),
    targets: &HashSet<(usize, usize)>,
) -> HashMap<(usize, usize), usize> {
    let height = grid.len();
    let width = grid[0].len();
    let mut dist = HashMap::new();
    let mut visited = HashSet::new();
    let mut queue = VecDeque::new();

    dist.insert(start, 0);
    visited.insert(start);
    queue.push_back(start);

    let dirs = [(-1, 0), (1, 0), (0, -1), (0, 1)];

    while let Some((r, c)) = queue.pop_front() {
        let d = dist[&(r, c)];
        for &(dr, dc) in &dirs {
            let nr = r as isize + dr;
            let nc = c as isize + dc;
            if nr < 0 || nr >= height as isize || nc < 0 || nc >= width as isize {
                continue;
            }
            let (nr, nc) = (nr as usize, nc as usize);
            if visited.contains(&(nr, nc)) {
                continue;
            }
            let ch = grid[nr].as_bytes()[nc] as char;
            if ch == '#' {
                continue;
            }
            visited.insert((nr, nc));
            dist.insert((nr, nc), d + 1);
            if targets.contains(&(nr, nc)) {
                // Don't stop; continue to find all reachable targets
            }
            queue.push_back((nr, nc));
        }
    }

    dist
}

pub fn region_min_cost(region: &Region) -> Option<usize> {
    let num_robots = region.robots.len();
    let num_shelters = region.shelters.len();

    if num_robots == 0 || num_shelters == 0 || num_robots != num_shelters {
        return None;
    }

    let target_set: HashSet<(usize, usize)> = region.shelters.iter().copied().collect();

    // Build cost matrix: cost[robot_i][shelter_j]
    let mut cost_matrix = vec![vec![0usize; num_shelters]; num_robots];

    for (i, robot) in region.robots.iter().enumerate() {
        let dists = bfs_distance(&region.rows, *robot, &target_set);
        for (j, shelter) in region.shelters.iter().enumerate() {
            cost_matrix[i][j] = *dists.get(shelter).unwrap_or(&usize::MAX);
        }
    }

    // Try all permutations of shelters assigned to robots
    let mut min_cost = usize::MAX;
    let mut perm = (0..num_shelters).collect::<Vec<_>>();

    // Brute force: try all permutations
    fn permute_and_min(
        cost: &[Vec<usize>],
        perm: &mut Vec<usize>,
        idx: usize,
        current_cost: usize,
        min: &mut usize,
    ) {
        if idx == perm.len() {
            if current_cost < *min {
                *min = current_cost;
            }
            return;
        }
        for i in idx..perm.len() {
            perm.swap(idx, i);
            let c = cost[idx][perm[idx]];
            if c == usize::MAX {
                perm.swap(idx, i);
                continue;
            }
            let new_cost = current_cost.saturating_add(c);
            if new_cost < *min {
                permute_and_min(cost, perm, idx + 1, new_cost, min);
            }
            perm.swap(idx, i);
        }
    }

    permute_and_min(&cost_matrix, &mut perm, 0, 0, &mut min_cost);

    if min_cost == usize::MAX {
        None
    } else {
        Some(min_cost)
    }
}

pub fn solve(input: &str) -> Option<usize> {
    let regions = parse_regions(input);
    let mut product: usize = 1;

    for region in &regions {
        match region_min_cost(region) {
            Some(cost) => {
                product = product.checked_mul(cost)?;
            }
            None => return None,
        }
    }

    Some(product)
}

