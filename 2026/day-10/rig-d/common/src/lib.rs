//! Day 10 "Icy Expanse".
//!
//! A region is a grid of walls, open floor, robots and shelters. Part 1 moves the robots one at a
//! time, one tile per instruction, so a plan costs the sum of the distances its robots walk and a
//! region's answer is the cheapest way to give every robot its own shelter: shortest paths by
//! breadth-first search, then a min-cost assignment between the two point sets.
//!
//! Part 2 sends each instruction to every robot at once — a robot steps only where it can, and
//! stands still otherwise — so the object minimised is a single instruction word whose final
//! configuration has every robot on a shelter. That is a shortest-path search over the product of
//! one small automaton per robot, guided by a heuristic that solves the one-robot and two-robot
//! versions of the region exactly.

use std::collections::{BinaryHeap, HashMap, VecDeque};

/// Sentinel for a pair of cells with no path between them.
pub const UNREACHABLE: usize = usize::MAX;

/// Bitmask dynamic programs are exponential in the number of shelters; far beyond what the
/// input has, an upper bound is cheaper than an out-of-control allocation.
const MAX_SHELTERS: usize = 30;

/// One map block: a rectangular grid plus the robots and shelters standing on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Region {
    pub rows: usize,
    pub cols: usize,
    /// Flat `row * cols + col` mask: `true` for floor, robot and shelter cells.
    pub walkable: Vec<bool>,
    /// Robot cells, in reading order.
    pub robots: Vec<usize>,
    /// Shelter cells, in reading order.
    pub shelters: Vec<usize>,
}

impl Region {
    pub fn index(&self, row: usize, col: usize) -> usize {
        row * self.cols + col
    }

    /// The walkable cells one step away from `cell` (up, down, left, right).
    pub fn neighbours(&self, cell: usize) -> impl Iterator<Item = usize> + '_ {
        let mut out = Vec::with_capacity(4);
        if self.cols > 0 {
            let row = cell / self.cols;
            let col = cell % self.cols;
            let mut push = |candidate: Option<usize>| match candidate {
                Some(candidate) if self.walkable[candidate] => out.push(candidate),
                _ => {}
            };
            if row > 0 {
                push(Some(self.index(row - 1, col)));
            }
            if row + 1 < self.rows {
                push(Some(self.index(row + 1, col)));
            }
            if col > 0 {
                push(Some(self.index(row, col - 1)));
            }
            if col + 1 < self.cols {
                push(Some(self.index(row, col + 1)));
            }
        }
        out.into_iter()
    }

    /// Step counts from `start` to every cell in this region; `-1` where unreachable.
    pub fn bfs_distances(&self, start: usize) -> Vec<i32> {
        let mut dist = vec![-1i32; self.rows * self.cols];
        dist[start] = 0;
        let mut queue = VecDeque::new();
        queue.push_back(start);
        while let Some(cell) = queue.pop_front() {
            let next = dist[cell] + 1;
            for neighbour in self.neighbours(cell) {
                if dist[neighbour] < 0 {
                    dist[neighbour] = next;
                    queue.push_back(neighbour);
                }
            }
        }
        dist
    }
}

fn is_wall(ch: char) -> bool {
    ch != '.' && ch != '@' && ch != 'S'
}

/// Split the file into blocks of non-blank lines and read each as a [`Region`].
pub fn parse_regions(text: &str) -> Vec<Region> {
    let mut blocks: Vec<Vec<&str>> = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            blocks.push(Vec::new()); // a separator: the next block starts fresh
        } else if let Some(block) = blocks.last_mut().filter(|b| !b.is_empty()) {
            block.push(line);
        } else {
            let mut block = Vec::new();
            block.push(line);
            blocks.push(block);
        }
    }

    blocks
        .into_iter()
        .filter(|block| !block.is_empty())
        .map(|block| {
            let rows = block.len();
            let cols = block.iter().map(|l| l.chars().count()).max().unwrap_or(0);
            let mut walkable = vec![false; rows * cols];
            let mut robots = Vec::new();
            let mut shelters = Vec::new();
            for (row, line) in block.iter().enumerate() {
                for (col, ch) in line.chars().enumerate() {
                    let cell = row * cols + col;
                    if is_wall(ch) {
                        continue; // short rows leave the tail of the row unwalkable
                    }
                    walkable[cell] = true;
                    if ch == '@' {
                        robots.push(cell);
                    } else if ch == 'S' {
                        shelters.push(cell);
                    }
                }
            }
            Region {
                rows,
                cols,
                walkable,
                robots,
                shelters,
            }
        })
        .collect()
}

