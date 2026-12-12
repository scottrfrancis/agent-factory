//! Shared library for the Day 6 "Obscured Airfield" puzzle.

use std::collections::VecDeque;

use rustc_hash::{FxHashMap, FxHashSet};

/// Undirected graph of lights (vertices) joined by wires (edges).
#[derive(Debug, Default)]
pub struct Graph {
    ids: Vec<u32>,
    index_by_id: FxHashMap<u32, usize>,
    adj: Vec<Vec<u32>>,
}

impl Graph {
    /// Number of lights.
    pub fn node_count(&self) -> usize {
        self.ids.len()
    }

    /// Number of unique wires.
    pub fn edge_count(&self) -> usize {
        self.adj.iter().map(Vec::len).sum::<usize>() / 2
    }

    /// IDs of every light, in compact-index order (ascending).
    pub fn ids(&self) -> &[u32] {
        &self.ids
    }

    /// Degree of the light with the given original ID.
    pub fn degree(&self, id: u32) -> usize {
        self.adj[self.index_by_id[&id]].len()
    }
}

/// Parse the instruction manual into an undirected graph.
pub fn parse(input: &str) -> Graph {
    let mut node_ids: Vec<u32> = Vec::new();
    let mut edges: Vec<(u32, u32)> = Vec::new();
    let mut seen_edges: FxHashSet<(u32, u32)> = FxHashSet::default();

    for line in input.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((left, right)) = line.split_once('-') else {
            continue;
        };
        let Ok(left_id) = left.trim().parse::<u32>() else {
            continue;
        };
        node_ids.push(left_id);

        for token in right.split(',') {
            let Ok(right_id) = token.trim().parse::<u32>() else {
                continue;
            };
            if left_id == right_id {
                continue;
            }
            node_ids.push(right_id);
            let key = if left_id < right_id {
                (left_id, right_id)
            } else {
                (right_id, left_id)
            };
            if seen_edges.insert(key) {
                edges.push(key);
            }
        }
    }

    node_ids.sort_unstable();
    node_ids.dedup();
    let index_by_id: FxHashMap<u32, usize> = node_ids
        .iter()
        .enumerate()
        .map(|(index, &id)| (id, index))
        .collect();
    let mut adj: Vec<Vec<u32>> = vec![Vec::new(); node_ids.len()];
    for (u, v) in edges {
        let (iu, iv) = (index_by_id[&u], index_by_id[&v]);
        adj[iu].push(iv as u32);
        adj[iv].push(iu as u32);
    }

    Graph {
        ids: node_ids,
        index_by_id,
        adj,
    }
}

/// ID of the light exactly in the middle of the grid.
pub fn center_light(graph: &Graph) -> u32 {
    let corners: Vec<usize> = (0..graph.node_count())
        .filter(|&index| graph.adj[index].len() == 2)
        .collect();
    assert_eq!(
        corners.len(),
        4,
        "a square grid has exactly four corner lights"
    );

    let corner_distances: Vec<Vec<u32>> = corners
        .iter()
        .map(|&corner| bfs_distances(graph, corner))
        .collect();

    let mut best_min = 0u32;
    let mut best_index = usize::MAX;
    let mut ties = 0usize;
    for index in 0..graph.node_count() {
        let min_distance = corner_distances
            .iter()
            .map(|distances| distances[index])
            .min()
            .expect("at least one corner");
        if best_index == usize::MAX || min_distance > best_min {
            best_min = min_distance;
            best_index = index;
            ties = 1;
        } else if min_distance == best_min {
            ties += 1;
        }
    }
    assert_eq!(ties, 1, "the middle light must be unique");

    graph.ids[best_index]
}

/// BFS distances from `start` to every light in the graph.
fn bfs_distances(graph: &Graph, start: usize) -> Vec<u32> {
    let mut distances = vec![u32::MAX; graph.node_count()];
    distances[start] = 0;
    let mut queue = VecDeque::from([start]);
    while let Some(current) = queue.pop_front() {
        for &next in &graph.adj[current] {
            let next = next as usize;
            if distances[next] == u32::MAX {
                distances[next] = distances[current] + 1;
                queue.push_back(next);
            }
        }
    }
    distances
}
