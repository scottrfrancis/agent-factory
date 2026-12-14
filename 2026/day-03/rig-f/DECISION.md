---
principle: pair enumeration with set membership
category: data structures
catalog_version: unrecorded
principle_part2: pair enumeration with 90-degree rotation
category_part2: geometry
---

## Plan check

The plan holds both parts: Part 1 in `PLAN.md:8-133` and Part 2 in `PLAN.md:137-284`, each with its own self-test. The code is `common/src/lib.rs`, `day03/src/main.rs` and one test file, `common/tests/squares.rs`.

### Sections

- Approach: followed. Part 1 takes two trees on a row as the top corners and asks a hash set for the two bottom corners (`PLAN.md:12-21`). The code is at `common/src/lib.rs:44-59`. Part 2 takes every ordered pair of trees as a directed edge, rotates it a quarter turn, asks the set for the other two corners, and divides the raw count by 4 (`PLAN.md:143-167`). The code is at `common/src/lib.rs:67-86`.
- Input: followed. Lines are trimmed of trailing whitespace, blank lines dropped, and the width is the longest row (`PLAN.md:25-31`, `PLAN.md:171-173`). The code is at `common/src/lib.rs:13-42`, and the binary reads `input.txt` at `day03/src/main.rs:2`.
- Data structures: followed. `Grid` holds height, width, `row_trees` and a `HashSet<(usize, usize)>` (`PLAN.md:35-45`) at `common/src/lib.rs:4-10`. Part 2 adds a row-major `trees` vector filled in the same parse pass (`PLAN.md:177-180`, `common/src/lib.rs:15`, `common/src/lib.rs:28`).
- Algorithm: followed, cost included. Part 1 is pairs within each row and two lookups (`PLAN.md:49-63`, `common/src/lib.rs:46-57`). Part 2 is two nested loops over `trees`, `r = (dc, -dr)`, a sign check, two lookups, an assertion and `raw / 4` (`PLAN.md:184-194`, `common/src/lib.rs:69-85`). The plan's cost for Part 2 is 2,432,040 ordered pairs and about 4.9 million lookups (`PLAN.md:[puzzle example removed]-200`). That count equals `1560 * 1559`, and the code does that work.
- Edge cases: followed. The pair with `P = Q` is skipped (`PLAN.md:213-214`, `common/src/lib.rs:71-73`). Corners with a negative coordinate are rejected before the lookup (`PLAN.md:215-216`, `common/src/lib.rs:144-146`). The raw count must divide by 4, and the code asserts it (`PLAN.md:219-220`, `common/src/lib.rs:84`). Part 1's bottom row outside the map is rejected by the set (`PLAN.md:73-74`, `common/src/lib.rs:50-51`).

### Planned tests

