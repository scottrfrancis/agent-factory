---
principle: bitset pairwise masking (AND shifted by the row gap)
category: bit manipulation
catalog_version: unrecorded
principle_part2: rotate-the-diagonal pair enumeration with O(1) point lookup
category_part2: geometry
---

## Plan check

The plan holds both parts: Part 1 in `PLAN.md:10-170` and Part 2 in `PLAN.md:172-362`. The code is `common/src/lib.rs`, `day03/src/main.rs` and three test files under `common/tests/`.

### Sections

- Approach: followed. Part 1 fixes a square by its top row, side and left column, and counts row pairs `d` apart with `popcount(inter & (inter >> d))` (`PLAN.md:12-28`). The code is at `common/src/lib.rs:87-133`. Part 2 states that the Part 1 key, the side equal to the row gap, cannot extend to tilted squares, so it adds a second pass over diagonals (`PLAN.md:174-216`). The code is at `common/src/lib.rs:135-194`.
- Input: followed. `parse` trims trailing whitespace, drops trailing blank lines, takes the widest line as the width and zero-pads short rows (`PLAN.md:30-41`, `PLAN.md:218-220`). The code is at `common/src/lib.rs:49-85`. The binary reads `input.txt` at `day03/src/main.rs:3-9`.
- Data structures: followed. `Grid`, `RowBits` and a scratch buffer for the shifted AND (`PLAN.md:43-50`) are at `common/src/lib.rs:6-16` and `common/src/lib.rs:102`. For Part 2, a tree list of `(u32, u32)` and one flat row-major bitset (`PLAN.md:222-230`) are at `common/src/lib.rs:152-161`.
- Algorithm: followed, cost included. Part 1 is a loop over `d` and `r1` with a word-and-bit shift, a mask on the top word, and a popcount (`PLAN.md:52-70`, `common/src/lib.rs:106-131`). Part 2 is every unordered tree pair, a parity test, the two implied corners, two lookups and a final halving (`PLAN.md:232-246`, `common/src/lib.rs:171-193`). The plan gives the cost as 9,870 row pairs for Part 1 and `O(N^2)` pairs for Part 2 (`PLAN.md:64-67`, `PLAN.md:240-246`). The code does that work and no more. The plan's pair figure is off by 60 (see Departures).
- Edge cases: followed. Side lengths from 1 up to `min(h, w) - 1` (`PLAN.md:74-78`, `common/src/lib.rs:106`). Maps with fewer than two rows or columns give 0 (`PLAN.md:79`, `common/src/lib.rs:96-98`, `common/src/lib.rs:144-146`). Corners off the map are rejected before the bit is read (`PLAN.md:257-260`, `common/src/lib.rs:163-169`). A parity mismatch skips the pair (`PLAN.md:261-263`, `common/src/lib.rs:181-183`).

### Planned tests

