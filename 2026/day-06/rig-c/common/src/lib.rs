//! Obscured Airfield: recover a square grid embedding from a wire listing.
//!
//! The manual is the adjacency list of a graph known to be an `n` by `n` grid graph.
//! A grid layout is recovered from adjacency alone: two neighbours of a light are
//! opposite (collinear through it) iff they share exactly one common neighbour — the
//! light itself — and perpendicular iff they share two (the light and the diagonal
//! cell). "Continue straight" is therefore a local rule, and maximal straight walks are
//! exactly the rows and columns.

use itertools::Itertools;
use rustc_hash::FxHashMap;
use std::collections::VecDeque;

/// A light ID as written in the manual.
pub type LightId = u32;
/// A light's internal index into `Graph::ids` / `Graph::adj`.
pub type Node = u32;

/// A wire network: `ids[i]` is the input ID of internal node `i`, `adj[i]` its neighbours.
pub struct Graph {
    ids: Vec<LightId>,
    adj: Vec<Vec<Node>>,
}

/// A placement of every light on an `n` by `n` board: `grid[y * n + x]` is the light at
/// column `x`, row `y`.
pub struct Embedding {
    pub n: usize,
    pub grid: Vec<Node>,
}

impl Graph {
    pub fn len(&self) -> usize {
        self.ids.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    pub fn light_of(&self, v: Node) -> LightId {
        self.ids[v as usize]
    }

    pub fn node_of(&self, id: LightId) -> Option<Node> {
        self.ids
            .binary_search(&id)
            .ok()
            .map(|p| p as Node)
    }

    pub fn neighbours(&self, v: Node) -> &[Node] {
        &self.adj[v as usize]
    }

    pub fn degree(&self, v: Node) -> usize {
        self.adj[v as usize].len()
    }

    /// Number of undirected edges.
    pub fn edge_count(&self) -> usize {
        self.adj.iter().map(|a| a.len()).sum::<usize>() / 2
    }

    /// How many vertices have each degree, indexed by degree.
    pub fn degree_histogram(&self) -> Vec<usize> {
        let widest = self.adj.iter().map(|a| a.len()).max().unwrap_or(0);
        let mut hist = vec![0usize; widest + 1];
        for a in &self.adj {
            hist[a.len()] += 1;
        }
        hist
    }

    /// The degree-2 vertices — the four corners of the grid — as input IDs, ascending.
    pub fn corner_ids(&self) -> Vec<LightId> {
        (0..self.ids.len() as Node)
            .filter(|&v| self.degree(v) == 2)
            .map(|v| self.light_of(v))
            .collect()
    }

    /// Breadth-first hop counts from `from` to every light.
    pub fn bfs(&self, from: Node) -> Vec<u32> {
        let mut dist = vec![u32::MAX; self.ids.len()];
        dist[from as usize] = 0;
        let mut queue = VecDeque::new();
        queue.push_back(from);
        while let Some(v) = queue.pop_front() {
            let next = dist[v as usize] + 1;
            for &w in self.neighbours(v) {
                if dist[w as usize] == u32::MAX {
                    dist[w as usize] = next;
                    queue.push_back(w);
                }
            }
        }
        dist
    }

    /// The light whose cell is `x` columns and `y` rows from the layout's anchor.
    pub fn at(&self, e: &Embedding, x: usize, y: usize) -> LightId {
        self.light_of(e.at(x, y))
    }
}

impl Embedding {
    pub fn at(&self, x: usize, y: usize) -> Node {
        self.grid[y * self.n + x]
    }

    /// `(x, y)` of a light, if it was placed.
    pub fn cell_of(&self, v: Node) -> Option<[usize; 2]> {
        self.grid
            .iter()
            .position(|&c| c == v)
            .map(|p| [p % self.n, p / self.n])
    }
}

/// Parse an instruction manual: `ID-NEIGH,NEIGH,...` per line, connections undirected.
/// A light may appear only as somebody else's neighbour, so the vertex set is every ID
/// on either side of a dash; a pair named from both sides is one edge.
pub fn parse(manual: &str) -> Graph {
    let mut ids: Vec<LightId> = Vec::new();
    let mut pairs: Vec<(LightId, LightId)> = Vec::new();
    for line in manual.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let (head, tail) = match line.split_once('-') {
            Some(halves) => halves,
            None => {
                ids.push(line.parse().expect("light id"));
                continue;
            }
        };
        let a: LightId = head.trim().parse().expect("light id");
        ids.push(a);
        for token in tail.split(',') {
            let token = token.trim();
            if token.is_empty() {
                continue;
            }
            let b: LightId = token.parse().expect("neighbour id");
            ids.push(b);
            pairs.push((a, b));
        }
    }

    ids.sort_unstable();
    ids.dedup();
    let index: FxHashMap<LightId, Node> = ids
        .iter()
        .copied()
        .enumerate()
        .map(|(i, id)| (id, i as Node))
        .collect();