- Part 1, the ten example maps, 1, 1, 1, 1, 2, 2, 2, 2, 5, 30: found, passed (`PLAN.md:89-98`, `common/tests/squares.rs:16-85`, `T78`).
- Part 1, empty input, single `#`, one row and one column give 0: found as three tests, passed (`PLAN.md:102`, `common/tests/squares.rs:88-102`, `T78`).
- Part 1, 2x2 gives 1 and 2x4 gives 3: found, passed (`PLAN.md:103`, `common/tests/squares.rs:105-117`, `T78`).
- Part 1, 3x4 gives 8: found, passed (`PLAN.md:104`, `common/tests/squares.rs:119-123`, `T78`).
- Part 1, 500 random grids against `count_squares_brute`: found, passed (`PLAN.md:107-108`, `common/tests/squares.rs:161-180`, `T78`).
- Part 1, real input is 141x141 with 1,560 trees and matches the brute force: found, passed (`PLAN.md:109-110`, `common/tests/squares.rs:182-194`, `T78`).
- Part 2, example 1, corners of a 5x5 map, 1: found as `part2_example_diagonal_corners`, passed (`PLAN.md:231`, `common/tests/squares.rs:205`, `T78`).
- Part 2, example 2, tilted square, 1: found as `part2_example_rotated_square`, passed (`PLAN.md:232`, `common/tests/squares.rs:212`, `T78`).
- Part 2, example 3, diamond, 1: found as `part2_example_diamond`, passed (`PLAN.md:233`, `common/tests/squares.rs:219`, `T78`).
- Part 2, example 4, large tilted square, 1: found as `part2_example_large_rotated_square`, passed (`PLAN.md:234`, `common/tests/squares.rs:226`, `T78`).
- Part 2, example 5, 3x3 lattice, 6: found as `part2_example_six_squares_three_by_three_lattice`, passed (`PLAN.md:235-237`, `common/tests/squares.rs:235`, `T78`).
- Part 2, example 6, tilted lattice, 6: found as `part2_example_six_squares_rotated_lattice`, passed (`PLAN.md:238`, `common/tests/squares.rs:244`, `T78`).
- Part 2, example 7, noisy map, 5: found as `part2_example_busy_pattern_has_five_squares`, passed (`PLAN.md:239-240`, `common/tests/squares.rs:253`, `T78`).
- Part 2, example 8, full 7x7 map, [puzzle example removed]: found as `part2_example_full_seven_by_seven_grid`, passed (`PLAN.md:241`, `common/tests/squares.rs:260`, `T78`).
- Part 2, the Part 1 examples keep their Part 1 answers under `count_squares`: found as the unchanged Part 1 tests, passed (`PLAN.md:245-246`, `common/tests/squares.rs:16-85`, `T78`).
- Part 2, 2x2 gives 1: found as `part2_two_by_two_block_is_one_square`, passed (`PLAN.md:247`, `common/tests/squares.rs:269`, `T78`).
- Part 2, 3x3 gives 6: found as `part2_three_by_three_full_grid_has_six_squares`, passed (`PLAN.md:247-248`, `common/tests/squares.rs:276`, `T78`).
- Part 2, count at least Part 1's on every Part 1 example: found, passed (`PLAN.md:249`, `common/tests/squares.rs:283-305`, `T78`).
- Part 2, 500 random grids up to 8x8 against the diagonal oracle: found as `random_grids_match_diagonal_brute_force`, passed (`PLAN.md:250-251`, `common/tests/squares.rs:308-326`, `T78`).
- Part 2, exhaustive four-subset check on grids of at most 12 trees: found as `tiny_grids_match_exhaustive_four_subsets`, passed (`PLAN.md:252-255`, `common/tests/squares.rs:388-412`, `T78`).
- Part 2, real map is 141x141 with 1,560 trees, equals the diagonal oracle and is at least Part 1's: found, passed (`PLAN.md:256-258`, `common/tests/squares.rs:415-425`, `T78`).

### Added tests

- Part 1, `shared_corners_count_every_square_once`: not in the plan's list. Passed (`common/tests/squares.rs:126-131`, `T78`).
- Part 1, `trailing_newline_and_crlf_are_tolerated`: the plan names the behaviour as an edge case and lists no test. Passed (`PLAN.md:75-76`, `common/tests/squares.rs:134-141`, `T78`).
- Part 2: none. The 14 new tests are the plan's list, and with Part 1's 20 they make 34 (`PLAN.md:266-271`, `T78`).

### Departures

- Reported: no `apply_patch` binary, so files were written with shell heredocs (`PLAN.md:129-131`, `PLAN.md:281-283`, `T40`, `T41`, `T42`).
- Reported: in Part 1 one test-only path, `../../input.txt`, was corrected to `../input.txt` (`PLAN.md:131-133`, `common/tests/squares.rs:416`).
- Reported: the workspace had no `input.txt` in Part 2, so it was copied from `/puzzle/input.txt` (`PLAN.md:283-284`, `T50`, `T55`, `T57`).
- Unreported: Part 1 gained two tests the plan does not list, `shared_corners_count_every_square_once` and the CRLF test, while the self-test says there is no departure in design or API (`PLAN.md:118-121`, `PLAN.md:129-130`, `common/tests/squares.rs:126-141`).

### Gaps

- The plan names `HashSet` and does not say which hasher. The code uses the standard library's, and the vendored `rustc-hash` was left unused (`PLAN.md:114-116`, `common/src/lib.rs:1`).
- The plan does not say where the real-input tests find the map. The tests read `CARGO_MANIFEST_DIR/../input.txt` and fail, not skip, if it is absent (`common/tests/squares.rs:415-418`, `PLAN.md:283-284`).
- The plan does not say how to reach the pinned toolchain. The build had to search for `cargo` and then put `/usr/local/cargo/bin` on the path (`PLAN.md:114-116`, `T27`, `T36`, `T65`).

