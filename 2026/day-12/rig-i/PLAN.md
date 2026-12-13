---
principle: hierarchical shortest paths via boundary-port distance summaries
category: shortest path
---

# Day 12 plan

## Approach

The workshop is a self-similar map. Each room type has a recursive layout, which is a square grid of room names, and a mundane layout, which is a square grid of walls and floor. Start from the recursive layout of one root room. Expand it a fixed number of times. Then replace every remaining name with that room's mundane layout. The answer is the shortest 4-neighbour walk over floor cells from any floor cell in the leftmost column to any floor cell in the rightmost column. After the expansions, the map is far too large to build. Instead, the plan summarises each room type at each expansion level as a small set of *ports* with a distance matrix between them. Ports are the floor cells on the room's outer border. Level 0 is the mundane layout, and the matrix comes from BFS. Level L+1 for room X is a graph made from the level-L summaries of the children in X's recursive layout. Two kinds of edges join the ports. Ports of the same child are linked by that child's matrix. Ports that face each other across a shared side of adjacent children are linked with weight 1. Running Dijkstra from each outer port of this graph gives the level-L+1 matrix. The answer comes from the root's summary at the final level. It is the minimum matrix entry from a west-side port to an east-side port. Within one level, every room type has the same side length, so adjacent children always line up.

## Input

The input is a text file of room blocks separated by blank lines. Each block has a header line with the room's one-character, case-sensitive name in double quotes. After the header come a blank line and the recursive layout. The recursive layout has n lines of n name characters. Then come a blank line and the mundane layout, which has m lines of n cells made of `#` and `.`. The two layouts may have different sizes. The example uses 5 and 5, and the real input uses 19 and 19, with 36 room types. Trailing newlines and extra blank lines are allowed. Parse the file line by line with a small state machine: header → recursive rows → mundane rows. Use the line counts to decide where one block ends. Do not rely on the number of blank lines. Store each room as `struct Room { name: char, rec: Vec<Vec<u8>>, mundane: Vec<Vec<bool>> }`, where `true` means floor. Keep the rooms in a `HashMap<u8, usize>` from name to index. The root room is `T`. Validate that all recursive grids have one size n, that all mundane grids have one size m, and that every name used in a layout is defined.

## Data structures

- `Port { side: u8 /*0=N,1=E,2=S,3=W*/, pos: u64 }`. `pos` is the offset along the side, measured in final-level cells from the top or left end of that side. It needs `u64` because a side at the top level has m·n^(k+1) cells.
- `Summary { ports: Vec<Port>, dist: Vec<Vec<u64>> }` for each room at each level. An unreachable pair is stored as `u64::MAX`. Additions saturate.
- One `Vec<Summary>` per level, indexed by room. Only the current level and the next level are needed.
- A temporary composite graph for each room and level, stored as adjacency lists `Vec<Vec<(usize, u64)>>`. Its nodes are (child row, child col, port index) triples, numbered densely. Add a lookup from (child, side, pos) to the node index for the cross-child edges. For example, sort or hash each child's ports by side and position.
- `BinaryHeap<Reverse<(u64, usize)>>` for Dijkstra.

## Algorithm

1. Parse the input. The number of levels is `expansions + 1`. The first composition, made from the root's own recursive layout, counts as expansion 0.
2. Level 0: for each room, list the floor cells on the border of the mundane layout. A corner cell lies on two sides and becomes two ports. Run BFS from each of these cells inside the m×m grid. Keep the distances between port cells. Cell size s = m.
3. Repeat `expansions + 1` times to build level L+1 from level L, with child size s. For each room X:
   - Create a node for every port of every child c=(i,j) in X's layout. Child c uses the level-L summary of the room named at `rec[i][j]`.
   - Add the child's matrix entries as edges inside each child, both ways.
   - For each child port on side E, find the port of the child at (i,j+1) on side W with the same `pos`. Do the same for S and the child at (i+1,j) on side N. Add a weight-1 edge both ways for each matching pair.
   - The outer ports are the child ports on sides that lie on X's border. Their new `pos` is `child_offset * s + pos`.
   - Run Dijkstra from each outer port and record the distances to all outer ports.
   - Optional pruning: drop an outer port that cannot reach any other outer port. It cannot be part of any west-to-east walk. Store the result as X's level-(L+1) summary. Then set s ← s·n.
4. In the root's final summary, the answer is the minimum `dist[a][b]` over ports a on side W and b on side E. If both are on the W/E sides, a top-left or bottom-left corner floor cell can be both. Steps are counted as moves, so a start cell equal to the end cell would count 0.

Cost: the real input has n = 19 and 361 children per composite. Each child has at most 4·19 ports before pruning, and in practice there are only a few, one per door. Each composite therefore has at most a few thousand nodes. Dijkstra runs from at most 76 outer ports. Over 36 rooms × 9 levels, the whole run is tens of milliseconds. The largest distances are about 10^15, which fits in `u64`.

## Edge cases

- Stated assumption: each mundane room has one opening per side. The input matches it, and every opening is the middle cell of its side. Do not hard-code that. A general border-port treatment costs nothing extra.
- Some rooms have openings that do not connect to each other, or have no connections at all. Their matrix rows are `u64::MAX`, so use saturating addition.
- A shortest path between two ports of a room may leave that room and come back in through a neighbour. This only happens in the composite one level up, and Dijkstra there handles it. Summaries are never used as final answers except at the root.
- With 0 expansions, the map is just the root's layout made of mundane rooms. The example's 25×25 map is this case.
- Distances exceed 32 bits. Use `u64` for positions and distances.
- If the root has no W-to-E path, report a clear error. The puzzle implies that a path exists.
- Parsing must handle CRLF and a missing final newline.

## Tests

`TESTS.md` lists the puzzle's own example first. It uses the four-room schematic, root `T`, and `solve(input, expansions)` with expansion counts 0 and 8. Both expected values come from the puzzle text. A 1-expansion check from the reference prototype covers the boundary between composition levels. Unit tests cover these parts: port extraction and BFS distances for a single mundane room, the mapping of composite-port `pos` across child offsets, cross-child edge matching, and parsing details such as block counts and grid sizes. The last test runs the real input with 8 expansions as a regression.

## Self-test

- Tests: 14 in total (12 in `common`, 2 binary tests in `day12`), all passing under `cargo test`.
- Time: the full `cargo test` run takes about 0.5 s after the build. The release binary takes about 81 ms on the real input.
- Departures from the plan:
  - Parsing finds the end of each block by the next `Room "` header, not by counting the recursive and mundane lines. Blank lines are dropped first.
  - `level0` takes only the room and derives the cell size from the grid. `build_graph` takes no lookup table argument and builds its cross-child index per pair.
  - TESTS.md item 6 (room `2` has four mutually unreachable doors) is wrong for the example. Room `2` connects N to W and E to S, so the test checks those distances and that the cross pairs are unreachable.
  - The binary hard-codes 8 expansions, as the puzzle requires.
  - Clippy is not installed for the pinned toolchain, so lint was not run.
