---
principle: bitset pairwise masking (AND shifted by the row gap)
category: bit manipulation
principle_part2: rotate-the-diagonal pair enumeration with O(1) point lookup
category_part2: geometry
---

# Plan — Day 3: Foggy Forest (parts 1 and 2)

## Approach

A grid-aligned square is fully determined by its top row `r1`, its side length
`d >= 1`, and its left column `c`: the four corners are `(r1, c)`, `(r1, c+d)`,
`(r1+d, c)`, `(r1+d, c+d)`. So instead of testing quadruples of trees, iterate
over pairs of rows that are `d` apart and ask how many columns `c` have trees at
both `c` and `c+d` in *both* rows. Represent each row as a bitset over columns;
then that set of columns is exactly

    popcount(inter & (inter >> d))   where inter = row[r1] & row[r2]

(`inter >> d` has bit `c` set iff `inter` has bit `c+d` set, so the AND keeps one
bit per qualifying left column `c`). Summing over all `(r1, d)` gives the number
of squares, each counted exactly once because `(r1, d, c)` is a square's unique
top row, side and left column.

The design is data-driven: parsing produces a `Grid` of any width/height and
`count_squares(&Grid)` works on it, which is what the small worked examples from
the puzzle text are tested through.

## Input

`input.txt` in the binary's working directory: 141 lines of 141 characters, each
character `#` (tree) or `.` (ground), newline terminated; other characters are
treated as ground. `common::parse(&str) -> Grid` trims each line's trailing
whitespace, drops trailing empty lines, and records

    Grid { height: usize, width: usize, rows: Vec<RowBits> }

`RowBits(Vec<u64>)` is a little-endian bitset: column `c` is bit `c % 64` of word
`c / 64`, `words = ceil(width / 64)`. Lines shorter than `width` are zero-padded
(missing characters are ground); only `#` sets a bit.

## Data structures

- `Grid { height, width, rows: Vec<RowBits> }` — immutable for the whole run.
- `RowBits(Vec<u64>)` — one row of the map as a bitset over columns; spare high
  bits of the last word stay zero, and the shift step masks them anyway.
- Two scratch bitsets reused per row pair: `inter` and `shifted` (or a single
  fused loop that computes the AND and the shifted AND word by word, which is
  what the implementation does, so no allocation happens inside the loops).

## Algorithm

1. Parse the input into `Grid`.
2. `limit = min(height, width)`; a square's side `d` satisfies `1 <= d < limit`.
3. For each `d` in `1..limit`, for each `r1` in `0..height - d`, let `r2 = r1 + d`:
   count words of `row[r1] & row[r2]` shifted right by `d` bits against
   unshifted `row[r1] & row[r2]`, add the popcount to a `u64` total. The
   right-shift by `d` bits is a whole-word plus a bit-level shift across
   neighbouring words; bits that fall off the top are dropped and the top word
   is masked to `width` bits so padding columns can never be counted.
4. Print the total.

Cost at the input's size (`141 x 141`, `words = 3`): `sum over d of (141 - d)` =
9870 row pairs, each doing a couple of passes over 3 words — well under a
microsecond of arithmetic; the whole run is dominated by process startup and is
reported in the `Self-test` section. Memory: 141 rows x 3 words.

Max possible answer, a full `141 x 141` map, is `sum_{k=1}^{140} k^2 = 924{,}490`,
so `u64` (even `u32`) is ample.

## Edge cases

- Squares of every side length count, including `d = 1` (the `5x5` full-grid
  example counts 30 = 16 + 9 + 4 + 1, so all sizes are in scope).
- Rectangles that are not squares must not count: only the row pairs whose gap
  equals the column gap contribute, which the shift enforces.
- `d >= width` or `d >= height` produce no squares; the loops stop at `min(h, w)`.
- Empty input, a single row, or a single column give 0.
- Ragged input: a row shorter than the widest row is ground beyond its end; a row
  longer than the widest is truncated to `width` (the real input is regular, all
  rows are 141 characters).
- Trailing newline / trailing blank line at end of file must not add a row.
- Characters other than `#` (e.g. `.`) are ground.
- A tree reused as a corner of several squares is counted once per square.

## Tests

All in `common/tests/squares.rs`, each building a `Grid` with
`common::parse(input)` and asserting `common::count_squares(&grid) == expected`;
`count_squares` takes the grid (any size) as its parameter, so every example runs
through the same function the binary uses on the 141x141 map.

Examples containing one square:

[puzzle example removed]

