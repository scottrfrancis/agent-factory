---
principle: brute-force enumeration of axis-aligned squares by top-left corner
category: grid
catalog_version: unrecorded
principle_part2: lattice squares from tree pairs by 90-degree vector rotation
category_part2: geometry
---

## Plan check

The plan holds both parts: Part 1 in `PLAN.md:8-94`, Part 2 in `PLAN.md:96-154`, and a self-test for each at `PLAN.md:156-186`. The code is `common/src/lib.rs` and `day03/src/main.rs`.

### Sections

- Approach: followed. Part 1 anchors each square on its top-left corner and a side `k >= 1` (`PLAN.md:12-19`). The code does that at `common/src/lib.rs:59-77`. Part 2 takes each tree pair as an edge `d`, rotates it to `(dc, -dr)`, and counts the square once from the edge that lies in the quadrant `dr >= 0, dc >= 1` (`PLAN.md:98-111`). The code is at `common/src/lib.rs:89-106`.
- Input: followed. Split by `lines()`, drop blank lines, map `#` to `true` (`PLAN.md:23-33`). `parse` does this at `common/src/lib.rs:42-56`, and the binary reads `input.txt` at `day03/src/main.rs:4`.
- Data structures: followed. `Grid { cells, height, width }` with a bounds-safe `tree` accessor (`PLAN.md:30-38`) is at `common/src/lib.rs:5-19`. The Part 2 additions `tree_at` and `trees` (`PLAN.md:115-118`) are at `common/src/lib.rs:22-38`.
- Algorithm: followed, cost included. Part 1 is a loop over trees and sides with strict bounds, at most 140 constant-time checks per tree (`PLAN.md:44-53`, `common/src/lib.rs:61-75`). Part 2 is every later tree in row-major order, a skip when `dc < 1`, and two lookups (`PLAN.md:119-125`, `common/src/lib.rs:92-104`). The Part 2 cost is about 1.2 million pairs, each O(1) (`PLAN.md:130-132`). The code has no early exit and no division, so it matches that bound.
- Edge cases: followed. `k` starts at 1 (`PLAN.md:60`, `common/src/lib.rs:67`). Ragged rows read as ground (`PLAN.md:66-67`, `common/src/lib.rs:13-19`). Corners that leave the grid, even to the left of column 0, are ground (`PLAN.md:134-137`, `common/src/lib.rs:22-24`). The diamond test pins the left-of-start case (`PLAN.md:152-154`, `common/src/lib.rs:257-261`). Ragged rows have no test of their own.

### Planned tests

- Part 1, ten example maps with answers 1, 1, 1, 1, 2, 2, 2, 2, 5, 30: found, all passed (`PLAN.md:73-87`, `common/src/lib.rs:121-174`, `T31`).
- Part 1, CRLF and trailing-newline parse: found, passed (`PLAN.md:91-92`, `common/src/lib.rs:176-186`, `T31`).
- Part 1, empty input and single tree give 0: found as one test, passed (`PLAN.md:93`, `common/src/lib.rs:188-192`, `T31`).
- Part 1, non-square grid `###/###` gives 2: found, passed (`PLAN.md:94`, `common/src/lib.rs:194-197`, `T31`).
- P1, corners of a 5x5 map, 1: found as `p2_example_1_axis_aligned`, passed (`PLAN.md:143`, `common/src/lib.rs:201-204`, `T31`).
- P2, tilted square, 1: found as `p2_example_2_tilted`, passed (`PLAN.md:144`, `common/src/lib.rs:206-209`, `T31`).
- P3, diamond, 1: found as `p2_example_3_diamond`, passed (`PLAN.md:145`, `common/src/lib.rs:211-214`, `T31`).
- P4, large tilted square, 1: found as `p2_example_4_large_tilted`, passed (`PLAN.md:146`, `common/src/lib.rs:216-224`, `T31`).
- P5, 3x3 lattice, 6: found as `p2_example_5_lattice_3x3`, passed (`PLAN.md:147`, `common/src/lib.rs:226-234`, `T31`).
- P6, tilted lattice, 6: found as `p2_example_6_tilted_lattice`, passed (`PLAN.md:148`, `common/src/lib.rs:236-244`, `T31`).
- P7, noisy 5x5 map, 5: found as `p2_example_7_noisy_map`, passed (`PLAN.md:149`, `common/src/lib.rs:246-249`, `T31`).
- P8, full 7x7 map, [puzzle example removed]: found as `p2_example_8_full_7x7`, passed (`PLAN.md:150`, `common/src/lib.rs:251-255`, `T31`).
- The small diamond gives 1 for Part 2 and 0 for Part 1: found, passed (`PLAN.md:152-153`, `common/src/lib.rs:257-261`, `T31`).
- The full 5x5 map gives 50: found as `p2_full_5x5`, passed (`PLAN.md:153-154`, `common/src/lib.rs:263-266`, `T31`).
- Empty input and a single tree give 0 for Part 2: found as `p2_empty_and_single_tree`, passed (`PLAN.md:154`, `common/src/lib.rs:268-272`, `T31`).

