//! Advent of Code 2026 - Day 6: Obscured Airfield.
//!
//! The instruction manual describes an unlabeled square grid of lights through its wire
//! connections only. Part 1 asks for the id of the light sitting exactly in the middle of
//! the grid; part 2 orients the recovered board with three anchor lights (a flip, a
//! rotation and the wire spacing) and reports the plane coordinates of a chosen light.

use std::collections::{BTreeSet, HashMap, VecDeque};

/// Undirected wire graph. `ids[i]` is the light id of internal node `i`.
pub struct Graph {
    pub ids: Vec<usize>,
    lookup: HashMap<usize, usize>,
    pub adj: Vec<Vec<usize>>,
}

impl Graph {
    pub fn len(&self) -> usize {
        self.ids.len()
    }

    /// True when nothing is wired at all (never true for a real manual).
    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    /// Internal index of a light id, `usize::MAX` when the id is unknown.
    pub fn index_of(&self, id: &usize) -> usize {
        self.lookup.get(id).copied().unwrap_or(usize::MAX)
    }

    pub fn degree(&self, i: usize) -> usize {
        self.adj[i].len()
    }

    /// Number of wires (undirected edges).
    pub fn edges(&self) -> usize {
        self.adj.iter().map(|a| a.len()).sum::<usize>() / 2
    }

    /// Nodes with the given degree, in internal index order.
    pub fn nodes_with_degree(&self, d: usize) -> Vec<usize> {
        (0..self.len()).filter(|&i| self.adj[i].len() == d).collect()
    }

    /// Breadth-first distances from `src`; `usize::MAX` marks unreachable.
    pub fn bfs(&self, src: usize) -> Vec<usize> {
        let mut dist = vec![usize::MAX; self.len()];
        dist[src] = 0;
        let mut queue = VecDeque::new();
        queue.push_back(src);
        while let Some(u) = queue.pop_front() {
            for &v in &self.adj[u] {
                if dist[v] == usize::MAX {
                    dist[v] = dist[u] + 1;
                    queue.push_back(v);
                }
            }
        }
        dist
    }
}

/// `ID-a,b,c` lines -> undirected simple graph. Ids that only ever appear on the right
/// hand side still become nodes, and every wire is inserted in both directions.
pub fn parse_input(input: &str) -> Graph {
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    let mut ids: BTreeSet<usize> = BTreeSet::new();
    for line in input.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let (head, rest) = line
            .split_once('-')
            .unwrap_or_else(|| panic!("malformed manual line: {line:?}"));
        let a: usize = head.trim().parse().unwrap_or_else(|_| panic!("bad id in {line:?}"));
        ids.insert(a);
        let rest = rest.trim();
        if rest.is_empty() {
            continue;
        }
        for tok in rest.split(',') {
            let b: usize = tok.trim().parse().unwrap_or_else(|_| panic!("bad id in {line:?}"));
            ids.insert(b);
            pairs.push((a, b));
        }
    }
    let ids: Vec<usize> = ids.into_iter().collect();
    let lookup: HashMap<usize, usize> =
        ids.iter().copied().enumerate().map(|(i, id)| (id, i)).collect();
    let mut sets = vec![BTreeSet::new(); ids.len()];
    for (a, b) in pairs {
        let (ia, ib) = (lookup[&a], lookup[&b]);
        assert_ne!(ia, ib, "light {a} wired to itself");
        sets[ia].insert(ib);
        sets[ib].insert(ia);
    }
    Graph { ids, lookup, adj: sets.into_iter().map(|s| s.into_iter().collect()).collect() }
}

/// Integer square root, used to recover the grid side from the light count.
/// Side length of a `lights`-cell square grid, `None` when the count is not a square.
/// Pure integer arithmetic (integer sqrt by Newton iteration), so no rounding and no
/// float formatting can creep into the answer.
pub fn grid_side(lights: usize) -> Option<usize> {
    if lights < 9 {
        return None;
    }
    let mut root = lights;
    let mut next = (root + 1) / 2;
    while next < root {
        root = next;
        next = (root + lights / root) / 2;
    }
    if root >= 3 && root * root == lights {
        Some(root)
    } else {
        None
    }
}

