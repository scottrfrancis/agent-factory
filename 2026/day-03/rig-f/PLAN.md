---
principle: pair enumeration with set membership
category: data structures
principle_part2: pair enumeration with 90-degree rotation
category_part2: geometry
---

# Day 3, part 1: Foggy Forest

## Approach

A square is determined by its top row and the two columns of its top corners:
if trees stand at `(r, c1)` and `(r, c2)` with `c1 < c2`, then the trees at
`(r + d, c1)` and `(r + d, c2)`, where `d = c2 - c1`, complete an axis-aligned
square of side `d` (rows `r` and `r+d` are the top and bottom edges). So the
whole count is obtained by enumerating every unordered pair of trees that share
a row, treating them as the two top corners, and asking a hash set whether the
two matching bottom corners are also trees. Each square has a unique top row and
a unique pair of top corners, so every square is produced exactly once and no
de-duplication is needed. A separate brute-force implementation (every top-left
corner and every side length) is kept as a test oracle.

## Input

The puzzle input is a rectangular grid of `#` (tree) and `.` (ground)
characters, one row per line. The solver reads `input.txt` from the current
working directory as a `String`, splits it into lines, strips trailing
`\r`/whitespace, and drops empty lines. Each line becomes a row; a tree at
column `c` of row `r` is recorded in the grid's data structures. Rows are kept
as given (missing trailing positions, if any, count as ground); the grid width
is the maximum row length and the height is the number of rows.

## Data structures

`Grid` holds:

- `height: usize`, `width: usize` — grid dimensions (141 x 141 for the real input).
- `row_trees: Vec<Vec<usize>>` — for each row, the tree columns in ascending
  order (natural by-product of scanning each line left to right). Used to
  enumerate top-corner pairs.
- `tree_set: HashSet<(usize, usize)>` — set of all tree coordinates, for O(1)
  membership tests of the two bottom corners.

Parsing builds both structures in one pass; the set has one entry per tree
(1560 trees in the real input), the row lists hold the same 1560 entries total.

## Algorithm

`count_squares(&self) -> u64`:

1. `count = 0`.
2. For each row `r` in `0..height`, for each pair `c1 < c2` drawn from
   `row_trees[r]` (two nested loops over the ascending list), let `d = c2 - c1`.
3. If `tree_set` contains `(r + d, c1)` and `(r + d, c2)`, increment `count`.
   The set lookup also rejects the case `r + d >= height`.
4. Return `count`.

Cost: the number of pair checks is `sum over rows of k_r choose 2`, where `k_r`
is the number of trees in row `r`; each check is two hash lookups. Worst case
(all 1560 trees in one row) is about 1.2M pairs and 2.4M lookups; for the real
input the rows are sparse, so it is far below that. Parsing is O(R*C). Memory is
O(T) for T trees. The oracle `count_squares_brute` is O(R * C * min(R, C))
(about 2.8M corner tests at 141x141) and is used only in tests.

## Edge cases

- Squares of side 1 (four trees in a 2x2 block) count, as in the `.##./.##.`
  example.
- Squares may share corner trees; each distinct square counts separately
  (5x5 all-tree grid contains 30 squares: 16 of side 1, 9 of side 2, 4 of
  side 3, 1 of side 4).
- The grid need not be square; side length is limited by both `height` and
  `width` (the set lookup rejects out-of-grid bottom rows).
- A pair of top corners is only a square when the bottom row is in range.
- Empty input, blank lines, a trailing newline, CRLF line endings, and grids
  with no trees must yield 0, not an error.
- Duplicate counting is impossible: a square is keyed by its top row and its
  two top-corner columns, which are unique.

## Tests

All tests live in `common/tests/squares.rs` and call `Grid::count_squares`
(the grid itself is the only parameter; there is no smaller parameter variant
in this puzzle). `parse_grid` turns each example string into a `Grid`; the
oracle `count_squares_brute` cross-checks every example and randomized grids.

Puzzle examples, each with its input and expected answer:

[puzzle example removed]
10. `##### / ##### / ##### / ##### / #####` -> 30

Additional edge-case tests:

