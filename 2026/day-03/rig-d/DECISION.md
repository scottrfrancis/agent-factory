---
principle: row-pair bitset shift-and-popcount
category: bit manipulation
catalog_version: unrecorded
principle_part2: side-vector enumeration with 4-fold symmetry division
category_part2: geometry
---

## Plan check

The plan holds both parts: Part 1 in `PLAN.md:8-214` with its self-test at `PLAN.md:366-394`, and Part 2 in `PLAN.md:216-364` with its self-test at `PLAN.md:396-443`. The code is `common/src/lib.rs`, `day03/src/main.rs` and two test files under `common/tests/`.

### Sections

- Approach: followed. Part 1 groups the count by pairs of rows and counts column pairs `d` apart with `popcount(I & (I >> d))` (`PLAN.md:12-27`). The code is at `common/src/lib.rs:84-124`. Part 2 takes each tree pair as one side, completes it with either perpendicular, and divides the hits by 4 (`PLAN.md:231-255`). The code is at `common/src/lib.rs:126-151`.
- Input: followed. `parse_grid` ignores blank lines and trailing whitespace and pads short rows with ground (`PLAN.md:31-48`). The code is at `common/src/lib.rs:62-82`, and the binary reads `input.txt` at `day03/src/main.rs:2-9`.
- Data structures: followed. One `Vec<u64>` bitset per row and nothing else for Part 1 (`PLAN.md:50-56`) is at `common/src/lib.rs:6-13`. For Part 2, `tree_at` with signed bounds and a row-major `points` list (`PLAN.md:273-279`) are at `common/src/lib.rs:37-59`.
- Algorithm: followed, cost included. Part 1 is the row-pair loop with a word shift and a bit shift (`PLAN.md:58-86`, `common/src/lib.rs:95-122`). Part 2 is the unordered pair loop with two rotation tests and `hits / 4` (`PLAN.md:259-271`, `common/src/lib.rs:138-150`). The plan's cost is 9,870 row pairs times three words for Part 1, and `O(n^2)` pairs with at most four bit tests per pair for Part 2 (`PLAN.md:84-86`, `PLAN.md:281-285`). The code matches that shape. The plan's pair figure is off by 300, and Part 1's loop has one skip the plan does not show (see Departures).
- Edge cases: followed. Side 0 never arises, `d >= w` is skipped, and small or empty maps give 0 (`PLAN.md:90-100`, `common/src/lib.rs:98-100`). Part 2 candidates off the map are ground, and both rotations are tested so axis-aligned squares stay inside the count (`PLAN.md:292-304`, `common/src/lib.rs:37-43`, `common/src/lib.rs:142-147`).

### Planned tests