/// The four corners of the grid: in a plain square grid they are exactly the
/// degree-2 lights.
pub fn corners(g: &Graph, side: usize) -> Vec<usize> {
    let expected_deg2 = 4;
    let got = g.nodes_with_degree(2);
    assert_eq!(got.len(), expected_deg2, "a {side}x{side} grid has 4 corners");
    assert_eq!(
        g.nodes_with_degree(3).len(),
        4 * (side - 2),
        "rim lights must have degree 3"
    );
    assert_eq!(
        g.nodes_with_degree(4).len(),
        (side - 2) * (side - 2),
        "inner lights must have degree 4"
    );
    assert_eq!(g.edges(), 2 * side * (side - 1), "grid wire count");
    got
}

/// Method A: the centre is the only light whose distance to all four corners is equal.
pub fn centre_by_corner_distances(g: &Graph, side: usize) -> usize {
    let corners = corners(g, side);
    let dists: Vec<Vec<usize>> = corners.iter().map(|&c| g.bfs(c)).collect();
    let mut hits: Vec<usize> = Vec::new();
    for i in 0..g.len() {
        if dists[1..].iter().all(|d| d[i] == dists[0][i]) {
            hits.push(i);
        }
    }
    assert_eq!(hits.len(), 1, "the middle cell must be unique");
    hits[0]
}

/// Method B: rebuild (row, col) for every light from the wire graph alone.
///
/// Two *adjacent* corners give two distance fields; along a wire d1 always rises,
/// while d2 rises only for one of the two grid directions, which splits the wires
/// into rows and columns.
pub fn embed(g: &Graph, side: usize) -> Vec<(usize, usize)> {
    let corner_list = corners(g, side);
    let a1 = corner_list[0];
    let d1 = g.bfs(a1);
    let a2 = *corner_list
        .iter()
        .find(|&&c| c != a1 && d1[c] == side - 1)
        .expect("an adjacent corner at distance side-1");
    let d2 = g.bfs(a2);
    assert_eq!(d1[a2], side - 1, "chosen corners must be neighbours along a side");

    // Classify wires: row wires (d2 falls while d1 rises) vs column wires.
    let mut row_parent = Parent::new(g.len());
    let mut col_parent = Parent::new(g.len());
    for u in 0..g.len() {
        for &v in &g.adj[u] {
            if u >= v {
                continue; // each wire once
            }
            let (lo, hi) = if d1[u] < d1[v] { (u, v) } else { (v, u) };
            assert_ne!(d1[lo], d1[hi]);
            assert_ne!(d2[lo], d2[hi]);
            if d2[lo] > d2[hi] {
                row_parent.union(lo, hi);
            } else {
                col_parent.union(lo, hi);
            }
        }
    }

    let rows = groups(&mut row_parent, g.len(), side);
    let cols = groups(&mut col_parent, g.len(), side);
    assert_eq!(rows.len(), side, "one group per row");
    assert_eq!(cols.len(), side, "one group per column");

    // Order inside a line by d1: a corner's distance field is monotone along a row
    // (left->right) and along a column (top->bottom), which is what makes the two
    // layouts agree on a single (row, col) per light.
    let mut col_index = vec![usize::MAX; g.len()];
    for members in rows.iter() {
        let mut ordered = members.clone();
        ordered.sort_by_key(|&x| d1[x]);
        assert_eq!(ordered.len(), side);
        for (c, &x) in ordered.iter().enumerate() {
            col_index[x] = c;
        }
    }
    let mut row_index = vec![usize::MAX; g.len()];
    for members in cols.iter() {
        let mut ordered = members.clone();
        ordered.sort_by_key(|&x| d1[x]);
        assert_eq!(ordered.len(), side);
        for (r, &x) in ordered.iter().enumerate() {
            row_index[x] = r;
        }
    }
    let coords: Vec<(usize, usize)> =
        (0..g.len()).map(|i| (row_index[i], col_index[i])).collect();
    // Every row line must sit in one grid row and cover all columns, and the layout
    // must be a bijection onto the side x side board.
    let mut seen = vec![false; side * side];
    for members in rows.iter() {
        let rows_here: Vec<usize> = members.iter().map(|&x| row_index[x]).collect();
        assert!(rows_here.iter().all(|&r| r == rows_here[0]), "a row line spans rows");
        let mut cols_here: Vec<usize> = members.iter().map(|&x| col_index[x]).collect();
        cols_here.sort_unstable();
        assert_eq!(cols_here, (0..side).collect::<Vec<usize>>(), "row line misses columns");
    }
    for members in cols.iter() {
        let cols_here: Vec<usize> = members.iter().map(|&x| col_index[x]).collect();
        assert!(cols_here.iter().all(|&c| c == cols_here[0]), "a column line spans columns");
    }
    for i in 0..g.len() {
        let (r, c) = coords[i];
        let slot = r * side + c;
        assert!(!seen[slot], "two lights share cell {r},{c}");
        seen[slot] = true;
    }
    assert!(seen.iter().all(|&s| s), "every cell must hold a light");
    coords
}

