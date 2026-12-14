---
principle: "BFS Manhattan distance fields recover grid coordinates"
category: "graph search"
principle_part2: "similarity fit from three anchors (rotation/reflection + uniform scale + translation)"
category_part2: "geometry"
---

# PLAN - Advent of Code [puzzle example removed] Day 6 (Obscured Airfield)

Part 1: the id of the light exactly in the middle of the grid.
Part 2: the coordinates of light [puzzle example removed] after the grid is flipped/rotated so that lights
1, 2, 3 land on given plane coordinates.

## Approach

The manual is a list of lines `ID-a,b,c`: light `ID` is wired to lights a,b,c. Wires are
undirected ([puzzle example removed] == [puzzle example removed]), a light may only ever appear on the right-hand side of other
lines, and not every light heads a line. The lights are the cells of a **large square
grid**, wired only to the orthogonally adjacent cells (no diagonals, no wrap), and the
manual hides the geometry. Statement example (3x3, ids 1..9, middle shown as 6) -> 6.
Real input: 1577 lines, 1681 distinct ids, ids up to [puzzle example removed] -> 1681 = 41^2, so a 41x41 grid
with a unique middle cell. Wires must number 2*41*40 = 3280. Everything below is integer
arithmetic; no floating point touches the answer.

1. `parse_input`: node set = every id seen (left or right side); edge set = each wire
   added in both directions into a per-node BTreeSet, so repeated or one-sided listings
   collapse into one simple undirected edge. Deterministic (BTreeSet / HashMap of ids).
2. `grid_side`: recover the side as the integer square root of the light count (Newton
   iteration on integers); require side >= 3 and side*side == count.
3. `corners`: assert the grid degree signature - exactly 4 lights of degree 2 (corners),
   4*(side-2) of degree 3 (rim), (side-2)^2 of degree 4 (inner), 2*side*(side-1) wires.
   A handful of asserts is what proves the graph really is a plain square grid before any
   geometric claim is trusted.
4. Method A (part 1 answer): on a grid BFS distance from a corner *is* Manhattan distance,
   so the middle light is the ONE light whose distance to all four corners is equal. BFS
   from each of the 4 corners, keep the equal-distance light, assert the hit count is 1
   (uniqueness verified, not assumed).
5. Method B (`embed`): rebuild a (row, col) slot for every light from wires alone. Two
   *adjacent* corners give two distance fields; along any wire d1 strictly rises, while d2
   rises for exactly one of the two grid directions, so wires split into row-wires and
   column-wires (union-find). Each component must be a line of exactly `side` lights;
   ordering inside a line by d1 gives left->right (rows) and top->bottom (columns). Both
   layouts are validated to agree, to be a bijection onto the side x side board, and to
   make every wire a unit step. `solve` asserts method A == method B.
6. Part 2 (`Part 2` section below): the embedding is known only up to the 8 symmetries of
   the square; the three anchor coordinates fix that freedom, and the target light's plane
   point follows by one exact rational matrix-vector product.

## Input

`src`-free plain text, one line per heading light: `ID,n1,n2,...` with `ID` and every `n`
a positive integer (real input: ids 1..[puzzle example removed], not contiguous, 1681 of them). Parsing:
trim each line, skip empty ones, split once on the first `-`, parse the head id, split the
tail on `,` and parse each token; whitespace around tokens is tolerated.
Types: `parse_input -> common::Graph { ids: Vec<usize>, lookup: HashMap<usize,usize>,
adj: Vec<Vec<usize>> }` (internal node index = position in the sorted id list);
`grid_side(usize) -> Option<usize>`; `embed -> Vec<(usize, usize)>` of board slots
(row, col), indexed by internal node index; part 2 anchors arrive as
`[(usize, (i64, i64)); 3]` (light id -> plane pair) and points are `common::Point { x, y }`.

## Data structures

- `Graph`: adjacency as `Vec<Vec<usize>>` sorted ascending (built through `BTreeSet`s, so
  wires are simple and deduplicated) plus the id<->index map. 1681 nodes, 3280 wires.
- `Vec<usize>` BFS distance fields, `usize::MAX` = unreachable; four of them for method A.
- `Parent` (ranked disjoint-set forest with path compression) groups wires into the 41
  row-lines and 41 column-lines; `groups()` materialises the member lists.
- `coords: Vec<(usize,usize)>` one board slot per light - part 1's centre lookup and
  part 2's input geometry.
- Part 2: `Point { x: i64, y: i64 }` for plane points and `Similarity { m: [i128; 4], den:
  i128, from: Point, origin: (i64,i64), sq: i128 }` - the exact rational matrix
  L = m/den plus anchor point and abstract origin; `sq` is the squared wire length times
  den^2. `Vec<Point>` (or `[i128;2]`) holds all placed points during verification.

