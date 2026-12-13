use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Tile {
    Wall,
    Path,
}

#[derive(Debug, Clone)]
pub struct Region {
    pub robots: Vec<(usize, usize)>,
    pub shelters: Vec<(usize, usize)>,
    pub width: usize,
    pub height: usize,
    tiles: Vec<Vec<Tile>>,
}

pub fn parse_input(input: &str) -> Vec<Region> {
    let mut regions = Vec::new();
    let mut current: Option<Vec<String>> = None;

    for line in input.lines() {
        if line.trim().is_empty() {
            if let Some(grid) = current.take() {
                regions.push(parse_region(&grid));
            }
        } else {
            current.get_or_insert_with(Vec::new).push(line.to_string());
        }
    }
    if let Some(grid) = current {
        regions.push(parse_region(&grid));
    }

    regions
}

fn parse_region(grid: &[String]) -> Region {
    let height = grid.len();
    let width = grid[0].len();
    let mut tiles = vec![vec![Tile::Wall; width]; height];
    let mut robots = Vec::new();
    let mut shelters = Vec::new();

    for (y, line) in grid.iter().enumerate() {
        for (x, ch) in line.chars().enumerate() {
            let tile = match ch {
                '#' => Tile::Wall,
                '.' => Tile::Path,
                '@' => {
                    robots.push((y, x));
                    Tile::Path
                }
                'S' => {
                    shelters.push((y, x));
                    Tile::Path
                }
                _ => Tile::Wall,
            };
            tiles[y][x] = tile;
        }
    }

    Region {
        tiles,
        robots,
        shelters,
        width,
        height,
    }
}

fn bfs_distance(
    tiles: &Vec<Vec<Tile>>,
    start: (usize, usize),
    width: usize,
    height: usize,
) -> Vec<Vec<usize>> {
    let mut dist = vec![vec![usize::MAX; width]; height];
    let mut queue = VecDeque::new();

    dist[start.0][start.1] = 0;
    queue.push_back((start.0, start.1, 0));

    let directions = [(-1i32, 0), (1, 0), (0, -1), (0, 1)];

    while let Some((y, x, d)) = queue.pop_front() {
        for &(dy, dx) in &directions {
            let ny = y as i32 + dy;
            let nx = x as i32 + dx;
            if ny >= 0 && ny < height as i32 && nx >= 0 && nx < width as i32 {
                let ny = ny as usize;
                let nx = nx as usize;
                if tiles[ny][nx] != Tile::Wall && dist[ny][nx] == usize::MAX {
                    dist[ny][nx] = d + 1;
                    queue.push_back((ny, nx, d + 1));
                }
            }
        }
    }

    dist
}

pub fn min_steps_for_region(region: &Region) -> Option<u64> {
    let n = region.robots.len();
    if n == 0 {
        return Some(0);
    }

    // Compute distance matrix: dist[r][s] = shortest path from robot r to shelter s
    let mut dist_matrix = vec![vec![usize::MAX; n]; n];

    for (r, robot_pos) in region.robots.iter().enumerate() {
        let dist_map = bfs_distance(&region.tiles, *robot_pos, region.width, region.height);
        for (s, shelter_pos) in region.shelters.iter().enumerate() {
            dist_matrix[r][s] = dist_map[shelter_pos.0][shelter_pos.1];
        }
    }

    // Find minimum cost perfect matching using permutation
    let mut min_total: u64 = u64::MAX;

    // Generate all permutations of shelter indices
    let mut perm: Vec<usize> = (0..n).collect();
    loop {
        let mut total: u64 = 0;
        let mut valid = true;
        for r in 0..n {
            let d = dist_matrix[r][perm[r]];
            if d == usize::MAX {
                valid = false;
                break;
            }
            total += d as u64;
        }
        if valid && total < min_total {
            min_total = total;
        }
        if !next_permutation(&mut perm) {
            break;
        }
    }

    if min_total == u64::MAX {
        None
    } else {
        Some(min_total)
    }
}

fn next_permutation(v: &mut Vec<usize>) -> bool {
    let n = v.len();
    if n <= 1 {
        return false;
    }
    // Find largest i such that v[i] < v[i+1]
    let mut i: isize = n as isize - 2;
    while i >= 0 && v[i as usize] >= v[(i + 1) as usize] {
        i -= 1;
    }
    if i < 0 {
        return false;
    }
    // Find largest j > i such that v[i] < v[j]
    let mut j: isize = n as isize - 1;
    while v[i as usize] >= v[j as usize] {
        j -= 1;
    }
    v.swap(i as usize, j as usize);
    v[(i as usize + 1)..].reverse();
    true
}

