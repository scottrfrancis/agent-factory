use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::{Error, Mat, Schematic, D, INF, L, NO_TYPE, R, U};

const SIDES: [&str; 4] = ["left", "right", "top", "bottom"];

/// Level-0 matrix: interior distances between the doorways of a plain room.
pub fn leaf_matrix(s: &Schematic, ty: u8) -> Mat {
    let t = s.index_of[ty as usize];
    assert!(t != NO_TYPE, "no room named {:?}", ty as char);
    leaf(s, t as usize)
}

/// Fewest steps from the left side to the right side of the workshop, after
/// `expansions` recursive expansions of room `T` and mundane deployment of the result.
pub fn fewest_steps(s: &Schematic, expansions: u32) -> Result<u64, Error> {
    let n = s.n;
    let types = s.names.len();
    let mut cur: Vec<Mat> = (0..types).map(|t| leaf(s, t)).collect();
    let mut next = vec![[[INF; 4]; 4]; types];
    let vertices = n * n * 4;
    let mut dist = vec![INF; vertices];
    let mut heap = BinaryHeap::new();
    let mut comp = vec![0u32; vertices];
    let mut stack = Vec::new();

    for level in 1..=expansions + 1 {
        for ty in 0..types {
            let node = Node { n, children: &s.rec[ty], cur: &cur };
            check_liveness(&node, level, s.names[ty], &mut comp, &mut stack)?;
            next[ty] = level_matrix(&node, &mut dist, &mut heap);
        }
        std::mem::swap(&mut cur, &mut next);
    }

    match cur[s.top][L][R] {
        INF => Err(Error::NoPath),
        steps => Ok(steps),
    }
}

/// Cell indices of the middle doorway of each side: L, R, U, D.
fn doors(n: usize) -> [usize; 4] {
    let m = n / 2;
    [m * n, m * n + n - 1, m, (n - 1) * n + m]
}

fn leaf(s: &Schematic, t: usize) -> Mat {
    let doors = doors(s.n);
    let mut m = [[INF; 4]; 4];
    for (p, &src) in doors.iter().enumerate() {
        let dist = bfs(&s.plain[t], s.n, src);
        for (q, &dst) in doors.iter().enumerate() {
            m[p][q] = dist[dst];
        }
    }
    m
}

/// Breadth-first distances over floor cells, from `src`; `INF` where unreachable.
fn bfs(plain: &[bool], n: usize, src: usize) -> Vec<u64> {
    let mut dist = vec![INF; n * n];
    let mut queue = vec![src];
    dist[src] = 0;
    let mut head = 0;
    while head < queue.len() {
        let c = queue[head];
        head += 1;
        let (r, col) = (c / n, c % n);
        let mut nbrs = [0usize; 4];
        let mut k = 0;
        if r > 0 {
            nbrs[k] = c - n;
            k += 1;
        }
        if r + 1 < n {
            nbrs[k] = c + n;
            k += 1;
        }
        if col > 0 {
            nbrs[k] = c - 1;
            k += 1;
        }
        if col + 1 < n {
            nbrs[k] = c + 1;
            k += 1;
        }
        for &nb in &nbrs[..k] {
            if plain[nb] && dist[nb] == INF {
                dist[nb] = dist[c] + 1;
                queue.push(nb);
            }
        }
    }
    dist
}

/// The child graph of one node at one level. Vertex id is `cell * 4 + port`,
/// where `port` is the child's L, R, U or D doorway in that cell's child.
struct Node<'a> {
    n: usize,
    children: &'a [u8],
    cur: &'a [Mat],
}

