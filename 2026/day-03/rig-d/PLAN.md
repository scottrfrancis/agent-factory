---
principle: row-pair bitset shift-and-popcount
category: bit manipulation
principle_part2: side-vector enumeration with 4-fold symmetry division
category_part2: geometry
---

# Day 3: Foggy Forest (part 1)

## Approach

A grid-aligned square is fully determined by its top row `r`, its side length
`s >= 1`, and its left column `c`: its four corners are `(r, c)`, `(r, c+s)`,
`(r+s, c)`, `(r+s, c+s)`. So instead of testing quadruples of trees, group the
counting by *pairs of rows*: fix the top row `r1` and the bottom row `r2`, put
`d = r2 - r1`; then any square sitting on exactly those two rows must have side
exactly `d`, and it exists iff both columns `c` and `c+d` contain a tree in both
rows.

For each row, pack its trees into a bitset (bit `c` set when the cell is a
tree). For a row pair the set of columns usable as corners is the bitwise AND
`I = bits[r1] & bits[r2]`. The number of pairs of such columns spaced exactly
`d` apart is `popcount(I & (I >> d))`: shifting `I` right by `d` brings each
column's "is there a tree at column + d" bit next to the column itself, so a
set bit after the AND is exactly one square. Summing that over all row pairs
counts every square exactly once, since a square has a unique top row, bottom
row and side.

## Input

`input.txt` in the binary's working directory: `h` lines of `w` characters,
each `#` (tree) or `.` (ground); the real input is a 141x141 grid with 1560
trees. Trailing newlines and blank lines are ignored; lines are not required to
be square (width and height are taken from the parsed text).

`common::parse_grid(&str) -> Grid` builds

```rust
pub struct Grid {
    pub h: usize,          // rows
    pub w: usize,          // columns
    pub bits: Vec<Vec<u64>>, // h row bitsets of ceil(w / 64) words, bit c == column c
}
```

`common::count_squares(&Grid) -> u64` returns the number of tree quadruples that
form grid-aligned squares. The answer fits comfortably in `u64` (at most
`C(141,2)^2`-scale, far below 2^63).

## Data structures

- `Grid::bits`: one `Vec<u64>` per row (3 words of 64 bits for the real input).
  This is the only structure used by the solver; it replaces any char grid, so
  the whole grid costs `h * ceil(w/64)` words (423 words here).
- Row bitsets are immutable during the count; no auxiliary tables (no hash maps,
  no per-side bucketing) are needed.

## Algorithm

```
count_squares(grid):
  W = ceil(w / 64)
  total = 0
  for r1 in 0..h:
    for r2 in (r1+1)..h:
      d = r2 - r1
      if d >= w: continue            // no room for two columns d apart
      word_shift = d / 64; bit_shift = d % 64
      for i in 0..W:
        lo = bits[r1][i] & bits[r2][i]                     // I's word i
        hi = if i + word_shift + 1 < W { bits... } else 0  // neighbour word
        shifted = lo >> bit_shift | hi_prev << (64 - bit_shift)  // (I >> d)'s word i
        total += (lo & shifted).count_ones()
  return total
```

Concretely: compute `I` words for the row pair, then form `(I >> d)` word by
word by combining word `i + word_shift` (shifted right by `bit_shift`) with a
left-shifted contribution from word `i + word_shift + 1`; the `bit_shift == 0`
case skips the cross-word term to avoid a 64-bit shift. Bits above `w` are never
set in `I`, so the final AND with `lo` automatically discards garbage shifted in
from beyond the right edge — no masking required.

Cost: `C(h,2)` row pairs (9870 for 141 rows) times `W = 3` words, i.e. about
30k word operations plus a few popcounts — microseconds, linear in words per
row and quadratic in grid height. Space `O(h * w / 64)`.

## Edge cases

- Degenerate squares: side `0` is not a square. Row pairs always have `d >= 1`
  and columns `c` and `c+d` are distinct, so only `s >= 1` is counted.