/// Disjoint set forest used to group wires into rows and columns.
struct Parent {
    p: Vec<usize>,
    rank: Vec<u8>,
}

impl Parent {
    fn new(n: usize) -> Self {
        Parent { p: (0..n).collect(), rank: vec![0; n] }
    }
    fn find(&mut self, x: usize) -> usize {
        let mut root = x;
        while self.p[root] != root {
            root = self.p[root];
        }
        let mut cur = x;
        while self.p[cur] != root {
            let next = self.p[cur];
            self.p[cur] = root;
            cur = next;
        }
        root
    }
    fn union(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra == rb {
            return;
        }
        match self.rank[ra].cmp(&self.rank[rb]) {
            std::cmp::Ordering::Less => self.p[ra] = rb,
            std::cmp::Ordering::Greater => self.p[rb] = ra,
            std::cmp::Ordering::Equal => {
                self.p[rb] = ra;
                self.rank[ra] += 1;
            }
        }
    }
}

/// Members of each component; every component must hold exactly `side` lights.
fn groups(parent: &mut Parent, n: usize, side: usize) -> Vec<Vec<usize>> {
    let mut map: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
    for i in 0..n {
        let root = parent.find(i);
        map.entry(root).or_default().push(i);
    }
    let out: Vec<Vec<usize>> = map.into_values().collect();
    for g in &out {
        assert_eq!(g.len(), side, "a grid line must hold exactly {side} lights");
    }
    out
}

/// Solve part 1 and cross-check both reconstructions.
pub fn solve(input: &str) -> usize {
    let g = parse_input(input);
    let side = grid_side(g.len()).unwrap_or_else(|| {
        panic!("{} lights do not form a square grid", g.len());
    });
    let a = centre_by_corner_distances(&g, side);
    let coords = embed(&g, side);
    let mid = (side - 1) / 2;
    let b = coords.iter().position(|&c| c == (mid, mid)).expect("centre cell exists");
    assert_eq!(a, b, "method A (corner distances) and method B (embedding) disagree");
    g.ids[a]
}

// ---------------------------------------------------------------------------
// Part 2: orient the recovered board with three anchors, then read a plane point
// ---------------------------------------------------------------------------

/// A point of the plane the grid is finally laid out in; prints as the manual's `x,y`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Point {
    pub x: i64,
    pub y: i64,
}

impl Point {
    pub fn new(x: i64, y: i64) -> Point {
        Point { x, y }
    }
}

impl std::fmt::Display for Point {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{},{}", self.x, self.y)
    }
}

/// The three anchor lights of the puzzle: their ids, the board slot each one currently
/// occupies, and the plane point each one has to end up on.
#[derive(Clone, Copy, Debug)]
pub struct Anchors {
    pub ids: [usize; 3],
    pub slots: [(i64, i64); 3],
    pub plane: [Point; 3],
}

