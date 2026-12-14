---
principle: graph center by minimum eccentricity (all-pairs BFS)
category: graph search
principle_part2: grid embedding via BFS distances from two corners, then matching one of 8 isometries
category_part2: geometry
---

# Day 6 part 1 — Obscured Airfield

## Approach
The wiring describes an undirected n×n grid graph whose node IDs are scrambled. The light
"exactly in the middle" of an odd-sided grid is the unique node of minimum eccentricity
(the graph center): in an n×n grid the BFS distance is Manhattan distance, so a node at
(r,c) has eccentricity max(r,n-1-r)+max(c,n-1-c), minimised only at the middle cell.
So: build the adjacency, BFS from every node, return the node whose maximum distance is
smallest. Orientation/scrambling never matters.

## Input
Each non-empty line is `ID-A,B,C`: split on the first `-`, parse the left as `u32`, split
the right on `,` and parse each as `u32`. Each pair (ID, X) is an undirected edge; add it in
both directions. IDs are arbitrary (input: 1681 distinct IDs, max [puzzle example removed]), so map them to dense
indices `0..N` in order of first appearance via a `HashMap<u32, usize>`, keeping `ids: Vec<u32>`.

## Data structures
- `ids: Vec<u32>` index → ID; `index: HashMap<u32, usize>` ID → index.
- `adj: Vec<Vec<usize>>` adjacency lists, deduplicated (an edge may be listed from both ends).
- BFS: `dist: Vec<u32>` reused per source, `VecDeque<usize>` queue.

## Algorithm
1. Parse into `Graph { ids, adj }` (`parse(&str) -> Graph`).
2. For each node s, BFS to get eccentricity ecc(s) = max dist (`eccentricity(&Graph, s)`).
3. Return `ids[argmin ecc]` (`middle_light(&str) -> u32`).
Cost: N BFS of O(N+E) with N=1681, E≈3280 → ~8M steps, well under a second.

## Edge cases
- Edges listed twice (from both endpoints) or a node with no line of its own (only appears
  on right side): handled by the ID map and dedup.
- Trailing newline / blank lines: skipped. Whitespace around numbers: trimmed.
- A 1×1 grid would have no edges; the single node is the answer (not in our input).
- Even side length would have 4 centers; input has 1681 = 41² nodes, so odd — unique center.

## Tests
1. Puzzle example (the 7-line manual from the statement) → `middle_light` = `6`.
2. `parse` of the example: 9 nodes, node 6 has degree 4, node 4 has degree 2 (a corner).
3. `eccentricity` on the example: center 6 → 2, corner 4 → 4.
4. Edge listed from both ends (`[puzzle example removed]\n[puzzle example removed]`) gives degree 1 for each (dedup).
No example uses a different parameter from the real puzzle.

## Part 2
Now every light needs actual coordinates. The graph is an n×n grid (n = √N); recover a
local embedding, then find which of the 8 grid symmetries plus translation puts lights 1, 2, 3
on their given coordinates, and apply it to light [puzzle example removed]. Unit spacing (example: 1 and 3 are
adjacent and land 1 apart).

**Local embedding** (`local_coords(&Graph) -> Vec<(i64,i64)>`): `n = isqrt(N)`, m = n-1.
Pick a corner c0 (any node of degree 2; for n=1 the only node). BFS distances `d0` from c0
(`bfs(&Graph, s) -> Vec<u32>`, refactored out of `eccentricity`). Pick c1 = a degree-2 node
with d0 = m (an adjacent corner). BFS `d1` from c1. Putting c0 at (0,0) and c1 at (m,0):
d0 = x+y, d1 = (m-x)+y, so `x = (d0-d1+m)/2`, `y = (d0+d1-m)/2`. O(N+E).

**Orientation** (`orient(local: [(i64,i64);3], target: [(i64,i64);3]) -> Option<(R, t)>`):
for each of the 8 matrices R = (a,b,c,d) with entries in {0,±1} that are signed
permutations, compute t = target₁ − R·local₁ and accept if R·localᵢ + t = targetᵢ for i=2,3.
Lights 1,2,3 aren't collinear in practice, so the match is unique; return the first.

**Answer** (`locate(input, anchors: [(i64,i64);3], target_id: u32) -> (i64,i64)`): parse,
embed, orient with ids 1,2,3, transform target. The binary calls it with anchors
([puzzle example removed]),([puzzle example removed]),([puzzle example removed]), target [puzzle example removed], and prints `x,y`. The anchors are the parameter
that differs in the example.

Edge cases: lights 1,2,3,[puzzle example removed] all present in input (checked). No orientation fitting →
panic (input inconsistent). Node IDs are mapped through `ids` as in part 1.

Tests (part 2):
5. Example: `locate(EX, [([puzzle example removed]),([puzzle example removed]),([puzzle example removed])], 7)` → `([puzzle example removed])` (a reflection).
6. `local_coords` on the example: 9 distinct coords in 0..=2, light 6 at (1,1), every edge
   has Manhattan length 1.
7. Identity-like placement from the drawn picture (x=column, y=row): anchors 1→(0,1),
   2→(2,0), 3→(0,2); light 7 → (2,2).
8. 180° rotation of that: anchors 1→(0,-1), 2→(-2,0), 3→(0,-2); light 7 → (-2,-2).

## Self-test (part 2)
- `cargo test`: 8 tests pass (4 part 1, 4 part 2); the 4 new ones were written first and
  failed against `unimplemented!()` stubs before the implementation went in.
- `cargo run --release` with `input.txt` (copied from `/puzzle/input.txt`) prints `[answer]` and
  nothing else; the run takes about 1 ms.
- Departures from the plan: none of substance. `eccentricity` now calls the shared `bfs`.
  `orient` returns the matrix as `[i64; 4]` (row-major) with the translation.
