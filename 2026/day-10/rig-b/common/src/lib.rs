use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, VecDeque};

const WALL: u8 = b'#';
const ROBOT: u8 = b'@';
const SHELTER: u8 = b'S';
const FLOOR: u8 = b'.';
const NO_COMPONENT: u32 = u32::MAX;
const UNREACHABLE: u16 = u16::MAX;
const UNSOLVABLE: &str = "robots can never all be on their goals at once";

/// One map: row-major tiles, plus the flat indices of robots and shelters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Region {
    pub width: usize,
    pub height: usize,
    pub cells: Vec<u8>,
    pub robots: Vec<usize>,
    pub shelters: Vec<usize>,
}

/// Splits the input into maps at blank lines and parses each one.
pub fn parse_regions(input: &str) -> Result<Vec<Region>, String> {
    let mut blocks: Vec<Vec<&str>> = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    // `lines` already strips `\r\n`.
    for line in input.lines() {
        if line.is_empty() {
            if !current.is_empty() {
                blocks.push(std::mem::take(&mut current));
            }
        } else {
            current.push(line);
        }
    }
    if !current.is_empty() {
        blocks.push(current);
    }
    blocks
        .iter()
        .enumerate()
        .map(|(k, lines)| parse_region(lines).map_err(|e| format!("region {k}: {e}")))
        .collect()
}

fn parse_region(lines: &[&str]) -> Result<Region, String> {
    let height = lines.len();
    let width = lines[0].len();
    if lines.iter().any(|line| line.len() != width) {
        return Err("lines have different widths".into());
    }
    let mut cells = Vec::with_capacity(width * height);
    let mut robots = Vec::new();
    let mut shelters = Vec::new();
    for (r, line) in lines.iter().enumerate() {
        for (c, &byte) in line.as_bytes().iter().enumerate() {
            match byte {
                WALL | FLOOR | ROBOT | SHELTER => {}
                other => {
                    return Err(format!(
                        "unexpected byte {:?} at row {r}, column {c}",
                        other as char
                    ))
                }
            }
            match byte {
                ROBOT => robots.push(cells.len()),
                SHELTER => shelters.push(cells.len()),
                _ => {}
            }
            cells.push(byte);
        }
    }
    for (idx, &byte) in cells.iter().enumerate() {
        let (r, c) = (idx / width, idx % width);
        let on_border = r == 0 || c == 0 || r + 1 == height || c + 1 == width;
        if on_border && byte != WALL {
            return Err(format!("open tile on the border at row {r}, column {c}"));
        }
    }
    Ok(Region {
        width,
        height,
        cells,
        robots,
        shelters,
    })
}

/// Fewest instructions to put every robot of `region` on its shelter, one robot
/// instruction at a time.
///
/// Walls split the map into compartments; robots in different compartments
/// never interact, so the cost is the sum of each compartment's shortest path.
pub fn region_cost(region: &Region) -> Result<u64, String> {
    let (comp, ncomp) = label_components(region);
    let mut dist = vec![u32::MAX; region.cells.len()];
    let mut frontier = VecDeque::new();
    let mut total = 0u64;
    for c in compartments(region, &comp, ncomp)? {
        total += shortest_path(region, c.robot, c.shelter, &mut dist, &mut frontier)?;
    }
    Ok(total)
}

/// Fewest instructions, broadcast to every robot at once, after which every
/// robot of `region` stands on its own shelter at the same time.
///
/// Each compartment becomes a machine; the answer is the BFS distance in the
/// product of the machines, found by A* with pairwise exact distances as the
/// heuristic.
pub fn region_cost_broadcast(region: &Region) -> Result<u64, String> {
    let machines = build_machines(region)?;
    let packing = Packing::new(&machines)?;
    let tables = pair_tables(&machines)?;
    let start = packing.pack(machines.iter().map(|m| m.start));
    let goal = packing.pack(machines.iter().map(|m| m.goal));
    search(&machines, &packing, &tables, start, goal)
}

/// Product of the per-region costs.
pub fn solve(input: &str) -> Result<u64, String> {
    product_of(input, region_cost)
}

/// Product of the per-region broadcast costs.
pub fn solve_broadcast(input: &str) -> Result<u64, String> {
    product_of(input, region_cost_broadcast)
}