impl Anchors {
    /// Resolve anchor ids to board slots through an embedding. `None` when an anchor id is
    /// not a light of the manual.
    pub fn build(
        g: &Graph,
        coords: &[(usize, usize)],
        spec: &[(usize, (i64, i64)); 3],
    ) -> Option<Anchors> {
        let mut ids = [0usize; 3];
        let mut slots = [(0i64, 0i64); 3];
        let mut plane = [Point::new(0, 0); 3];
        for k in 0..3 {
            let (id, p) = spec[k];
            let i = g.index_of(&id);
            if i >= coords.len() {
                return None;
            }
            ids[k] = id;
            slots[k] = (coords[i].0 as i64, coords[i].1 as i64);
            plane[k] = Point::new(p.0, p.1);
        }
        Some(Anchors { ids, slots, plane })
    }
}

/// 2D cross product of two integer vectors, in i128 so coordinate products cannot
/// overflow.
fn cross(a: (i128, i128), b: (i128, i128)) -> i128 {
    a.0 * b.1 - a.1 * b.0
}

fn dot(a: (i128, i128), b: (i128, i128)) -> i128 {
    a.0 * b.0 + a.1 * b.1
}

fn norm_sq(a: (i128, i128)) -> i128 {
    dot(a, a)
}

/// `p = L * (slot - origin) + from`, with `L = m / den` stored as `m = [L00, L01, L10,
/// L11] * den`. `sq` is the common squared column length of `m`, i.e. `s^2 * den^2` for
/// the wire spacing `s`. Every quantity is an exact integer; no float is involved.
#[derive(Clone, Copy, Debug)]
pub struct Similarity {
    pub m: [i128; 4],
    pub den: i128,
    pub sq: i128,
    pub origin: (i64, i64),
    pub from: Point,
}

/// One of the eight symmetries of the square applied to a slot of a `board x board` grid:
/// `o` 0..3 are the rotations, 4..7 the mirrored ones. The board size only enters through
/// the translation that keeps slots inside `0..=board-1`.
pub fn transform_slot(board: i64, o: usize, r: i64, c: i64) -> (i64, i64) {
    let n = board - 1;
    match o % 8 {
        0 => (r, c),
        1 => (c, n - r),
        2 => (n - r, n - c),
        3 => (n - c, r),
        4 => (r, n - c),
        5 => (n - r, c),
        6 => (c, r),
        _ => (n - c, n - r),
    }
}

/// Fit the single affine map that carries the three anchor slots onto the three anchor
/// points, and require it to be a rotation or flip with one uniform spacing: with
/// `d2, d3` the board differences from anchor 1 and `q2, q3` the plane differences,
/// `L = P * D^-1`, i.e. `L = m / den` where `den = cross(d2, d3)` (zero exactly when the
/// anchors are collinear) and `m` is `P` times the adjugate of `D`. `None` when the
/// anchors are collinear or `L^T L != s^2 I` - a shear, or two different spacings.
pub fn fit_similarity(a: &Anchors) -> Option<Similarity> {
    let d2 = (
        i128::from(a.slots[1].0 - a.slots[0].0),
        i128::from(a.slots[1].1 - a.slots[0].1),
    );
    let d3 = (
        i128::from(a.slots[2].0 - a.slots[0].0),
        i128::from(a.slots[2].1 - a.slots[0].1),
    );
    let q2 = (
        i128::from(a.plane[1].x - a.plane[0].x),
        i128::from(a.plane[1].y - a.plane[0].y),
    );
    let q3 = (
        i128::from(a.plane[2].x - a.plane[0].x),
        i128::from(a.plane[2].y - a.plane[0].y),
    );
    let den = cross(d2, d3);
    if den == 0 {
        return None; // collinear anchors cannot pin an orientation
    }
    let m = [
        q2.0 * d3.1 - q3.0 * d2.1,
        q3.0 * d2.0 - q2.0 * d3.0,
        q2.1 * d3.1 - q3.1 * d2.1,
        q3.1 * d2.0 - q2.1 * d3.0,
    ];
    let (col1, col2) = ((m[0], m[2]), (m[1], m[3]));
    let sq = norm_sq(col1);
    if sq == 0 || norm_sq(col2) != sq || dot(col1, col2) != 0 {
        return None; // not a flip/rotation with a single wire spacing
    }
    Some(Similarity { m, den, sq, origin: a.slots[0], from: a.plane[0] })
}

