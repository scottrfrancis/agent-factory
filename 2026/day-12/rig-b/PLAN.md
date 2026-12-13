---
principle: hierarchical shortest paths over self-similar 4-port nodes
category: shortest path
---

# Day 12, part 1: plan

## Approach

The schematic defines several room types. Each type has two square diagrams of the same size `n` (odd). One is a grid of room names used when the type is expanded recursively. The other is a wall/floor maze used when the type is placed as a plain room. A plain room is walled all round except for one doorway per side, and the doorway sits at the middle cell of that side. The workshop is room `T` expanded recursively a fixed number of times (`expansions`, which is 8 for the real puzzle), with every room in the resulting name grid then placed as a plain room. We want the fewest 4-directional moves from any floor cell in the map's leftmost column to any floor cell in its rightmost column. The full map is `n^(expansions+2)` cells on a side, far too big to build, so we never build it.

Call a plain room a level-0 node. A level-k node of type `X` is `X`'s name grid with each name replaced by a level-(k-1) node. The workshop is `T` at level `expansions + 1`. Every node has the same outer shape: a square whose boundary openings are the outward doors of the leaf rooms along its edge. The key fact, checked against the real input and the example at every level the puzzle uses, is that only the opening at the middle of each side is **live**: it connects to some other boundary opening through the node's interior. Every other opening is a dead end. A shortest path can never pass through a dead opening, so each node, at every level, acts as a **4-port node** with ports L, R, U, D and a 4×4 matrix of interior distances between them. Level 0 matrices come from BFS inside each maze. A level-k matrix comes from Dijkstra over the `n×n` grid of level-(k-1) 4-port children, where crossing from one child's port to the neighbouring child's facing port costs one step. The answer is entry `[L][R]` of `T`'s matrix at level `expansions + 1`. Since the real input only satisfies this property by design, the solution checks it at every level and fails loudly if it breaks, rather than returning a wrong number.

## Input

Plain text with blank-line-separated blocks, three per room type:

1. a header line holding the type's one-character name between double quotes (names are case-sensitive, and digits count as names);
2. `n` lines of `n` name characters: the recursive diagram;
3. `n` lines of `n` characters from `#` and `.`: the plain diagram.

Parse by splitting the text into lines. Strip a trailing `\r` from each line and skip blank lines. Then read the stream as repeating groups of header, `n` recursive rows, and `n` plain rows. `n` is the length of the first diagram row and must not be hard-coded: the example uses 5 and the real input uses 19. Map each name `u8` to a dense index `0..R` through a `[u8; 256]` lookup table (`R` is 36 in the real input). Into:

- `n: usize`, `mid = n / 2`;
- `names: Vec<u8>` (index → char), `index_of: [u8; 256]` (with a sentinel for unknown);
- `rec: Vec<Vec<u8>>`: per type, `n*n` child type indices in row-major order;
- `plain: Vec<Vec<bool>>`: per type, `n*n` floor flags in row-major order.

Validate while parsing:

- every diagram is `n×n`;
- every name in a recursive diagram is a defined type;
- type `T` exists;
- each plain diagram's border has floor exactly at the middle cell of each side and nowhere else on that side. Corners count as part of two sides.

Any failure is an `Err`.

## Data structures

- `type Mat = [[u64; 4]; 4]`, with port order `L=0, R=1, U=2, D=3` and `INF = u64::MAX` meaning not connected. The diagonal is 0.
- `levels: Vec<Mat>` indexed by type, for the current level, and replaced wholesale per level (double buffer: `cur`, `next`).
- The child graph for one node `X` at one level has `n*n*4` vertices, with id `(r*n + c)*4 + port`. Edges are not stored. They are generated on the fly from `rec[X][r*n+c]` and `cur`:
  - *interior* edges `p → q` (`p ≠ q`) with weight `cur[child][p][q]` when finite;
  - *crossing* edges of weight 1: `R` of `(r,c)` ↔ `L` of `(r,c+1)`, and `D` of `(r,c)` ↔ `U` of `(r+1,c)`.
- Dijkstra uses `dist: Vec<u64>` of length `n*n*4` (reused across runs) and a `BinaryHeap<Reverse<(u64, u32)>>`.
- The liveness check uses `comp: Vec<u32>` (component labels over the same vertex ids) and an explicit stack.

## Algorithm

