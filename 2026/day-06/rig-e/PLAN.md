# Plan — AoC [puzzle example removed] Day 6, Part 1: Obscured Airfield

```yaml
principle: graph center of a square grid via multi-source BFS from the corners
category: graph search
```

## Approach

The manual describes an undirected graph that is exactly an `N × N` square grid
(each light is wired to its orthogonal neighbours). Verified on the real input:
1681 = 41² nodes, 4 nodes of degree 2 (corners), 156 = 4·(41−2) of degree 3
(edges), 1521 = 39² of degree 4 (interior); every edge is listed exactly once.

We never need to reconstruct coordinates. The light exactly in the middle of an
odd `N × N` grid is the **unique graph center**: the node whose maximum distance
to the four corners is minimal. For node `(r, c)` the farthest-corner distance
is `max(r, N−1−r) + max(c, N−1−c)`, uniquely minimized at
`r = c = (N−1)/2` when `N` is odd. So: find the four corners (degree-2 nodes),
BFS from each of them, and return the ID of the unique node minimizing the
maximum corner distance (for the real input that max is `N−1 = 40`).

## Input

- Lines of the form `head-a,b,c` (`head` = light ID, then a `-`, then a
  comma-separated list of connected IDs). A head may have one or several
  neighbours; connections are undirected but each edge is written on exactly one
  line, so edges must be added in both directions.
- IDs are arbitrary `u32` (not contiguous, not bounded by node count — the real
  input uses IDs up to [puzzle example removed] for a 41² graph, and the example uses IDs 1–9 with
  some nodes, e.g. `2` and `4`, appearing only as neighbours, never as heads).
- Parse with `str::split` / `split(',')` + `trim` + `parse::<u32>()`; no regex
  needed. Blank lines are skipped.

## Data structures

- `FxHashMap<u32, Vec<u32>>` adjacency map (node → neighbours), built
  symmetric: `adj[a].push(b); adj[b].push(a)`, creating entries for both sides
  so neighbour-only nodes are included. Uses vendored `rustc-hash`.
- BFS per corner: `VecDeque<u32>` frontier plus `FxHashMap<u32, u32>` distance
  map.
- Four distance maps are merged into `max_dist: FxHashMap<u32, u32>` = max over
  the four corner distances per node.

## Algorithm

1. `parse(input: &str) -> FxHashMap<u32, Vec<u32>>` — build the undirected
   adjacency map, skipping duplicate edges defensively.
2. `corners(...) -> Vec<u32>` — collect degree-2 nodes; puzzle guarantees 4.
3. `bfs(adj, corner) -> FxHashMap<u32, u32>` — unweighted shortest distances.
4. For each node, `max_corner_dist = max` over the 4 BFS maps; answer is the
   `argmin`. Assert uniqueness (fails loudly otherwise).

Cost at the input's size: `V = 1681`, `E = 3280`. Four BFS runs at
`O(V + E)` each ≈ 4 · 5000 operations — instantaneous; parsing is `O(E)`.

## Edge cases

- Nodes appearing only in neighbour lists (example: lights `2` and `4`) — the
  symmetric insert covers them.
- Blank/whitespace lines in the input — skipped.
- Duplicate edge listings — deduplicated on insert.
- Headless/invalid input (no corners, disjoint graph, even grid): functions
  panic with a clear message rather than returning a wrong ID; not expected
  from the puzzle text, which states the system is one square grid.

## Tests

1. **Puzzle example** (3×3 grid) → middle ID is `6`:
   ```text
[puzzle example removed]
   ```
   `middle_light(example) == 6`.
2. Example properties: corners are `{4, 2, 3, 7}`; node `6` is at distance `2`
   (`N−1`) from every corner; the minimizer is unique.
3. **Synthetic 5×5 grid**, built by a test helper `grid_input(n)` that wires
   IDs `r·n+c+1` orthogonally and then reverses line order (order-invariance):
   `middle_light(grid_input(5)) == 13`.
4. **Real input** (via `include_str!("../../input.txt")` after copying
   `/puzzle/input.txt` to `/work/input.txt`): minimizer exists, is unique, and
   its max corner distance is `40` (= 41−1). No hard-coded answer — this tests
   the center property, the printed value is then trusted.

`middle_light` takes the full manual text; there is no size parameter (the
example and the real input both describe complete grids), so the example is
tested through the same entry point the binary uses.

## Build layout

Cargo workspace at `/work`: shared library crate `common` (parse, BFS,
`middle_light`) and one binary crate `day06` that reads `input.txt` from its
working directory and prints only the answer. Offline, pinned toolchain, only
vendored crates (`rustc-hash`) via source replacement at `/opt/vendor`.

## Self-test

- `cargo test --offline` — red first (4/4 failing on `unimplemented!()` stubs),
  then green: 4/4 pass (example middle = 6; example corners/distances;
  synthetic 5×5 reversed-order grid = 13; real-input 41×41 center property).
- `cargo run --release --offline` in `/work` on `input.txt` prints `[answer]`
  (verified byte-exact: `5 5 1 \n` via `od -c`, nothing else on stdout).
- Wall time for the release run: ~25 ms including process startup; the four
  BFS passes over 1681 nodes / 3280 edges are sub-millisecond.

Departures from the plan: none in the design — the build follows the sections
above. One pre-plan probe was corrected along the way: a quick shell
mention-count of IDs (110×1, 437×2, 663×3, 471×4) looked incompatible with a
grid, but a proper edge-set analysis proved the premise (each edge listed once,
asymmetrically; degrees 4×2, 156×3, 1521×4 — exactly a 41×41 grid); the plan's
assumption stands. The plan named `rustc-hash` for maps and that is what the
code uses; `itertools`/`regex` turned out unnecessary.

## Part 2

_Not requested — part 1 only._