impl Similarity {
    /// The plane point of a board slot. Exact integer arithmetic; the division by `den`
    /// must come out even, which it does for any slot an integer spacing can reach.
    pub fn try_apply(&self, slot: (i64, i64)) -> Option<Point> {
        let d = (i128::from(slot.0 - self.origin.0), i128::from(slot.1 - self.origin.1));
        let num = (
            self.m[0] * d.0 + self.m[1] * d.1,
            self.m[2] * d.0 + self.m[3] * d.1,
        );
        if num.0 % self.den != 0 || num.1 % self.den != 0 {
            return None;
        }
        let x = i128::from(self.from.x) + num.0 / self.den;
        let y = i128::from(self.from.y) + num.1 / self.den;
        let (x, y) = (i64::try_from(x).ok()?, i64::try_from(y).ok()?);
        Some(Point::new(x, y))
    }

    /// The same, but a non-integral result is a bug rather than an input to tolerate.
    pub fn apply(&self, slot: (i64, i64)) -> Point {
        self.try_apply(slot).expect("plane coordinates come out integral")
    }

    /// The squared wire spacing of this placement, when it is a whole number.
    pub fn wire_length_sq(&self) -> Option<i64> {
        let den_sq = self.den * self.den;
        if self.sq % den_sq != 0 {
            return None;
        }
        i64::try_from(self.sq / den_sq).ok()
    }
}

/// Plane point of every light, indexed exactly like `coords`.
pub fn place_all(coords: &[(usize, usize)], sim: &Similarity) -> Option<Vec<Point>> {
    coords.iter().map(|&(r, c)| sim.try_apply((r as i64, c as i64))).collect()
}

/// Re-check a placement geometrically instead of trusting the algebra: no two lights share
/// a point, every wire has the same non-zero squared length, and at every light two wires
/// meet at right angles (so the wires really do form squares around each light). Returns
/// that common squared wire length.
pub fn verify_placement(g: &Graph, side: usize, pts: &[Point]) -> Option<i64> {
    if pts.len() != g.len() || g.len() != side * side {
        return None;
    }
    let mut wire_sq: Option<i64> = None;
    for u in 0..g.len() {
        for &v in &g.adj[u] {
            if u >= v {
                continue; // each wire once
            }
            let d = (i128::from(pts[u].x - pts[v].x), i128::from(pts[u].y - pts[v].y));
            let s = i64::try_from(norm_sq(d)).ok()?;
            if s == 0 {
                return None; // two lights on one point
            }
            match wire_sq {
                Some(w) if w != s => return None,
                Some(_) => {}
                None => wire_sq = Some(s),
            }
        }
    }
    let wire_sq = wire_sq?;
    // every point distinct
    let mut sorted: Vec<Point> = pts.to_vec();
    sorted.sort_by_key(|p| (p.x, p.y));
    if sorted.windows(2).any(|w| w[0] == w[1]) {
        return None;
    }
    // perpendicular wires at every light
    for u in 0..g.len() {
        if g.adj[u].len() < 2 {
            return None; // a grid light has at least two wires
        }
        let right_angle = (0..g.adj[u].len()).any(|a| {
            (a + 1..g.adj[u].len()).any(|b| {
                let p = g.adj[u][a];
                let q = g.adj[u][b];
                let va = (i128::from(pts[p].x - pts[u].x), i128::from(pts[p].y - pts[u].y));
                let vb = (i128::from(pts[q].x - pts[u].x), i128::from(pts[q].y - pts[u].y));
                dot(va, vb) == 0
            })
        });
        if !right_angle {
            return None;
        }
    }
    Some(wire_sq)
}

