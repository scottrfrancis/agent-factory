---
principle: minimum-cost bipartite assignment over shortest-path distances
category: graph search
---

# Approach

The input holds several independent rectangular mazes, one per group of robots. In
each maze, a set of robots scattered on open floor must each end up on a distinct
shelter tile. A robot is steered one square at a time, and every such step counts
as one instruction; robots cannot enter wall tiles, and two robots may never be on
the same square at once. We are asked for the fewest instructions that get every
robot of a group into its own shelter, and then for the product of those minima over
all groups.

Because only one robot moves at a time and parked robots need never move again, the
total number of instructions is simply the sum of the lengths of the routes the
robots take, and we are free to pick any order in which to drive them. The task per
maze therefore factors into two classic sub-problems: first find each robot's
shortest distance to every shelter (unweighted grid BFS), then choose a one-to-one
robot-to-shelter pairing that minimizes the sum of those distances (a minimum-cost
perfect matching, solved with the Hungarian algorithm). Pairwise routes follow
shortest paths in an open-floor maze, so occupied squares on a route are vacated
either before the moving robot arrives (they are another robot's start, which moves
away as part of the plan) or are the target shelter of an already parked robot (which
a shortest-path route can be chosen to pass around without extra length); the worked
examples confirm that the realized optimum equals the assignment optimum, so the
no-co-occupancy rule does not add moves. The final answer is the product of the
per-maze minima.

# Input

The input is one text file containing several mazes separated from each other by
blank lines. Each maze block is one maximal run of non-empty lines. Every line of a
block is a row of single-character cells of four kinds: wall, open path, robot start
(which is also open path), and shelter (which robots may enter). All rows within a
block have equal length. Each parsed block becomes a `Region`: its `width` and
`height` as `usize`, its cells as a flat `Vec<u8>` in row-major order, the row-major
indices of all robot starts in row order as `Vec<usize>`, and likewise the indices
of all shelters. Blank lines (including several in a row, or surrounding whitespace)
only delimit blocks; trailing newlines are ignored. Any block whose rows differ in
length is a parse error.

# Data structures

- `Region { width, height, cells: Vec<u8>, robots: Vec<usize>, shelters: Vec<usize> }`,
  one per maze; cell values are raw bytes of the four kinds.
- During BFS from one robot: a queue (`VecDeque<usize>`) of cell indices and a
  `dist: Vec<u32>` grid (with an unreachable sentinel), both size `width * height`.
- Cost matrix `cost: Vec<Vec<i64>>` of shape `robots × shelters`, entry = BFS
  distance or a large finite sentinel `INF` when a shelter is unreachable.
- Hungarian working set for a rectangular `n × m` matrix (`n ≤ m`): potentials
  `u`, `v`, match column→row `p`, and back-pointer `way`, each `Vec<i64>` /
  `Vec<usize>` of length about `n + 1` or `m + 1`, 1-indexed.

# Algorithm

1. Parse: split the file into blocks on blank lines, parse each into a `Region`,
   collecting robot and shelter indices while scanning cells.
2. Per region: for each robot `r`, run plain BFS over the passable cells (anything
   that is not a wall — paths, shelters, robot starts) from the robot's start, giving
   shortest distances to every cell; read off the distances to all shelters into row
   `r` of the cost matrix (sentinel `INF` when unreachable).
3. Matching: with `n` robots and `m` shelters (`n ≤ m` required, else error), run
   the Hungarian algorithm on the `n × m` cost matrix to assign every robot a
   distinct shelter at minimum total cost. Standard potential-based implementation,
   `O(n²·m)` additions/comparisons. If the optimum uses a sentinel edge (i.e. the
   result is at least `INF`), the region is unsolvable: report an error.
4. The region's answer is the optimum total as `u64`. The puzzle answer is the
   product of the per-region answers, accumulated in `u64`.

At the real input's size this is trivial: the largest maze has about 5k cells
(`width × height ≤ 97 × 49`), BFS is `O(width·height)` per robot for at most a dozen
robots, and the Hungarian step is `O(n²·m)` with `n = m ≤ 12` — microseconds in all.
The whole run is dominated by reading the file.

# Edge cases

- Several blank lines between mazes, surrounding whitespace, and a trailing newline
  must not create phantom regions.
- Ragged rows inside one block are a parse error.
- A maze may contain more shelters than robots; the rectangular Hungarian handles
  `n < m`. Fewer shelters than robots is unsolvable: error.
- A shelter unreachable from some robot yields an `INF` matrix entry; the matching
  falls back to reachable pairs, and only when no perfect matching of finite cost
  exists does the region report failure.
- A region with zero robots (or no regions at all) is malformed input: error, not
  an answer of 1.
- Distances and sums far exceed `u32` range once multiplied across regions, so
  instructions are counted in `i64` internally and the product in `u64`.
- On any failure (parse error, unsolvable region) the binary prints nothing to
  stdout and exits with a non-zero status, reporting the cause on stderr.

# Tests

`TESTS.md` lists them in full. In order of importance: the three worked example
mazes each through `min_instructions` against their stated minima; the whole worked
example through `solve` and through the real binary's stdout against the stated
product; then small hand-built mazes that isolate one behavior each — a one-step
solve, a maze where the globally optimal pairing is not any robot's own nearest
shelter, unreachable shelters, and the binary's failure mode (empty stdout, non-zero
exit).

# Self-test

12 tests (10 library integration tests in `common`, 2 end-to-end binary tests in
`day10` that run the built binary in a temp directory), all passing. The full
release-profile `cargo test` plus `cargo run --release` completed in well under a
second combined; the solver itself runs in about a millisecond on the real input
and prints the answer alone on stdout. Details (commands and raw output) are in
`SELFTEST.md`. The build followed the plan with one elaboration: robot start tiles
and shelter tiles were both treated as passable during BFS (implied by the design,
made explicit in the code), and ragged rows plus robot-less or shelter-less regions
were made hard errors rather than being silently tolerated.