- Part 1, tests 1 to 10, the ten example maps: found, passed (`PLAN.md:109-199`, `common/tests/day03.rs:8-56`, `T66`).
- Part 1, test 11 `empty_and_degenerate`: found, passed (`PLAN.md:200-201`, `common/tests/day03.rs:58`, `T66`).
- Part 1, test 12 `rectangular_grid`: found, passed (`PLAN.md:202-203`, `common/tests/day03.rs:66`, `T66`).
- Part 1, test 13 `no_trailing_newline_and_blank_lines`: found, passed (`PLAN.md:204-205`, `common/tests/day03.rs:71`, `T66`).
- Part 1, test 14 `real_input_shape`: found, passed (`PLAN.md:206-207`, `common/tests/day03.rs:77`, `T66`).
- Part 1, test 15 `matches_brute_force_on_random_maps`: found, passed (`PLAN.md:208-212`, `common/tests/day03.rs:109`, `T66`).
- Part 1, test 16 `real_input_matches_brute_force`: found, passed (`PLAN.md:213-214`, `common/tests/day03.rs:136`, `T66`).
- Part 2, test 1 `p2_axis_aligned_still_counts`, 1: found, passed (`PLAN.md:311`, `common/tests/day03_part2.rs:10`, `T76`).
- Part 2, test 2 `p2_rotated_1x3`, 1: found, passed (`PLAN.md:312-313`, `common/tests/day03_part2.rs:15`, `T76`).
- Part 2, test 3 `p2_diamond`, 1: found, passed (`PLAN.md:314`, `common/tests/day03_part2.rs:21`, `T76`).
- Part 2, test 4 `p2_large_rotated`, 1: found, passed (`PLAN.md:315-316`, `common/tests/day03_part2.rs:27`, `T76`).
- Part 2, test 5 `p2_lattice_spacing_three`, 6: found, passed (`PLAN.md:317-319`, `common/tests/day03_part2.rs:36`, `T76`).
- Part 2, test 6 `p2_rotated_mix`, 6: found, passed (`PLAN.md:320-321`, `common/tests/day03_part2.rs:45`, `T76`).
- Part 2, test 7 `p2_dense_5x5`, 5: found, passed (`PLAN.md:322`, `common/tests/day03_part2.rs:51`, `T76`).
- Part 2, test 8 `p2_full_7x7`, [puzzle example removed]: found, passed (`PLAN.md:323`, `common/tests/day03_part2.rs:58`, `T76`).
- Part 2, test 9 `p2_degenerate`, empty, single row, single column, all ground, a right angle, a 4x5 rectangle and a rhombus all 0: found, passed (`PLAN.md:324-328`, `common/tests/day03_part2.rs:64-77`, `T76`).
- Part 2, test 10 `p2_small_maps_exact_values`, the 3-lattice 6 and the 5x5 block 50: found, passed (`PLAN.md:329-335`, `common/tests/day03_part2.rs:79-86`, `T76`).
- Part 2, test 11 `p2_matches_subset_brute_force_on_random_maps`: found, passed (`PLAN.md:336-341`, `common/tests/day03_part2.rs:199-212`, `T76`).
- Part 2, test 12 `p2_matches_canonical_corner_on_random_maps`: found, passed (`PLAN.md:342-351`, `common/tests/day03_part2.rs:215-227`, `T76`).
- Part 2, test 13 `p2_real_input_matches_canonical_corner`: found, passed (`PLAN.md:352-353`, `common/tests/day03_part2.rs:229-234`, `T76`).
- Part 2, test 14 `p2_matches_diagonal_oracle_on_random_maps`: found, passed (`PLAN.md:354-361`, `common/tests/day03_part2.rs:266-280`, `T76`).
- Part 2, test 14 `p2_real_input_matches_diagonal_oracle`: found, passed (`PLAN.md:354-361`, `common/tests/day03_part2.rs:282-285`, `T76`).
- Part 2, test 15 `p2_part1_answer_unchanged`, Part 1 still [answer] and Part 2 above it: found, passed (`PLAN.md:362-364`, `common/tests/day03_part2.rs:288-296`, `T76`).

### Added tests

- None against the final plan: the suite has 32 tests, Part 1's 16 and Part 2's 16, and the plan lists all of them (`PLAN.md:404-407`, `T76`). Three of the Part 2 tests, the two diagonal-oracle tests and the Part 1 pin, were put into the plan after the code existed (see Departures).

### Departures

- Reported: Part 1 added two extra tests for multi-word rows, the random-map oracle and the same oracle on the real input (`PLAN.md:387-389`, `common/tests/day03.rs:109-136`).
- Reported: Part 1 added `Grid::tree` and `Grid::tree_count`, which the solver does not use (`PLAN.md:390-392`, `common/src/lib.rs:22-32`).
- Reported: `Grid::words()` keeps a minimum of one word (`PLAN.md:393-394`, `common/src/lib.rs:17-19`).
- Reported: `input.txt` had gone missing between the parts, and the rig restored it into `/work` and `day03/` (`PLAN.md:426-429`, `T20`).
- Reported: the plan sketched two cross-checks and the build wrote three, adding the diagonal solver because its arithmetic is shared with neither side enumeration (`PLAN.md:430-434`, `common/tests/day03_part2.rs:241-285`, `T70`, `T71`).
- Reported: the canonical-corner oracle runs on maps up to 34x32 and not 70x70, to keep the debug profile fast (`PLAN.md:435-439`, `common/tests/day03_part2.rs:215-227`).
- Reported: `tree_at` and `points` are `pub` for the test oracles, and clippy was not installed (`PLAN.md:440-443`, `common/src/lib.rs:37-46`, `T79`).
- Unreported: the plan gives `C(1560, 2)` as 1,215,720 and the hit bound as `4 * C(n, 2)`, about 2.4 million (`PLAN.md:281`, `PLAN.md:303-304`). `1560 * 1559 / 2` is 1,216,020, and with two rotations per pair the hits cannot exceed about 2.4 million. The bound's formula and its figure disagree. The code is unaffected (`common/src/lib.rs:138-150`).
- Unreported: Part 1's inner loop skips a word whose `I` bits are all zero, which the plan's pseudocode does not show (`PLAN.md:69-73`, `common/src/lib.rs:111-114`).
- Unreported: `p2_part1_answer_unchanged` was conceived while the build was running, after the first green, and the self-test's departure list does not mention it (`T70`, `T77`, `PLAN.md:424-443`, `common/tests/day03_part2.rs:288-296`).

### Gaps

