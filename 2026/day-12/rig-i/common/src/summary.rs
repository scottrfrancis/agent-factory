use crate::parse::Room;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, VecDeque};

pub const NORTH: u8 = 0;
pub const EAST: u8 = 1;
pub const SOUTH: u8 = 2;
pub const WEST: u8 = 3;
pub const UNREACHABLE: u64 = u64::MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Port {
    pub side: u8,
    pub pos: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Summary {
    pub ports: Vec<Port>,
    pub dist: Vec<Vec<u64>>,
}

fn border_ports(grid: &[Vec<bool>]) -> Vec<(usize, usize, Port)> {
    let last = grid.len() - 1;
    let mut ports = Vec::new();
    for r in 0..grid.len() {
        for c in 0..grid.len() {
            if !grid[r][c] {
                continue;
            }
            if r == 0 {
                ports.push((r, c, Port { side: NORTH, pos: c as u64 }));
            }
            if c == last {
                ports.push((r, c, Port { side: EAST, pos: r as u64 }));
            }
            if r == last {
                ports.push((r, c, Port { side: SOUTH, pos: c as u64 }));
            }
            if c == 0 {
                ports.push((r, c, Port { side: WEST, pos: r as u64 }));
            }
        }
    }
    ports
}

fn bfs(grid: &[Vec<bool>], start: (usize, usize)) -> Vec<Vec<u64>> {
    let size = grid.len();
    let mut dist = vec![vec![UNREACHABLE; size]; size];
    dist[start.0][start.1] = 0;
    let mut queue = VecDeque::from([start]);
    while let Some((r, c)) = queue.pop_front() {
        let here = dist[r][c];
        let neighbours = [
            (r.wrapping_sub(1), c),
            (r + 1, c),
            (r, c.wrapping_sub(1)),
            (r, c + 1),
        ];
        for (nr, nc) in neighbours {
            if nr < size && nc < size && grid[nr][nc] && dist[nr][nc] == UNREACHABLE {
                dist[nr][nc] = here + 1;
                queue.push_back((nr, nc));
            }
        }
    }
    dist
}

pub fn level0(room: &Room) -> Summary {
    let grid = &room.mundane;
    let found = border_ports(grid);
    let ports: Vec<Port> = found.iter().map(|&(_, _, port)| port).collect();
    let dist = found
        .iter()
        .map(|&(r, c, _)| {
            let from_here = bfs(grid, (r, c));
            found.iter().map(|&(br, bc, _)| from_here[br][bc]).collect()
        })
        .collect();
    Summary { ports, dist }
}

pub struct Graph {
    pub adj: Vec<Vec<(usize, u64)>>,
    pub base: Vec<usize>,
    pub outer: Vec<(usize, Port)>,
}

pub fn build_graph(
    rec: &[Vec<u8>],
    summaries: &[Summary],
    index: &HashMap<u8, usize>,
    child: u64,
) -> Graph {
    let n = rec.len();
    let last = n - 1;
    let mut base = Vec::with_capacity(n * n);
    let mut total = 0;
    for row in rec {
        for &name in row {
            base.push(total);
            total += summaries[index[&name]].ports.len();
        }
    }
    let mut adj = vec![Vec::new(); total];
    let mut outer = Vec::new();
    for i in 0..n {
        for j in 0..n {
            let k = i * n + j;
            let summary = &summaries[index[&rec[i][j]]];
            for (a, row) in summary.dist.iter().enumerate() {
                for (b, &d) in row.iter().enumerate() {
                    if a != b && d != UNREACHABLE {
                        adj[base[k] + a].push((base[k] + b, d));
                    }
                }
            }
            let offset = |port: Port| -> Option<u64> {
                match port.side {
                    NORTH if i == 0 => Some(j as u64 * child + port.pos),
                    SOUTH if i == last => Some(j as u64 * child + port.pos),
                    WEST if j == 0 => Some(i as u64 * child + port.pos),
                    EAST if j == last => Some(i as u64 * child + port.pos),
                    _ => None,
                }
            };
            for (a, &port) in summary.ports.iter().enumerate() {
                if let Some(pos) = offset(port) {
                    outer.push((base[k] + a, Port { side: port.side, pos }));
                }
            }
            if j < last {
                link(&mut adj, summary, &summaries[index[&rec[i][j + 1]]], base[k], base[k + 1], EAST, WEST);
            }
            if i < last {
                link(&mut adj, summary, &summaries[index[&rec[i + 1][j]]], base[k], base[k + n], SOUTH, NORTH);
            }
        }
    }
    Graph { adj, base, outer }
}

fn link(
    adj: &mut [Vec<(usize, u64)>],
    here: &Summary,
    there: &Summary,
    here_base: usize,
    there_base: usize,
    side: u8,
    facing: u8,
) {
    let far: HashMap<(u8, u64), usize> = there
        .ports
        .iter()
        .enumerate()
        .map(|(b, port)| ((port.side, port.pos), b))
        .collect();
    for (a, port) in here.ports.iter().enumerate() {
        if port.side != side {
            continue;
        }
        if let Some(&b) = far.get(&(facing, port.pos)) {
            let from = here_base + a;
            let to = there_base + b;
            adj[from].push((to, 1));
            adj[to].push((from, 1));
        }
    }
}

fn dijkstra(adj: &[Vec<(usize, u64)>], start: usize) -> Vec<u64> {
    let mut dist = vec![UNREACHABLE; adj.len()];
    dist[start] = 0;
    let mut heap = BinaryHeap::from([Reverse((0u64, start))]);
    while let Some(Reverse((here, node))) = heap.pop() {
        if here > dist[node] {
            continue;
        }
        for &(next, weight) in &adj[node] {
            let candidate = here.saturating_add(weight);
            if candidate < dist[next] {
                dist[next] = candidate;
                heap.push(Reverse((candidate, next)));
            }
        }
    }
    dist
}

pub fn compose(rec: &[Vec<u8>], summaries: &[Summary], index: &HashMap<u8, usize>, child: u64) -> Summary {
    let graph = build_graph(rec, summaries, index, child);
    let from_each: Vec<Vec<u64>> = graph
        .outer
        .iter()
        .map(|&(node, _)| dijkstra(&graph.adj, node))
        .collect();
    let keep: Vec<usize> = (0..graph.outer.len())
        .filter(|&a| {
            (0..graph.outer.len()).any(|b| a != b && from_each[a][graph.outer[b].0] != UNREACHABLE)
        })
        .collect();
    let ports = keep.iter().map(|&a| graph.outer[a].1).collect();
    let dist = keep
        .iter()
        .map(|&a| keep.iter().map(|&b| from_each[a][graph.outer[b].0]).collect())
        .collect();
    Summary { ports, dist }
}
