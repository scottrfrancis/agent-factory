---
principle: brute-force enumeration of axis-aligned squares
category: grid
---

# Day 3 part 1: Foggy Forest

## Approach
Read the map as a boolean grid. A square that lines up with the grid is fixed by its top-left corner (r, c) and its side length d >= 1, with corners (r,c), (r,c+d), (r+d,c), (r+d,c+d). Count every (r, c, d) where all four corners are trees. A square is counted once per (top-left, size), so there's no double counting.

## Input
The input is `#`/`.` text with one row per line. Trim whitespace, skip blank lines, and turn each line into `Vec<bool>`, giving `Vec<Vec<bool>>`. Rows may differ in length, so treat any cell outside a row as ground.

## Data structures
`Grid { cells: Vec<Vec<bool>> }` with `get(r, c) -> bool` that returns false outside the grid.

## Algorithm
1. Parse.
2. For each tree at (r, c), and for d from 1 while r+d < rows and c+d < width: if (r, c+d), (r+d, c) and (r+d, c+d) are all trees, add 1.
3. Return the count as `u64`.

The input is 141x141, so this costs at most about 141^3 ≈ 2.8M checks, a few milliseconds.

## Edge cases
- A single row or column, or an empty map, has no squares: answer 0.
- Squares of size 1, where four trees sit next to each other in a 2x2 block, count.
- Squares overlap and share corners, and each one counts on its own (the 5x5 all-tree example gives 30 = 16+9+4+1).
- The input may end with a newline or a `\r`, so trim each line.

## Tests
Write `count_squares(input: &str) -> u64` in `common`. Every example uses the same rule as the real puzzle, so no extra parameter is needed.
[puzzle example removed]
10. `#####` x5 rows → 30
11. Edge: empty input → 0; a single row `####` → 0.

# Part 2: rotated squares

## Part 2
Squares may now be at any rotation. A square is fixed by one corner p and an edge vector v = (dr, dc); the other corners are p+v, p+v+w and p+w, where w = (dc, -dr) is v turned 90°. Each square has four directed edges going round it one way, and exactly one of them has dc >= 1 and dr >= 0, so restricting v to that quadrant counts each square exactly once. The axis-aligned squares are the case dr = 0.

- Input and data structures: unchanged (`Grid`), plus a signed lookup `get_i(r: i64, c: i64) -> bool` that returns false outside the grid.
- Algorithm: for each tree p, for dr in 0..rows, dc in 1..width, check the three other corners and add 1 when all are trees. That is about 1560 trees × 141² ≈ 31M lookups, well under a second in release.
- Edge cases: tilted squares can run off the grid on any side, so the lookup must accept negative coordinates. Empty input or a single row gives 0.
- Tests: write `count_rotated_squares(input: &str) -> u64` in `common`, with no extra parameter.
[puzzle example removed]
  7. `#.###/.##.#/##.##/.#.#./.##.#` → 5
  8. `#######` × 7 rows → [puzzle example removed]
  9. Edge: empty input → 0
- The binary now prints `count_rotated_squares`.

## Self-test
- `cargo test --offline`: all 21 tests pass (12 part 1, 9 part 2: the 8 puzzle examples plus empty input). The 8 part 2 tests were seen failing against a stub that returned 0, then passed once the code was written.
- `cargo run --release` in `/work` with `input.txt` (copied from `/puzzle/input.txt`) prints `[answer]` and nothing else, in about 0.03 s.
- Departures from the plan: none. The part 1 function and its tests stay as they were, and the binary now calls `count_rotated_squares`.