impl Node<'_> {
    /// Writes the edges out of vertex `v` into `out` and returns how many (at most 4).
    fn edges(&self, v: usize, out: &mut [(u32, u64); 4]) -> usize {
        let n = self.n;
        let (cell, port) = (v / 4, v % 4);
        let (r, c) = (cell / n, cell % n);
        let mut k = 0;
        let cross = match port {
            R if c + 1 < n => Some((cell + 1) * 4 + L),
            L if c > 0 => Some((cell - 1) * 4 + R),
            D if r + 1 < n => Some((cell + n) * 4 + U),
            U if r > 0 => Some((cell - n) * 4 + D),
            _ => None,
        };
        if let Some(u) = cross {
            out[k] = (u as u32, 1);
            k += 1;
        }
        let m = &self.cur[self.children[cell] as usize];
        for q in 0..4 {
            if q != port && m[port][q] != INF {
                out[k] = ((cell * 4 + q) as u32, m[port][q]);
                k += 1;
            }
        }
        k
    }
}

/// Fills `comp` with a connected-component label for every vertex.
fn label_components(node: &Node, comp: &mut [u32], stack: &mut Vec<usize>) {
    comp.fill(u32::MAX);
    let mut next = 0u32;
    let mut out = [(0u32, 0u64); 4];
    for start in 0..comp.len() {
        if comp[start] != u32::MAX {
            continue;
        }
        comp[start] = next;
        stack.push(start);
        while let Some(v) = stack.pop() {
            let k = node.edges(v, &mut out);
            for &(u, _) in &out[..k] {
                let u = u as usize;
                if comp[u] == u32::MAX {
                    comp[u] = next;
                    stack.push(u);
                }
            }
        }
        next += 1;
    }
}

/// Every outward doorway of the node: (vertex, side, index along the side).
fn openings(n: usize) -> Vec<(usize, usize, usize)> {
    let mut out = Vec::with_capacity(4 * n);
    for i in 0..n {
        out.push(((i * n) * 4 + L, 0, i));
        out.push(((i * n + n - 1) * 4 + R, 1, i));
        out.push((i * 4 + U, 2, i));
        out.push((((n - 1) * n + i) * 4 + D, 3, i));
    }
    out
}

/// Only the middle opening of each side may connect to another opening.
fn check_liveness(
    node: &Node,
    level: u32,
    name: u8,
    comp: &mut [u32],
    stack: &mut Vec<usize>,
) -> Result<(), Error> {
    label_components(node, comp, stack);
    let openings = openings(node.n);
    let mid = node.n / 2;
    let mut count = vec![0u32; comp.len()];
    for &(v, _, _) in &openings {
        count[comp[v] as usize] += 1;
    }
    for &(v, side, i) in &openings {
        if i != mid && count[comp[v] as usize] > 1 {
            return Err(Error::Liveness(format!(
                "level {level}, room {}: {} opening {i} is live",
                name as char, SIDES[side]
            )));
        }
    }
    Ok(())
}

fn dijkstra(node: &Node, src: usize, dist: &mut [u64], heap: &mut BinaryHeap<Reverse<(u64, u32)>>) {
    dist.fill(INF);
    heap.clear();
    dist[src] = 0;
    heap.push(Reverse((0, src as u32)));
    let mut out = [(0u32, 0u64); 4];
    while let Some(Reverse((d, v))) = heap.pop() {
        let v = v as usize;
        if d > dist[v] {
            continue;
        }
        let k = node.edges(v, &mut out);
        for &(u, w) in &out[..k] {
            let u = u as usize;
            let nd = d.saturating_add(w);
            if nd < dist[u] {
                dist[u] = nd;
                heap.push(Reverse((nd, u as u32)));
            }
        }
    }
}

/// The node's 4-port matrix: distances between its middle openings.
fn level_matrix(node: &Node, dist: &mut [u64], heap: &mut BinaryHeap<Reverse<(u64, u32)>>) -> Mat {
    let d = doors(node.n);
    let src = [d[0] * 4 + L, d[1] * 4 + R, d[2] * 4 + U, d[3] * 4 + D];
    let mut m = [[INF; 4]; 4];
    for p in 0..4 {
        dijkstra(node, src[p], dist, heap);
        for q in 0..4 {
            m[p][q] = dist[src[q]];
        }
    }
    m
}