fn product_of(input: &str, cost: fn(&Region) -> Result<u64, String>) -> Result<u64, String> {
    let regions = parse_regions(input)?;
    if regions.is_empty() {
        return Err("no regions in input".into());
    }
    let mut product = 1u64;
    for (k, region) in regions.iter().enumerate() {
        let region_cost = cost(region).map_err(|e| format!("region {k}: {e}"))?;
        product = product
            .checked_mul(region_cost)
            .ok_or_else(|| format!("product overflows u64 at region {k}"))?;
    }
    Ok(product)
}

/// The tile one step from `idx` in direction `d` (0 up, 1 down, 2 left, 3 right),
/// if it lies inside the grid.
fn step(idx: usize, d: usize, width: usize, height: usize) -> Option<usize> {
    let (r, c) = (idx / width, idx % width);
    match d {
        0 => (r > 0).then(|| idx - width),
        1 => (r + 1 < height).then(|| idx + width),
        2 => (c > 0).then(|| idx - 1),
        _ => (c + 1 < width).then(|| idx + 1),
    }
}

/// 4-neighbours of `idx` that lie inside the grid.
fn neighbours(idx: usize, width: usize, height: usize) -> impl Iterator<Item = usize> {
    (0..4).filter_map(move |d| step(idx, d, width, height))
}

/// Component id per tile (`NO_COMPONENT` for walls) and the number of components.
fn label_components(region: &Region) -> (Vec<u32>, usize) {
    let (w, h) = (region.width, region.height);
    let mut comp = vec![NO_COMPONENT; region.cells.len()];
    let mut frontier = VecDeque::new();
    let mut next = 0u32;
    for start in 0..region.cells.len() {
        if region.cells[start] == WALL || comp[start] != NO_COMPONENT {
            continue;
        }
        comp[start] = next;
        frontier.push_back(start);
        while let Some(i) = frontier.pop_front() {
            for j in neighbours(i, w, h) {
                if region.cells[j] != WALL && comp[j] == NO_COMPONENT {
                    comp[j] = next;
                    frontier.push_back(j);
                }
            }
        }
        next += 1;
    }
    (comp, next as usize)
}

/// A compartment holding a robot, and the one shelter it must reach.
struct Compartment {
    id: usize,
    robot: usize,
    shelter: usize,
}

/// Every compartment that holds a robot or a shelter. Errors unless each of
/// those compartments holds exactly one robot and exactly one shelter.
fn compartments(region: &Region, comp: &[u32], ncomp: usize) -> Result<Vec<Compartment>, String> {
    let mut robots_in: Vec<Vec<usize>> = vec![Vec::new(); ncomp];
    let mut shelters_in: Vec<Vec<usize>> = vec![Vec::new(); ncomp];
    for &i in &region.robots {
        robots_in[comp[i] as usize].push(i);
    }
    for &i in &region.shelters {
        shelters_in[comp[i] as usize].push(i);
    }
    let mut found = Vec::new();
    for id in 0..ncomp {
        match (robots_in[id].as_slice(), shelters_in[id].as_slice()) {
            ([], []) => {}
            ([robot], [shelter]) => found.push(Compartment {
                id,
                robot: *robot,
                shelter: *shelter,
            }),
            (robots, shelters) => {
                return Err(format!(
                    "component {id} has {} robots and {} shelters; expected one of each",
                    robots.len(),
                    shelters.len()
                ))
            }
        }
    }
    Ok(found)
}

/// BFS over non-wall tiles. `dist` may hold values from earlier components:
/// a BFS never leaves its component, so those entries are never read.
fn shortest_path(
    region: &Region,
    from: usize,
    to: usize,
    dist: &mut [u32],
    frontier: &mut VecDeque<usize>,
) -> Result<u64, String> {
    let (w, h) = (region.width, region.height);
    frontier.clear();
    dist[from] = 0;
    frontier.push_back(from);
    while let Some(i) = frontier.pop_front() {
        if i == to {
            return Ok(u64::from(dist[i]));
        }
        for j in neighbours(i, w, h) {
            if region.cells[j] != WALL && dist[j] == u32::MAX {
                dist[j] = dist[i] + 1;
                frontier.push_back(j);
            }
        }
    }
    Err(format!("shelter at {to} unreachable from robot at {from}"))
}