## Cues

- The 5x5 all-tree map gives 30, so every side counts, and the 7x7 map gives [puzzle example removed], of which 91 are axis-aligned and 105 rotated (`PLAN.md:69-71`, `PLAN.md:206-208`).
- The offset tilted example has trees at (0,1), (1,4), (3,0) and (4,3). The rig worked out that the edge from (0,1) to (1,4), turned a quarter turn, lands on the other two, so tilted squares come from edge pairs (`T19`).
- The real map has 1,560 trees, so ordered pairs number about 2.4 million, which a hash set can serve (`PLAN.md:[puzzle example removed]-200`).

## Design decisions

- Part 1: pair the trees within a row as top corners, because a square then has one top row and one pair of top corners and is produced once (`PLAN.md:12-21`, `common/src/lib.rs:46-57`).
- Part 1: keep a hash set of tree coordinates for constant-time lookup of the bottom corners, with the row lists for the pairs (`PLAN.md:35-45`, `common/src/lib.rs:4-10`).
- Part 2: enumerate ordered pairs with one fixed rotation direction. Each square then appears once per directed edge of its own orientation, four times, and the reverse orientation matches none, so the raw count is divided by 4 and asserted divisible (`PLAN.md:154-159`, `common/src/lib.rs:69-85`).
- Part 2: reuse Part 1's set for the other two corners, and add only a row-major `trees` list (`PLAN.md:177-180`, `common/src/lib.rs:28`).
- Keep a second method as an oracle. Part 1's is a corner scan, and Part 2's treats pairs as diagonals and halves (`PLAN.md:20-21`, `PLAN.md:161-167`, `common/src/lib.rs:93-142`).

## Alternatives

- Pairs as diagonals, halved, with an evenness test for integer corners. The transcript calls the edge approach simpler and keeps the diagonal approach as the independent oracle (`T19`, `PLAN.md:161-167`).
- Unordered pairs with both perpendicular sides tested. The transcript writes this variant out and settles on the ordered edge with one rotation (`T19`).
- The plan names no further alternative for Part 1 beyond the brute-force scan kept as an oracle (`PLAN.md:20-21`).

## Departures

- None in design or API (`PLAN.md:129`, `PLAN.md:281`). The reported items are tooling and the input copy.
- Two Part 1 tests were added without a note (`common/tests/squares.rs:126-141`).

## Tests and self-test

- Part 1: 20 passed, `[answer]` printed, and 0.018 s (`PLAN.md:118-127`).
- Part 2 red: the new tests failed to compile because `count_rotated_squares` and `count_rotated_squares_brute` did not exist (`T66`, `T67`).
- Part 2 green: 34 passed, 0 failed, in 1.21 s (`T78`, `PLAN.md:266-271`).
- `cargo run --release` printed `[answer]\n`, and the self-test says about 0.06 s while the timed run read 0.045 s (`T78`, `PLAN.md:272-274`).
- Both methods agree on [answer] on the real map. Part 1's [answer] sits inside it, so the self-test counts 1,600 squares that exist only with rotation (`PLAN.md:275-279`, `common/tests/squares.rs:415-425`).
- The run record gives 525 lines of code, 821,486 tokens, [puzzle example removed].6 s of wall time and the answer [answer]: [record](../../../records/day-03-part-2-i55-rig-f-r1.jsonl).

## Limits

- The two Part 2 methods share one parser and one set, so a mistake in parsing would reach both. The real-map test confirms the shape, 141x141 and 1,560 trees, and nothing else (`common/tests/squares.rs:415-420`).
- `input.txt` is not in the evidence, so the real-map tests cannot be rerun. The [answer] comes from `T78` and the record.
- The cost of the ordered double loop against an unordered one is not measured. The evidence has only the whole-process times (`T78`, `PLAN.md:272-274`).
- The run record names the model `glm-5.4`. The evidence shows nothing behind the name.
- The catalog version is not in the evidence, so it is marked `unrecorded`.
