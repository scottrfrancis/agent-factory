---
principle: portal-graph dynamic programming over a recursively substituting maze
category: shortest path
---

# Approach

The map is never materialised. It is defined by a two-stage process: a *substitution* stage
repeatedly replaces every cell of a grid of type names with that type's *template* (a square
grid of type names), and a *deployment* stage replaces every remaining type name with a fixed
square diagram of wall and floor cells. The result is a tiling of equal-sized square tiles, one
tile per name, and the pattern of tile types is the output of the substitution stage.

Every tile has exactly one opening in the middle of each of its four outer walls, so in the
deployed map each tile is joined to each of its four neighbours by a single cell-wide passage
(the openings of adjacent tiles coincide because they sit at the same offset). The map is
therefore a grid graph whose vertices are tile openings and tile interiors.

The key observation is that a tile-boundary opening which is not connected, through the
interior of its own tile, to another opening of that tile is a dead end: a path that enters it
can only leave by the way it came, so no shortest path uses it. The same statement holds at
every level of the substitution hierarchy for any square block of tiles that is aligned with
the hierarchy: an opening on the outer boundary of such a block that is not connected through
the block to another opening on the block's boundary is unusable. This prunes the boundary of a
block from thousands of openings down to a handful (at most four in practice), and the count
does not grow with the level, because the interior of a block is a maze whose through-paths
are the same at every scale.

Each block type is therefore summarised, at each level, by a *portal structure*: the surviving
boundary openings, each recorded with its side and its offset along that side, grouped into
connected groups, together with the shortest distance inside the block between every pair of
openings in a group.

Portal structures are built bottom-up. A block one level up is an n x n arrangement of blocks
of the previous level, whose types are read from a template, so its portal structure follows
from the structures one level down: form a weighted graph whose vertices are pairs
(sub-block, surviving opening); join every two openings of the same group of a sub-block by an
edge weighted with their distance through that sub-block; join, with weight one, each opening
on the side of a sub-block that faces a neighbouring sub-block to the opening at the same
offset on the facing side of that neighbour, when both survive; then compute shortest paths
between the openings that lie on the outer boundary of the arrangement. Openings that reach at
least one other boundary opening survive and form the groups of the new structure; the others
are discarded, which is exactly the dead-end rule one level up.

Repeating this to the required number of expansions gives the portal structure of the whole
map. The answer is the smallest distance between an opening on the left boundary and an opening
on the right boundary of the same group.

# Input

The schematic is a sequence of blocks. Each block starts with a header line of the form
`Room "X":` where `X` is a single, case-sensitive character naming the type; the header is
followed by two square diagrams separated from the header and from each other by blank lines.
The first diagram is the template: a square grid of type names. The second is the deployment
diagram: a square grid over the two symbols `#` (wall) and `.` (floor).

Parsing produces, per type, a name (`char`), a template (`Vec<Vec<char>>`) and a deployment
diagram (`Vec<Vec<u8>>`, one cell per character, with floor marked distinctly from wall). All
templates and all deployment diagrams of one schematic are squares of the same side length;
the parser rejects a schematic that violates this, that uses a name outside the schematic's own
alphabet, or that contains a character other than the two wall/floor symbols.

The starting grid is the template of one particular type, fixed by the puzzle statement and
supplied to the solver as a parameter (the schematic does not mark it). The number of
substitution rounds is likewise a parameter of the puzzle statement, not of the schematic.

# Data structures

- `Schematic`: the parsed rooms, an index from name to room, and the starting name.
- `Room`: name, template (grid of names), deployment diagram (grid of wall/floor flags).
- `Grid` (`Vec<Vec<u8>>`): a materialised map of wall/floor cells, used only for the base
  level of the recursion and for the reference search.
- `Portal`: the summary of one block at one level:
  - `doors: Vec<Door>` — the surviving boundary openings; a `Door` is a side
    (north/east/south/west) plus an offset along that side, in cell coordinates;
  - `comps: Vec<Vec<usize>>` — groups of indices into `doors` that are mutually reachable
    through the block;
  - `dist: Vec<Vec<Vec<u64>>>` — for each group, the symmetric matrix of distances through
    the block between its openings.
- The composition graph is an adjacency list `Vec<Vec<(usize, u64)>>` over
  `(sub-block row, sub-block column, opening index)` triples flattened to `usize` ids, plus a
  list of candidate boundary openings, each a triple (side, offset in whole-block coordinates,
  graph id).
- `BinaryHeap` entries `(Reverse(cost), node)` for the shortest-path searches.

Distances are `u64`: the map's side grows geometrically with the level and so does the answer.

# Algorithm

1. Parse the schematic; validate shapes, alphabet and symbols.
2. Base level (level 0), per type: materialise the deployment of the type's template
   (n x n tiles of m x m cells), enumerate the openings on the four sides of that block,
   label the connected components of floor cells, and keep the openings that belong to a
   component containing at least two openings. For each kept group, run one breadth-first
   search per opening to fill the distance matrix.