/// `cost[r][s]`: the fewest steps for robot `r` to reach shelter `s`, or [`UNREACHABLE`].
pub fn region_costs(region: &Region) -> Vec<Vec<usize>> {
    region
        .robots
        .iter()
        .map(|&robot| {
            let dist = region.bfs_distances(robot);
            region
                .shelters
                .iter()
                .map(|&shelter| {
                    let steps = dist[shelter];
                    if steps < 0 {
                        UNREACHABLE
                    } else {
                        steps as usize
                    }
                })
                .collect()
        })
        .collect()
}

/// Fewest instructions to put every robot on its own shelter, or `None` if that is
/// impossible. `dp[mask]` is the cheapest way for the robots whose bits are set in `mask` to
/// occupy the first `popcount(mask)` shelters.
pub fn min_instructions(region: &Region) -> Option<usize> {
    let robots = region.robots.len();
    let shelters = region.shelters.len();
    if robots == 0 {
        return Some(0);
    }
    if robots > shelters || shelters > MAX_SHELTERS {
        return None;
    }

    let costs = region_costs(region);
    let states = 1usize << shelters;
    let mut dp = vec![UNREACHABLE; states];
    dp[0] = 0;
    for mask in 0..states {
        let robot = mask.count_ones() as usize; // the next robot to place
        if robot >= robots || dp[mask] == UNREACHABLE {
            continue;
        }
        for shelter in 0..shelters {
            let bit = 1usize << shelter;
            if mask & bit != 0 || costs[robot][shelter] == UNREACHABLE {
                continue;
            }
            let total = dp[mask] + costs[robot][shelter];
            let next = mask | bit;
            if total < dp[next] {
                dp[next] = total;
            }
        }
    }

    if robots == shelters {
        best(dp[states - 1])
    } else {
        (0..states)
            .filter(|&mask| mask.count_ones() as usize == robots)
            .filter_map(|mask| best(dp[mask]))
            .min()
    }
}

fn best(total: usize) -> Option<usize> {
    if total == UNREACHABLE {
        None
    } else {
        Some(total)
    }
}

/// The product of every region's minimum; `None` when some region cannot be solved. Regions
/// without robots are left out rather than multiplying the product away.
pub fn product_of_regions(text: &str) -> Option<u128> {
    let mut product: u128 = 1;
    for region in parse_regions(text) {
        let instructions = min_instructions(&region)?;
        if region.robots.is_empty() {
            continue;
        }
        product *= instructions as u128;
    }
    Some(product)
}

// ============================ part 2: broadcast mode ============================
//
// One instruction now goes to every robot of a region at once; a robot takes the step only where the
// tile it points at is walkable, and stands still otherwise. The thing being minimised is a word over
// the four instructions, and it succeeds when the configuration it ends in has every robot on a
// shelter. Parking is not sticky: a sheltered robot keeps obeying instructions and will walk out of
// its shelter if told to, so only the word's final configuration counts.
//
// A robot's position is a pure function of the word read so far, so a region is the product of one
// small automaton per robot — states are cells, the alphabet is the four instructions, the transition
// is "step if you can, otherwise stay" — and the answer is the shortest word carrying the product's
// start state into the accepting set. The product is searched with A*, whose heuristic is the maximum
// over relaxations of what is left: what one robot still needs, and what each pair of robots still
// needs, both solved exactly.

/// The four instructions, in the order the transition tables are indexed by.
pub const DIRECTIONS: [Direction; 4] = [
    Direction::Up,
    Direction::Down,
    Direction::Left,
    Direction::Right,
];

/// One broadcast instruction, sent to every robot of a region at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

impl Direction {
    /// Index into the per-pocket transition tables.
    pub fn index(self) -> usize {
        match self {
            Direction::Up => 0,
            Direction::Down => 1,
            Direction::Left => 2,
            Direction::Right => 3,
        }
    }
}

