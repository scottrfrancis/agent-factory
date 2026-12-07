use rustc_hash::FxHashMap;
use std::collections::VecDeque;

pub struct Graph {
    pub ids: Vec<u32>,
    pub adj: Vec<Vec<usize>>,
}

pub fn parse(input: &str) -> Graph {
    let mut ids: Vec<u32> = Vec::new();
    let mut index: FxHashMap<u32, usize> = FxHashMap::default();
    let mut adj: Vec<Vec<usize>> = Vec::new();
    let mut get = |id: u32, ids: &mut Vec<u32>, adj: &mut Vec<Vec<usize>>| -> usize {
        *index.entry(id).or_insert_with(|| {
            ids.push(id);
            adj.push(Vec::new());
            ids.len() - 1
        })
    };
    for line in input.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let (left, right) = line.split_once('-').expect("missing '-'");
        let u = get(left.trim().parse().expect("bad id"), &mut ids, &mut adj);
        for part in right.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            let v = get(part.parse().expect("bad id"), &mut ids, &mut adj);
            adj[u].push(v);
            adj[v].push(u);
        }
    }
    for list in &mut adj {
        list.sort_unstable();
        list.dedup();
    }
    Graph { ids, adj }
}

pub fn eccentricity(g: &Graph, s: usize) -> u32 {
    bfs(g, s).into_iter().max().unwrap_or(0)
}

pub fn middle_light(input: &str) -> u32 {
    let g = parse(input);
    let best = (0..g.ids.len())
        .min_by_key(|&s| eccentricity(&g, s))
        .expect("empty graph");
    g.ids[best]
}


pub fn bfs(g: &Graph, s: usize) -> Vec<u32> {
    let mut dist = vec![u32::MAX; g.adj.len()];
    let mut queue = VecDeque::new();
    dist[s] = 0;
    queue.push_back(s);
    while let Some(u) = queue.pop_front() {
        for &v in &g.adj[u] {
            if dist[v] == u32::MAX {
                dist[v] = dist[u] + 1;
                queue.push_back(v);
            }
        }
    }
    dist
}

pub type Pt = (i64, i64);

pub fn local_coords(g: &Graph) -> Vec<Pt> {
    let n_nodes = g.adj.len();
    let mut n = (n_nodes as f64).sqrt() as usize;
    while n * n > n_nodes {
        n -= 1;
    }
    while (n + 1) * (n + 1) <= n_nodes {
        n += 1;
    }
    assert_eq!(n * n, n_nodes, "not a square grid");
    if n == 1 {
        return vec![(0, 0)];
    }
    let m = (n - 1) as u32;
    let c0 = (0..n_nodes).find(|&v| g.adj[v].len() == 2).expect("no corner");
    let d0 = bfs(g, c0);
    let c1 = (0..n_nodes)
        .find(|&v| g.adj[v].len() == 2 && d0[v] == m)
        .expect("no adjacent corner");
    let d1 = bfs(g, c1);
    let m = m as i64;
    d0.iter()
        .zip(&d1)
        .map(|(&a, &b)| {
            let (a, b) = (a as i64, b as i64);
            ((a - b + m) / 2, (a + b - m) / 2)
        })
        .collect()
}

fn apply(r: [i64; 4], p: Pt) -> Pt {
    (r[0] * p.0 + r[1] * p.1, r[2] * p.0 + r[3] * p.1)
}

pub fn orient(local: [Pt; 3], target: [Pt; 3]) -> Option<([i64; 4], Pt)> {
    let mut mats = Vec::new();
    for s0 in [1, -1] {
        for s1 in [1, -1] {
            mats.push([s0, 0, 0, s1]);
            mats.push([0, s0, s1, 0]);
        }
    }
    mats.into_iter().find_map(|r| {
        let p = apply(r, local[0]);
        let t = (target[0].0 - p.0, target[0].1 - p.1);
        let ok = (1..3).all(|i| {
            let q = apply(r, local[i]);
            (q.0 + t.0, q.1 + t.1) == target[i]
        });
        ok.then_some((r, t))
    })
}

pub fn locate(input: &str, anchors: [Pt; 3], target_id: u32) -> Pt {
    let g = parse(input);
    let c = local_coords(&g);
    let at = |id: u32| c[g.ids.iter().position(|&x| x == id).expect("missing id")];
    let (r, t) = orient([at(1), at(2), at(3)], anchors).expect("no orientation fits");
    let q = apply(r, at(target_id));
    (q.0 + t.0, q.1 + t.1)
}

