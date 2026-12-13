//! Shared library: schematic parsing, the hierarchical portal-model solver,
//! and an explicit portal-graph reference solver used by the tests.
//!
//! Model: every room blueprint has exactly one opening per side (verified by
//! tests), so blocks at every recursion level touch their neighbours only at
//! aligned middle-of-side doorways. For each room `n` and level `k` we keep a
//! 4x4 matrix of minimum doorway-to-doorway step counts. Level 0 comes from
//! BFS on the blueprints; level k comes from Dijkstra on a reduced graph of
//! the template cells whose intra-cell edges are the children matrices and
//! whose inter-cell seam edges have weight 1.

use std::collections::BinaryHeap;
use std::cmp::Reverse;

/// Distance sentinel: "unreachable". Kept well below u64::MAX so additions
/// never overflow; any finite distance in this puzzle is far below this.
pub const INF: u64 = u64::MAX / 4;

/// Side indices.
pub const LEFT: usize = 0;
pub const RIGHT: usize = 1;
pub const TOP: usize = 2;
pub const BOTTOM: usize = 3;

/// 4x4 doorway-to-doorway distance matrix, indexed `[from_side][to_side]`.
pub type Dist = [[u64; 4]; 4];

/// A parsed schematic: a catalogue of room types.
pub struct Schematic {
    /// Side length of template and blueprint grids.
    pub s: usize,
    /// Room identifier per index.
    pub names: Vec<char>,
    /// Identifier (ASCII) -> room index.
    pub name_to_idx: [Option<usize>; 128],
    /// Per room: S*S template cells as room indices, row-major (y, x).
    pub templates: Vec<Vec<u8>>,
    /// Per room: S*S wall flags, row-major; true = wall.
    pub walls: Vec<Vec<bool>>,
}

impl Schematic {
    pub fn room_count(&self) -> usize {
        self.names.len()
    }

    pub fn room_index(&self, name: char) -> Option<usize> {
        self.name_to_idx.get(name as usize).copied().flatten()
    }
}

/// Parse a schematic text into a [`Schematic`].
///
/// Layout: blank-line separated chunks; a header chunk (`Room "X":`), then
/// the template chunk of S lines, then the blueprint chunk of S lines,
/// repeating per room.
pub fn parse_schematic(text: &str) -> Schematic {
    let mut chunks: Vec<Vec<&str>> = Vec::new();
    let mut cur: Vec<&str> = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            if !cur.is_empty() {
                chunks.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push(line);
        }
    }
    if !cur.is_empty() {
        chunks.push(cur);
    }

    let mut names: Vec<char> = Vec::new();
    let mut name_to_idx: [Option<usize>; 128] = [None; 128];
    let mut raw_templates: Vec<Vec<&str>> = Vec::new();
    let mut raw_walls: Vec<Vec<&str>> = Vec::new();
    let mut s: Option<usize> = None;

    let mut i = 0;
    while i < chunks.len() {
        let header = &chunks[i];
        assert!(header.len() == 1, "room header must be a single line");
        let line = header[0];
        let name = line
            .strip_prefix("Room \"")
            .and_then(|rest| rest.strip_suffix("\":"))
            .and_then(|id| {
                let mut it = id.chars();
                let c = it.next()?;
                (it.next().is_none() && c.is_ascii()).then_some(c)
            })
            .unwrap_or_else(|| panic!("bad room header: {line:?}"));
        let tmpl = chunks.get(i + 1).expect("template chunk after header");
        let blue = chunks.get(i + 2).expect("blueprint chunk after header");
        let size = tmpl[0].len();
        match s {
            None => s = Some(size),
            Some(prev) => assert_eq!(prev, size, "uniform S expected"),
        }
        assert!(tmpl.iter().all(|l| l.len() == size) && tmpl.len() == size);
        assert!(blue.iter().all(|l| l.len() == size) && blue.len() == size);
        let idx = names.len();
        names.push(name);
        name_to_idx[name as usize] = Some(idx);
        raw_templates.push(tmpl.clone());
        raw_walls.push(blue.clone());
        i += 3;
    }

    let s = s.expect("at least one room");
    let mut templates = Vec::new();
    let mut walls = Vec::new();
    for (t, b) in raw_templates.iter().zip(raw_walls.iter()) {
        let mut cells = Vec::with_capacity(s * s);
        for line in t {
            for c in line.chars() {
                let ti = name_to_idx[c as usize]
                    .unwrap_or_else(|| panic!("undefined room {c:?} in template"));
                cells.push(ti as u8);
            }
        }
        let mut flags = Vec::with_capacity(s * s);
        for line in b {
            for c in line.chars() {
                flags.push(match c {
                    '#' => true,
                    '.' => false,
                    other => panic!("bad blueprint char {other:?}"),
                });
            }
        }
        templates.push(cells);
        walls.push(flags);
    }

    Schematic {
        s,
        names,
        name_to_idx,
        templates,
        walls,
    }
}

