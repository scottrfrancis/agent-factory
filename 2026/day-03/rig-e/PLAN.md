---
principle: square-corner enumeration
category: grid
---

# Day 3: Foggy Forest — Part 1

Count how many sets of four trees (`#`) sit exactly at the four corners of a
grid-aligned (axis-parallel) square.

## Approach

An axis-aligned square is uniquely determined by its top-left corner `(r, c)`
and side length `d >= 1`. Walk every cell `(r, c)` of the grid; whenever it
holds a tree, try every side length `d` that keeps the square inside the grid
and test whether the other three corners `(r, c+d)`, `(r+d, c)`, `(r+d, c+d)`
are trees too. Each match is one square. With a 141×141 input the worst case is
roughly `rows * cols * min(rows, cols)` ≈ 2.8·10⁶ corner checks — trivial for a
release binary, so no bitsets or pruning are needed; clarity wins.

## Input

`input.txt` (read from the binary's working directory) holds the map: one row
per line, each character either `#` (tree) or `.` (ground). The real input is
141 lines of 141 characters. Parse into `Vec<Vec<bool>>`, `true` meaning tree:
split the text on newlines, skip a possible trailing empty line, map each byte
`b'#'` to `true`. Lines need not be assumed equal-length at parse time; the
algorithm must tolerate ragged rows by treating out-of-range cells as ground.

## Data structures

- `Grid = Vec<Vec<bool>>` — row-major map, `grid[r][c] == true` iff tree.
- A `u64` accumulator for the count (far above any plausible answer).

## Algorithm

`count_squares(grid: &[Vec<bool>]) -> u64`:

1. `rows = grid.len()`; `cols = grid[r].len()` per row (ragged-safe).
2. For each `r` in `0..rows`, for each `c` where `grid[r][c]`:
   for each `d` in `1..` while `r + d < rows` and `c + d < cols_of_row_r`:
   check `grid[r][c + d]`, `grid[r + d][c]`, `grid[r + d][c + d]`
   (with bounds checks per row length for ragged input); if all three hold,
   increment the count.
3. Return the count.

Cost at 141×141: O(R·C·min(R,C)) ≈ 2.8 million corner tests, well under a
millisecond-to-millisecond range in release; nothing faster is warranted.

## Edge cases

- Empty input / no rows → 0 squares.
- Grids with fewer than 2 rows or 2 columns → 0.
- Unit side length: `.##. /.##.` style 2×2 blocks count (d = 1).
- Squares "floating" with ground rows/columns between corners still count —
  only the four corners matter (per the `#...#` 5×5 example).
- Overlapping squares sharing corners or edges each count separately
  (5×5 all-trees map → 30, confirmed by Σ (5−d)² for d=1..4 = 16+9+4+1).
- Ragged trailing rows must not panic.

## Tests

All examples come straight from the puzzle; each feeds its map (as a string)
to `common::parse` and checks `common::count_squares`. No parameter differs
from the real puzzle (same rule, full-size grid), so `count_squares` itself is
the function under test and the binary calls it directly on the real input.

One-square maps (expect 1 each):

```
[puzzle example removed]
```

```
[puzzle example removed]
```

```
[puzzle example removed]
```

```
[puzzle example removed]
```

Two-square maps (expect 2 each):

```
[puzzle example removed]
```

```
[puzzle example removed]
```

```
[puzzle example removed]
```

```
[puzzle example removed]
```

Five-square map (four small, one large; expect 5):

```
[puzzle example removed]
```

Thirty-square map (expect 30):

```
[puzzle example removed]
```

Plus: empty map → 0; single row of trees → 0.

## Self-test

- Red: with `count_squares` stubbed to 0, `cargo test` failed the 10 example
  tests (only the two expect-0 edge tests passed).
- Green: after implementing per this plan, all 12 `cargo test` tests pass.
- `cargo build --release` and `./target/release/day03` on the real 141×141
  `input.txt` prints `[answer]` alone (verified via `cargo run --release
  2>/dev/null | od -c` → `[answer]\n`) in about 1 ms wall-clock.
- Departures from plan: none — no extra dependencies (std only, within the
  vendored set), and the ragged-row tolerance landed as bounds-safe lookups
  in `count_squares` exactly as described.
