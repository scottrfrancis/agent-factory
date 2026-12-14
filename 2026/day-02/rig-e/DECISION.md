---
principle: modular arithmetic step distance
category: simulation
catalog_version: unrecorded
principle_part2: greedy max-distance instruction selection over a multiset
category_part2: sorting and selection
---

# Day 2, Part 2: rig-e decision record

The run record is [day-02-part-2-i39-rig-e-r1.jsonl](../../../records/day-02-part-2-i39-rig-e-r1.jsonl). The catalog version is not in the evidence, so the front matter marks it unrecorded. This is the first decision record for rig-e on day 2. The Part 1 front matter above is read from the plan (`PLAN.md:2`, `PLAN.md:3`). The record checks the Part 2 sections of the plan (`PLAN.md:82`). Part 1's `solve` is left untouched (`common/src/lib.rs:22`, `PLAN.md:131`).

## Plan check

### Sections

- Approach: followed. The plan keeps only the multiset and takes the colour `(c + 6 - k) mod 6` for the first `k` in 0 to 5 whose count is above zero (`PLAN.md:86`, `PLAN.md:93`, `PLAN.md:94`). The code probes in that order (`common/src/lib.rs:56`, `common/src/lib.rs:57`, `common/src/lib.rs:58`).
- Input: followed. `parse` is unchanged and its result is passed to `solve_part2` (`PLAN.md:104`, `common/src/lib.rs:3`, `common/src/lib.rs:114`).
- Data structures: followed. The plan has `count: [u64; 6]`, `c: u64` and `total: u64`, and no absolute position (`PLAN.md:110`, `PLAN.md:112`, `PLAN.md:113`). The code has the same (`common/src/lib.rs:46`, `common/src/lib.rs:50`, `common/src/lib.rs:51`).
- Algorithm: followed, cost included. The plan tallies, then loops: take the first colour with a count, stop when none is left, decrement, move, add the distance (`PLAN.md:120`, `PLAN.md:122`, `PLAN.md:124`, `PLAN.md:125`). The code does so in one `loop` with a `match` on the pick (`common/src/lib.rs:52`, `common/src/lib.rs:59`, `common/src/lib.rs:60`, `common/src/lib.rs:62`, `common/src/lib.rs:64`). The plan's cost is O(6n) time and O(1) extra space (`PLAN.md:128`). The code has a 6-slot array and at most 6 probes per move, with no vector built (`common/src/lib.rs:46`, `common/src/lib.rs:56`).
- Edge cases: followed. The current colour wins while any remain, an empty program gives 0, one colour gives Part 1's total, and order is irrelevant (`PLAN.md:135`, `PLAN.md:139`, `PLAN.md:140`, `PLAN.md:142`). The code has the `k = 0` probe first, the `None` break, and counts only (`common/src/lib.rs:57`, `common/src/lib.rs:60`, `common/src/lib.rs:46`). The empty and single-colour cases are tested (`common/src/lib.rs:141`, `common/src/lib.rs:148`).

### Planned tests

- `rybryb` gives 32: found as `part2_walkthrough_rybryb`, passed (`PLAN.md:148`, `common/src/lib.rs:118`, `T42`).
- [puzzle example removed] gives 33: found as `part2_example_vrvbvg`, passed (`PLAN.md:149`, `common/src/lib.rs:124`, `T42`).
- [puzzle example removed] gives 55: found as `part2_example_groovyyoyo`, passed (`PLAN.md:150`, `common/src/lib.rs:130`, `T42`).
- [puzzle example removed] gives [puzzle example removed]: found as `part2_example_three_cycles`, passed (`PLAN.md:151`, `common/src/lib.rs:135`, `T42`).
- Empty program gives 0: found as `part2_empty_program`, passed (`PLAN.md:152`, `common/src/lib.rs:140`, `T42`).
- [puzzle example removed] gives 35: found as `part2_single_color_matches_part1`, passed (`PLAN.md:153`, `common/src/lib.rs:146`, `T42`).

### Added tests

- None. The suite is Part 1's 6 tests plus these 6, and `cargo test` reports `12 passed` (`T42`). There are two extra assertions inside planned tests: `rrr` gives 18, and a whitespace-only program gives 0 (`common/src/lib.rs:142`, `common/src/lib.rs:149`).

