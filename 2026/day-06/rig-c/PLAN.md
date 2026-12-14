---
principle: grid-graph embedding by collinearity (straight-line walks from adjacency)
category: graph search
principle_part2: rigid-registration of the layout to three anchor points (search over the 8 dihedral symmetries)
category_part2: geometry
---

# Day 6: Obscured Airfield (part 1)

## Approach

The instruction manual is the adjacency list of a graph that we are told *is* a square
grid graph: lights are cells, wires join orthogonally adjacent cells. The task is to
recover the geometric position of every light from adjacency alone and report the ID of
the light in the centre cell.

The only thing needed locally is to tell, at a vertex `v`, which of its neighbours lie
*straight through* from a given neighbour and which are *turns*. That is decided by
counting common neighbours: for two neighbours `u, w` of `v` in a grid,

- `u` and `w` are perpendicular (adjacent directions through `v`) iff they share **two**
  common neighbours, `v` itself and the diagonal cell;
- `u` and `w` are opposite (collinear through `v`) iff they share exactly **one** common
  neighbour, namely `v`.

So `straight(v, prev)` — the neighbour of `v` reached by continuing past `v` in the same
direction one arrived from `prev` — is a well-defined local function. Maximal
`straight` walks are exactly the rows and columns of the grid, so we can lay the grid out:
start at a corner (a degree-2 vertex), walk one boundary line to get the X axis and learn
`N`, then at each axis cell step to its off-axis neighbour and walk the whole column. Every
light gets coordinates; the centre cell `(N/2, N/2)` holds the answer.

The reconstruction is unique up to the eight dihedral symmetries of the square (a grid
graph with `N ≥ 3` has exactly those automorphisms, all of them geometric), and all of
them fix the centre cell, so the arbitrary choices of starting corner and of which
boundary line becomes the X axis cannot change the answer.

## Input

Text lines of the form `ID-NEIGH,NEIGH,...`: an integer light ID, a dash, then a
comma-separated list of the IDs it is wired to. Blank input is impossible; each line has
at least one neighbour in a grid (`N ≥ 2`).

- Connections are undirected and the manual may list a pair from either side only, and
  **not every light owns a line**: the real manual has 1577 lines but 1681 lights, because
  104 lights appear only as someone else's neighbour. So the node set is every ID
  occurring on *either* side of a dash, not the set of line prefixes.
- Edges are made undirected by inserting both directions and sorting/deduplicating each
  adjacency list (defensive: a pair listed from both sides must not become a double edge,
  which would break the common-neighbour counts).
- Light IDs are *not* dense: the real input uses `1..=1680` plus [puzzle example removed] and skips
  `1681..=2025`. Arrays are therefore never indexed by ID. Parsing builds `ids: Vec<u32>`
  (all IDs, ascending) plus `index: HashMap<u32, usize>` (rustc-hash), and
  `adj: Vec<Vec<u32>>` of internal indices, so the whole graph is `Graph { ids, adj }`
  with `adj.len() == ids.len()`.

## Data structures

- `Graph { ids: Vec<LightId>, adj: Vec<Vec<Node>> }` — compact graph, adjacency sorted and
  deduplicated; `LightId = u32` (input ID), `Node = u32` (index into `ids`/`adj`).
- `index: HashMap<LightId, Node>` — used only during parsing, then dropped.
- `Embedding { n: usize, grid: Vec<Node> }` — `grid[y * n + x]` is the light placed at
  column `x`, row `y`; cells start as `Option::None`, so a collision is a caught
  double-write rather than a silent overwrite, and a leftover `None` is an unfilled cell.
  `Embedding::at(x, y)` and `Embedding::cell_of(v)` read it both ways; the validation pass
  builds a `pos: Vec<[usize; 2]>` (cell of each node) from `grid` once, so checking all
  edges is `O(V + E)` rather than a scan per lookup.
- Degrees are read straight from `adj[v].len()`; no separate structure.

## Algorithm

1. Parse the manual into `Graph` (above). Cost `O(E)` hash lookups.
2. `common(u, w)`: merge-intersect the two sorted adjacency lists; each has length ≤ 4, so
   this is at most 8 comparisons.