3. Level k+1, per type, given the portal structure of every type at level k and the side length
   of a level-k block:
   - build the composition graph: one vertex per surviving opening of each of the n x n
     sub-blocks; intra-sub-block edges from the level-k groups; inter-sub-block edges of cost
     one between facing openings at equal offsets;
   - enumerate the openings on the outer boundary of the arrangement (each is a surviving
     opening of a boundary sub-block lying on its outward-facing side), mapping its offset
     into whole-block coordinates;
   - run one Dijkstra search per boundary opening over the composition graph; two boundary
     openings are in the same group exactly when one is reachable from the other;
   - keep the groups of size at least two and record their pairwise distances.
4. The answer for the whole map is the minimum, over groups of the top-level portal structure,
   of the distance between a west-side opening and an east-side opening.
5. The program prints that number alone. If the schematic cannot be parsed, or no group
   contains both a west and an east opening, it prints nothing and exits with a non-zero
   status.

Cost. Let n be the template side (tiles per block side at the base level) and d the number of
surviving openings per sub-block (empirically at most 4, and it does not grow with the level).
A composition graph has O(n^2 d) vertices and O(n^2 d^2) edges; at most O(n d) boundary
openings are searched, each with a Dijkstra run over that graph. Per level and type this is
O(n^3 d^3 log(n d)) operations; with the schematic's constants (n = 19, 36 types, 8 levels)
the whole computation is a few million operations and a few kilobytes, so it runs in
milliseconds.

# Edge cases

- A type whose interior connects no two openings yields an empty portal structure; the
  composition must cope with sub-blocks that contribute no vertices at all.
- Several groups in one portal structure, and groups whose openings all lie on one side.
- Openings that coincide in offset across a side boundary: the composition joins openings by
  offset, never by index, so a sub-block with several openings on one side is handled.
- Corner sub-blocks contribute openings on two sides to the arrangement's boundary.
- Distances grow geometrically with the level, so all costs are 64-bit.
- The leftmost and rightmost columns of the deployed map contain floor cells only at tile
  openings, and a dead-end opening cannot serve as a start or an end, so restricting the answer
  to surviving openings loses nothing.
- The maze is a forest (no cycles) in practice, which makes the shortest path unique, but the
  algorithm does not rely on that: it computes shortest paths, so it stays correct if a
  schematic produced cycles.
- A malformed schematic, a missing input file, or a map with no route must produce no output
  and a non-zero exit status, never a guess.

# Tests

`TESTS.md` lists the tests and the inputs they use. They cover:

- parsing: the schematic's blocks, sizes, names and symbols are read exactly, and malformed
  schematics are rejected;
- the base level: deploying the starting template with zero substitution rounds reproduces a
  published map cell for cell, which validates parsing, substitution and deployment together;
- the reference search: a plain breadth-first search over a materialised map gives the expected
  answer for several small numbers of rounds, which validates the reference itself;
- the dynamic program against the reference: for every number of rounds for which the map can
  be materialised, the dynamic program's answer equals the reference answer, and the portal
  structure of a composed level equals the one computed directly from the materialised block,
  which validates the dead-end pruning and the composition;
- the published answers for the full number of rounds, for both the small example schematic and
  the real one;
- the program's output: for each schematic the program can run on, the program is executed on
  that schematic and its output, trimmed, equals the expected answer, with no label or
  decoration;
- failure behaviour: with no input the program prints nothing and exits non-zero.

# Self-test

- Tests: 16 integration tests, all passing — 3 on parsing, 3 on deployment and the reference
  search, 7 on the dynamic program and its portal structures, 3 on the program itself. There are
  no unit tests inside the crates.
- The whole `cargo test` run takes about 17 s, almost all of it spent in the reference
  breadth-first searches over materialised maps (the largest is 6859 x 6859 cells) and in
  rebuilding every level in the portal-shape test. `cargo run --release` on the input takes
  about 0.2 s.
- Where the build departed from the plan:
  - The portal structures and the direct portal computation belong to the library's public
    interface, so a test can compare a composed level against a directly computed one; the plan
    treats them as internal data structures.
  - The reference breadth-first search lives in the library, not in the tests, so that both
    schematics can be driven from the tests without duplicating it.
  - The plan put the whole computation at "a few million operations ... milliseconds"; measured,
    the nine levels of the real schematic take about 0.2 s in release mode, most of it in the
    Dijkstra searches over composition graphs of about 1.4 thousand nodes.
  - The bound of at most four surviving openings per block is enforced by a test rather than
    assumed; the algorithm itself does not depend on it.
  - The program is a thin wrapper over `common::solve`: it reads `input.txt`, calls the solver
    with the puzzle's number of rounds and prints the result, exiting non-zero with no output
    if the schematic cannot be read or has no route.