/// Where a robot standing on `cell` ends up after `dir`: its own cell when the step is blocked.
fn step_cell(region: &Region, cell: usize, dir: Direction) -> usize {
    let row = cell / region.cols;
    let col = cell % region.cols;
    let target = match dir {
        Direction::Up if row > 0 => cell - region.cols,
        Direction::Down if row + 1 < region.rows => cell + region.cols,
        Direction::Left if col > 0 => cell - 1,
        Direction::Right if col + 1 < region.cols => cell + 1,
        _ => return cell,
    };
    if region.walkable[target] {
        target
    } else {
        cell
    }
}

/// Apply one instruction to every robot; `None` when the result would put two robots on one tile.
pub fn simulate_step(region: &Region, positions: &[usize], dir: Direction) -> Option<Vec<usize>> {
    let moved: Vec<usize> = positions
        .iter()
        .map(|&cell| step_cell(region, cell, dir))
        .collect();
    for (i, a) in moved.iter().enumerate() {
        if moved[i + 1..].iter().any(|b| b == a) {
            return None;
        }
    }
    Some(moved)
}

/// Replay a whole instruction word from the robots' starting cells; `None` if a step is illegal.
pub fn simulate(region: &Region, plan: &[Direction]) -> Option<Vec<usize>> {
    let mut positions = region.robots.clone();
    for &dir in plan {
        positions = simulate_step(region, &positions, dir)?;
    }
    Some(positions)
}

/// A pair of cells from which the robots can never both end up on shelters.
const NEVER: u16 = u16::MAX;

/// A heuristic reading that says "no word finishes from here".
const HOPELESS: u32 = u32::MAX / 2;

/// Pair tables are only a heuristic, so they are capped instead of dominating memory.
const PAIR_TABLE_BUDGET: usize = 16 * 1024 * 1024;

/// The joint state is a single packed `u128`.
const MAX_STATE_BITS: u32 = 128;

/// One connected component of walkable terrain, numbered from inside itself: a robot can never leave
/// its component, so its cells are the whole state space of the robots standing in it. Local index 0
/// is always a shelter.
struct Pocket {
    /// Local index to region cell.
    cell_at: Vec<usize>,
    /// `transition[dir][local]`: where one instruction takes a robot, itself when it is blocked.
    transition: [Vec<u16>; 4],
    /// `predecessors[target]`: the local cells a single instruction leads into, deduplicated.
    predecessors: Vec<Vec<u16>>,
    is_shelter: Vec<bool>,
    /// Fewest instructions a lone robot would need from each cell, by a fill back from the shelters.
    to_shelter: Vec<u16>,
}

impl Pocket {
    fn size(&self) -> usize {
        self.cell_at.len()
    }
}

/// The exact number of instructions two robots need to park both, for every pair of cells they could
/// stand on: the two-robot version of the region, solved once and read as a table afterwards.
struct PairTable {
    i: usize,
    j: usize,
    width: usize,
    table: Vec<u16>,
}

/// A region in broadcast form: one coordinate per robot, all packed into one machine word.
struct Problem {
    pockets: Vec<Pocket>,
    /// Per robot, in robot order: the pocket it stands in and its starting cell within that pocket.
    start: Vec<(usize, usize)>,
    shift: Vec<u32>,
    mask: Vec<u128>,
    /// Robot pairs sharing a pocket: the only pairs that can ever occupy the same tile.
    sharing: Vec<(usize, usize)>,
    tables: Vec<PairTable>,
}

/// Bits needed to name one of `size` cells.
fn width_of(size: usize) -> u32 {
    (usize::BITS - size.saturating_sub(1).leading_zeros()).max(1)
}

