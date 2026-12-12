//! AoC 2026 Day 6, Part 1 — find the light in the exact middle of a square
//! grid described by a wire-connection manual (see PLAN.md).

use rustc_hash::FxHashMap;
use std::collections::VecDeque;

/// Undirected adjacency map: light ID -> connected light IDs.
pub type Adjacency = FxHashMap<u32, Vec<u32>>;

fn add_edge(adj: &mut Adjacency, a: u32, b: u32) {
    for (from, to) in [(a, b), (b, a)] {
        let entry = adj.entry(from).or_default();
        if !entry.contains(&to) {
            entry.push(to);
        }
    }
}

/// Parse the manual into a symmetric adjacency map.
///
/// Each non-blank line is `head-a,b,c`: a light ID, a dash, then a
/// comma-separated list of connected IDs. Connections are undirected and each
/// edge is written on one line only, so every edge is added both ways; lights
/// that never head a line still get an entry.
pub fn parse(input: &str) -> Adjacency {
    let mut adj = Adjacency::default();
    for line in input.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let (head, rest) = line
            .split_once('-')
            .unwrap_or_else(|| panic!("malformed line (no '-'): {line:?}"));
        let head: u32 = head.trim().parse().expect("head is not a light ID");
        adj.entry(head).or_default();
        for tok in rest.split(',') {
            let tok = tok.trim();
            if tok.is_empty() {
                continue;
            }
            let other: u32 = tok.parse().expect("neighbour is not a light ID");
            add_edge(&mut adj, head, other);
        }
    }
    adj
}

/// IDs of the corner lights (degree 2 in a square grid), in ID order.
pub fn corners(adj: &Adjacency) -> Vec<u32> {
    let mut cs: Vec<u32> = adj
        .iter()
        .filter(|(id, nb)| nb.len() == 2 && adj.contains_key(id))
        .map(|(id, _)| *id)
        .collect();
    cs.sort_unstable();
    cs
}

/// Unweighted shortest distances from `start` to every reachable light.
pub fn bfs(adj: &Adjacency, start: u32) -> FxHashMap<u32, u32> {
    let mut dist = FxHashMap::default();
    let mut queue = VecDeque::new();
    dist.insert(start, 0u32);
    queue.push_back(start);
    while let Some(node) = queue.pop_front() {
        let d = dist[&node] + 1;
        for &next in &adj[&node] {
            if !dist.contains_key(&next) {
                dist.insert(next, d);
                queue.push_back(next);
            }
        }
    }
    dist
}

/// ID of the light exactly in the middle of the square grid: the unique node
/// minimizing the maximum distance to the four corners (the graph center).
/// Panics unless the graph has exactly 4 corners and a unique minimizer.
pub fn middle_light(manual: &str) -> u32 {
    let adj = parse(manual);
    let cs = corners(&adj);
    assert_eq!(cs.len(), 4, "a square grid has 4 corners, found {cs:?}");
    let dists: Vec<FxHashMap<u32, u32>> = cs.iter().map(|&c| bfs(&adj, c)).collect();
    let worst = |node: &u32| dists.iter().map(|d| d[node]).max().unwrap();
    let best = adj.keys().map(worst).min().expect("empty manual");
    let mut winners = adj.keys().filter(|n| worst(n) == best);
    let answer = *winners.next().unwrap();
    assert!(
        winners.next().is_none(),
        "middle light is not unique on this grid"
    );
    answer
}