## Algorithm

1. Read `input.txt` from the working directory.
2. Parse to `Graph`; `grid_side(len)` -> 41 for the real input.
3. `corners` runs the degree/wire-count signature asserts.
4. Method A: 4 BFS runs (O(V+E) each, 1681+6560 nodes-wires -> microseconds), keep the
   single light equidistant from all corners -> part 1 answer.
5. Method B: 2 BFS runs, one pass over the 6560 directed adjacency entries into the two
   union-find forests, sort each of the 82 lines (41 log 41), then the bijectivity and
   unit-step checks. `solve` asserts A == B.
6. Part 2: `fit_similarity` on the three anchor pairs (constant cost: a 2x2 solve plus
   4 integer products), then place 1681 points (1681 matrix-vector products) and verify
   globally: 3280 wires of equal squared length, perpendicularity over the 41*41 inner
   corners, 1681 distinct points. Total is O(V+E) with small constants; whole program is
   well under 0.1 s in release.
   Cost statement: parsing O(E log V); BFS O(V+E) x 6; union-find O(E alpha(V)); part 2
   O(V+E). Memory O(V+E).

## Edge cases

- Ids that never head a line (only ever on the right-hand side) are still lights; the
  example has none, so `parse_input` is written for it and unit-tested on it.
- The same wire listed from both sides, or a line with an empty tail (`5-`), must not
  create a parallel wire or panic.
- Light wired to itself is rejected.
- Blank lines and stray whitespace are ignored rather than fatal.
- Light count that is not a perfect square, or a side below 3, is rejected by
  `grid_side`; a graph that is not a plain grid (wrong degrees or wire count) is rejected
  by `corners`.
- Odd side only: the "exactly in the middle" cell exists solely for odd `side` (41 is
  odd), so `(side-1)/2` is used and even grids never reach it.
- Part 2: anchors collinear in board space (`det == 0`) make the fit impossible and must
  fail loudly; a wrong anchor triple (no flip/rotation/scaling fits) must be rejected by
  the `L^T L = s^2 I` test rather than silently producing a sheared grid; the target id
  must exist in the manual; plane coordinates can be large and the translation can make
  intermediate products large, so i128 is used for the products.

## Tests

Statement examples first. Tests live in `day6/tests/part1_solve.rs`,
`day6/tests/part1_units.rs`, `day6/tests/part2.rs`; the real-manual tests read
`input.txt` next to the `day6` package (`concat!(env!("CARGO_MANIFEST_DIR"), "/input.txt")`).

Part 1 (already built; kept green):
- `example_middle_is_6`: the statement manual (7 lines, ids 1..9) -> `solve` == 6.
- `example_embedding_is_a_valid_square_layout`: same manual -> `embed(&g, 3)` puts 6 at
  (1,1), makes all 12 wires unit steps, and the four degree-2 lights {2,3,4,7} land on the
  four corner cells.
- `synthetic_grids` / `shifted_ids_still_work`: generated 3,5,7,11 grids, ids permuted
  (offset 1 or 500), transposed, each wire written from one side only -> centre id as
  built. Parameterised by `solve`'s `side` through the generated manual.
- `non_square_light_count_is_rejected`, `grid_side_round_trip`: `grid_side(1680) == None`,
  `grid_side(1681) == Some(41)`, `grid_side(8) == None`, ...
- parsing units: undirected + deduplicated, right-hand-side-only ids, blank/whitespace
  tolerance, self-wire rejection.
- `bfs_uses_the_grid_metric`: 3x3 row-major manual -> d(1,9)==4, d(1,5)==2, d(1,3)==2.
- `degree_signature_identifies_corners`: row-major 3x3 -> corners {1,3,7,9}.
- `integer_answer_never_prints_as_float`: an id formats as plain digits.
- real manual: 1681 lights, side 41, degrees 4/156/1521, 3280 wires, both methods agree,
  and the answer is 40 steps from all four corners and unique with that property.