/// Everything part 2 needs from the manual: the wire graph, the side, the board slots, the
/// resolved anchors and the fitted similarity.
fn prepare(
    input: &str,
    spec: &[(usize, (i64, i64)); 3],
) -> Option<(Graph, usize, Vec<(usize, usize)>, Anchors, Similarity)> {
    let g = parse_input(input);
    let side = grid_side(g.len())?;
    let coords = embed(&g, side);
    let anchors = Anchors::build(&g, &coords, spec)?;
    let sim = fit_similarity(&anchors)?;
    Some((g, side, coords, anchors, sim))
}

/// Plane point of every light of the manual, or `None` when the manual is not a square
/// grid, the anchor ids are missing, or the anchor coordinates cannot be reached by
/// flipping, rotating and scaling the grid.
pub fn try_placement(input: &str, spec: &[(usize, (i64, i64)); 3]) -> Option<Vec<Point>> {
    let (g, side, coords, _anchors, sim) = prepare(input, spec)?;
    let pts = place_all(&coords, &sim)?;
    let measured = verify_placement(&g, side, &pts)?;
    // the spacing the anchors imply and the spacing the wires have must be the same
    if sim.sq != i128::from(measured) * sim.den * sim.den {
        return None;
    }
    Some(pts)
}

/// The same, but a failure is a hard error rather than an `Option`.
pub fn placement(input: &str, spec: &[(usize, (i64, i64)); 3]) -> Vec<Point> {
    try_placement(input, spec).expect("part 2: manual and anchors must describe a grid")
}

/// The coordinates of `target` once the grid is oriented by the three anchors.
pub fn try_solve_part2(
    input: &str,
    spec: &[(usize, (i64, i64)); 3],
    target: usize,
) -> Option<Point> {
    let pts = try_placement(input, spec)?;
    let g = parse_input(input);
    let i = g.index_of(&target);
    if i >= pts.len() {
        return None;
    }
    Some(pts[i])
}

/// The same, but a failure is a panic with a message rather than an `Option`.
pub fn solve_part2(input: &str, spec: &[(usize, (i64, i64)); 3], target: usize) -> Point {
    try_solve_part2(input, spec, target)
        .expect("part 2: the anchors must pin the grid and the target light must exist")
}

/// Does orientation `o` of a `board x board` board agree with the anchor coordinates, i.e.
/// is there one positive scale that turns BOTH board differences between anchor 1 and the
/// other two anchors into their plane differences? Checked with integers only: cross
/// products vanish for collinearity, dot products are positive for equal direction, and
/// squared lengths are proportional for one shared scale.
pub fn orientation_agrees(o: usize, board: i64, a: &Anchors) -> bool {
    let turned: Vec<(i128, i128)> = a
        .slots
        .iter()
        .map(|&(r, c)| {
            let (x, y) = transform_slot(board, o, r, c);
            (i128::from(x), i128::from(y))
        })
        .collect();
    let w = [(turned[1].0 - turned[0].0, turned[1].1 - turned[0].1),
             (turned[2].0 - turned[0].0, turned[2].1 - turned[0].1)];
    let q = [(i128::from(a.plane[1].x - a.plane[0].x), i128::from(a.plane[1].y - a.plane[0].y)),
             (i128::from(a.plane[2].x - a.plane[0].x), i128::from(a.plane[2].y - a.plane[0].y))];
    for k in 0..2 {
        if cross(q[k], w[k]) != 0 || dot(q[k], w[k]) <= 0 || norm_sq(w[k]) == 0 {
            return false;
        }
    }
    norm_sq(q[0]) * norm_sq(w[1]) == norm_sq(q[1]) * norm_sq(w[0])
}

/// Which of the eight symmetries of the square survive the anchor coordinates. Three
/// non-collinear anchors leave exactly one, which is the proof that the puzzle fixes the
/// orientation of the grid.
pub fn agreeing_orientations(a: &Anchors, board: i64) -> Vec<usize> {
    (0..8).filter(|&o| orientation_agrees(o, board, a)).collect()
}