/// One robot-bearing compartment as a deterministic automaton. Tiles are
/// numbered row-major within the compartment.
struct Machine {
    /// `next[t][d]`: local id one step from `t` in direction `d`, or `t`
    /// itself when that step is a wall.
    next: Vec<[u16; 4]>,
    start: u16,
    goal: u16,
}

/// One machine per robot-bearing compartment, in component order.
fn build_machines(region: &Region) -> Result<Vec<Machine>, String> {
    let (w, h) = (region.width, region.height);
    let (comp, ncomp) = label_components(region);
    let found = compartments(region, &comp, ncomp)?;

    // Local id of each open tile, and the tile count of each compartment.
    let mut local = vec![0usize; region.cells.len()];
    let mut size = vec![0usize; ncomp];
    for (i, &byte) in region.cells.iter().enumerate() {
        if byte != WALL {
            let c = comp[i] as usize;
            local[i] = size[c];
            size[c] += 1;
        }
    }

    let mut machine_of = vec![None; ncomp];
    let mut out = Vec::with_capacity(found.len());
    for c in &found {
        if size[c.id] > usize::from(u16::MAX) + 1 {
            return Err(format!(
                "component {} has {} tiles; at most 65536 are supported",
                c.id, size[c.id]
            ));
        }
        machine_of[c.id] = Some(out.len());
        out.push(Machine {
            next: vec![[0; 4]; size[c.id]],
            start: local[c.robot] as u16,
            goal: local[c.shelter] as u16,
        });
    }

    for i in 0..region.cells.len() {
        if region.cells[i] == WALL {
            continue;
        }
        let Some(m) = machine_of[comp[i] as usize] else {
            continue;
        };
        let mut row = [0u16; 4];
        for (d, slot) in row.iter_mut().enumerate() {
            let j = step(i, d, w, h)
                .filter(|&j| region.cells[j] != WALL)
                .unwrap_or(i);
            *slot = local[j] as u16;
        }
        out[m].next[local[i]] = row;
    }
    Ok(out)
}

/// Bit layout of a joint state: machine `m` occupies `bits[m]` bits at `shift[m]`.
struct Packing {
    shift: Vec<u32>,
    bits: Vec<u32>,
}

impl Packing {
    fn new(machines: &[Machine]) -> Result<Self, String> {
        let mut shift = Vec::with_capacity(machines.len());
        let mut bits = Vec::with_capacity(machines.len());
        let mut total = 0u32;
        for m in machines {
            // ceil(log2(tiles)), at least one bit.
            let b = (usize::BITS - m.next.len().saturating_sub(1).leading_zeros()).max(1);
            shift.push(total);
            bits.push(b);
            total += b;
        }
        if total > 64 {
            return Err(format!("joint state needs {total} bits; at most 64 are supported"));
        }
        Ok(Packing { shift, bits })
    }

    fn pack(&self, positions: impl Iterator<Item = u16>) -> u64 {
        positions
            .zip(&self.shift)
            .fold(0, |state, (p, &sh)| state | (u64::from(p) << sh))
    }

    fn get(&self, state: u64, m: usize) -> usize {
        ((state >> self.shift[m]) & ((1u64 << self.bits[m]) - 1)) as usize
    }
}

/// The joint state one broadcast instruction `d` leads to from `state`.
fn successor(machines: &[Machine], packing: &Packing, state: u64, d: usize) -> u64 {
    machines.iter().enumerate().fold(0, |t, (m, machine)| {
        let p = packing.get(state, m);
        t | (u64::from(machine.next[p][d]) << packing.shift[m])
    })
}

/// Exact fewest-instruction distances for machine `a` together with machine
/// `b`, or for `a` alone when `b` is None. Entry `pa * nb + pb` is the distance
/// from positions `(pa, pb)` to the goal positions, `UNREACHABLE` if none.
struct PairTable {
    a: usize,
    b: Option<usize>,
    nb: usize,
    dist: Vec<u16>,
}

impl PairTable {
    fn lookup(&self, packing: &Packing, state: u64) -> u16 {
        let pa = packing.get(state, self.a);
        let pb = self.b.map_or(0, |b| packing.get(state, b));
        self.dist[pa * self.nb + pb]
    }
}