3. `straight(v, prev)`: among `adj[v]`, the unique `w != prev` with `common(prev, w) == 1`
   (`== 1` also implies that single common neighbour is `v`, since both are neighbours of
   `v`). Returns `None` when the straight direction falls off the grid, which is what ends
   a walk.
4. `walk(start, next)`: emit `start`, `next`, then repeatedly `straight(prev, cur)` until
   it returns `None` — a maximal straight line, i.e. a full row or column.
5. Corners = the degree-2 vertices, sorted by ID (`Graph::corner_ids`; the tests assert
   there are exactly four). Pick one, `c`, and call its two neighbours `u0` (the
   numerically first, which becomes the X axis) and `u1`.
   - `row0 = walk(c, u0)`; `n = row0.len()`; assert `walk(c, u1).len() == n` and
     `n * n == graph.len()` and `n >= 3`.
6. Place `row0[i]` at `(i, 0)`. For each `i`, find the axis cell's neighbour that is not on
   `row0` (exactly one exists, since `row0` is a boundary line); `walk(axis, that)` is the
   whole column, whose elements `1..n` go to `(i, 1..n)` — element `0` is the axis light
   itself — asserting each target cell is empty and the column has `n` lights.
7. Validate the reconstruction (`is_valid_embedding`): every light in exactly one cell, all
   `n * n` cells filled, every wire joining cells at Manhattan distance exactly 1, and each
   light's degree equal to the number of in-board neighbours its cell has — which forces
   every orthogonal neighbour pair to be wired. Together these prove the layout *is* the
   grid, so `(n/2, n/2)` really is "exactly in the middle".
8. Answer: `ids[grid[(n / 2) * n + n / 2]]`.

Costs at the real input (`n = 41`, 1681 vertices, 3280 edges, max degree 4): parsing and
layout are `O(V + E)` with tiny constants — about 5k adjacency probes in total — plus
`O(n²)` cells; the whole program is well under a millisecond. Memory: a few tens of KB.

## Edge cases

- The 3×3 example: `n` is derived from the walks, not hard-coded, and the centre is
  `n/2 = 1`.
- Lights with no line of their own (104 of them) must still be in the graph, otherwise
  `n * n == len` fails.
- A pair of lights described from both sides must collapse to one edge.
- IDs are sparse and `[puzzle example removed] > 1681`, so ID-indexed arrays are wrong.
- `straight` legitimately has no answer at the far end of a line, and also at `v` when
  `prev` is a corner's neighbour heading out of the grid — handled by `Option`.
- The two neighbours of a corner are interchangeable, and any of the four corners may
  start the layout: the result must not depend on either choice (tested).
- The common-neighbour rule needs `n ≥ 3` (a 2×2 grid is a 4-cycle where every vertex has
  degree 2); asserted, not handled.
- N is odd (41), so exactly one light is exactly in the middle.

## Tests

All in `common` (`common/src/lib.rs`), using the parameterised entry points
`middle_id(&str) -> LightId` and `embed(&str) -> Embedding`, which derive `n` from the
manual itself, so the 3×3 example and the 41×41 real input run through the same code.

1. `example_manual_centre_is_6` — the manual
   ```
[puzzle example removed]
   ```
   `middle_id == 6`.
2. `example_manual_is_a_3x3_grid` — `embed(EXAMPLE).n == 3`, its `grid` passes the
   validity check, and node `6` sits at `(1, 1)`.
3. `straight_walks_are_rows_and_columns` — on the example, `walk` from `4` through `9` is
   `[4, 9, 2]` and from `4` through `1` is `[4, 1, 3]` (and likewise `7,8 -> [7,8,3]`,
   `2,5 -> [2,5,7]`).
4. `example_layout_matches_the_drawn_picture` — every row and column of the manual's ASCII
   picture (`4 9 2`, `1 6 5`, `3 8 7`, `4 1 3`, `9 6 8`, `2 5 7`) occurs as a row or column
   of the reconstructed board, in either direction, so the layout is congruent to the
   drawing rather than merely valid.
5. `real_input_is_a_41x41_grid` — from `/work/input.txt`: `n == 41`, `1681` lights,
   `3280` undirected edges, degree histogram 4 vertices of degree 2, 156 of degree 3,
   1521 of degree 4, and the embedding is valid.