### Departures

- Reported: the Part 2 self-test says there was no departure, that `solve` stayed in `common`, and that no external crate was used (`PLAN.md:189`).
- Unreported: `input.txt` was missing from `/work`, though Part 1's self-test says it was copied. The rig copied it again (`PLAN.md:166`, `T19`, `T21`).

### Gaps

- The plan does not say how the red state is made. The build added an `unimplemented!()` stub for `solve_part2` (`PLAN.md:162`, `T27`, `T34`).
- The plan does not say how the tests turn a program string into the argument. The build wrote the helper `run2` (`PLAN.md:146`, `common/src/lib.rs:113`).
- The plan does not say what to do when `input.txt` is absent (`T19`, `T21`).
- The plan does not name an independent check. `python3` failed and the rig used awk (`T47`, `T48`, `T52`, `PLAN.md:187`).
- The plan does not say how an invalid character is handled in the new path. Part 1 rejects it by panic, and no test covers that (`PLAN.md:54`, `common/src/lib.rs:14`).

## Cues

- The instructions can be rearranged, so only their colour counts matter (`PLAN.md:86`).
- Six distinct colours give six distinct step lengths, so there are no ties (`PLAN.md:90`, `PLAN.md:92`, `T16`).
- The thinking worked the examples by hand. It first misread the distances from red, then recomputed and reached 32, 33, 55 and [puzzle example removed] (`T16`).
- The real input has 951 bytes, and the binary needs `input.txt` in `/work` (`T21`, `T22`).

## Design decisions

- Scan `k = 0..=5` over `(c + 6 - k) % 6` and take the first colour with a count, paired with its distance `6 - k` (`PLAN.md:93`, `common/src/lib.rs:56`, `common/src/lib.rs:57`).
- Build no vector, only counts, and add the distance as it goes. The cost is O(1) extra space (`PLAN.md:128`, `common/src/lib.rs:46`, `common/src/lib.rs:64`).
- Keep `solve` and print `solve_part2` from the binary (`PLAN.md:131`, `day02/src/main.rs:6`).
- Write a stub first, so the red run fails at run time and not at compile time (`T27`, `T34`).
- Label Part 2 `sorting and selection`. The thinking lists the category set, weighs `simulation` and picks selection because each move picks the maximum (`PLAN.md:5`, `T16`, `T23`).

## Alternatives

- The thinking first draws a version with a `best` variable and a `for` loop, then writes the `find` form that went into the code (`T16`, `common/src/lib.rs:56`).
- A reuse of Part 1's `solve` for scoring is noted and dropped: Part 2 does not need it (`T16`).
- A reversal-invariance test was considered and not written (`T16`).
- Rearranging into a vector, as other rigs do, is not mentioned by this rig.

## Departures

- None in the design. The code matches the plan section by section.
- Process: `input.txt` was copied again (`T21`).

## Tests and self-test

- Red: the part 2 tests failed on the stub, with the 6 Part 1 tests green (`PLAN.md:178`, `T34`, `T35`).
- Green: `12 passed` (`T42`, `PLAN.md:180`).
- The binary printed `[answer]\n`, shown by `od -c`, in 0.180 s with the build (`T46`, `PLAN.md:183`, `PLAN.md:185`).
- An awk implementation gave `[answer]` (`T52`, `T53`, `PLAN.md:187`).
- The run record shows verdict `suite-passed`, answer [answer], 139 lines of code, 228,367 tokens and 72.0 s of wall time.

## Limits

- The transcript's thinking is cut at some points, so how the plan was worded is not fully shown (`T16`).
- The plan's approach says the hand check covered "all three part-2 examples" and then names four programs, so the count in the plan text is wrong (`PLAN.md:98`, `PLAN.md:99`, `PLAN.md:100`).
- No entry shows why Part 1's category was `simulation` and Part 2's was `sorting and selection`, beyond the weighing in `T16`.
- The run record names the model `kimi-k3`, and the evidence does not show more.
- The record counts 4 test runs. The transcript shows `cargo test` at `T33`, `T39` and `T41` and a final one at `T58`, and the record does not say how it counted them (`T33`, `T39`, `T41`, `T58`).