Examples containing two squares:

- `[puzzle example removed]` -> 2
[puzzle example removed]

Other worked examples:

- `[puzzle example removed]` -> 5 (four small, one large)
- `[puzzle example removed]` -> 30

Structural cases:

- `""` -> 0 (empty map)
- `#` -> 0 (single cell)
- `####` -> 0 (no second row: no squares)
- `#.#\n...\n#.#` -> 1 (corners only 2 rows apart)
- `[puzzle example removed]` -> 2 (row gap 2 pairs columns 2 apart: 0-2 and 2-4; 0-4 is a rectangle)
- `side_must_equal_row_gap`: `#..#\n#..#` -> 0 (four trees, but the side would have to be 3 while the rows are 1 apart: rectangles don't count)
- `dense_maps_agree_with_brute_force`, `bitset_matches_brute_force_on_random_maps`: about 50 randomly generated maps (xorshift64, sizes up to 14x16, densities 10-70%) for which `count_squares` must equal an independent O(h^2 w^2) corner scan written in the test file.

Real input:

- `common/tests/real_input.rs` reads `day03/input.txt` (relative to the crate via
  `CARGO_MANIFEST_DIR`, skipping with a printed note if the file is absent),
  asserts the map is 141 x 141, that the bitset count equals the brute-force
  corner scan on the real map, and that the answer is [answer].

## Self-test

What ran (all with `cargo --offline`, pinned toolchain 1.100.0, no dependencies
beyond the workspace itself — none of the vendored crates were needed):

1. `cargo test --offline` (red first): before the implementation the suite was
   12 failed / 4 passed, with every worked example from the puzzle text failing
   against the stubbed `parse` + `count_squares`.
   After implementing: 19 passed / 0 failed
   (`tests/squares.rs` 18, `tests/real_input.rs` 1, unit and bin tests 0),
   `real_input.rs` in 0.01 s (that is the brute-force cross-check on the real
   141 x 141 map) and the rest in 0.00 s. No compiler warnings from
   `cargo build --offline --all-targets`.
2. `cargo run --release` from `/work/day03` and from `/work` (an identical copy
   of the input, md5 `24f994d8bd0824e1f7b3750ba71d6be4`, sits in both so the
   binary finds `input.txt` in either working directory; it matches
   `/puzzle/input.txt`): prints exactly one line,

       [answer]

   measured 20 consecutive runs in 0.020 s wall, i.e. about 1 ms per run
   including process start-up and parsing — the arithmetic itself is
   unmeasurable at this size.

Answer for part 1: **[answer]**.

Departures from the plan, and why:

- The plan's expected value for `[puzzle example removed]` was wrong (3); the side
  must equal the row gap 2, so only the column pairs 0-2 and 2-4 qualify and the
  answer is 2. The brute-force cross-check in the tests caught it, and the
  `Tests` section above now reads 2. Consistent with the puzzle's own
  5 x 5 lattice example, which contributes four small squares (two per pair of
  rows two apart) plus one large one.
- Added tests beyond the plan's list: `side_must_equal_row_gap`,
  `bitset_matches_brute_force_on_random_maps`, `dense_maps_agree_with_brute_force`
  and `real_input.rs`, all comparing against an independent corner scan.
- `parse` derives `width` as the longest line and treats any character that is
  not `#` as ground, as planned; the implementation of the shift works on a
  scratch word buffer with a zero tail, so the padding mask is applied once per
  row pair instead of once per output word.

## Part 2 — squares at any rotation

### What changes in the design

Part 1's algorithm keys on "the side length equals the row gap", which only
exists for grid-aligned squares, so it cannot be extended in place: rotated
squares have no row-aligned edge at all. Everything up to and including parsing
stays as it is (`Grid`, `RowBits`, `parse`, `count_squares` for part 1), and part
2 is a second pass `common::count_all_squares(&Grid) -> u64` next to it. The
binary now prints part 2's number.

### Approach

Work from the *diagonals* instead of the sides. Every square is determined by one
of its diagonals, and conversely: given two distinct lattice points `A` and `C`
taken as opposite corners, the remaining two corners are forced — they are the
midpoint plus and minus the diagonal vector rotated by 90° and halved. With
`A = (ar, ac)`, `C = (cr, cc)` in (row, column) and `dr = cr - ar`, `dc = cc - ac`,
the rotation of `(dr, dc)` by 90° is `(-dc, dr)`, so

    B = ((ar + cr - dc) / 2, (ac + cc + dr) / 2)
    D = ((ar + cr + dc) / 2, (ac + cc - dr) / 2)

and `A, B, C, D` are a square's corners exactly when `B` and `D` are lattice
points that both hold trees.

Two facts make this an exhaustive, non-overlapping enumeration:

- *Completeness.* A lattice square with side vector `(a, b)` (rows, cols) has
  diagonal vector `(a + b, b - a)`, whose components have the same parity, and
  the numerator parity of `B` and `D` is exactly `dr - dc (mod 2)`. So both
  numerators are even for every real diagonal — the test `dr != dc (mod 2) ⇒
  skip` throws away only pairs that cannot be a diagonal (a lattice square can
  never have them as opposite corners), never a genuine square. Grid-aligned
  squares are the `b = 0` case and fall out of the same code.
- *Exactly two hits per square.* A square's 6 unordered corner pairs are its 4
  sides and its 2 diagonals; run on a side pair, the formula produces the two
  points that would make *that pair* a diagonal, which are the corners of a
  different square (`A, C` would then be opposite, not adjacent) — such a
  quadruple is counted when its own diagonal pairs are examined, not here.
  Hence each square is counted once per diagonal, i.e. twice, and the total is
  divided by 2.

So: collect the tree positions, loop over the `N(N-1)/2` unordered pairs, test
`B` and `D` for membership, halve.

### Input

Unchanged: `common::parse` on the 141 x 141 `input.txt`.

### Data structures

- `Grid` as in part 1, read-only; trees are collected with `Grid::is_tree`.
- `trees: Vec<(u32, u32)>` — the `N` tree coordinates, row-major, so `i < j`
  enumerates unordered pairs once.
- `bits: Vec<u64>` — the whole map as one flat row-major bitset, row `r` starting
  at word `r * words` where `words = ceil(width / 64)`; membership is one load,
  shift and test with no pointer chasing. 141 x 141 needs 423 words = 3.4 KiB,
  so the lookups stay in L1 and are cheaper than hashing the coordinates.

### Algorithm and cost

1. Parse, then sweep the grid once to fill `bits` and `trees` (`O(h * w)`).
2. `for i in 0..N`, `for j in i+1..N`: `A = trees[i]`, `C = trees[j]`; skip unless
   `dr` and `dc` have the same parity; compute `B` and `D` as above; if both lie
   inside the map and both bits are set, add 1.
3. Print `total / 2` (each square seen from its two diagonals).

Cost: `N = 1560` trees in the real map → `1,215,960` pairs, each doing one parity
check and at most two bit tests: a few million instructions, i.e. milliseconds
end to end, dominated by process start-up. Memory: `O(N + h * w / 64)`.
The complexity is `O(N²)` in the number of trees instead of part 1's
`O(min(h,w) · h · w / 64)` in the grid, which is the right trade here: the map is
sparse (7.8% trees). A dense `141 x 141` map would be `2.0 · 10⁸` pairs — still
runnable in a second or so, and the answer bound below shows no overflow risk.

Upper bound on the answer: a shape is a side vector `(a, b)`, `a >= 1`, `b >= 0`,
`a + b < min(h, w)`, and its bounding box has side `a + b`, so a full map holds
`sum_{s=1}^{min(h,w)-1} s · (h-s)(w-s)` squares = `32,936,190` for a full
`141 x 141` map (the number of lattice squares in an `n x n` point grid,
`n = 141`; it reproduces the puzzle's [puzzle example removed] for `n = 7`); `u64` is ample, `u32`
would be too.

### Edge cases (part 2)

- Rotated squares whose corners stick out of the map: `B`/`D` can be negative or
  past the last row/column; bounds are tested before the bit is read, and the
  halves are exact because of the parity test, so integer division never rounds
  a wrong candidate into the map.
- Pairs of trees that are a *side*, not a diagonal, contribute 0 (their computed
  partners are not trees, or fall outside); pairs whose deltas differ in parity
  contribute 0 without any lookup.
- Fewer than 3 trees, a 1-row or 1-column map, an empty map: 0.
- Two trees can be the diagonal of a square only if the other diagonal is
  non-degenerate, which it is for distinct points, so no degenerate
  "zero-area square" can be counted; `B == A` would need `dr = dc = 0`.
- Grid-aligned squares still count (part 1's [answer] is a subset of part 2's answer,
  which the tests check as an inequality).
- A tree shared by many squares is counted once per square, as before.

### Tests (part 2)

All in `common/tests/rotated_squares.rs`, each via
`check(input, expected)` = `count_all_squares(&parse(input))`, i.e. through the
same function the binary calls on the real map (`count_all_squares` takes the
`Grid`, so any size map runs through it).

Examples that contain one square:

[puzzle example removed]

Examples that contain 6 squares (four small, a medium and a large):

[puzzle example removed]

Other worked examples:

- `[puzzle example removed]` -> 5 (part 1 counted 1 of these)
- 7 x 7 all trees -> [puzzle example removed]

Structural and cross-check cases:

- `""` -> 0, `#` -> 0, `####` -> 0.
- `##\n##` -> 1: the one unit square; no rotated square fits a 2 x 2 map.
- `#.#\n...\n#.#` -> 1 and `[puzzle example removed]` -> 6 (only the shapes `(1,0)`,
  `(2,0)` and `(1,1)` fit a 3 x 3 point grid, giving 4 + 1 + 1 squares),
  pinning down which shapes exist on a small map.
- `part2_extends_part1`: on the random maps below, `count_all_squares >=
  count_squares` (every grid-aligned square is the `b = 0` case).
- `rotated_matches_shape_enumeration`: ~50 random maps (sizes up to 14 x 16,
  densities 10-70%) plus ~10 near-full maps, each checked against an independent
  shape enumeration written in the test file: for every `(a, b)` with `a >= 1`,
  `b >= 0`, `s = a + b < min(h, w)` and every bounding-box top-left
  `(r0, c0)`, test the corners `(r0+b, c0)`, `(r0+a+b, c0+b)`, `(r0, c0+a)`,
  `(r0+a, c0+a+b)`. That family lists each lattice-square shape exactly once,
  and shares no code with the pair enumeration.

`common/tests/real_input.rs` additionally checks, on the real 141 x 141 map, that
the pair enumeration equals the shape enumeration and that the answer is the one
recorded below.

### Self-test (part 2)

What ran (all `cargo --offline`, pinned toolchain 1.100.0, still no dependencies:
none of the vendored crates were needed, the pair enumeration needs only a `Vec`
bitset):

1. `cargo test --offline`, red first: with the part 2 tests written but
   `count_all_squares` absent the suite failed to build
   (`E0432: no count_all_squares in the root`). After implementing:
   **36 passed / 0 failed** — `tests/rotated_squares.rs` 17, `tests/squares.rs`
   18 (part 1, untouched and still green), `tests/real_input.rs` 1 — the real
   input test in 0.83 s, which is the shape-enumeration cross-check running over
   the whole 141 x 141 map, everything else in 0.00 s. `cargo build --offline
   --all-targets` is warning-free.
2. `cargo run --release` from `/work/day03` (and from `/work`; both hold a copy
   of `input.txt` identical to `/puzzle/input.txt`, md5
   `24f994d8bd0824e1f7b3750ba71d6be4`) prints exactly one line,

       [answer]

   `od -c` confirms the output is `1 9 8 0 \n` and nothing else. 20 consecutive
   runs in 0.145 s wall, about 7 ms per run including process start-up, parsing
   and the 1.2 M pair tests.
3. Cross-validation of the real answer: the library's pair enumeration and the
   independent shape enumeration both give [answer] on the real map (asserted in
   `real_input.rs`), and part 1's [answer] grid-aligned squares are inside that set.
   The formula's shape count also reproduces the puzzle's own totals for all
   eight part 2 examples, including [puzzle example removed] for the full 7 x 7 map.

Answer for part 2: **[answer]**.

Departures from the plan, and why:

- None of substance. The implementation is the pair enumeration as written above;
  `has_tree` takes `i64` coordinates so the bounds test happens before the bit
  read, which is what the plan's edge-case entry asked for.
- `count_all_squares` allocates its flat bitset and tree list per call rather
  than reusing the grid's per-row `RowBits`: 141 small allocations, amortised to
  nothing against 1.2 M pair tests, and it keeps part 1's `RowBits` interface
  unchanged. A flat bitset was chosen over `rustc_hash::FxHashSet<(u32, u32)>`
  because the whole map fits in 3.4 KiB of L1, so the shift-and-test beats a
  hash of the coordinates.
- Tests added beyond the plan's list: `full_three_by_three_has_six_shapes`,
  `part_two_extends_part_one`, `dense_maps_match_shape_enumeration` (which
  includes the all-trees maps for `n = 2..7`, where every shape occurs at every
  position and the counts must match the closed form `sum_s s (n - s)^2`).