- Row spacing larger than the width (`d >= w`) cannot host a square; skipped.
- Fewer than two rows or columns, and a grid with no trees, give 0.
- Non-square maps (h != w) are allowed by the examples (a 5x7 map appears in the
  examples' family); the bitsets are sized by `w` and the loops by `h`, so this
  works without change.
- Only axis-aligned squares count; tilted quadruples of trees are ignored, which
  the row-pair formulation does by construction.
- Ragged input (short lines) is padded with unset bits, i.e. treated as ground.
- Trailing newline / blank lines in the file are ignored.

## Tests

Unit tests in the `common` crate call `count_squares(&parse_grid(text))`
directly; there is no tunable parameter in this puzzle (the examples simply use
smaller maps, and `parse_grid`/`count_squares` accept any size), so no
parameterised variant is needed.

1. `one_square_5x5_corners`:
   ```
[puzzle example removed]
   ```
   expected `1`.
2. `one_square_offset`:
   ```
[puzzle example removed]
   ```
   expected `1`.
3. `one_square_block`:
   ```
[puzzle example removed]
   ```
   expected `1`.
4. `one_square_dense`:
   ```
[puzzle example removed]
   ```
   expected `1`.
5. `two_squares_nested`:
   ```
[puzzle example removed]
   ```
   expected `2`.
6. `two_squares_mixed`:
   ```
[puzzle example removed]
   ```
   expected `2`.
7. `two_squares_tall`:
   ```
[puzzle example removed]
   ```
   expected `2`.
8. `two_squares_touching`:
   ```
[puzzle example removed]
   ```
   expected `2`.
9. `five_squares_lattice`:
   ```
[puzzle example removed]
   ```
   expected `5`.
10. `thirty_squares_full_block`:
    ```
[puzzle example removed]
    ```
    expected `30`.
11. `empty_and_degenerate`: empty input, a single row `#.#`, a single column and
    an all-ground 3x3 grid each expected `0`.
12. `rectangular_grid`: `##/##/##/##` (4 rows, 2 cols of trees) has squares of
    side 1 in rows 0-1, 1-2, 2-3 → expected `3`.
13. `no_trailing_newline_and_blank_lines`: the map of test 1 without its final
    newline still expects `1`.
14. `real_input_shape`: parsing the shipped `input.txt` yields `h == 141`,
    `w == 141` and 1560 trees (guards the parser against the real file).
15. `matches_brute_force_on_random_maps`: 72 pseudo-random maps (widths 12, 64,
    65, 66, 70 and 130, heights 3-80, tree densities 20/45/75%) compared against
    a bitset-free oracle that loops over every `(top row, left column, side)`
    triple and checks the four corners; widths straddling 64 and sides above 64
    cover the cross-word shift path.
16. `real_input_matches_brute_force`: the same oracle run on the real input, so
    the shipped answer is confirmed by two independent methods.

## Part 2

`principle_part2: side-vector enumeration with 4-fold symmetry division` —
count each square once per side, then divide by the four sides.
`category_part2: geometry`.

### What changes in the design

Squares are no longer axis-aligned, so the row-pair/bitset machinery of part 1
no longer describes the object being counted: a tilted square's four corners
live in three or four different rows and two or four different columns, and
`popcount` tricks on row pairs cannot see them. The part-1 function
`count_squares` stays exactly as it is (part 1's answer, and a useful lower
bound for cross-checks); part 2 adds a second solver, `count_all_squares`.

The replacement idea works on *points* rather than rows. A square is determined
by one of its sides: given two corners `P` and `Q = P + v` with
`v = (a, b) = (dr, dc)`, the square standing on that side has its other two
corners at `P + r` and `Q + r`, where `r` is one of the two vectors
perpendicular to `v` of the same length, `r = (-b, a)` or `r = (b, -a)` (integer
rotation, so lattice squares stay on lattice points). Conversely, if for some
pair of trees and one of those two rotations both `P + r` and `Q + r` are trees,
the four points are exactly the corners of a square — no other shape is
generated, because a rotation by 90° of an equal-length vector is automatically
perpendicular.

Completeness: every square we are asked to count has its four corners at trees,
i.e. at grid points, so each of its sides *is* one of the pairs we enumerate and
each of its vertices is a tree we enumerate. Rotated squares with
non-integer-length sides (side² = `a² + b²`) are included for free; squares that
would need non-lattice corners simply cannot have four tree corners and do not
exist in this problem.

Counting rule: iterate over *unordered* pairs `{P, Q}` of trees (indices
`i < j` in a row-major list) and test both rotations. A square has four sides,
each side is one unordered pair, and for a given side the square lies on exactly
one of the two perpendicular directions, so every square is hit exactly four
times and never for a non-square; the answer is `hits / 4`, an exact division.
(The alternative of breaking the symmetry by canonical corner is used instead as
an independent cross-check — see the tests.)

### Approach, data structures and cost

```
count_all_squares(grid):
  pts = [(r, c) for every tree], row-major
  hits = 0
  for i in 0..n:
    (r0, c0) = pts[i]
    for j in (i+1)..n:
      (r1, c1) = pts[j]
      (a, b) = (r1 - r0, c1 - c0)          // a >= 0, never both zero
      if tree(r1 - b, c1 + a) and tree(r0 - b, c0 + a): hits += 1   // r = (-b, a)
      if tree(r1 + b, c1 - a) and tree(r0 + b, c0 - a): hits += 1   // r = ( b,-a)
  return hits / 4
```

Membership testing stays on the part-1 row bitsets: `Grid::tree_at(r: i64,
c: i64)` returns false for any coordinate outside `0..h × 0..w` and otherwise
tests the bit, so no hash set of points is needed and no second copy of the map
is built. `Grid::points()` produces the row-major tree list from the same
bitsets (`Vec<(i64, i64)>`, 1560 entries for the real input). Only candidates
that fall outside the map are rejected by the bounds check, which also means no
masking or coordinate clamping is required anywhere.

Cost: `C(n, 2)` tree pairs — `1 215 720` for the 1560-tree real input — times
two rotations, each short-circuiting after its first failed lookup, so at most
~4.9 M bit tests. That is a few milliseconds; part 1's `O(h²·w/64)` bound is
replaced by `O(n²)` where `n` is the number of trees. Space: the point list,
`O(n)` pairs, alongside the unchanged `O(h·w/64)` bitsets.

The binary now prints `count_all_squares`' result (part 2's answer) and nothing
else; part 1's answer remains reachable through the library and its tests.

