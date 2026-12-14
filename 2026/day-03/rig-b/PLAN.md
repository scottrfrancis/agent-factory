---
principle: brute-force enumeration of axis-aligned squares by top-left corner
category: grid
principle_part2: lattice squares from tree pairs by 90-degree vector rotation
category_part2: geometry
---

# Day 3: Foggy Forest — Part 1

## Approach

The map is a boolean grid of trees. A "grid-aligned square" is a square whose
sides run along the rows and columns (the 5×5 all-tree example gives
30 = 4² + 3² + 2² + 1², which counts only axis-aligned squares; tilted ones would
add more). Each such square is identified uniquely by its top-left corner
`(r, c)` and its side length `k ≥ 1`; its other corners are `(r, c+k)`,
`(r+k, c)` and `(r+k, c+k)`. So: for every tree, try every side length that
fits in the grid and count the cases where the three other corners are trees.
Anchoring on the top-left corner means every square is counted exactly once.

## Input

`input.txt` is text: one grid row per line, `#` = tree, `.` = ground. Parsing
(`common::parse(&str) -> Grid`):

- split with `str::lines()` (handles `\n` and `\r\n`, and a trailing newline),
- skip lines that are empty after trimming trailing whitespace,
- map each byte to `bool` (`b'#'` → `true`, anything else → `false`).

`Grid` is a small struct `{ cells: Vec<Vec<bool>>, height: usize, width: usize }`
where `width` is the length of the longest row. A helper
`Grid::tree(r, c) -> bool` returns `false` for any position outside a row (so
ragged rows behave as if padded with ground).

## Data structures

- `Grid` as above (141 × 141 for the real input, ~20 KB of bools).
- A `u64` counter for the answer.

## Algorithm

`common::count_squares(&Grid) -> u64`:

1. For each `r` in `0..height`, each `c` in `0..width` with `tree(r, c)`:
2. For each `k` in `1..` while `r + k < height` and `c + k < width`:
   if `tree(r, c+k) && tree(r+k, c) && tree(r+k, c+k)`, increment the count.
3. Return the count.

`common::solve(&str) -> u64` = `count_squares(&parse(input))`.

Cost: for each tree at most `min(height-r, width-c) - 1 ≤ 140` side lengths,
each O(1). The input has 1,560 trees, so ≤ ~220k checks; the worst case
(all trees) is about n³/3 ≈ 0.93M checks for n = 141. Negligible.

The binary (`day03`) reads `input.txt` from its working directory, calls
`common::solve`, and prints the number alone.

## Edge cases

- Side length 0 is not a square (a single tree) — `k` starts at 1.
- Squares touching the bottom or right edge: the bounds `r + k < height`,
  `c + k < width` are strict so the far corner is still inside the grid.
- Squares nested inside or overlapping other squares, and squares sharing
  corners, are all counted separately (the `#.#.#` example: 4 small + 1 large).
- Only axis-aligned squares count, not tilted ones.
- Non-square grids / ragged rows: handled by `height`, `width` and
  out-of-row lookups returning ground.
- Trailing newline, CRLF line endings, empty input (→ 0).
- Answer fits easily in `u64` (≤ ~141⁴/12 squares even for an all-tree map).

## Tests

All examples use the same rules and no different parameter, so they all go
through `common::solve(&str)` (unit tests in the `common` crate):

| # | Input (rows joined by `/`) | Expected |
|---|---|---|
[puzzle example removed]
| 10 | `#####/#####/#####/#####/#####` | 30 |

Additional tests:

- `parse` on `"#.\r\n.#\r\n"` gives a 2×2 grid with trees at (0,0) and (1,1)
  (CRLF and trailing newline).
- Empty input → 0; a single tree `#` → 0 (no degenerate squares).
- Non-square grid `###/###` (2×3) → 2 (two 1×1 squares).

## Part 2

Now squares may be rotated: any four trees that are the corners of a square
at any angle count. The corners are lattice points, so every edge vector is an
integer vector `d = (dr, dc)`, and walking around the square the next edge is
`d` turned by 90°: `rot(dr, dc) = (dc, -dr)`. (Checks: the 7×7 all-tree
example gives Σ_{k=1}^{6} k·(7−k)² = 36+50+48+36+20+6 = [puzzle example removed], the standard count
of all lattice squares, so tilted squares really do count, and axis-aligned
squares are the special case `dr = 0`.)