/// Cut a region into pockets and pack the robots into them. `None` when a robot has no shelter to
/// walk to, when a pocket holds more robots than shelters, or when the joint state would not fit.
fn problem(region: &Region) -> Option<Problem> {
    let empty = Problem {
        pockets: Vec::new(),
        start: Vec::new(),
        shift: Vec::new(),
        mask: Vec::new(),
        sharing: Vec::new(),
        tables: Vec::new(),
    };
    if region.robots.is_empty() {
        return Some(empty);
    }

    let cells = region.rows * region.cols;
    let mut comp_of = vec![usize::MAX; cells];
    let mut comp_cells: Vec<Vec<usize>> = Vec::new();
    for cell in 0..cells {
        if !region.walkable[cell] || comp_of[cell] != usize::MAX {
            continue;
        }
        let id = comp_cells.len();
        comp_cells.push(Vec::new());
        comp_of[cell] = id;
        let mut queue = VecDeque::new();
        queue.push_back(cell);
        while let Some(cell) = queue.pop_front() {
            comp_cells[id].push(cell);
            for next in region.neighbours(cell) {
                if comp_of[next] == usize::MAX {
                    comp_of[next] = id;
                    queue.push_back(next);
                }
            }
        }
    }

    let shelter_set: std::collections::HashSet<usize> = region.shelters.iter().copied().collect();
    let mut local_of = vec![usize::MAX; cells];
    let mut pockets = Vec::new();
    let mut pocket_of_robot = vec![usize::MAX; region.robots.len()];
    let mut start_of_robot = vec![usize::MAX; region.robots.len()];

    for id in 0..comp_cells.len() {
        let robots: Vec<usize> = (0..region.robots.len())
            .filter(|&r| comp_of[region.robots[r]] == id)
            .collect();
        if robots.is_empty() {
            continue; // no robot can ever enter this component, shelters in it included
        }
        let shelters: Vec<usize> = region
            .shelters
            .iter()
            .copied()
            .filter(|&shelter| comp_of[shelter] == id)
            .collect();
        if shelters.is_empty() || robots.len() > shelters.len() {
            return None;
        }

        let mut list = comp_cells[id].clone();
        if list.len() > u16::MAX as usize {
            return None;
        }
        let shelter_at = list.iter().position(|&cell| cell == shelters[0])?;
        list.swap(0, shelter_at); // local 0 is a shelter
        for (index, &cell) in list.iter().enumerate() {
            local_of[cell] = index;
        }
        let size = list.len();

        let transition: [Vec<u16>; 4] = DIRECTIONS.map(|dir| {
            list.iter()
                .map(|&cell| local_of[step_cell(region, cell, dir)] as u16)
                .collect()
        });
        let mut predecessors: Vec<Vec<u16>> = vec![Vec::new(); size];
        for dir in DIRECTIONS {
            for (local, &target) in transition[dir.index()].iter().enumerate() {
                predecessors[target as usize].push(local as u16);
            }
        }
        for list in predecessors.iter_mut() {
            list.sort_unstable();
            list.dedup();
        }
        let is_shelter: Vec<bool> = list.iter().map(|&cell| shelter_set.contains(&cell)).collect();

        // A fill back from the shelters along `predecessors`: the instructions a lone robot needs.
        let mut to_shelter = vec![NEVER; size];
        let mut queue = VecDeque::new();
        for (local, &sheltered) in is_shelter.iter().enumerate() {
            if sheltered {
                to_shelter[local] = 0;
                queue.push_back(local);
            }
        }
        while let Some(cell) = queue.pop_front() {
            let next = to_shelter[cell] + 1;
            for &predecessor in &predecessors[cell] {
                if to_shelter[predecessor as usize] == NEVER {
                    to_shelter[predecessor as usize] = next;
                    queue.push_back(predecessor as usize);
                }
            }
        }

        let pocket_id = pockets.len();
        pockets.push(Pocket {
            cell_at: list.clone(),
            transition,
            predecessors,
            is_shelter,
            to_shelter,
        });
        for robot in robots {
            pocket_of_robot[robot] = pocket_id;
            start_of_robot[robot] = local_of[region.robots[robot]];
        }
        for &cell in &list {
            local_of[cell] = usize::MAX; // only one pocket needs the mapping live at a time
        }
    }

    let start: Vec<(usize, usize)> = (0..region.robots.len())
        .map(|robot| (pocket_of_robot[robot], start_of_robot[robot]))
        .collect();
    let widths: Vec<u32> = start
        .iter()
        .map(|&(pocket, _)| width_of(pockets[pocket].size()))
        .collect();
    if widths.iter().sum::<u32>() > MAX_STATE_BITS {
        return None;
    }
    let mut shift = Vec::with_capacity(widths.len());
    let mut mask = Vec::with_capacity(widths.len());
    let mut offset = 0u32;
    for &width in &widths {
        shift.push(offset);
        mask.push((1u128 << width) - 1);
        offset += width;
    }

    let mut sharing = Vec::new();
    for i in 0..start.len() {
        for j in i + 1..start.len() {
            if start[i].0 == start[j].0 {
                sharing.push((i, j));
            }
        }
    }

    // Pair tables, cheapest pair first until the budget is spent. Dropping a pair only makes the
    // heuristic weaker, never wrong.
    let mut pairs: Vec<(usize, usize, usize)> = Vec::new();
    for i in 0..start.len() {
        for j in i + 1..start.len() {
            pairs.push((
                pockets[start[i].0].size() * pockets[start[j].0].size(),
                i,
                j,
            ));
        }
    }
    pairs.sort_unstable();
    let mut tables = Vec::new();
    let mut spent = 0usize;
    for (cost, i, j) in pairs {
        if spent + cost > PAIR_TABLE_BUDGET {
            continue;
        }
        spent += cost;
        tables.push(build_pair_table(
            &pockets,
            start[i].0,
            start[j].0,
            i,
            j,
        ));
    }

    Some(Problem {
        pockets,
        start,
        shift,
        mask,
        sharing,
        tables,
    })
}