/// One table per pair of machines. A single machine gets a table of its own.
fn pair_tables(machines: &[Machine]) -> Result<Vec<PairTable>, String> {
    let k = machines.len();
    let mut tables = Vec::new();
    if k == 1 {
        tables.push(build_table(machines, 0, None)?);
    }
    for a in 0..k {
        for b in a + 1..k {
            tables.push(build_table(machines, a, Some(b))?);
        }
    }
    Ok(tables)
}

/// Backward BFS from the goal pair over the explicit reverse edges. Successors
/// are many-to-one (wall bumps), so predecessors cannot be derived per tile.
fn build_table(machines: &[Machine], a: usize, b: Option<usize>) -> Result<PairTable, String> {
    let na = machines[a].next.len();
    let nb = b.map_or(1, |b| machines[b].next.len());
    let n = na * nb;
    let step_b = |pb: usize, d: usize| b.map_or(0, |b| usize::from(machines[b].next[pb][d]));

    let mut succ = vec![0u32; 4 * n];
    for pa in 0..na {
        for pb in 0..nb {
            for d in 0..4 {
                let t = usize::from(machines[a].next[pa][d]) * nb + step_b(pb, d);
                succ[4 * (pa * nb + pb) + d] = t as u32;
            }
        }
    }

    // Reverse edges in CSR form: predecessors of t are pred[first[t]..first[t + 1]].
    let mut first = vec![0u32; n + 1];
    for &t in &succ {
        first[t as usize + 1] += 1;
    }
    for t in 0..n {
        first[t + 1] += first[t];
    }
    let mut fill = first.clone();
    let mut pred = vec![0u32; 4 * n];
    for s in 0..n {
        for &t in &succ[4 * s..4 * s + 4] {
            let slot = &mut fill[t as usize];
            pred[*slot as usize] = s as u32;
            *slot += 1;
        }
    }

    let goal = usize::from(machines[a].goal) * nb + b.map_or(0, |b| usize::from(machines[b].goal));
    let mut dist = vec![UNREACHABLE; n];
    dist[goal] = 0;
    let mut queue = vec![goal as u32];
    let mut head = 0;
    while head < queue.len() {
        let t = queue[head] as usize;
        head += 1;
        for &s in &pred[first[t] as usize..first[t + 1] as usize] {
            let s = s as usize;
            if dist[s] == UNREACHABLE {
                let d = dist[t] + 1;
                if d == UNREACHABLE {
                    return Err("pair distance does not fit in u16".into());
                }
                dist[s] = d;
                queue.push(s as u32);
            }
        }
    }
    Ok(PairTable { a, b, nb, dist })
}

/// A* over joint states. The heuristic is the maximum of the pair tables. It
/// is admissible (any solving word solves every pair) and consistent (one
/// instruction changes each pair distance by at most 1), so the first pop of
/// the goal state has the optimal cost.
fn search(
    machines: &[Machine],
    packing: &Packing,
    tables: &[PairTable],
    start: u64,
    goal: u64,
) -> Result<u64, String> {
    let heuristic = |state: u64| -> u16 {
        let mut h = 0;
        for table in tables {
            let d = table.lookup(packing, state);
            if d == UNREACHABLE {
                return UNREACHABLE;
            }
            h = h.max(d);
        }
        h
    };

    let h0 = heuristic(start);
    if h0 == UNREACHABLE {
        return Err(UNSOLVABLE.into());
    }
    let mut best: HashMap<u64, u16> = HashMap::from([(start, 0)]);
    let mut heap = BinaryHeap::from([Reverse((h0, 0u16, start))]);
    while let Some(Reverse((_, g, state))) = heap.pop() {
        if g > best[&state] {
            continue;
        }
        if state == goal {
            return Ok(u64::from(g));
        }
        let g_next = g.checked_add(1).ok_or("cost does not fit in u16")?;
        for d in 0..4 {
            let next = successor(machines, packing, state, d);
            if best.get(&next).is_some_and(|&old| old <= g_next) {
                continue;
            }
            let h = heuristic(next);
            if h == UNREACHABLE {
                continue;
            }
            let f = g_next.checked_add(h).ok_or("cost does not fit in u16")?;
            best.insert(next, g_next);
            heap.push(Reverse((f, g_next, next)));
        }
    }
    Err(UNSOLVABLE.into())
}