    let mut adj = vec![Vec::new(); ids.len()];
    for (a, b) in pairs {
        let (u, v) = (index[&a], index[&b]);
        if u == v {
            continue;
        }
        adj[u as usize].push(v);
        adj[v as usize].push(u);
    }
    for list in &mut adj {
        list.sort_unstable();
        list.dedup();
    }

    Graph { ids, adj }
}

/// How many neighbours `a` and `b` have in common; each list holds at most four.
fn common(g: &Graph, a: Node, b: Node) -> usize {
    let (x, y) = (g.neighbours(a), g.neighbours(b));
    let (mut i, mut j, mut hits) = (0, 0, 0);
    while i < x.len() && j < y.len() {
        match x[i].cmp(&y[j]) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                hits += 1;
                i += 1;
                j += 1;
            }
        }
    }
    hits
}

/// The unique neighbour of `v` lying straight through from `prev`, or `None` when
/// continuing past `v` would leave the grid.
fn straight(g: &Graph, v: Node, prev: Node) -> Option<Node> {
    g.neighbours(v)
        .iter()
        .copied()
        .filter(|&w| w != prev && common(g, prev, w) == 1)
        .exactly_one()
        .ok()
}

/// A maximal straight walk `start, next, ...` — one full row or column of the grid.
pub fn walk(g: &Graph, start: Node, next: Node) -> Vec<Node> {
    let mut line = vec![start, next];
    let (mut prev, mut cur) = (start, next);
    while let Some(w) = straight(g, cur, prev) {
        line.push(w);
        prev = cur;
        cur = w;
    }
    line
}

/// Lay the grid out, anchoring the corner `corner` at `(0, 0)` and walking the boundary
/// line through its numerically-first neighbour out along the X axis. The choice of
/// corner and of axis is arbitrary: the layout is unique up to the symmetries of the
/// square, all of which fix the centre.
pub fn embed_from(g: &Graph, corner: LightId) -> Embedding {
    let c = g.node_of(corner).expect("unknown light");
    assert_eq!(g.degree(c), 2, "the anchor must be a corner");

    let row0 = walk(g, c, *g.neighbours(c).first().expect("a corner has neighbours"));
    let n = row0.len();
    assert!(n >= 3, "the shared-neighbour rule needs at least a 3x3 grid");
    assert_eq!(
        n * n,
        g.len(),
        "the boundary line length must square to the number of lights"
    );
    for &neighbour in g.neighbours(c) {
        assert_eq!(walk(g, c, neighbour).len(), n, "lines from a corner disagree");
    }

    let mut grid: Vec<Option<Node>> = vec![None; n * n];
    let mut on_row0 = vec![false; g.len()];
    for (i, &v) in row0.iter().enumerate() {
        grid[i] = Some(v); // row y = 0
        on_row0[v as usize] = true;
    }

    for i in 0..n {
        let s = row0[i];
        // `row0` is a boundary line, so exactly one neighbour steps into the grid.
        let inner: Vec<Node> = g
            .neighbours(s)
            .iter()
            .copied()
            .filter(|&w| !on_row0[w as usize])
            .collect();
        assert_eq!(inner.len(), 1, "expected one wire leaving the boundary line");
        // The walk starts back on the axis light, which already holds cell (i, 0).
        let column = walk(g, s, inner[0]);
        assert_eq!(column.len(), n, "a column came up short");
        for (j, &v) in column.iter().enumerate().skip(1) {
            let cell = j * n + i;
            assert!(grid[cell].is_none(), "two lights in cell {i},{j}");
            grid[cell] = Some(v);
        }
    }

    let grid = grid
        .into_iter()
        .map(|c| c.expect("a cell was left empty"))
        .collect();
    Embedding { n, grid }
}

/// Lay the grid out from a manual, anchoring at the lowest-numbered corner.
pub fn embed(manual: &str) -> Embedding {
    anchored_at_first_corner(&parse(manual))
}

fn anchored_at_first_corner(g: &Graph) -> Embedding {
    let corner = *g.corner_ids().first().expect("no corner: not a grid");
    embed_from(g, corner)
}

/// Does `e` place the lights exactly as the wires require: every light in one cell, every
/// wire a single orthogonal step, and each cell wired to all of its in-board neighbours?
pub fn is_valid_embedding(g: &Graph, e: &Embedding) -> bool {
    if g.len() != e.n * e.n || e.grid.len() != e.n * e.n {
        return false;
    }
    let mut placed = vec![false; g.len()];
    for &v in &e.grid {
        if v as usize >= g.len() || std::mem::replace(&mut placed[v as usize], true) {
            return false;
        }
    }
    for v in 0..g.len() as Node {
        let [x, y] = e.cell_of(v).expect("light not placed");
        for &w in g.neighbours(v) {
            let [x2, y2] = e.cell_of(w).expect("light not placed");
            let step = (x as i64 - x2 as i64).abs() + (y as i64 - y2 as i64).abs();
            if step != 1 {
                return false;
            }
        }
        let expected = usize::from(x > 0)
            + usize::from(x + 1 < e.n)
            + usize::from(y > 0)
            + usize::from(y + 1 < e.n);
        if g.degree(v) != expected {
            return false;
        }
    }
    true
}