6. `real_centre_agrees_with_eccentricity_centre` — independent check on the real input: the
   ID at `grid[20 * 41 + 20]` equals the unique vertex minimising the maximum BFS distance
   to the four corners (in a grid graph that minimum is attained only at the centre), and
   that vertex is exactly `40` hops from each corner.
7. `centre_is_independent_of_corner_choice` — re-anchoring the layout at each of the four
   corners yields a valid embedding with the same centre ID, for the example and for the
   real input.
8. `real_answer` — `middle_id(real) == [answer]`.

## Self-test

What ran, from `/work` with the pinned offline toolchain (`cargo 1.100.0`, `rustc 1.100.0`,
`--offline`, vendored `itertools` and `rustc-hash` only). The workspace is `common` (the
library: `parse`, `walk`, `embed_from`, `embed`, `is_valid_embedding`, `middle_id`) and the
single binary `airfield`, which reads `input.txt` from its working directory:

- `cargo test` — red first (all 7 original tests failing on `todo!()` bodies and the
  placeholder answer), then green: `8 passed; 0 failed; 0 ignored` in 0.14 s, no warnings.
  Doc-tests: 0.
- `cargo run --release` from `/work`, which holds `input.txt` — prints `[answer]` and nothing
  else: the whole stdout is the 4 bytes `[answer]\n`, exit status 0, and repeated runs are
  identical. Wall clock 0.023 s under cargo, 0.009 s run directly (process start-up; the
  layout work itself is sub-millisecond).
- `cargo build --release` emits no warnings.

The answer, **[answer]**, is corroborated three ways beyond the reconstruction: the placement is
verified to be a genuine grid embedding (bijective, every wire a unit orthogonal step, every
cell wired to all of its in-board neighbours), the same light is the unique minimiser of
maximum hop distance to the four corners, and it is exactly 40 hops from each corner — the
same graph-theoretic property in any layout, so it does not depend on the anchor chosen.

Departures from the plan:

- `Iterator::exactly_one` is not in this toolchain's `std`, so `straight` takes it from
  `itertools::Itertools`; the algorithm is unchanged.
- The tests reach the real input through
  `include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../input.txt"))` rather than a
  relative path, so they do not depend on the test binary's working directory; the single
  copy of the input lives at the workspace root (`/work/input.txt`, a copy of
  `/puzzle/input.txt`) and the binary reads `input.txt` from its working directory as
  specified.
- The column walk skips its own first element (the axis light, already placed on row 0)
  and asserts the column has exactly `n` lights; the plan's "place the `j`-th element at
  `(i, j)`" quietly double-placed the axis light, which the collision assert caught.
- `walk` grew a `line.len() < g.len()` guard against a runaway straight walk; it never
  fires on a grid.
- `middle_id` and `embed` share a private `anchored_at_first_corner(&Graph)` helper, so the
  binary parses the manual once instead of twice — 9 ms of process start-up dominates, but
  it keeps the two entry points from ever disagreeing about which corner anchors.
- Test 4, `example_layout_matches_the_drawn_picture`, was added while checking the
  reconstruction against the manual's picture: it checks the layout is congruent to the
  drawing, not merely valid.

# Part 2

The untangled grid has the right *shape* but an unknown *orientation*: the layout recovered
in part 1 is determined only up to the eight symmetries of the square, and the puzzle gives
three absolute positions — light `1` at `[puzzle example removed]`, light `2` at `[puzzle example removed]`, light `3` at `[puzzle example removed]` —
which pin it down. We then report the coordinates of light [puzzle example removed].

## Approach (part 2)

Part 1 places every light on an `n` by `n` board of *cell* coordinates, and proves that
layout correct up to the dihedral group `D4` (four rotations, four reflections): no further
information can be extracted from adjacency alone. The three anchors are exactly the extra
information needed to choose one of those eight, and nothing else, because the required
map is a **rigid motion of the square lattice**: the physical grid is only flipped and
rotated, and then slid into place. So the part-2 search space is finite and tiny.

A rigid motion of the lattice is `q = M·p + t` with `p` the local cell coordinate, `M` one of
the eight `2×2` signed permutation matrices (`M` orthogonal, entries in `{0, ±1}`, `M` maps
the square onto itself) and `t` an integer translation. A rigid motion is determined by
where it sends two points, and the image of the third decides the remaining mirror
ambiguity — so: for each of the eight `M`, keep `M` iff it carries the local *difference*
vector `p2 - p1` onto the target `T2 - T1` **and** `p3 - p1` onto `T3 - T1` (using
differences only, so the not-yet-known translation is not involved). Exactly one `M` should
survive, provided `1, 2, 3` are not collinear; its translation is then forced to be
`t = T1 - M·p1`. The answer is `M·p([puzzle example removed]) + t`, printed as `x,y`.