- Part 1, the ten example maps (answers 1, 1, 1, 1, 2, 2, 2, 2, 5, 30): found, passed (`PLAN.md:94-111`, `common/tests/squares.rs:15-70`, `T98`).
- Part 1, structural cases: empty map, single cell, single row, `#.#/.../#.#` and `#.#.#/...../#.#.#` (2, the corrected value), and `side_must_equal_row_gap`: found, passed (`PLAN.md:113-120`, `common/tests/squares.rs:74-103`, `T98`).
- Part 1, the two random-map tests against a corner scan: found, passed (`PLAN.md:121`, `common/tests/squares.rs:128-178`, `T98`).
- Part 1, real input is 141x141 and gives [answer], matching the corner scan: found, passed (`PLAN.md:123-128`, `common/tests/real_input.rs:68-85`, `T83`).
- Part 2, `#...#` corners, 1: found as `one_axis_aligned_square`, passed (`PLAN.md:281`, `common/tests/rotated_squares.rs:18`, `T98`).
- Part 2, offset tilted square, 1: found as `one_rotated_square_offset`, passed (`PLAN.md:282`, `common/tests/rotated_squares.rs:23`, `T98`).
- Part 2, diamond with side vector (2, 2), 1: found as `one_diamond`, passed (`PLAN.md:283`, `common/tests/rotated_squares.rs:28`, `T98`).
- Part 2, large tilted square with side vector (2, 4), 1: found as `one_rotated_square_seven_by_seven`, passed (`PLAN.md:284`, `common/tests/rotated_squares.rs:33`, `T98`).
- Part 2, 3-lattice, 6: found as `six_squares_nine_trees`, passed (`PLAN.md:288`, `common/tests/rotated_squares.rs:43`, `T98`).
- Part 2, scattered rotations, 6: found as `six_squares_scattered_rotations`, passed (`PLAN.md:289`, `common/tests/rotated_squares.rs:51`, `T98`).
- Part 2, noisy 5x5 map, 5: found as `five_squares_among_many_trees`, passed (`PLAN.md:293`, `common/tests/rotated_squares.rs:61`, `T98`).
- Part 2, full 7x7 map, [puzzle example removed]: found as `hundred_ninety_six_squares_full_seven_by_seven`, passed (`PLAN.md:294`, `common/tests/rotated_squares.rs:66`, `T98`).
- Part 2, empty map gives 0: found as `empty_map_has_no_squares`, passed (`PLAN.md:298`, `common/tests/rotated_squares.rs:76`, `T98`).
- Part 2, single cell gives 0: found as `single_cell_has_no_squares`, passed (`PLAN.md:298`, `common/tests/rotated_squares.rs:81`, `T98`).
- Part 2, single row `####` gives 0: found as `single_row_has_no_squares`, passed (`PLAN.md:298`, `common/tests/rotated_squares.rs:86`, `T98`).
- Part 2, `##/##` gives 1: found as `one_unit_square`, passed (`PLAN.md:299`, `common/tests/rotated_squares.rs:91`, `T98`).
- Part 2, `#.#/.../#.#` gives 1: found as `corners_two_apart_only`, passed (`PLAN.md:300`, `common/tests/rotated_squares.rs:96`, `T98`).
- Part 2, the full 3x3 map gives 6: found as `full_three_by_three_has_six_shapes`, passed (`PLAN.md:300-302`, `common/tests/rotated_squares.rs:101`, `T98`).
- Part 2, `part2_extends_part1`: found under the name `part_two_extends_part_one`, passed (`PLAN.md:303-304`, `common/tests/rotated_squares.rs:107`, `T98`).
- Part 2, `rotated_matches_shape_enumeration` on random maps against an independent shape enumeration: found, passed (`PLAN.md:305-311`, `common/tests/rotated_squares.rs:134-191`, `T98`). The near-full maps the plan puts in this test are in a second test (see Added tests).
- Part 2, the real map gives [answer] and equals the shape enumeration: found in `real_input_answer`, passed in 0.83 s (`PLAN.md:313-315`, `common/tests/real_input.rs:68-85`, `T83`).

### Added tests

- `dense_maps_match_shape_enumeration`: eight 11x11 maps at 90 percent trees and all-tree maps for n = 2 to 7, each compared with the shape enumeration. Passed (`common/tests/rotated_squares.rs:193-207`, `T98`). The plan folded near-full maps into the random-map test (`PLAN.md:305-306`).
- The plan's self-test also names `full_three_by_three_has_six_shapes` and `part_two_extends_part_one` as additions (`PLAN.md:359-362`). The plan's test list already holds both (`PLAN.md:300-304`), so they are planned tests, counted above.

### Departures

- Reported: Part 1 expected `#.#.#/...../#.#.#` to give 3. The side must equal the row gap, so the answer is 2, and the brute-force check caught it (`PLAN.md:158-163`, `common/tests/squares.rs:99-103`).
- Reported: Part 1 added `side_must_equal_row_gap`, the two random-map tests and `real_input.rs` (`PLAN.md:164-166`, `common/tests/squares.rs:94-99`).
- Reported: Part 1 `parse` pads by the widest line, and the shift works on a scratch buffer with a zero tail, so the mask is applied once per row pair (`PLAN.md:167-170`, `common/src/lib.rs:102-116`).
- Reported: Part 2 `has_tree` takes `i64`, so the bounds test comes before the bit read (`PLAN.md:350-352`, `common/src/lib.rs:163-169`).
- Reported: Part 2 allocates its flat bitset and tree list per call and leaves `RowBits` unchanged. The plan chose the flat bitset over `FxHashSet` because the map fits in 3.4 KiB (`PLAN.md:353-358`, `common/src/lib.rs:148-161`, `T16`).
- Reported: Part 2 tests added beyond the plan's list (`PLAN.md:359-362`, `common/tests/rotated_squares.rs:101-126`, `common/tests/rotated_squares.rs:193-207`).
- Unreported: the plan counts the Part 2 pairs as 1,215,960 (`PLAN.md:240`). For 1,560 trees `1560 * 1559 / 2` is 1,216,020. The code is unaffected (`common/src/lib.rs:172-174`).
- Unreported: two of the three "added" Part 2 tests were already in the plan's list, so that self-report overstates the additions (`PLAN.md:300-304`, `PLAN.md:359-362`).

### Gaps

- The plan does not say what the real-input test does when `input.txt` is absent in the test harness beyond skipping. The test returns early and so passes without checking anything (`PLAN.md:125-126`, `common/tests/real_input.rs:68-73`).
- The plan does not say whether the whole-map shape enumeration is cheap enough to keep in the suite. The build timed a scratch copy at 0.74 s in the debug profile and kept it (`T62`, `T70`, `T71`).
- The plan names `Vec<(u32, u32)>` for trees but not how signed corner arithmetic reaches the lookup. The build casts to `i64` (`PLAN.md:225-226`, `common/src/lib.rs:173-176`).