/// Open (non-wall) cells on a blueprint side, as (x, y) cell coordinates.
fn side_cells(s: usize, walls: &[bool], side: usize) -> Vec<(usize, usize)> {
    (0..s)
        .filter_map(|i| {
            let (x, y) = match side {
                LEFT => (0, i),
                RIGHT => (s - 1, i),
                TOP => (i, 0),
                BOTTOM => (i, s - 1),
                _ => unreachable!(),
            };
            (!walls[y * s + x]).then_some((x, y))
        })
        .collect()
}

/// BFS over one blueprint from multiple zero-distance sources; returns the
/// distance grid (INF for walls/unreached cells).
fn blueprint_bfs(s: usize, walls: &[bool], sources: &[(usize, usize)]) -> Vec<u64> {
    let mut dist = vec![INF; s * s];
    let mut queue = std::collections::VecDeque::new();
    for &(x, y) in sources {
        dist[y * s + x] = 0;
        queue.push_back((x, y));
    }
    while let Some((x, y)) = queue.pop_front() {
        let d = dist[y * s + x] + 1;
        let mut step = |nx: usize, ny: usize| {
            if !walls[ny * s + nx] && dist[ny * s + nx] == INF {
                dist[ny * s + nx] = d;
                queue.push_back((nx, ny));
            }
        };
        if x > 0 {
            step(x - 1, y);
        }
        if x + 1 < s {
            step(x + 1, y);
        }
        if y > 0 {
            step(x, y - 1);
        }
        if y + 1 < s {
            step(x, y + 1);
        }
    }
    dist
}

/// Level-0 doorway distance matrices: one per room, from BFS on blueprints.
pub fn level0(sch: &Schematic) -> Vec<Dist> {
    let s = sch.s;
    (0..sch.room_count())
        .map(|r| {
            let walls = &sch.walls[r];
            let portals: Vec<Vec<(usize, usize)>> =
                (0..4).map(|side| side_cells(s, walls, side)).collect();
            let mut m: Dist = [[INF; 4]; 4];
            for from in 0..4 {
                let dist = blueprint_bfs(s, walls, &portals[from]);
                for to in 0..4 {
                    m[from][to] = portals[to]
                        .iter()
                        .map(|&(x, y)| dist[y * s + x])
                        .min()
                        .unwrap_or(INF);
                }
            }
            m
        })
        .collect()
}

/// Node id helpers for a grid of cells with 4 side-nodes per cell.
#[inline]
fn node(x: usize, y: usize, side: usize, cells_per_side: usize) -> usize {
    ((y * cells_per_side) + x) * 4 + side
}

/// Boundary node ids of one side of a `cells_per_side`^2 cell grid.
fn boundary_nodes(side: usize, n: usize) -> Vec<usize> {
    (0..n)
        .map(|i| match side {
            LEFT => node(0, i, LEFT, n),
            RIGHT => node(n - 1, i, RIGHT, n),
            TOP => node(i, 0, TOP, n),
            BOTTOM => node(i, n - 1, BOTTOM, n),
            _ => unreachable!(),
        })
        .collect()
}

/// One multi-source Dijkstra over the reduced graph whose cells carry the
/// distance matrices `cell_mat`; `cell_type` maps cell index (row-major) to
/// the matrix index. Returns distances for all `4 * n * n` side-nodes.
fn reduced_dijkstra(
    n: usize,
    cell_type: &[u8],
    cell_mat: &[Dist],
    sources: &[usize],
) -> Vec<u64> {
    let mut dist = vec![INF; 4 * n * n];
    let mut heap: BinaryHeap<Reverse<(u64, u32)>> = BinaryHeap::new();
    for &src in sources {
        dist[src] = 0;
        heap.push(Reverse((0, src as u32)));
    }
    while let Some(Reverse((d, id))) = heap.pop() {
        let id = id as usize;
        if d != dist[id] {
            continue;
        }
        let cell = id / 4;
        let side = id % 4;
        let (x, y) = (cell % n, cell / n);
        let m = &cell_mat[cell_type[cell] as usize];
        // intra-cell: doorway-to-doorway through the cell's interior
        for other in 0..4 {
            let w = m[side][other];
            if w < INF {
                relax(&mut dist, &mut heap, node(x, y, other, n), d + w);
            }
        }
        // inter-cell: unit-cost seam to the aligned doorway of the neighbour
        match side {
            LEFT if x > 0 => relax(&mut dist, &mut heap, node(x - 1, y, RIGHT, n), d + 1),
            RIGHT if x + 1 < n => relax(&mut dist, &mut heap, node(x + 1, y, LEFT, n), d + 1),
            TOP if y > 0 => relax(&mut dist, &mut heap, node(x, y - 1, BOTTOM, n), d + 1),
            BOTTOM if y + 1 < n => relax(&mut dist, &mut heap, node(x, y + 1, TOP, n), d + 1),
            _ => {}
        }
    }
    dist
}

