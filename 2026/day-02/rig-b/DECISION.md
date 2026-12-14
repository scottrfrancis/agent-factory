---
principle: modular arithmetic on a cyclic sequence
category: simulation
catalog_version: unrecorded
principle_part2: greedy selection over color counts
category_part2: simulation
---

# Day 2, Part 2: rig-b decision record

The run record is [day-02-part-2-i39-rig-b-r1.jsonl](../../../records/day-02-part-2-i39-rig-b-r1.jsonl). The catalog version is not in the evidence, so the front matter marks it unrecorded. Part 1's design is unchanged and is carried by the same crate (`common/src/lib.rs:23`, `common/src/lib.rs:40`). This record checks the Part 2 sections of the plan (`PLAN.md:78`).

## Plan check

### Sections

- Approach: followed. The plan keeps only the multiset of colors and takes, at every move, the remaining color that moves the robot furthest (`PLAN.md:80`, `PLAN.md:87`). The code does this in `rearrange` (`common/src/lib.rs:56`, `common/src/lib.rs:64`).
- Input: followed. The plan leaves `parse` unchanged (`PLAN.md:83`). `solve_part2` calls the same `parse` (`common/src/lib.rs:76`, `common/src/lib.rs:23`).
- Data structures: departed, in one type. The plan names a `[u32; 6]` count (`PLAN.md:84`). The code uses `[usize; 6]` (`common/src/lib.rs:57`). The current color `u8`, the output `Vec<Color>` and the `u64` total are as planned (`common/src/lib.rs:61`, `common/src/lib.rs:62`, `common/src/lib.rs:43`).
- Algorithm: followed, cost included. The plan counts, then n times scans the preference list `(c + 6 - k) % 6` and takes the first color with a count above zero (`PLAN.md:92`). The code does the same with `find` (`common/src/lib.rs:63`, `common/src/lib.rs:64`, `common/src/lib.rs:66`). The total reuses Part 1's `total_distance` (`PLAN.md:95`, `common/src/lib.rs:77`). The plan's cost is O(6n) (`PLAN.md:96`). The code does at most 6 probes per move, one counting pass and one scoring pass, so it is O(n) time and O(n) space for the output vector (`common/src/lib.rs:58`, `common/src/lib.rs:63`, `common/src/lib.rs:62`).
- Edge cases: followed. An empty program gives 0 (`PLAN.md:100`, `common/src/lib.rs:182`). A missing color is skipped by the count check (`common/src/lib.rs:66`). The start is red because `cur` starts at 0 (`common/src/lib.rs:61`). Whitespace is trimmed and a bad character is an `Err` (`common/src/lib.rs:25`, `common/src/lib.rs:184`).

### Planned tests

- `rybryb` gives 32: found as `part2_example_rybryb`, passed (`PLAN.md:106`, `common/src/lib.rs:145`, `T23`).
- [puzzle example removed] gives 33: found as `part2_example_vrvbvg`, passed (`PLAN.md:107`, `common/src/lib.rs:150`, `T23`).
- [puzzle example removed] gives 55: found as `part2_example_groovyyoyo`, passed (`PLAN.md:108`, `common/src/lib.rs:155`, `T23`).
- [puzzle example removed] gives [puzzle example removed]: found as `part2_example_roygbv_x3`, passed (`PLAN.md:109`, `common/src/lib.rs:160`, `T23`).
- `rearrange` of `rybryb` is `rrbbyy` and of [puzzle example removed] is [puzzle example removed]: found as `part2_rearranged_orders`, passed (`PLAN.md:110`, `common/src/lib.rs:165`, `T23`).
- `rearrange` keeps the multiset on [puzzle example removed]: found as `part2_rearrange_keeps_multiset`, passed (`PLAN.md:112`, `common/src/lib.rs:171`, `T23`).
- Empty input gives 0, `rybryb\n` gives 32 and `rxb` is an `Err`: found as `part2_whitespace_empty_invalid`, passed (`PLAN.md:114`, `common/src/lib.rs:181`, `T23`).

### Added tests

- None. The suite is Part 1's 8 tests plus these 7, and `cargo test` reports `15 passed` (`T23`).

### Departures