**Unique representation.** A square has four directed edges going around it in
one sense; their vectors are `d, rot d, rot² d = −d, rot³ d`. The four 90°
rotations of a non-zero vector put exactly one of them in the half-open
quadrant `Q = { dr ≥ 0, dc ≥ 1 }`. So each square is counted exactly once by
the pair (start corner `p`, edge vector `d ∈ Q`), with the corners
`p`, `q = p + d`, `q + rot d`, `p + rot d`.

**Design change.** Parsing and `Grid` are unchanged. New in `common`:

- `Grid::tree_at(r: i64, c: i64) -> bool`: signed lookup, `false` for
  negative or out-of-range positions (rotated corners can leave the grid on
  any side, including left of column 0).
- `Grid::trees() -> Vec<(i64, i64)>`: all tree positions in row-major order.
- `count_rotated_squares(&Grid) -> u64`:
  1. `t = grid.trees()` (1,560 trees in the real input).
  2. For each `i`, for each `j > i`: `p = t[i]`, `q = t[j]`,
     `(dr, dc) = q − p`. Because the list is row-major, `dr ≥ 0` always (and
     `dc ≥ 1` when `dr = 0`); skip the pair unless `dc ≥ 1`, i.e. `d ∈ Q`.
  3. `(er, ec) = rot d = (dc, −dr)`; if `tree_at(p + e)` and `tree_at(q + e)`
     count one square.
- `solve_part2(&str) -> u64 = count_rotated_squares(&parse(input))`.
  `solve` / `count_squares` stay for part 1 and keep their tests.
- The binary now prints `solve_part2`.

**Cost.** T(T−1)/2 ≈ 1.2 M pairs for T = 1,560, each O(1): instant. Even an
all-tree 141×141 map (T ≈ 19,900, ≈ 198 M pairs) would finish in well under a
second in release.

**Edge cases (new).** Rotated corners falling off any edge of the grid,
including negative coordinates (hence `i64` and `tree_at`); a square must not
be counted once per corner or once per orientation (the quadrant rule); a
single tree or two trees never form a square; the answer still fits in `u64`.

**Tests (part 2, through `common::solve_part2`, no different parameter).**

| # | Input (rows joined by `/`) | Expected |
|---|---|---|
[puzzle example removed]
| P7 | `#.###/.##.#/##.##/.#.#./.##.#` | 5 |
| P8 | `#######` × 7 rows | [puzzle example removed] |

Additional: the diamond `.#./#.#/.#.` → 1 for part 2 (and 0 for part 1),
whose rotated corner lies left of the start corner's column; the 5×5 all-tree
map → 50 (= 16+18+12+4); empty input and a single tree → 0.

## Self-test

- Workspace: `/work/Cargo.toml` with members `common` (library: `Grid`,
  `parse`, `count_squares`, `solve` + all tests) and `day03` (the only binary).
  No external crates were needed. The real input was copied to
  `/work/input.txt`.
- Red: with `unimplemented!()` stubs, `cargo test` ran 13 tests, all 13 failed.
- Green: after the implementation, `cargo test` passed 13/13 (the 10 puzzle
  examples, the CRLF/trailing-newline parse test, empty/single-tree, and the
  non-square grid test).
- `cargo run --release` in `/work` printed `[answer]` and nothing else
  (`[answer]\n`). The run took ~0.05 s wall time through cargo (the binary alone
  takes ~1 ms) after a 0.24 s release build.
- Departures from the plan: none in the design. The only addition is that the
  example maps are written in the tests as `/`-joined rows and turned into
  newline-separated text by a small `map` helper.

### Part 2 self-test

- Added to `common`: `Grid::tree_at`, `Grid::trees`, `count_rotated_squares`,
  `solve_part2`, and 11 part 2 tests. `day03` (still the only binary) now
  prints `solve_part2`.
- Red: with `count_rotated_squares` stubbed as `unimplemented!()`,
  `cargo test` ran 24 tests: the 13 part 1 tests passed, all 11 new ones failed.
- Green: after the implementation, `cargo test` passed 24/24 (the 8 part 2
  examples, the small diamond, the 5×5 all-tree map = 50, empty/single tree,
  and all part 1 tests).
- `cargo run --release` in `/work` printed `[answer]` and nothing else
  (`[answer]\n`). The run took ~0.02 s through cargo (the binary alone ~4 ms)
  after a 0.29 s release build.
- Departures from the plan: none.