- Empty input -> 0; single `#` -> 0; `##` (one row) -> 0; `# / #` (one column) -> 0.
- 2x2 all trees -> 1; 2x4 all trees -> 3 (side-1 squares only; no room for side 2).
- A 3x4 grid of all trees -> 3*2 + 2*1 = 8.
- Rectangular grid where a candidate square's bottom row would fall outside
  the grid is not counted (covered by example 9's row-2 pairs).
- Property test: deterministic pseudo-random grids up to 8x8, every density,
  compared against `count_squares_brute`.
- Real-input test: `input.txt` parses to 141x141 with 1560 trees, and
  `count_squares` equals `count_squares_brute` on it.

## Self-test

All commands were run from `/work` with the pinned offline toolchain
`rustc 1.100.0` and no external crates (the vendored `itertools`, `regex`,
`rustc-hash` were not needed).

- `cargo test` — 20 tests in `common/tests/squares.rs` (all ten puzzle
  examples, the edge cases, a 500-grid randomized property test against
  `count_squares_brute`, and the real-input cross-check): 20 passed, 0 failed
  in 0.30 s; whole command about 0.5 s.
- `cargo build --release` — clean build, no warnings, 0.28 s.
- `cargo run --release` — reads `./input.txt` and prints `[answer]` followed by a
  newline and nothing else (`od -c` shows `3 8 0 \n`), 0.018 s.
- Answer for the real puzzle input: **[answer]**, confirmed by both the fast pair
  enumeration and the independent brute-force oracle on the real 141x141 grid
  (1560 trees).

Departures from the plan: none in design or API. The container had no
`apply_patch` binary, so files were written with shell heredocs instead. During
the red-green cycle one test-only path (`../../input.txt` resolved above the
workspace) was corrected to `../input.txt`; the implementation and all other
tests were unchanged.

---

# Day 3, part 2: Foggy Forest

## Part 2

### Approach

A square at any rotation is still pinned down by one of its edges. If trees
stand at `P` and `Q`, then for `P` and `Q` to be adjacent corners of a square,
the other two corners must be `P + r` and `Q + r`, where `r` is the vector
`Q - P` rotated by 90 degrees (for an edge vector `(dr, dc)`, one rotation is
`(dr, dc) -> (dc, -dr)`). So enumerate every ordered pair of distinct trees as
a directed edge, form `r = (dc, -dr)`, and ask the hash set whether `P + r` and
`Q + r` are trees too. Because `r` is perpendicular to `Q - P` and has the same
length, the four points `P, Q, Q + r, P + r` always form a genuine square (a
nonzero vector cannot equal its own perpendicular), so every hit is a real
square and no shape test or de-duplication set is needed.

With the rotation direction fixed to `r = (dc, -dr)`, a square is generated by
exactly the four directed edges of the cyclic order that matches that rotation
(edge vectors `v, r(v), -v, -r(v)`); the reverse cyclic order matches none of
them. Hence every square contributes exactly 4 to the raw count, and the answer
is the raw count divided by 4. Axis-aligned squares are simply the rotation-0
case and are included.

An independent oracle treats pairs of trees as diagonals instead: for a pair
`P = (pr, pc)`, `Q = (qr, qc)` the other two corners are the midpoint plus and
minus the perpendicular of the half diagonal, i.e.
`((pr + qr - (qc - pc)) / 2, (pc + qc + (qr - pr)) / 2)` and
`((pr + qr + (qc - pc)) / 2, (pc + qc - (qr - pr)) / 2)`. Both coordinates of a
candidate corner must be even (integer point) and the point must be a tree.
Every square has exactly two diagonals, so this raw count is divided by 2.

### Input

Unchanged from part 1: the binary reads `input.txt` from the current working
directory, and `Grid::parse` turns the same rectangular `#`/`.` text into the
same grid.

### Data structures

`Grid` gains one field, `trees: Vec<(usize, usize)>`, holding every tree
coordinate in row-major order, appended during the same parse pass that fills
`row_trees` and `tree_set`. `tree_set` stays the O(1) membership oracle and
`row_trees` stays for part 1's pair enumeration. Nothing else changes.

### Algorithm

`count_rotated_squares(&self) -> u64`:

1. `raw = 0`.
2. For every ordered pair of distinct trees `P = (pr, pc)`, `Q = (qr, qc)`
   drawn from `trees` (two nested loops):
   - `dr = qr - pr`, `dc = qc - pc` (in `isize`).
   - `r = (dc, -dr)`.
   - `a = (pr, pc) + r`, `b = (qr, qc) + r`.
   - If `a` and `b` are both non-negative and both are in `tree_set`,
     `raw += 1`.
3. Assert `raw % 4 == 0` and return `raw / 4`.

Cost: `T(T-1)` ordered pairs, i.e. 2,432,040 pairs for the real input
(`T = 1560`), with at most two hash lookups each (about 4.9M lookups); O(T^2)
time and O(1) extra memory. The diagonal oracle examines `T(T-1)/2` =
1,216,020 unordered pairs with at most two lookups each, so it is also fast
enough to run on the real input.

### Edge cases

- Axis-aligned squares (rotation 0) are included, so part 2's count is always
  at least part 1's count.
- Every square is counted once after the division by 4, even when squares share
  edges or corner trees; the full 7x7 grid contains 91 axis-aligned and 105
  rotated squares, [puzzle example removed] in total.
- The rotation direction is fixed, so a square is generated only by the four
  directed edges of the cyclic orientation matching it. The mirror square across
  one of its edges, if it exists, is generated by that edge in the opposite
  direction and is a genuinely different square.
- Degenerate candidates cannot arise: `r` is perpendicular to a nonzero vector,
  so the four candidate corners are always distinct.
- Computed corners may be negative or outside the grid; the sign check runs
  before the hash lookup, and the set membership rejects any out-of-grid point.
- Empty input, blank lines, CRLF line endings and grids with fewer than four
  trees all yield 0.
- The raw count always divides by 4 (asserted); the final count fits easily in
  `u64`.

### Tests

Part-2 tests live in `common/tests/squares.rs` alongside the part-1 tests and
call `Grid::count_rotated_squares` (the grid is the only parameter; there is no
smaller-parameter variant). The diagonal-based `Grid::count_rotated_squares_brute`
cross-checks every example and randomized grid.

Part-2 puzzle examples, each with its input and expected answer:

[puzzle example removed]
   6 (four side-3 axis-aligned squares, one side-6 axis-aligned square, one
   rotated square of side `3*sqrt(2)` through the midpoints)
6. `..#.... / ....#.. / .#....# / ...#... / #....#. / ..#.... / ....#..` -> 6
7. `#.### / .##.# / ##.## / .#.#. / .##.#` -> 5 (the one axis-aligned square
   from part 1 plus four rotated squares)
8. `#######` repeated on seven rows -> [puzzle example removed]

Additional part-2 tests:

- The part-1 examples keep their part-1 answers under `count_squares`
  (regression: part 2 adds code without touching that path).
- 2x2 all trees -> 1; 3x3 all trees -> 6 (four side-1, one side-2 and one
  diamond with bounding box 2x2).
- `count_rotated_squares >= count_squares` on every part-1 example.
- Property test: 500 deterministic pseudo-random grids up to 8x8, comparing
  `count_rotated_squares` against `count_rotated_squares_brute`.
- Tiny-grid exhaustive test: for grids with at most 12 trees, try every
  4-subset in every cyclic order and accept it when the consecutive edge
  vectors are equal-length and perpendicular and the fourth point closes the
  square; compare that count with `count_rotated_squares`.
- Real-input test: `input.txt` parses to 141x141 with 1560 trees;
  `count_rotated_squares` equals `count_rotated_squares_brute` on it and is at
  least `count_squares`.

## Part 2 self-test

All commands were run from `/work` with the pinned offline toolchain
`rustc 1.100.0` and no external crates (the vendored `itertools`, `regex`,
`rustc-hash` were not needed).

- `cargo test` — 34 tests in `common/tests/squares.rs` (the 20 part-1 tests
  unchanged, plus 14 part-2 tests: all eight part-2 puzzle examples, the 2x2 and
  3x3 grids, the part-1-vs-part-2 inequality, a 500-grid randomized comparison
  against the diagonal oracle, a 200-grid exhaustive four-subset check, and the
  real-input cross-check): 34 passed, 0 failed in 1.21 s; whole command about
  1.34 s.
- `cargo build --release` — clean build, no warnings, 0.33 s.
- `cargo run --release` — reads `./input.txt` and prints `[answer]` followed by a
  newline and nothing else (`od -c` shows `1 9 8 0 \n`), about 0.06 s.
- Answer for the real puzzle input: **[answer]**, confirmed by two independent
  methods on the real 141x141 grid (1560 trees) — the ordered-edge enumeration
  with quarter-turn rotation and the diagonal/midpoint oracle agree. The part-1
  answer [answer] is included in it, so 1600 squares are visible only once rotations
  are allowed.

Departures from the plan: none in design or API. The container has no
`apply_patch` binary, so files were written with shell heredocs instead. The
workspace had no `input.txt`, so it was copied from `/puzzle/input.txt` before
running the binary and the real-input tests, which read it from the workspace.