- The plan does not say how the tests find the real map. Three tests use `include_str!("../../input.txt")`, which fails to compile if the file is missing (`common/tests/day03_part2.rs:230`, `common/tests/day03_part2.rs:283`, `common/tests/day03_part2.rs:289`, `T20`).
- The plan does not say how large the random oracle maps may be. The build shrank them for debug-profile time (`PLAN.md:435-439`).
- The plan does not say how to time the count apart from process start-up. The build timed 500 runs, about 9 ms each (`PLAN.md:411-414`, `T78`).

## Cues

- The 5x5 all-tree map counts 30, so every side length counts, and the 7x7 map counts [puzzle example removed], so tilted squares count in Part 2 (`PLAN.md:329-335`, `PLAN.md:323`).
- A tilted square has corners in three or four rows, so the row-pair bitset cannot see it (`PLAN.md:224-229`, `T16`).
- The real map has 1,560 trees, so tree pairs number about 1.2 million (`PLAN.md:277-285`).

## Design decisions

- Part 1: group by row pair, because the square's side is then forced to the row gap, and count the column pairs with AND, shift and popcount (`PLAN.md:14-27`, `common/src/lib.rs:84-124`).
- Part 2: a square is determined by one side. Test both perpendiculars of every tree pair and divide the hits by 4, because each square has four sides and lies on one side of each (`PLAN.md:231-253`, `common/src/lib.rs:128-150`).
- Part 2: keep the Part 1 row bitsets as the point store and add a signed `tree_at`, so no hash set and no second copy of the map exists (`PLAN.md:273-279`, `common/src/lib.rs:37-43`).
- Keep Part 1's `count_squares` as it was and add `count_all_squares` beside it (`PLAN.md:228-229`, `common/src/lib.rs:91`, `common/src/lib.rs:135`).
- Guard the answer with three independent solvers: a 4-subset check on small maps, a canonical-corner count that needs no division, and a diagonal count (`PLAN.md:254-255`, `PLAN.md:336-361`, `common/tests/day03_part2.rs:95-127`, `common/tests/day03_part2.rs:241-264`).

## Alternatives

- Pairs as diagonals, divided by 2. The transcript sets them aside as "not better" and uses them later as the third oracle (`T16`, `PLAN.md:354-361`).
- A canonical corner, counted once with no division. The transcript sets it aside as the primary because enumerating all vectors from each tree costs about 31 million iterations. It is kept as an oracle (`T16`, `T22`, `PLAN.md:342-351`).
- A hash set for membership. The transcript chooses the existing bitsets so no second structure is built (`T16`, `T22`, `PLAN.md:273-279`).
- Extending the row-pair bitset to tilted squares. The plan sets it aside because the corners sit in three or four rows (`PLAN.md:224-229`, `T16`).

## Departures

- The design did not move. All reported departures are additions or size changes (`PLAN.md:424-443`).
- The plan's pair arithmetic is wrong, one skip in Part 1 is not shown in the pseudocode, and one test was added without being reported (`PLAN.md:281`, `common/src/lib.rs:112-114`, `T77`).

## Tests and self-test

- Part 1: red as a compile failure, then 16 passed, and `[answer]` printed (`PLAN.md:370-383`).
- Part 2 red: the new test file failed to compile with six errors, among them `E0432` for `count_all_squares` and `E0599` for `tree_at` and `points` (`PLAN.md:398-402`, `T44`, `T45`).
- Part 2 green: 29 tests after the first oracle, then 32 passed with the diagonal oracle and the pin, 16 in 0.06 s and 16 in 1.17 s (`T66`, `T67`, `T76`, `PLAN.md:404-407`).
- `cargo run --release` printed `[answer]\n`. One run took 14 ms, and 500 runs took 4.7 s, about 9 ms each (`T69`, `T79`, `PLAN.md:408-414`).
- The canonical-corner and diagonal solvers both give [answer] on the real map, and Part 1 stays [answer] (`PLAN.md:415-420`).
- The run record gives 545 lines of code, 812.6 s of wall time, and the answer [answer]. Its token field is 0, shown as not recorded: [record](../../../records/day-03-part-2-i55-rig-d-r1.jsonl).

## Limits

- The token total is 0 in the run record, and the record's separate input, output and cached fields are not reconciled with it, so no token figure is claimed.
- `input.txt` is not in the evidence, so the tests that include it cannot be rerun. The 1.17 s and the [answer] come from `T76` and `T69`.
- The transcript holds the reason for dropping the canonical corner as the primary only as a rough count of iterations (`T16`). The thinking was not shown in full.
- The run record names the model `coder`. The evidence shows nothing behind the name.
- The catalog version is not in the evidence, so it is marked `unrecorded`.
