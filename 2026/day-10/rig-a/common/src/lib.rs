use std::collections::VecDeque;

struct Region {
    grid: Vec<Vec<u8>>,
    robots: Vec<(usize, usize)>,
    shelters: Vec<(usize, usize)>,
}

fn parse_region(text: &str) -> Region {
    let grid: Vec<Vec<u8>> = text
        .lines()
        .map(|l| l.trim_end().as_bytes().to_vec())
        .filter(|l| !l.is_empty())
        .collect();
    let mut robots = Vec::new();
    let mut shelters = Vec::new();
    for (r, row) in grid.iter().enumerate() {
        for (c, &ch) in row.iter().enumerate() {
            match ch {
                b'@' => robots.push((r, c)),
                b'S' => shelters.push((r, c)),
                _ => {}
            }
        }
    }
    Region { grid, robots, shelters }
}

fn bfs(grid: &[Vec<u8>], start: (usize, usize)) -> Vec<Vec<u32>> {
    let mut dist: Vec<Vec<u32>> = grid.iter().map(|r| vec![u32::MAX; r.len()]).collect();
    let mut q = VecDeque::new();
    dist[start.0][start.1] = 0;
    q.push_back(start);
    while let Some((r, c)) = q.pop_front() {
        let d = dist[r][c];
        let cand = [(r.wrapping_sub(1), c), (r + 1, c), (r, c.wrapping_sub(1)), (r, c + 1)];
        for (nr, nc) in cand {
            let Some(&ch) = grid.get(nr).and_then(|row| row.get(nc)) else { continue };
            if ch == b'#' || dist[nr][nc] != u32::MAX {
                continue;
            }
            dist[nr][nc] = d + 1;
            q.push_back((nr, nc));
        }
    }
    dist
}

/// Minimum total moves to put every robot of one region on a distinct shelter.
pub fn region_min_moves(text: &str) -> Result<u64, String> {
    let reg = parse_region(text);
    let (n, s) = (reg.robots.len(), reg.shelters.len());
    if n > s {
        return Err(format!("{n} robots but only {s} shelters"));
    }
    if s > 24 {
        return Err(format!("too many shelters ({s}) for bitmask assignment"));
    }
    let cost: Vec<Vec<u32>> = reg
        .robots
        .iter()
        .map(|&p| {
            let d = bfs(&reg.grid, p);
            reg.shelters.iter().map(|&(r, c)| d[r][c]).collect()
        })
        .collect();
    const INF: u64 = u64::MAX;
    let mut dp = vec![INF; 1 << s];
    dp[0] = 0;
    let mut best = INF;
    for mask in 0usize..(1 << s) {
        let cur = dp[mask];
        if cur == INF {
            continue;
        }
        let i = mask.count_ones() as usize;
        if i == n {
            best = best.min(cur);
            continue;
        }
        for j in 0..s {
            if mask & (1 << j) != 0 || cost[i][j] == u32::MAX {
                continue;
            }
            let nm = mask | (1 << j);
            let v = cur + cost[i][j] as u64;
            if v < dp[nm] {
                dp[nm] = v;
            }
        }
    }
    if best == INF {
        Err("no feasible assignment".into())
    } else {
        Ok(best)
    }
}

/// Product of the per-region minima.
pub fn solve(text: &str) -> Result<u128, String> {
    let norm = text.replace("\r\n", "\n");
    let mut product: u128 = 1;
    let mut count = 0;
    for block in norm.split("\n\n").filter(|b| !b.trim().is_empty()) {
        let m = region_min_moves(block)?;
        product = product.checked_mul(m as u128).ok_or("overflow")?;
        count += 1;
    }
    if count == 0 {
        return Err("no regions".into());
    }
    Ok(product)
}


struct Automaton {
    next: Vec<[u16; 4]>,
    h: Vec<u32>,
    start: u16,
}