This is a *registration*, not a placement: we never re-derive positions from the anchors, we
transform the already-validated layout, so the part-1 validity check (every wire a unit
orthogonal step) still guards the geometry, and `M` being orthogonal guarantees it stays
true after the mapping. Checking all three anchors rather than the two needed to fix `M`
also cross-validates the part-1 layout against the puzzle's stated coordinates: if the
embedding were wrong, no `M` would fit all three.

## Input (part 2)

No new input format. The three anchor pairs for the real puzzle are `(1, (47, 30))`,
`(2, (29, 59))`, `(3, (56, 35))`, and the queried ID is [puzzle example removed]; the manual is parsed exactly
as in part 1. The example's anchors `(1, (11, 20))`, `(2, (10, 22))`, `(3, (12, 20))` with
query `7` reach the same code through the same parameters.

## Data structures (part 2)

- `Point = [i64; 2]` — `[x, y]`, **signed**: the anchors are arbitrary coordinates and a
  layout cell maps to them through a translation, so intermediate and final values are not
  naturally unsigned. Arithmetic on `Point` is done with free functions (`sub`, `add`,
  `apply`), the coordinates are only 41 cells apart plus an offset in the forties.
- `Orientation = [[i64; 2]; 2]` — one `D4` matrix, rows of `M`; `dihedrals()` returns all
  eight, generated rather than hard-coded as the eight maps `(x, y)`, `(y, x)` and their
  sign flips, so none can be mistyped or omitted.
- `Placement { n, cells: Vec<Point>, id_of: … }` is deliberately *not* introduced: the
  oriented position of a light is derived on demand from `Embedding::cell_of` plus the
  chosen `Orientation` and translation, so the part-1 structure is the single source of
  truth and part 2 cannot drift from it.

## Algorithm (part 2)

1. `embed_from(g, corner)` as in part 1 → `Embedding`; `is_valid_embedding` as before.
2. Look up the local cells `p1, p2, p3` of the three anchor lights, converting
   `Embedding::cell_of` (`usize`) to `Point` (`i64`).
3. For each `M` in `dihedrals()`: test `M·(p2 - p1) == T2 - T1 && M·(p3 - p1) == T3 - T1`.
   Collect the survivors. Assert exactly one; `None`/`assert` if zero (inconsistent manual or
   anchors) or two (that would mean `1, 2, 3` collinear, i.e. an under-determined input).
4. `t = T1 - M·p1`; `position_of(id) = M·cell(id) + t`.
5. Binary prints `x,y` for `id = [puzzle example removed]` — the answer `[answer]`.

Cost: eight constant-time tests plus one map per queried light — negligible next to the
`O(V + E)` layout; the program stays at a few thousand adjacency probes.

## Edge cases (part 2)

- The example is a 3×3 grid whose anchors are only `1` apart or `√5` apart; the code takes
  the anchor coordinates as parameters and never assumes the real ones, and never assumes
  `n = 41`.
- `1, 2, 3` must exist in the manual and be non-collinear: asserted, with the collinear case
  reported as an under-determined orientation rather than silently picking a transform.
- Zero matching transforms must not print a wrong coordinate — the entry point returns
  `Option<Point>` and the binary unwraps it with a message.
- Our local `y` grows *down* the page while the puzzle's `y` direction is unstated; nothing
  depends on the convention because reflections are in the candidate set, which is the point
  of searching `D4` rather than the four rotations.
- Light [puzzle example removed] exists (`ids` are `1..=1680` plus [puzzle example removed]), but IDs are sparse, so its
  position comes from `node_of([puzzle example removed])`, never from an ID-indexed array.