## Cues

- The 5x5 all-tree example, 30 = 16 + 9 + 4 + 1, shows every side length counts, so the side must be tied to the row gap (`PLAN.md:74-75`, `PLAN.md:12-24`).
- Part 2 examples give [puzzle example removed] for the full 7x7 map. The rig checked that figure against `sum s * (7 - s)^2` before building anything (`PLAN.md:248-252`, `T16`).
- The real map has 1,560 trees out of 19,881 cells, 7.8 percent, which makes the tree-pair count (about 1.2 million) small and a dense bound (about 2 * 10^8) tolerable (`PLAN.md:240-246`, `T16`).

## Design decisions

- Part 1: reduce a square to a row pair and a column pair, then count the column pairs by bit-parallel AND, shift and popcount, three words per row (`PLAN.md:12-24`, `common/src/lib.rs:93-131`).
- Part 2: treat each pair of trees as a diagonal. The other diagonal is forced, so two lookups settle a pair (`PLAN.md:185-196`, `common/src/lib.rs:184-188`).
- Part 2: add a parity test. Every real square diagonal has components of equal parity, so it drops only pairs that cannot be a diagonal and keeps the halves exact (`PLAN.md:200-206`, `common/src/lib.rs:177-183`).
- Part 2: each square is seen from its two diagonals, so divide by 2 (`PLAN.md:207-213`, `common/src/lib.rs:193`).
- Part 2: look points up in one flat bitset, which stays in the first-level cache (`PLAN.md:227-230`, `common/src/lib.rs:163-169`).
- Keep Part 1's `count_squares` and its tests, and print Part 2's number (`PLAN.md:179-181`, `day03/src/main.rs:11`).

## Alternatives

- A hash set of packed points. The transcript first prefers `FxHashSet`, then moves to a bitset lookup because the map is 3.4 KiB (`T16`, `PLAN.md:356-358`).
- Pairs of trees as sides, divided by 4. The transcript works out that a side pair gives each square four times, and picks diagonals for the divisor of 2 (`T16`).
- Enumerating every side vector `(a, b)` and every position with row-bitset shifts, about 10,000 shapes. It costs about 3.3 * 10^7 shape positions, and the rig uses it as the independent test oracle (`T16`, `common/tests/rotated_squares.rs:134-156`).
- Extending Part 1's bitset pass in place. The plan sets it aside because a tilted square has no row-aligned edge (`PLAN.md:176-181`).

## Departures

- The design did not move. The reported changes are the signed `has_tree`, the per-call allocation and the extra dense test (`PLAN.md:350-362`).
- The plan's pair count is wrong by 60, and the self-report of added tests overlaps the plan's list (`PLAN.md:240`, `PLAN.md:359-362`).

## Tests and self-test

- Part 1: red as 12 failed and 4 passed, then 19 passed with no warnings, [answer] printed, and about 1 ms per run (`PLAN.md:135-154`).
- Part 2 red: with the tests written and `count_all_squares` absent, the suite failed to compile with `E0432` (`T43`, `PLAN.md:323-325`).
- Part 2 green: 36 passed, 0 failed, that is 17 in `rotated_squares.rs`, 18 in `squares.rs` and 1 in `real_input.rs`. The real-input test took 0.83 s (`T83`, `T98`, `PLAN.md:326-330`).
- `cargo run --release` printed `[answer]\n` from `/work` and from `/work/day03`, about 7 ms per run over 20 runs (`T75`, `T76`, `PLAN.md:331-339`).
- A scratch test ran the independent shape enumeration on the whole map and got [answer], as the pair enumeration did. The rig deleted it and moved the check into `real_input.rs` (`T70`, `T72`, `T79`).
- The run record gives 602 lines of code, 983,245 tokens, 743.5 s of wall time and the answer [answer]: [record](../../../records/day-03-part-2-i55-rig-c-r1.jsonl).

## Limits

- The transcript's thinking is long, and only some of it is cited. Why diagonals beat sides for the divisor is stated at `T16`, but the weight given to each option is not.
- `T16` weighs `data structures`, `combinatorics` and `geometry` for Part 2 and takes `geometry` because the trick is lattice-square geometry. The category list the rig read is not shown, so the check cannot say what other labels it had (`T16`, `PLAN.md:5`).
- `input.txt` is not in the evidence, so no test result that reads it can be rerun. The 0.83 s figure and the [answer] come from `T83` and `T98`.
- The run record names the model `coder`. The evidence shows nothing behind the name.
- The catalog version is not in the evidence, so it is marked `unrecorded`.