/// A backward fill over the product of two pockets, starting from the configurations where both
/// robots are parked. Read as "instructions left for this pair", it bounds the whole region below:
/// the other robots are only ever in the way, and deleting them cannot lengthen the word.
fn build_pair_table(
    pockets: &[Pocket],
    pocket_i: usize,
    pocket_j: usize,
    robot_i: usize,
    robot_j: usize,
) -> PairTable {
    let (a, b) = (&pockets[pocket_i], &pockets[pocket_j]);
    let width = b.size();
    let mut table = vec![NEVER; a.size() * width];
    let mut queue = VecDeque::new();
    for x in 0..a.size() {
        if !a.is_shelter[x] {
            continue;
        }
        for y in 0..b.size() {
            if b.is_shelter[y] {
                table[x * width + y] = 0;
                queue.push_back(x * width + y);
            }
        }
    }
    while let Some(cell) = queue.pop_front() {
        let (x, y) = (cell / width, cell % width);
        let next = table[cell] + 1;
        for dir in DIRECTIONS {
            let d = dir.index();
            for &px in &a.predecessors[x] {
                if a.transition[d][px as usize] != x as u16 {
                    continue;
                }
                for &py in &b.predecessors[y] {
                    // one instruction has to carry both robots along the same direction
                    if b.transition[d][py as usize] != y as u16 {
                        continue;
                    }
                    let from = px as usize * width + py as usize;
                    if table[from] == NEVER {
                        table[from] = next;
                        queue.push_back(from);
                    }
                }
            }
        }
    }
    PairTable {
        i: robot_i,
        j: robot_j,
        width,
        table,
    }
}

impl Problem {
    fn unpack(&self, state: u128, out: &mut [u16]) {
        for (i, (&shift, &mask)) in self.shift.iter().zip(self.mask.iter()).enumerate() {
            out[i] = ((state >> shift) & mask) as u16;
        }
    }

    fn pack(&self, coords: &[u16]) -> u128 {
        let mut state = 0u128;
        for (i, &value) in coords.iter().enumerate() {
            state |= (value as u128) << self.shift[i];
        }
        state
    }

    /// Broadcast one instruction over a packed state; the flag says whether any robot moved.
    fn advance(&self, state: u128, dir: Direction) -> (u128, bool) {
        let mut next = 0u128;
        let mut moved = false;
        for i in 0..self.start.len() {
            let local = ((state >> self.shift[i]) & self.mask[i]) as usize;
            let after = self.pockets[self.start[i].0].transition[dir.index()][local] as u128;
            moved |= after != local as u128;
            next |= after << self.shift[i];
        }
        (next, moved)
    }

    fn parked(&self, coords: &[u16]) -> bool {
        coords
            .iter()
            .zip(self.start.iter())
            .all(|(&local, &(pocket, _))| self.pockets[pocket].is_shelter[local as usize])
    }

    /// Robots sharing a pocket may not stand on one tile; robots in different pockets never can.
    fn collides(&self, coords: &[u16]) -> bool {
        self.sharing.iter().any(|&(i, j)| coords[i] == coords[j])
    }

