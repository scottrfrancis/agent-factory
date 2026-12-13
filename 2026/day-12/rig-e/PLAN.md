---
principle: hierarchical portal-graph shortest path
category: shortest path
---

# Approach

The workshop is a self-similar maze: a single-character room type is expanded
recursively — every character of an `S x S` template grid of room types is
replaced by that room's own template — and after a fixed number of expansions
every remaining character is finally replaced by that room's `S x S`
wall/floor blueprint. The fully expanded maze has side `S^(E+2)`, which is far
too large to materialize, so the shortest left-edge-to-right-edge path is
computed on a compressed hierarchical model instead of the grid itself.

The structural fact that makes this work: every room's wall/floor blueprint
has exactly one gap on each of its four sides, always at the middle cell of
the side. Therefore every block, at every level of the hierarchy, meets its
neighbours only through a seam of aligned single-cell doorways, and any
left-to-right route decomposes into segments that each stay inside one block
and run from one doorway of that block to another. The blocks themselves are
tiling copies of only a handful of distinct room types, so the whole maze is
described exactly by a *portal graph*: one node per doorway of one
wall/floor-sized cell, intra-cell edges weighted by the shortest
doorway-to-doorway distance measured inside that cell's blueprint, and
unit-weight edges between the aligned doorways of horizontally/vertically
adjacent cells. That graph is astronomically large but perfectly regular, so
we never build it; instead we compute, for every room type `n` and every
level `k`, a 4x4 matrix `M[k][n]` whose entries are the minimum number of
steps from any doorway on side X of a level-`k` block of type `n` to any
doorway on side Y (sides: left, right, top, bottom). Level 0 matrices come
from a plain BFS on each room's blueprint. The level-`k` matrix of a room is
computed from the level-`k-1` matrices of the rooms named in its template:
build a *reduced graph* whose nodes are `(x, y, side)` for the `S x S` cells
of the template and the four sides; intra-cell edges carry the child's matrix
entries, and inter-cell seam edges carry weight 1. Four multi-source
Dijkstras (sources = the cells on one block boundary, seeds at distance 0)
yield the four rows of `M[k][n]`. The final answer is the left-to-right entry
of the matrix of the starting room type at level `E+1`, where `E` is the
number of recursive expansions the puzzle demands (a parameter of the solver;
the binary uses the puzzle's value).

Correctness of the reduction is the main risk (a doorway-level model may in
principle underestimate the true grid distance, because it forgets which row
of a seam was used), so the plan includes an independent reference solver
that builds the portal graph explicitly for small expansion counts — where it
is merely large, not astronomical — and the tests assert that the two
solvers agree on both the sample schematic and the real input up to that
frontier, in addition to the sample's published answers.

# Input

The input is a catalogue of room types. Each room type is introduced by a
header line naming its single-character identifier, followed by a blank line,
then an `S x S` block of lines (the template grid; each character is the
identifier of another room type), a blank line, and an `S x S` block of
wall/floor characters (the blueprint), and a trailing blank line. Identifiers
are case-sensitive ASCII letters or digits; every identifier appearing in a
template has a definition. `S` is inferred from the line length and is
uniform across rooms (5 in the puzzle's sample, 19 in the real input).

Parsing produces, per room: its identifier, its template as an `S x S` array
of room indices (resolved through the identifier table), and its blueprint
as an `S x S` boolean wall grid.

The solver entry point takes the parsed catalogue, the identifier of the
starting room, and the expansion count `E` (the binary uses the puzzle's `E`;
tests exercise smaller `E`). It returns the step count or `None` if no path
exists, in which case the binary prints nothing and exits with a non-zero
status.

# Data structures

- `Schematic`: room count `R`, side length `S`, templates `Vec<[u8; S*S]>`
  (template cells as room indices), blueprints `Vec<Vec<bool>>` (wall flags),
  and the identifier→index table (`[Option<usize>; 128]` keyed by ASCII).
- `Dist = [[u64; 4]; 4]` matrices; `levels[k] = Vec<Dist>`, one matrix per
  room per level; levels are computed bottom-up and all kept (small).
- Distance sentinel `INF = u64::MAX / 4` for unreachable doorway pairs.
- Dijkstra state over `(x, y, side)` reduced-graph nodes during level-k
  evaluation: flat distance arrays of size `4 * S * S` plus a binary heap.
- Reference solver (tests only): expanded material grid `Vec<u8>` of room
  indices, side `S^(e+1)`; portal-graph distances as flat `u32` array of
  size `4 * N^2` plus a binary heap.

# Algorithm

1. Parse the catalogue; validate: all `S x S` blocks square and consistent,
   every template identifier defined, each blueprint has exactly one opening
   per side (asserted in tests; assumed by the design).
2. Level 0: for each room, locate its four doorway cells (the openings on the
   middle of each side) and run one BFS per doorway over its blueprint (open
   cells, 4-neighbour moves) to fill `M[0][room][X][Y]`; `INF` if a doorway
   pair is disconnected.
3. Levels 1..=E+1: for each room, form the reduced graph of its template:
   nodes `(x, y, side)`; intra-cell edges `(x,y,s) <-> (x,y,s')` weighted by
   the child's level-(k-1) matrix (skip `INF`); seam edges `(x,y,right) <->
   (x+1,y,left)` and `(x,y,bottom) <-> (x,y+1,top)`, both of weight 1. For each of the four sides run one multi-source Dijkstra seeded
   with the 19 (i.e., `S`) boundary nodes of that side at distance 0; the
   row `M[k][room][X][*]` is the minimum distance achieved at each boundary
   node set.
4. Answer: `M[E+1][start][LEFT][RIGHT]`.
5. Reference solver for tests: expand the template substitution `e` times
   into the material name grid (side `N = S^(e+1)`), run one Dijkstra over
   the explicit portal graph (4 nodes per cell; intra-cell edges from
   `M[0]`, seam edges of weight 1) from all left-column doorway nodes to all
   right-column doorway nodes.

Cost: level-0 BFS is `O(R * S^2)` per doorway, i.e. `O(4 R S^2)` total. Each
level-k evaluation runs `4` Dijkstras per room on `4 S^2` nodes with about
`14` edges per node, `O(R * 4 * S^2 log S)` per level; with `R = 36`,
`S = 19`, and ten levels this is a few million operations — instant. The
answer grows past `u32`, so all distances are `u64`.

# Edge cases

- Rooms whose blueprint is internally disconnected: some doorway pairs are
  unreachable (`INF`); such edges are simply absent from the reduced graph,
  and `INF` must propagate through summation without overflow (sentinel kept
  well below `u64::MAX`; `INF` edges never relaxed).
- A doorway may be unreachable from a whole block side at some level: the
  matrix entry stays `INF`.
- If the final left-to-right distance is `INF` (no route), the solver
  returns `None` and the binary exits non-zero silently.
- Start/end definition: starting *on* a leftmost empty cell costs 0 steps;
  the rightmost empty cell counts as reached when stepped on — the portal
  model matches this by seeding boundary nodes at 0.
- The seam edges are only valid because the doorways of neighbouring blocks
  line up row-for-row / column-for-column (every opening sits at its side's
  middle); a structural assertion test guards this.
- `S` differs between sample (5) and input (19): nothing is hard-coded to
  either; `E` likewise is a function parameter.

# Tests

`TESTS.md` lists them; in short: (1) unit tests of blueprint BFS distances,
including a disconnected blueprint from the sample; (2) the puzzle's sample
schematic at its two published checkpoints, driven through the
expansion-parameterized solver; (3) cross-validation of the hierarchical
model against the explicit portal-graph reference on the sample for small
expansion counts and on the real input for the two smallest counts;
(4) an end-to-end run of the compiled binary on the sample schematic
comparing its trimmed stdout with the sample's published answer.

# Self-test

10 tests cover the code (plus one heavyweight cross-check marked
`#[ignore]`): all pass in about 0.2 s in the default debug `cargo test` run,
and the ignored real-input cross-check at expansion count 2 passes in ~3.5 s
in release mode. The release binary on the real input completes in ~0.04 s
and prints the answer alone. Both published sample checkpoints are
reproduced exactly, and the hierarchical model agrees with the explicit
portal-graph reference everywhere the reference is computable.

Departures from the plan as written above: (a) the reference solver was
implemented by reusing the same reduced-graph Dijkstra over the materialized
cell grid with u64 distances instead of a separate u32 implementation —
simpler, and memory was ample even for the ignored heavyweight check; (b) the
level-0 BFS runs as one multi-source BFS per blueprint side rather than four
single-doorway BFS runs, which is equivalent given one opening per side; (c)
no vendored crates were needed — the implementation uses only the standard
library.