/// A position on the oriented board, `[x, y]`, in the puzzle's coordinate system.
pub type Point = [i64; 2];

/// One symmetry of the square lattice, as a `2 x 2` signed permutation matrix `M`,
/// acting by `q = M * p`. Applying one of these to a recovered layout is the only freedom
/// the wire listing leaves, so part 2 amounts to choosing which one.
pub type Orientation = [[i64; 2]; 2];

/// The eight symmetries of the square: `(x, y)` and `(y, x)`, each with both signs —
/// generated so that none can be omitted or mistyped, and all eight distinct.
pub fn dihedrals() -> Vec<Orientation> {
    let mut out = Vec::new();
    for swap in [false, true] {
        for sx in [1i64, -1] {
            for sy in [1i64, -1] {
                out.push(if swap {
                    [[0, sx], [sy, 0]]
                } else {
                    [[sx, 0], [0, sy]]
                });
            }
        }
    }
    debug_assert_eq!(out.len(), 8);
    out
}

/// `M * p`.
pub fn apply(m: Orientation, p: Point) -> Point {
    [
        m[0][0] * p[0] + m[0][1] * p[1],
        m[1][0] * p[0] + m[1][1] * p[1],
    ]
}

/// The orientations that carry the local cells onto the anchor requirement: `M` survives iff
/// it sends every anchor difference `p_i - p_0` to the required `T_i - T_0`. Differences
/// alone, because the translation that would place them is still unknown. Two anchors fix a
/// rigid motion up to its mirror; the third anchor settles that.
pub fn orientations_matching(
    cells: &dyn Fn(LightId) -> Point,
    anchors: &[(LightId, Point)],
) -> Vec<Orientation> {
    assert!(!anchors.is_empty(), "at least one anchor is needed");
    let local: Vec<Point> = anchors.iter().map(|&(id, _)| cells(id)).collect();
    let want: Vec<Point> = anchors.iter().map(|&(_, at)| at).collect();
    dihedrals()
        .into_iter()
        .filter(|&m| {
            (1..anchors.len()).all(|i| {
                let d = [local[i][0] - local[0][0], local[i][1] - local[0][1]];
                let t = [want[i][0] - want[0][0], want[i][1] - want[0][1]];
                apply(m, d) == t
            })
        })
        .collect()
}

/// The local cell of a light, as signed coordinates, or `None` if the manual has no such light.
fn cell_of_id(g: &Graph, e: &Embedding, id: LightId) -> Option<Point> {
    let [x, y] = e.cell_of(g.node_of(id)?)?;
    Some([x as i64, y as i64])
}

/// The coordinate of `query` once the layout described by `manual` is flipped, rotated and
/// slid so that the anchor lights sit on their required coordinates.
pub fn position_of(
    manual: &str,
    anchors: &[(LightId, Point)],
    query: LightId,
) -> Option<Point> {
    assert!(
        anchors.len() >= 3,
        "three anchors are needed to fix an orientation"
    );
    let g = parse(manual);
    let e = anchored_at_first_corner(&g);
    debug_assert!(is_valid_embedding(&g, &e), "the layout is not the grid");

    let cell = |id: LightId| -> Point {
        cell_of_id(&g, &e, id).unwrap_or_else(|| panic!("light {id} is not in the manual"))
    };
    for &(id, _) in anchors {
        assert!(cell_of_id(&g, &e, id).is_some(), "anchor light {id} is missing");
    }
    assert!(cell_of_id(&g, &e, query).is_some(), "light {query} is missing");
    // Non-collinear anchors: without this the orientation would be under-determined.
    let (d1, d2) = (
        [cell(anchors[1].0)[0] - cell(anchors[0].0)[0], cell(anchors[1].0)[1] - cell(anchors[0].0)[1]],
        [cell(anchors[2].0)[0] - cell(anchors[0].0)[0], cell(anchors[2].0)[1] - cell(anchors[0].0)[1]],
    );
    assert_ne!(
        d1[0] * d2[1] - d1[1] * d2[0],
        0,
        "anchors {} , {} , {} are collinear: the orientation is not determined",
        anchors[0].0,
        anchors[1].0,
        anchors[2].0
    );

    let fits = orientations_matching(&cell, anchors);
    assert_eq!(
        fits.len(),
        1,
        "the anchors must pick exactly one orientation, {} fitted",
        fits.len()
    );
    let m = fits[0];
    let anchor = apply(m, cell(anchors[0].0));
    let t = [anchors[0].1[0] - anchor[0], anchors[0].1[1] - anchor[1]];
    let q = apply(m, cell(query));
    Some([q[0] + t[0], q[1] + t[1]])
}

/// The ID of the light exactly in the middle of the grid described by a manual.
pub fn middle_id(manual: &str) -> LightId {
    let g = parse(manual);
    let e = anchored_at_first_corner(&g);
    debug_assert!(is_valid_embedding(&g, &e), "the layout is not the grid");
    g.at(&e, e.n / 2, e.n / 2)
}