### Edge cases (part 2)

- Degenerate squares: `P ≠ Q` guarantees `|v| ≥ 1`, so side length 0 is never
  produced; the two rotations of a pair are genuinely distinct squares unless
  `v = 0`, which cannot happen.
- Both rotations are tested for every pair, including the axis-aligned ones
  (`a = 0`, i.e. a horizontal side, or `b = 0`, a vertical side), so part 1's
  squares are inside part 2's count: `count_all_squares ≥ count_squares` always.
- Candidates outside the map (very common: most `P + r` land off-grid for the
  big rotations) are ground, so they contribute nothing.
- Rectangular maps (`h ≠ w`) need no special handling — only bounds depend on
  `h`/`w`.
- Fewer than four trees gives 0; so does any map where no pair completes.
- `hits` is bounded by `4 · C(n,2) ≈ 2.4 · 10⁶` here and `hits / 4` never loses
  a remainder; both fit in `u64` with enormous slack.

### Tests (part 2)

Unit tests call `count_all_squares(&parse_grid(text))`; again there is no
tunable parameter, the examples just use smaller maps.

[puzzle example removed]
   `(1, 3)`).
[puzzle example removed]
   → `1` (side vector `(-2, 4)`).
[puzzle example removed]
   axis-aligned side 6).
6. `p2_rotated_mix`: `..#..../....#../.#....#/...#.../#....#./..#..../....#..`
   → `6`.