#[inline]
fn relax(
    dist: &mut [u64],
    heap: &mut BinaryHeap<Reverse<(u64, u32)>>,
    id: usize,
    d: u64,
) {
    if d < dist[id] {
        dist[id] = d;
        heap.push(Reverse((d, id as u32)));
    }
}

/// Compute the level-`k` matrices for all rooms from the level-`k-1`
/// matrices: block B(n, k) tiles its template's S x S cells with the
/// children's level-`k-1` blocks.
fn next_level(sch: &Schematic, child: &[Dist]) -> Vec<Dist> {
    let s = sch.s;
    (0..sch.room_count())
        .map(|r| {
            let cell_type = &sch.templates[r];
            let mut m: Dist = [[INF; 4]; 4];
            for from in 0..4 {
                let dist = reduced_dijkstra(s, cell_type, child, &boundary_nodes(from, s));
                for to in 0..4 {
                    m[from][to] = boundary_nodes(to, s)
                        .iter()
                        .map(|&b| dist[b])
                        .min()
                        .unwrap_or(INF);
                }
            }
            m
        })
        .collect()
}

/// Build every level from 0 up to `max_level`.
fn levels_up_to(sch: &Schematic, max_level: usize) -> Vec<Vec<Dist>> {
    let mut levels: Vec<Vec<Dist>> = vec![level0(sch)];
    for _ in 1..=max_level {
        let child = levels.last().unwrap();
        levels.push(next_level(sch, child));
    }
    levels
}

/// Hierarchical solver: shortest path from any empty cell in the leftmost
/// column to any empty cell in the rightmost column of the map obtained by
/// starting from `start`, performing `expansions` recursive expansions and
/// then mundane deployment. Returns `None` if unreachable.
pub fn solve(sch: &Schematic, start: char, expansions: usize) -> Option<u64> {
    let start = sch.room_index(start)?;
    // After `expansions` expansions the material grid's deployment equals
    // the block B(start, expansions + 1).
    let levels = levels_up_to(sch, expansions + 1);
    let m = levels[expansions + 1][start];
    (m[LEFT][RIGHT] < INF).then_some(m[LEFT][RIGHT])
}

/// Materialize the name grid after `expansions` recursive expansions:
/// side S^(e+1) cells, each a room index.
fn expand_names(sch: &Schematic, start: usize, expansions: usize) -> (Vec<u8>, usize) {
    let s = sch.s;
    let mut grid: Vec<u8> = sch.templates[start].clone();
    let mut n = s; // current side length, in cells
    for _ in 0..expansions {
        let new_n = n * s;
        let mut next = vec![0u8; new_n * new_n];
        for y in 0..n {
            for x in 0..n {
                let t = &sch.templates[grid[y * n + x] as usize];
                for dy in 0..s {
                    let row = (y * s + dy) * new_n;
                    for dx in 0..s {
                        next[row + x * s + dx] = t[dy * s + dx];
                    }
                }
            }
        }
        grid = next;
        n = new_n;
    }
    (grid, n)
}

/// Reference solver: materializes the expanded name grid and runs Dijkstra
/// over the explicit portal graph (4 doorway nodes per material cell,
/// intra-cell edges from the blueprints, unit seam edges). Only feasible for
/// small expansion counts; used by tests to validate [`solve`].
pub fn reference_distance(sch: &Schematic, start: char, expansions: usize) -> Option<u64> {
    let start = sch.room_index(start)?;
    let (grid, n) = expand_names(sch, start, expansions);
    let m0 = level0(sch);
    let dist = reduced_dijkstra(n, &grid, &m0, &boundary_nodes(LEFT, n));
    let best = boundary_nodes(RIGHT, n)
        .iter()
        .map(|&b| dist[b])
        .min()
        .unwrap_or(INF);
    (best < INF).then_some(best)
}