1. **Level 0.** For each type, BFS the plain maze from each of the four door cells `(mid,0)`, `(mid,n-1)`, `(0,mid)` and `(n-1,mid)`, moving only on floor. Read off the distances to the other three doors, or `INF` if a door is unreachable. Cost: `R · 4 · n²`.
2. **Level k = 1 ..= expansions+1.** For each type `X`:
   - **Liveness check.** Label connected components of `X`'s child graph, counting an edge only when its weight is finite. The graph is undirected because the matrices are symmetric. The boundary ports of `X` are the outward ports of the border children: port L of `(i,0)`, R of `(i,n-1)`, U of `(0,i)` and D of `(n-1,i)` for `i in 0..n`, so 4n ports. For each boundary port with `i ≠ mid`, its component must contain no other boundary port. If one does, return `Err` naming the level, type, side and `i`. (Why the check is enough: a leaf opening that was dead at a lower level stays dead, because its reachable region is sealed inside that lower node. So the only candidate openings at level k are these `4n` outward child ports.)
   - **Matrix.** Run Dijkstra from each of the four middle boundary ports: L of `(mid,0)`, R of `(mid,n-1)`, U of `(0,mid)` and D of `(n-1,mid)`. Set `next[X][p][q]` to the distance found at the middle boundary port of side `q`. Use `saturating_add` or skip `INF` weights so nothing overflows.
   - Swap `cur` and `next`.
   - Per level: `R` types × (one component pass plus 4 Dijkstras) over `4n²` vertices, each with at most 4 edges. With `n=19` and `R=36` that is about 1.4k vertices per graph and about 200k Dijkstra-vertex settlements per level, for 9 levels. The total is milliseconds.
3. **Answer.** `cur[T][L][R]` after level `expansions+1`. If it is `INF`, return `Err("no path")`. Values reach about 10¹⁵, so use `u64` and never a 32-bit type.

Why the answer is the root's `L→R` port distance even though every left-column floor cell counts as a start and every right-column floor cell as an end: floor cells in the outermost column of the full map are exactly the outward doors of leaf rooms on that edge. By the liveness check, all but the middle one on each side are dead ends, so no path from them reaches the opposite side.

Public functions (the tests call these):

- `parse(input: &str) -> Result<Schematic, Error>`
- `leaf_matrix(s: &Schematic, ty: u8 /* name char */) -> Mat`: the level-0 matrix.
- `fewest_steps(s: &Schematic, expansions: u32) -> Result<u64, Error>`: the answer for `T` after `expansions` recursive expansions. With 0, only `T`'s own name grid is placed as plain rooms. The real puzzle calls it with `8`.
- `main` reads `/puzzle/input.txt` (or a path argument), calls `fewest_steps(&s, 8)` and prints the number.

## Edge cases

- **Disconnected doors inside a plain room.** Many mazes do not join all four doors, and some join none. These give `INF` matrix entries that must never be added as numbers.
- **Unreachable target.** `T`'s L and R ports may be disconnected at some level. Return an error and do not print `u64::MAX`.
- **The 4-port reduction does not hold.** A schematic where a non-middle edge child's outward door is live, for example a type whose grid is full of fully open rooms, must be rejected. The real input and the example both pass the check at every level.
- **Paths that leave a child and come back in through the same side, or turn back.** Dijkstra over the child graph handles these. Matrices hold interior-only distances. Paths that leave a node and come back are composed at the parent level.
- **The count of expansions.** 0 expansions means level 1 (the plain rooms of `T`'s grid). The real puzzle's 8 means level 9. Off-by-one here changes the answer by a factor of about `n`.
- **Size `n` differs** between the example (5) and the input (19). The door position is `n/2`, and `n` must be odd.
- **Case-sensitive names and digit names.** For example, `t` and `T` are different types, and `2` and `9` are names.
- **Types that never appear under `T`** are still parsed and computed. It is harmless and cheap.
- **CRLF, a trailing newline, or several blank lines** between blocks.

## Tests

`TESTS.md` lists them. They cover:

- **The puzzle's worked example at 0 and 8 expansions.** This is the only puzzle-given ground truth for both the small case and the full depth. It catches errors in the expansion count and in the recursion.
- **The example at 1, 2 and 3 expansions.** These values were confirmed by brute-force BFS over the fully built grid during planning, and they pin down each intermediate level.
- **Leaf matrices of the example rooms.** These check the BFS, the port order, the `INF` handling and symmetry before any recursion.
- **Small hand-made schematics:**
  - a straight corridor, whose answer is the map width minus 1 in closed form;
  - a schematic that breaks the liveness property, which must be rejected;
  - a schematic with no path, which must return an error.
- **Real input at 0 and 1 expansions** (checked by brute force), and the real answer at 8 as a regression value once the solution reproduces it.

## Self-test

- Tests: 20 in total (9 in `common/tests/example.rs`, 6 in `common/tests/hand.rs`, 3 in `common/tests/input.rs`, 2 in `day12/tests/binary.rs`). All pass.
- Run time: the full `cargo test` run takes under a second; the real-input tests take about 0.27 s. `cargo run --release` takes about 0.035 s.
- Departures from the plan:
  - The binary reads `input.txt` from its working directory, as AGENTS.md specifies, not `/puzzle/input.txt`. Workspace `input.txt` is a copy of the puzzle input.
  - The binary prints only the answer. On any error it prints nothing to stdout or stderr and exits 1.
  - The workspace has no external dependencies. The plan does not require any.
  - Dijkstra heap entries and component labels use `u32` vertex ids; distances are `u64`. Dijkstra and component labelling take caller-owned buffers, so the inner loops do not allocate.
  - Fixtures for the example and hand-made schematics are shared between the two test crates through `common/tests/fixtures/`.
  - No `rust-toolchain` file was added. The default toolchain (1.100.0) is used.