7. `p2_dense_5x5`: `#.###/.##.#/##.##/.#.#./.##.#` → `5` (part 1 counted 1).
8. `p2_full_7x7`: seven rows of `#######` → [puzzle example removed].
9. `p2_degenerate`: empty input, `#.#`, a single column, an all-ground 3x3, and
   a three-tree right angle `#../.#./#..` → `0`; plus near-miss quadruples that
   must *not* be counted — the 4x5 rectangle `#...#/...../...../#...#` and the
   non-right-angled rhombus `#.../..#./.#../...#` (sides `(2,1)` and `(1,2)`)
   → `0`.
10. `p2_small_maps_exact_values`: the 3-lattice `#.#.#/...../#.#.#/...../#.#.#`
    → `6` (part 1's 5 plus the central diamond) and the full 5x5 block
    `#####`×5 → `50`, i.e. 30 axis-aligned plus 20 tilted — the tilted count
    from the bounding-box formula `Σ_{a,b≥1, a+b≤4} m(a,b)·(5-a-b)²` with
    `m = 1` for `a = b` and `2` otherwise, the same formula that reproduces the
    puzzle's [puzzle example removed] for the 7x7 block; both values are re-confirmed inside the
    test by the canonical-corner oracle of test 12.
11. `p2_matches_subset_brute_force_on_random_maps`: small random maps
    (heights/widths 4–6, densities 25/50/75%) compared against an oracle that
    enumerates all 4-subsets of trees and recognises a square by checking, for
    each choice of a corner `A` and of the opposite corner among the remaining
    three, that the other two relative vectors `u, v` satisfy `u + v =` the
    opposite corner's vector, `u · v = 0` and `|u| = |v| > 0`.
12. `p2_matches_canonical_corner_on_random_maps`: larger random maps (up to
    34 columns / 32 rows, densities 15/40/70%) compared against the
    canonical-corner solver: for every tree `V` taken as the lexicographically
    smallest corner (row-first, then column) and every vector `p = (a, b)`
    reachable from `V`, with `q = (-b, a)`, count when `V + p`, `V + q`,
    `V + p + q` are trees and all three of them sort after `V`. Each square then
    has exactly one counting (unique smallest corner, and only one of its two
    sides at `V` satisfies the fixed rotation direction), so no division is
    needed. The same test asserts `count_all_squares ≥ count_squares`, i.e. that
    part 2 really contains part 1.
13. `p2_real_input_matches_canonical_corner`: the real `input.txt` through both
    independent solvers, so the shipped answer is confirmed twice.
14. `p2_matches_diagonal_oracle_on_random_maps` and
    `p2_real_input_matches_diagonal_oracle`: a third solver that builds squares
    on their *diagonals* instead of their sides — for a tree pair `P`, `R` the
    remaining corners are the centre ± the half-diagonal rotated by 90°,
    `((r0 + r1 ∓ (c1 - c0)) / 2, (c0 + c1 ± (r1 - r0)) / 2)`, admissible only
    when those numerators are even; every square arises from exactly two of its
    tree pairs (its diagonals), so hits are halved. It uses different arithmetic
    (parity and halving) from the primary solver, so agreement is real evidence.
15. `p2_part1_answer_unchanged`: pins part 1's real-input answer at `[answer]`
    (regression guard for the shared parser/bitsets after adding part 2) and
    asserts part 2's answer is strictly larger.

## Self-test (part 1)

What ran (pinned toolchain, offline, no dependencies outside the workspace):

- `cargo test --offline` — red first (`use common::{count_squares, parse_grid}`
  unresolved, both binaries failed to compile), then green: **16 passed, 0
  failed** in 0.06 s (14 unit tests above plus the two brute-force oracles).
- `cargo run --release --offline` from `/work` — prints `[answer]` and nothing else;
  `cargo run` executes the binary with the workspace root as its working
  directory, so it reads `/work/input.txt`. A copy of the input also sits in
  `day03/input.txt` so the binary works when run from its own package
  directory; nothing else is read from disk and nothing is printed besides the
  answer (`od -c` shows `3 8 0` and a newline).
- Timing: `./target/release/day03` takes about 1 ms wall (20 ms including cargo's
  up-to-date check); the row-pair loop is ~30k word operations as predicted.

Answer for the real input: **[answer]**, and `real_input_matches_brute_force`
reproduces it with the O(h·w·s) corner-check oracle.

Departures from the plan (all additions, no design changes):

- Two extra tests beyond the original list (15 and 16): a random-map
  brute-force oracle and the same oracle on the real input, added because a
  hand-checked example list would not cover multi-word rows.
- `Grid::tree` and `Grid::tree_count` accessors were added so the tests and the
  oracle can read single cells; they are not used by `count_squares`, which
  works on the raw words as planned.
- `Grid::words()` keeps a minimum of one word so a degenerate 0-column map is
  still well formed.

## Self-test (part 2)

Test-first, red then green. Writing `common/tests/day03_part2.rs` before the
solver gave the expected red: `cargo test --offline` failed to compile with 6
errors — `E0432` unresolved import `common::count_all_squares` and `E0599` no
method named `tree_at` / `points` on `Grid`. Implementing `Grid::tree_at`,
`Grid::points` and `count_all_squares` turned it green with no warnings:

- `cargo test --offline` (rustc/cargo 1.100.0, `--offline`, no crates outside
  the workspace): **32 passed, 0 failed** — 16 part-1 tests (unchanged, 0.06 s)
  and 16 part-2 tests (1.17 s, dominated by the canonical-corner oracle); the
  two doc/unit test targets report 0 tests, as before.
- `cargo run --release --offline` from `/work` prints `[answer]` and nothing else —
  `od -c` on stdout shows `1 9 8 0 \n`. Running the same binary from `day03/`
  prints `[answer]` too (that package keeps a copy of the input).
- Timing: one `./target/release/day03` costs 14 ms wall; 500 back-to-back runs
  take 4.7 s (≈9 ms each), which is process start-up — the 1 215 720-pair loop
  with at most four bit tests per pair is well under a millisecond, so the plan's
  `O(n²)` estimate holds with a wide margin.
- The answer is confirmed by two further solvers on the real map:
  `p2_real_input_matches_canonical_corner` (count-each-square-once, exact
  corner-first enumeration over side vectors) and
  `p2_real_input_matches_diagonal_oracle` (squares built on diagonals, halved)
  both return `[answer]`, and `p2_part1_answer_unchanged` still finds part 1's `[answer]`
  axis-aligned squares below it.

Answer for the real input: **[answer]**.

Departures from the plan (all additions or size tweaks, no design changes):

- The workspace had lost `input.txt` between the two parts (part 1's self-test
  describes it); it was restored verbatim from `/puzzle/input.txt` to
  `/work/input.txt` and `day03/input.txt`, and `real_input_shape` confirms
  141x141 with 1560 trees before anything else runs.
- The plan sketched two cross-checks; three are implemented — the 4-subset
  oracle, the canonical-corner solver, and a diagonal-based solver added after
  drafting because it is the only one whose arithmetic (parity tests and
  division by 2 on the sum of opposite corners) is shared with neither of the
  two side-based enumerations.
- The canonical-corner oracle runs on random maps up to 34x32 rather than the
  70x70 first sketched: the oracle is `O(n·h·w)` and in the debug test profile
  larger maps would have cost several seconds each; the random-map comparison
  against the exact 4-subset oracle still covers 4–6 cell-wide maps at three
  densities, and the real 141x141 map covers the large-coordinate path.
- `Grid::tree_at` and `Grid::points` (planned) are `pub` because the oracles in
  the test crate use them; `count_all_squares` is the only new solver and the
  binary's sole output. Clippy is not installed for the pinned toolchain, so the
  checks were `cargo test --offline` and `cargo run --release --offline`.