- Orienting from a different anchor corner (part 1's free choice) must give the same
  oriented coordinates: asserted for all four corners, since `D4 ∘ D4 = D4`.

## Tests (part 2)

Added to `common/src/lib.rs`, through the parameterised entry point
`position_of(manual: &str, anchors: &[(LightId, Point)], query: LightId) -> Option<Point>`,
which derives `n` and the orientation from the manual and the anchors it is handed.

9. `example_anchors_place_light_7_at_12_22` — the part-1 manual, with anchors
   `1 → [puzzle example removed]`, `2 → [puzzle example removed]`, `3 → [puzzle example removed]` and query `7`, gives `(12, 22)`.
10. `orientation_is_unique_for_the_example` — exactly one of the eight dihedral transforms
    satisfies the example's three anchors; and, on a synthetic anchor pair whose offset is
    diagonal (`6 → 0,0`, `2 → -1,-1`, which is the one shape where two transforms agree),
    two transforms survive while adding the off-diagonal third anchor (`1 → 0,1`) cuts it to
    one — so the test pins down what the third anchor buys.
11. `real_anchors_pick_one_orientation` — on the real input, exactly one transform fits
    `1 → [puzzle example removed]`, `2 → [puzzle example removed]`, `3 → [puzzle example removed]`, and after applying it, lights `1, 2, 3` sit on
    their anchors and every wire is still a unit orthogonal step.
12. `oriented_layout_is_independent_of_the_anchor_corner` — for the example and the real
    input, orienting the layout built at each of the four corners yields the same position
    for the queried light.
13. `real_answer_part2` — on the real input, `position_of(REAL_INPUT, REAL_ANCHORS, [puzzle example removed])`
    equals `[answer]`.
14. `oriented_coordinates_match_graph_hop_counts` — independent of the orientation code: BFS
    hop counts from light [puzzle example removed] to lights `1, 2, 3` in the wire graph equal the Manhattan
    distances from `[answer]` to the three anchors (29, 18 and 33 hops), which only the correct
    orientation can do.

## Self-test (part 2)

What ran, from `/work`, same pinned offline toolchain (`cargo 1.100.0`, `rustc 1.100.0`,
`--offline`, no new dependencies — part 2 needs only `std`):

- Red first: the four new tests (`9`, `10`, `11`, `12`) were written against `todo!()`
  stubs and failed — `13 passed → 8 passed; 4 failed` — while the part-1 tests stayed green
  throughout, then green after `dihedrals`, `apply`, `orientations_matching` and
  `position_of` were filled in.
- `cargo test` — `14 passed; 0 failed; 0 ignored` in 0.15 s, no warnings. Doc-tests: 0.
- `cargo build --release` — no warnings.
- `cargo run --release` from `/work` — prints `[answer]` and nothing else: stdout is exactly
  the 6 bytes `[answer]\n`, exit status 0, identical over repeated runs. Wall clock 0.022 s
  under cargo, 0.002 s run directly; the orientation search is eight constant-time tests on
  top of the part-1 layout, so the runtime is unchanged from part 1.

The answer, **[answer]**, is corroborated three ways beyond the transform itself: the unique
orientation is confirmed to land lights `1, 2, 3` exactly on their anchors while leaving
every wire a unit orthogonal step (test 11), the same coordinates come out whichever of the
four corners the part-1 layout is anchored at (test 12), and the BFS hop counts from light
[puzzle example removed] to the three anchor lights in the raw wire graph — 29, 18, 33 — equal the Manhattan
distances from `[answer]` to [puzzle example removed], [puzzle example removed], [puzzle example removed] (test 14), a check that never touches
the orientation code.

Departures from the plan (part 2):

- Test 10 originally asserted that two transforms survive when only two anchors are given.
  That is false for both the example and the real input: an offset `dx != dy` with both
  components non-zero already distinguishes `M` from its mirror, so the third anchor is a
  *consistency check* there rather than a necessity. The necessity is real but conditional —
  it appears exactly when an offset is diagonal — so test 10 now demonstrates it on a
  synthetic diagonal anchor pair instead of assuming it of the puzzle's anchors.
- The candidate set is searched over all of `D4`, including reflections, so the answer does
  not depend on whether the recovered layout is a mirror image of the physical grid or on
  which way local `y` points; existence of a matching `M` is itself the proof that the
  part-1 layout is congruent to the grid the Elves untangled.
- The binary now prints part 2's answer. Part 1's answer remains available as
  `common::middle_id`, still covered by its tests.
- Test 14 was added after the fact as an end-to-end check that does not share code with the
  orientation logic.