- Reported: the Part 2 self-test says the design did not change, and that one implementation made all the new tests pass at once because every test runs through `rearrange` (`PLAN.md:151`, `T18`, `T23`).
- Reported: `input.txt` was missing from `/work` although Part 1's note said it was copied, so it was copied again (`PLAN.md:139`, `T8`).
- Unreported: the count array is `[usize; 6]`, not the planned `[u32; 6]`, while the self-test says there was no departure in the design (`PLAN.md:84`, `PLAN.md:151`, `common/src/lib.rs:57`).

### Gaps

- The plan does not say how the red state is made. The build added the 7 tests against `todo!()` stubs for `rearrange` and `solve_part2` (`PLAN.md:104`, `T13`, `T17`).
- The plan does not give the integer type of the counts. The build chose `usize` (`PLAN.md:84`, `common/src/lib.rs:57`).
- The plan does not say what to do when `input.txt` is absent. The build copied it from `/puzzle` (`T7`, `T8`, `PLAN.md:139`).
- The plan does not say how to check the real answer. The build wrote an awk greedy and compared (`T28`, `T29`, `T30`, `PLAN.md:149`).

## Cues

- The order of the program no longer matters, only the count of each color (`PLAN.md:80`, `T6`).
- From a color `c` the six step lengths are the six distinct values 6 down to 1, so the best move is unique (`PLAN.md:87`, `PLAN.md:90`).
- The rig counted the colors of the real input: no `g`, and 244 `r`, 153 `o`, 176 `y`, 243 `b`, 134 `v` (`T8`, `PLAN.md:139`).
- Two puzzle examples were checked by hand before any code: `rybryb` as 32 and [puzzle example removed] as 33 (`T6`).

## Design decisions

- Count the colors in an array of six and take the first color with a count above zero along the preference order `c, c-1, ..., c-5` (`PLAN.md:88`, `common/src/lib.rs:64`).
- Emit the rearranged program as a vector so the puzzle's quoted orders `rrbbyy` and [puzzle example removed] can be tested literally, and score it with Part 1's `total_distance` (`PLAN.md:110`, `common/src/lib.rs:77`, `common/src/lib.rs:165`). The plan lists the output vector but does not give a reason; the test is the use the evidence shows.
- Keep Part 1's functions and tests, and point the binary at `solve_part2` (`PLAN.md:98`, `day02/src/main.rs:11`).
- Implement `rearrange` whole in one step. The thinking says it is needed by every test anyway (`T18`).
- Label Part 2 `simulation` again (`PLAN.md:5`). The reason is not in the evidence.

## Alternatives

- Test-by-test red and green was not done: since all seven tests go through `rearrange`, the thinking implements it once (`T18`, `PLAN.md:151`).
- Searching or enumerating arrangements is not weighed in the evidence. The plan says only that the greedy choice is unique, with no ties (`PLAN.md:90`).
- Keeping only the total, with no output vector, is not mentioned by this rig.

## Departures

- One type changed against the plan: `usize` for the counts (`PLAN.md:84`, `common/src/lib.rs:57`).
- Process only: red was 7 failed and 8 passed against stubs, then 15 passed (`T17`, `T23`).
- The rig checked the answer with an awk greedy and used the bound 6 * 951 = 5706 as a sanity check on [answer] (`T27`, `T30`, `PLAN.md:149`).

## Tests and self-test

- Red: the 7 new tests failed and Part 1's 8 passed (`T17`, `PLAN.md:142`). Green: `15 passed` (`T23`).
- The binary printed `[answer]`, in about 0.02 s (`T26`, `PLAN.md:146`).
- The awk cross-check printed `[answer]` (`T30`).
- The run record shows verdict `suite-passed`, answer [answer], 180 lines of code, 122,520 tokens and 53.0 s of wall time.

## Limits

- No entry explains why `simulation` was kept for Part 2 instead of a selection category (`T6`, `T9`).
- The plan's choice of `u32` and the code's `usize` are not discussed in any entry, so the reason for the change is not shown (`T14`).
- The run record counts 0 failed builds and 4 test runs. The transcript shows `cargo test` at `T15`, `T21` and `T29` and `cargo run` at `T25`, and the record does not say how it counted them.