fn build_automaton(grid: &[Vec<u8>], start: (usize, usize)) -> Result<Automaton, String> {
    let open = |r: usize, c: usize| grid.get(r).and_then(|row| row.get(c)).is_some_and(|&ch| ch != b'#');
    let mut index: std::collections::HashMap<(usize, usize), u16> = Default::default();
    let mut cells = vec![start];
    index.insert(start, 0);
    let mut i = 0;
    while i < cells.len() {
        let (r, c) = cells[i];
        i += 1;
        for (nr, nc) in [(r.wrapping_sub(1), c), (r + 1, c), (r, c.wrapping_sub(1)), (r, c + 1)] {
            if open(nr, nc) && !index.contains_key(&(nr, nc)) {
                index.insert((nr, nc), cells.len() as u16);
                cells.push((nr, nc));
            }
        }
    }
    let robots = cells.iter().filter(|&&(r, c)| grid[r][c] == b'@').count();
    let shelters: Vec<u16> = cells.iter().enumerate().filter(|(_, &(r, c))| grid[r][c] == b'S').map(|(k, _)| k as u16).collect();
    if robots != 1 || shelters.len() != 1 {
        return Err(format!("compartment has {robots} robots and {} shelters", shelters.len()));
    }
    let next: Vec<[u16; 4]> = cells
        .iter()
        .enumerate()
        .map(|(k, &(r, c))| {
            let mut out = [k as u16; 4];
            for (d, (nr, nc)) in [(r.wrapping_sub(1), c), (r + 1, c), (r, c.wrapping_sub(1)), (r, c + 1)].into_iter().enumerate() {
                if let Some(&j) = index.get(&(nr, nc)) {
                    out[d] = j;
                }
            }
            out
        })
        .collect();
    // BFS distance to shelter (graph is undirected for plain moves).
    let mut h = vec![u32::MAX; cells.len()];
    let mut q = VecDeque::new();
    h[shelters[0] as usize] = 0;
    q.push_back(shelters[0]);
    while let Some(k) = q.pop_front() {
        for &j in &next[k as usize] {
            if h[j as usize] == u32::MAX {
                h[j as usize] = h[k as usize] + 1;
                q.push_back(j);
            }
        }
    }
    Ok(Automaton { next, h, start: 0 })
}

/// Minimum broadcast instructions so every robot of one region is on its shelter at once.
pub fn region_broadcast_min(text: &str) -> Result<u64, String> {
    let reg = parse_region(text);
    if reg.robots.is_empty() {
        return Ok(0);
    }
    let autos: Vec<Automaton> = reg.robots.iter().map(|&p| build_automaton(&reg.grid, p)).collect::<Result<_, _>>()?;
    let bits = autos.iter().map(|a| 32 - (a.next.len() as u32).leading_zeros()).max().unwrap_or(1).max(1);
    if bits as usize * autos.len() > 128 {
        return Err("state does not fit in 128 bits".into());
    }
    let mask: u128 = (1u128 << bits) - 1;
    let n = autos.len();
    let decode = |s: u128, i: usize| ((s >> (bits as usize * i)) & mask) as usize;
    let heur = |s: u128| (0..n).map(|i| autos[i].h[decode(s, i)]).max().unwrap();
    let mut start: u128 = 0;
    for (i, a) in autos.iter().enumerate() {
        start |= (a.start as u128) << (bits as usize * i);
    }
    let h0 = heur(start);
    if h0 == u32::MAX {
        return Err("unreachable shelter".into());
    }
    let mut best: std::collections::HashMap<u128, u32> = Default::default();
    let mut buckets: Vec<Vec<(u128, u32)>> = vec![Vec::new(); h0 as usize + 1];
    best.insert(start, 0);
    buckets[h0 as usize].push((start, 0));
    let mut f = h0 as usize;
    while f < buckets.len() {
        let Some((s, g)) = buckets[f].pop() else { f += 1; continue };
        if best.get(&s).is_some_and(|&b| b < g) {
            continue;
        }
        if heur(s) == 0 {
            return Ok(g as u64);
        }
        for d in 0..4 {
            let mut t: u128 = 0;
            for (i, a) in autos.iter().enumerate() {
                t |= (a.next[decode(s, i)][d] as u128) << (bits as usize * i);
            }
            let ng = g + 1;
            if best.get(&t).is_some_and(|&b| b <= ng) {
                continue;
            }
            best.insert(t, ng);
            let nf = (ng + heur(t)) as usize;
            if nf >= buckets.len() {
                buckets.resize(nf + 1, Vec::new());
            }
            buckets[nf].push((t, ng));
        }
    }
    Err("no broadcast sequence shelters every robot".into())
}

/// Product of the per-region broadcast minima.
pub fn solve2(text: &str) -> Result<u128, String> {
    let norm = text.replace("\r\n", "\n");
    let mut product: u128 = 1;
    let mut count = 0;
    for block in norm.split("\n\n").filter(|b| !b.trim().is_empty()) {
        let m = region_broadcast_min(block)?;
        product = product.checked_mul(m as u128).ok_or("overflow")?;
        count += 1;
    }
    if count == 0 {
        return Err("no regions".into());
    }
    Ok(product)
}