Part 2:
- `example_light_7_lands_on_12_22`: statement manual, anchors `1 -> ([puzzle example removed])`,
  `2 -> ([puzzle example removed])`, `3 -> ([puzzle example removed])`, target 7 -> `Point { x: 12, y: 22 }` (the example uses
  much smaller coordinates than the real puzzle, so it goes through
  `solve_part2(input, anchors, target)`, which takes both parameters; the binary uses the
  puzzle's own anchors and target [puzzle example removed]).
- `example_placement_is_rigid_and_every_light_lands`: same manual and anchors -> the whole
  placement, which is `plane(row, col) = (row + 10, col + 20)` once the anchors are
  applied: 1 ([puzzle example removed]), 2 ([puzzle example removed]), 3 ([puzzle example removed]), 4 (10,20), 9 (10,21), 6 (11,21), 5 (11,22),
  8 (12,21), 7 ([puzzle example removed]), and squared wire length 1.
- `example_rejects_perturbed_anchor`: the same manual with `3 -> (12,21)` instead of
  ([puzzle example removed]) has no flip/rotation/scaling solution (`try_solve_part2` -> None), because light
  1 would sit sqrt(2) from light 3 while the board puts them one wire apart, and sqrt(5)
  from light 2, which is right - so one anchor coordinate out of line is refused rather
  than quietly shearing the grid; the untouched anchors still give 7 -> ([puzzle example removed]).
- `similarity_fit_recovers_scale_and_axes`: hand-computed exact fit for slots
  (0,0), (1,0), (0,2) mapped to ([puzzle example removed]), (10,20), (11,22): `m == [-2, 0, 0, 2]`,
  `den == 2`, `sq == 4`, spacing squared 1, and applying it gives (0,0) -> ([puzzle example removed]),
  (1,0) -> (10,20), (0,1) -> (11,21), (3,1) -> (8,21).
- `similarity_fit_rejects_non_similar_anchors`: slots (0,0), (1,0), (0,1) mapped to
  ([puzzle example removed]), (10,20), (11,22) would need `e_row -> (-1,0)` and `e_col -> (0,2)` - a shear -
  so `fit_similarity` returns None.
- `collinear_anchors_are_rejected`: three anchors in one board row give `den == 0` and are
  refused.
- `scaled_rotated_reflected_grids_round_trip`: generated 5x5 and 7x7 row-major manuals
  whose true plane placement is known - scale in {1,2,3}, all 8 sign/mirror combinations
  of the axes, translation (13,-7) - with anchors taken from a corner and its two
  neighbours (non-collinear), `solve_part2` must return the true plane point of the probe
  light at slot (3,3) and `placed` must reproduce every light's true point with squared
  wire length scale^2. Parameterised through `solve_part2` / `embed` / `transform_slot`,
  so the smaller synthetic sides and the non-unit scales stay testable.
- `every_orientation_of_the_board_gives_the_same_answer`: for both the example and the
  real manual, `agreeing_orientations` returns exactly one of the eight symmetries (the
  three anchors really do pin the orientation), and pre-turning the recovered board by any
  of the eight symmetries before re-fitting still yields the very same plane point for the
  target light.
- `real_anchors_match_the_board_distances`: with the puzzle's anchors (1 -> [puzzle example removed];
  2 -> [puzzle example removed]; 3 -> [puzzle example removed]) the squared board distances from light 1 to lights 2 and 3 are
  1165 and 106, equal to the squared plane distances, so the wire spacing is exactly one
  coordinate unit; exactly one orientation agrees.
- `real_placement_is_a_rigid_square_grid`: the real placement puts 1, 2, 3 exactly on the
  puzzle's coordinates, keeps all 1681 points distinct, gives all 3280 wires the same
  non-zero squared length 1, and has perpendicular wires at every light.