### Added tests

- None. The suite has 24 tests: Part 1's 13 and Part 2's 11, the same as the plan's lists (`PLAN.md:162-163`, `PLAN.md:178-181`, `T31`).

### Departures

- Reported: the example maps are written as `/`-joined rows and turned into text by a small `map` helper (`PLAN.md:169-171`, `common/src/lib.rs:117-119`).
- Reported: Part 2 has no departure (`PLAN.md:186`, `T36`).
- Unreported: none found. `Cargo.toml` still has no dependencies, and the binary prints only the Part 2 number (`PLAN.md:128`, `day03/src/main.rs:5`).

### Gaps

- The plan does not say where `input.txt` sits when cargo sets the working directory. The build copied it into `/work` (`PLAN.md:55-56`, `T7`, `T36`).
- The plan does not say how the examples are written in the tests. The build chose `/`-joined strings (`common/src/lib.rs:117-119`).
- The plan does not say how timing is measured. The build timed `cargo run --release` and the bare binary (`PLAN.md:183-185`, `T31`).
- The plan does not say whether to check the Part 2 answer by a second method. The build chose not to (`T32`).

## Cues

- The all-tree 5x5 example counts 30 as 16 + 9 + 4 + 1, which only grid-aligned squares give, so Part 1 means axis-aligned squares (`PLAN.md:12-15`).
- The all-tree 7x7 example counts [puzzle example removed] as the sum of `k * (7 - k)^2`, the count of all lattice squares, so tilted squares count in Part 2 and axis-aligned ones are the case `dr = 0` (`PLAN.md:98-104`, `T6`).
- The real map has 1,560 trees, so pairs of trees number about 1.2 million (`PLAN.md:51-53`, `PLAN.md:130`).

## Design decisions

- Part 1: anchor on the top-left corner, so each square is counted once with no de-duplication (`PLAN.md:15-19`, `common/src/lib.rs:59-77`).
- Part 1: use `Vec<Vec<bool>>` with an accessor that returns ground off the map, so ragged rows need no special case (`PLAN.md:30-33`, `common/src/lib.rs:13-19`).
- Part 2: enumerate pairs of trees, not vectors from each tree, and use the row-major order of the tree list to guarantee `dr >= 0` (`PLAN.md:121-123`, `common/src/lib.rs:93-98`).
- Part 2: fix the edge into the quadrant `dr >= 0, dc >= 1`, because exactly one of an edge's four 90-degree rotations lies in it. Each square is then found exactly once, and no divisor is needed (`PLAN.md:106-111`, `common/src/lib.rs:96-98`).
- Part 2: use signed coordinates and a signed lookup, because rotated corners can lie left of column 0 (`PLAN.md:115-117`, `common/src/lib.rs:22-24`).
- Keep Part 1's code and tests, and point the binary at `solve_part2` (`PLAN.md:126-128`, `day03/src/main.rs:5`).

## Alternatives

- The transcript weighs the pair-of-trees approach against enumerating a vector from each tree. It sets the vector enumeration aside because the pair approach is simpler, and both are workable in the worst case (`T6`).
- It also considers bounding the vectors by the side length so that the vector enumeration stays cheap, and does not take that route (`T6`).
- It sets aside counting each square once per corner and dividing, in favour of choosing the one directed edge in a half-plane (`T6`).
- The plan itself names no alternative (`PLAN.md:96-137`).

## Departures

- None in the design. The plan was edited before the stubs and tests were written (`T12`, `T15`, `T19`). Red then green followed (`T24`, `T31`), and the final account says the build follows the plan (`T36`, `PLAN.md:186`).

## Tests and self-test

- Part 1 self-test: 13 tests red with stubs, then 13 of 13 green, and `[answer]` printed alone (`PLAN.md:162-168`).
- Part 2 self-test: with `count_rotated_squares` stubbed, the 13 old tests passed and the 11 new ones failed (`PLAN.md:178-179`, `T24`, `T25`).
- After the implementation 24 of 24 passed (`PLAN.md:180-182`, `T31`).
- `cargo run --release` printed `[answer]` and a newline, and nothing else (`T31`, `PLAN.md:183-185`). It took about 0.02 s through cargo and about 4 ms for the bare binary (`PLAN.md:183-185`).
- The run record gives 242 lines of code, 160,875 tokens, 86.4 s of wall time and the answer [answer]: [record](../../../records/day-03-part-2-i55-rig-b-r1.jsonl).
- The binary alone was timed once after the green run, and no other method was run on the real map (`T31`, `T32`).

## Limits

- The transcript's thinking is summarised, so the exact reason for preferring pairs over vectors is the one line at `T6` and no more.
- No second method confirms [answer] on the real map. The agreement is only with the eight examples and the 5x5 and 7x7 closed forms (`T32`, `common/src/lib.rs:251-266`).
- No test reads the real map, and the evidence does not hold `input.txt`, so the answer [answer] rests on `T31` and the run record alone.
- The run record names the model `claude-opus-5-5`. The evidence shows nothing behind the name.
- The catalog version is not in the evidence, so it is marked `unrecorded`.