    /// The maximum over the one-robot and two-robot relaxations of the work left. Each entry is a
    /// lower bound and each moves by at most one per instruction, so the maximum is consistent: a
    /// state that leaves the heap already carries its optimal cost.
    fn heuristic(&self, coords: &[u16]) -> u32 {
        let mut best = 0u32;
        for (i, &local) in coords.iter().enumerate() {
            let need = self.pockets[self.start[i].0].to_shelter[local as usize];
            if need == NEVER {
                return HOPELESS;
            }
            best = best.max(need as u32);
        }
        for table in &self.tables {
            let value =
                table.table[coords[table.i] as usize * table.width + coords[table.j] as usize];
            if value == NEVER {
                return HOPELESS;
            }
            best = best.max(value as u32);
        }
        best
    }

    /// A*, cheapest estimated total first and, among equal totals, the deepest state first.
    fn solve(&self) -> Option<Vec<Direction>> {
        if self.start.is_empty() {
            return Some(Vec::new());
        }
        let start_coords: Vec<u16> = self
            .start
            .iter()
            .map(|&(_, local)| local as u16)
            .collect();
        if self.parked(&start_coords) {
            return Some(Vec::new());
        }
        let start_state = self.pack(&start_coords);
        let estimate = self.heuristic(&start_coords);
        if estimate == HOPELESS {
            return None;
        }

        // Heap entries are `(u32::MAX - f, cost, state)`, so popping the maximum pops the smallest
        // estimate and, among ties, the state furthest along.
        let mut open: BinaryHeap<(u32, u32, u128)> = BinaryHeap::new();
        open.push((u32::MAX - estimate, 0u32, start_state));
        let mut best: HashMap<u128, u32> = HashMap::new();
        best.insert(start_state, 0);
        let mut parent: HashMap<u128, (u128, Direction)> = HashMap::new();

        let mut coords = vec![0u16; self.start.len()];
        let mut next_coords = vec![0u16; self.start.len()];

        while let Some((_estimate, cost, state)) = open.pop() {
            if best.get(&state) != Some(&cost) {
                continue; // superseded by a cheaper way to reach this state
            }
            self.unpack(state, &mut coords);
            if self.parked(&coords) {
                return Some(self.word(&parent, state, start_state));
            }
            for &dir in DIRECTIONS.iter() {
                let (next, moved) = self.advance(state, dir);
                if !moved {
                    continue; // an instruction that moves nobody is never in a shortest word
                }
                if let Some(&seen) = best.get(&next) {
                    if seen <= cost + 1 {
                        continue;
                    }
                }
                self.unpack(next, &mut next_coords);
                if self.collides(&next_coords) {
                    continue;
                }
                let need = self.heuristic(&next_coords);
                if need == HOPELESS {
                    continue;
                }
                best.insert(next, cost + 1);
                parent.insert(next, (state, dir));
                open.push((u32::MAX - (cost + 1 + need), cost + 1, next));
            }
        }
        None
    }

    /// Walk the parent links back from the accepting state to recover the instruction word.
    fn word(
        &self,
        parent: &HashMap<u128, (u128, Direction)>,
        goal: u128,
        start: u128,
    ) -> Vec<Direction> {
        let mut plan = Vec::new();
        let mut current = goal;
        while current != start {
            let (previous, dir) = parent[&current];
            plan.push(dir);
            current = previous;
        }
        plan.reverse();
        plan
    }
}

/// A shortest instruction word that leaves every robot of the region on a shelter, or `None` when no
/// such word exists.
pub fn broadcast_plan(region: &Region) -> Option<Vec<Direction>> {
    let plan = problem(region)?.solve()?;
    debug_assert!(
        simulate(region, &plan).map_or(false, |end| {
            let shelters: std::collections::HashSet<usize> =
                region.shelters.iter().copied().collect();
            end.iter().all(|cell| shelters.contains(cell))
        }),
        "the plan returned does not park every robot"
    );
    Some(plan)
}

/// Fewest broadcast instructions that put every robot on a shelter, or `None` if that is impossible.
pub fn min_broadcast_instructions(region: &Region) -> Option<usize> {
    broadcast_plan(region).map(|plan| plan.len())
}

/// The product of every region's broadcast minimum; `None` when some region cannot be solved.
/// Regions without robots are left out rather than multiplying the product away.
pub fn broadcast_product_of_regions(text: &str) -> Option<u128> {
    let mut product: u128 = 1;
    for region in parse_regions(text) {
        let instructions = min_broadcast_instructions(&region)?;
        if region.robots.is_empty() {
            continue;
        }
        product *= instructions as u128;
    }
    Some(product)
}