- `real_answer_for_[puzzle example removed]`: `solve_part2` equals the `placement` lookup of light [puzzle example removed], equals
  the answer reached by an independent route with no matrix solve (the single agreeing
  orientation plus unit spacing from light 1's known point), and lies inside the placed
  board, whose span is 40 in both axes.
- `binary_prints_only_the_answer`: the built binary's stdout is exactly `x,y\n` with one
  comma (part 2, default), and `argv = 1` prints part 1's bare id.

## Part 2

What changes in the design. Part 1's `embed` recovers a (row, col) slot for every light,
but only up to the **eight symmetries of the square**: which corner it starts from, which
axis becomes rows, and whether the board is mirrored are all arbitrary. The puzzle removes
that freedom by demanding that light 1 sit at [puzzle example removed], light 2 at [puzzle example removed] and light 3 at
[puzzle example removed] after "flipping and rotating the grid appropriately", which is exactly a plane
**similarity**: `p = L * a + t` with `L = s * O`, `s > 0` the wire spacing, `O` one of the
eight signed permutation matrices (the dihedral group D4) and `t` a translation. Nothing
new has to be discovered about the graph - the same slots are reused, and part 2 is a
closed-form solve plus verification.

1. `Anchors::build(g, coords, spec)` resolves the three anchor ids to their board slots and
   pairs them with the given plane points. `fit_similarity(&Anchors)` then solves for `L`
   from the two independent anchor differences. With `d2 = a2 - a1`, `d3 = a3 - a1` (board
   slots) and `q2 = p2 - p1`, `q3 = p3 - p1` (plane points) as column pairs,
   `L = P * D^-1`, so by Cramer `L = m / den` with `den = cross(d2, d3)` (zero exactly when
   the anchors are collinear) and `m` the integer matrix
   `[[q2x*d3y - q3x*d2y, q3x*d2x - q2x*d3x], [q2y*d3y - q3y*d2y, q3y*d2x - q2y*d3x]]`,
   stored flat as `[m00, m01, m10, m11]`. Every entry is an exact rational over the common
   denominator `den`; no square roots, no floats, and the products run in i128.
   `Similarity` keeps `m`, `den`, `sq` (below), the anchor's slot (`origin`) and the anchor
   point (`from`), so a slot maps to `from + L * (slot - origin)`.
2. The body of `fit_similarity` is also the assert that this really is a flip/rotation with
   uniform spacing (the puzzle's "directly connected lights are all the same distance
   apart, and the wires neatly form squares"): clearing the denominator, `L^T L = s^2 I`
   means `m00*m01 + m10*m11 == 0` (the images of the two board axes are perpendicular) and
   `m00^2 + m10^2 == m01^2 + m11^2` (equal length), and the common value `sq > 0` is
   `s^2 * den^2`. `fit_similarity` returns `None` on `den == 0`, on a zero column, or on a
   failed similarity test, so wrong anchors are rejected instead of shearing the grid.
3. `place_all(coords, sim)` maps every slot to a plane point with exact integer division by
   `den`; a non-exact division (or a point outside `i64`) returns `None` - it cannot happen
   for a similarity of an integer lattice, but it is checked rather than assumed.
   `Similarity::apply` is the panicking wrapper used once a placement is known good.
4. `verify_placement(g, side, pts)` re-checks the placement geometrically instead of
   trusting the algebra: one point per light, no repeated point, every wire the same
   non-zero squared length, and at every light at least one pair of incoming wires meeting
   at right angles (so the wires really do form squares around each light). It returns that
   squared wire length, and `try_placement` compares it with the fitted spacing through the
   exact identity `sq == wire_len_sq * den^2`, which also covers a non-integer spacing.
5. `prepare` (parse, `grid_side`, `embed`, `Anchors::build`, `fit_similarity`) feeds
   `try_placement(input, spec) -> Option<Vec<Point>>` and
   `try_solve_part2(input, spec, target) -> Option<Point>`; `placement` and `solve_part2`
   are the panicking variants for callers that treat a bad manual as fatal. `Point` prints
   as `x,y`.
6. Independent cross-check of the orientation, integer-only: `transform_slot(board, o, r,
   c)` applies one of the 8 D4 maps to a slot, and `orientation_agrees(o, board,
   &Anchors)` tests whether a single positive scale carries the two board differences into
   the two plane differences (cross products zero for collinearity, dot products positive
   for the same direction, squared-length proportion
   `|q2|^2 * |w3|^2 == |q3|^2 * |w2|^2` for one common scale).
   `agreeing_orientations(&Anchors, board)` lists the passing orientations; exactly one
   must pass, which is the proof that three non-collinear anchors pin the grid's
   orientation. Note the asymmetry: of a *fixed* embedding only one of the eight
   orientations agrees, whereas pre-turning the embedding by an orientation and re-fitting
   always succeeds (the turn is absorbed by `L`) and must print the same answer - the
   second, independent confirmation that nothing depends on which corner `embed` happened
   to start from.

Coordinate convention: the anchors arrive as ordered pairs and the answer is printed as an
ordered pair in the same order, so the fit absorbs whatever the pair means (row/column
versus x/y) - the D4 freedom of the embedding is a superset of that ambiguity, and in the
statement's example both readings print [puzzle example removed].

New API: `Point`, `Anchors` (with `Anchors::build`), `Similarity` (with `apply`,
`try_apply`, `wire_length_sq`), `fit_similarity`, `place_all`, `verify_placement`,
`try_placement`, `placement`, `try_solve_part2`, `solve_part2`, `transform_slot`,
`orientation_agrees`, `agreeing_orientations`. Part 1's `solve` keeps returning the middle
light id,
so the part 1 tests are untouched. The `day6` binary takes an optional part argument:
`day6` (default) prints part 2's `x,y` alone on stdout, `day6 1` prints part 1's id alone;
diagnostics go to stderr and a bad input exits non-zero with a message instead of a panic
trace. It reads `input.txt` from its working directory (an optional argv path overrides).
Workspace layout: members `common` (the shared library, all of the above) and `day6` (the
one binary plus the integration tests and `input.txt`).

## Self-test

Ran on the real manual (1577 lines, 1681 lights, ids up to [puzzle example removed]).

* `cargo build --release` (after `touch`-ing both crates): rebuilt `common` and `day6`,
  **no warnings, no errors**.
* `cargo test`: **25 passed, 0 failed** in 0.80 s wall - `part1_solve` 7 (statement example
  -> 6, example embedding, synthetic 3/5/7/11 grids, shifted ids, non-square rejection,
  real manual 41x41 with both methods agreeing, part 1 answer equidistant from the corners),
  `part1_units` 6 (parsing, whitespace, BFS metric, corner signature, `grid_side` round
  trip, plain-integer printing), `part2` 12 (example -> [puzzle example removed], full example placement,
  perturbed anchor rejected, hand-computed fit, shear rejected, collinear anchors rejected,
  5x5/7x7 x scales {1,2,3} x 8 orientations round trip, orientation independence, real
  anchor distances 1165/106 with one agreeing orientation, real rigid placement, real answer
  by two routes, binary stdout). `cargo test --workspace`: the same 25.
* `cargo run --release` from `/work`: stdout is exactly `[answer]` (6 bytes including the
  newline), everything else on stderr. Same answer run from `day6/` (its own `input.txt`
  copy), same answer with `/puzzle/input.txt` given as argv. `day6 1` prints `[answer]`, which
  is part 1's unchanged answer.
* Timing: whole program (parse, embed, fit, place, verify, print) about **6 ms** - three
  consecutive runs measured 17 ms in total; the release build itself takes ~0.9 s.
* Diagnostics on stderr for the real manual: 1681 lights -> side 41, degrees 2x4 / 3x156 /
  4x1521, corners [285, 753, 1000, 1437], 3280 wires, part 1 middle light [answer], exactly one
  anchor orientation fits (index 7 of the eight), fitted spacing squared 1.
* Failure paths: a missing file prints `error: cannot read ...` and exits 1; the 3x3
  statement manual run against the puzzle's real anchors fits no orientation and exits 1
  with `error: part 2 is not solvable ...` instead of a panic trace.

**Part 2 answer: `[answer]`** (light [puzzle example removed]), printed alone by `cargo run --release`.

Departures from the plan:

1. Layout: the workspace was reshaped to the recipe's shape - members `common` (the shared
   library) and `day6` (the only binary, plus the integration tests and its own
   `input.txt`). Part 1's two test files moved to `day6/tests/part1_solve.rs` and
   `day6/tests/part1_units.rs` unchanged apart from `use common::*` and reading the manual
   through `concat!(env!("CARGO_MANIFEST_DIR"), "/input.txt")`; a second copy of the manual
   sits at the workspace root so `cargo run --release` from the root finds `input.txt`.
2. Binary output: part 1 previously printed two lines (`middle light: ...` and
   `answer: ...`); the recipe asks for the answer alone, so stdout now carries one line and
   the diagnostics moved to stderr. The part argument selects the part, with part 2 the
   default because that is the part being built.
3. `is_similarity` was folded into `fit_similarity` (it has no other caller), and the
   perpendicularity test in the plan was written with the wrong pairing of `m`'s entries:
   the columns are `(m00, m10)` and `(m01, m11)`, so the checked identity is
   `m00*m01 + m10*m11 == 0`. `L^T L = s^2 I` itself is unchanged.
4. The planned `slots_of` helper was not needed - `Anchors::build` does that lookup - and
   two `try_` variants (`try_placement`, `try_solve_part2`) were added so the binary can
   report a failure instead of unwinding a panic.
5. The spacing comparison in `try_placement` uses the exact identity
   `sq == wire_len_sq * den^2` instead of `wire_length_sq()`, so a hypothetical
   non-integer spacing would still verify; `wire_length_sq` stays as a diagnostic.
6. The orientation test's expectation was wrong as planned and is now stated correctly:
   pre-turning the recovered board by one of the eight symmetries and re-fitting succeeds
   for **all** eight turns (the turn is absorbed by `L`) and each gives the same answer,
   while the "exactly one orientation" claim belongs to `agreeing_orientations` on a fixed
   embedding. The test is named `every_orientation_of_the_board_gives_the_same_answer`.
7. The example's expected plane points in the plan's test list were guesses; they are now
   the derived ones for `plane(row, col) = (row + 10, col + 20)`: light 4 (10,20),
   light 9 (10,21), light 5 (11,22), light 8 (12,21) - consistent with the puzzle's own
   statement that light 7 lands on ([puzzle example removed]).
