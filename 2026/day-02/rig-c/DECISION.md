---
principle: modular arithmetic on a cyclic pattern (next-occurrence step in Z/6)
category: simulation
catalog_version: unrecorded
principle_part2: greedy selection — repeatedly spend the remaining colour with the largest step
category_part2: sorting and selection
---

# Day 2, Part 2: rig-c decision record

The run record is [day-02-part-2-i39-rig-c-r1.jsonl](../../../records/day-02-part-2-i39-rig-c-r1.jsonl). The catalog version is not in the evidence, so the front matter marks it unrecorded. This record checks the Part 2 sections of the plan (`PLAN.md:96`). Part 1's walker `travel_distance` is untouched and is reused (`common/src/lib.rs:42`, `common/src/lib.rs:107`).

## Plan check

### Sections

- Approach: followed. The step function is reused, only the choice of instruction changes, and the six targets form a strict order by distance with no ties (`PLAN.md:105`, `PLAN.md:109`, `PLAN.md:114`). The code scans step sizes from 6 down to 1 (`common/src/lib.rs:86`, `common/src/lib.rs:91`).
- Input: followed. The plan parses once into a count vector, remembers the length, strips whitespace and reports a bad byte with its offset before any instruction is spent (`PLAN.md:130`, `PLAN.md:131`, `PLAN.md:133`). The code does this in its first loop (`common/src/lib.rs:72`, `common/src/lib.rs:74`, `common/src/lib.rs:79`, `common/src/lib.rs:80`).
- Data structures: followed. The plan has `counts: [u32; 6]`, a `u8` colour and an output `String` with the program's capacity (`PLAN.md:137`, `PLAN.md:139`, `PLAN.md:141`). The code has the same three (`common/src/lib.rs:72`, `common/src/lib.rs:83`, `common/src/lib.rs:84`).
- Algorithm: followed, cost included. The plan parses, then repeats `length` times: take the largest `d` in 6 down to 1 whose target `(colour + d) % 6` has a count, spend it and move there, then score the output with Part 1's walker (`PLAN.md:149`, `PLAN.md:153`, `PLAN.md:158`). The code does each step (`common/src/lib.rs:91`, `common/src/lib.rs:95`, `common/src/lib.rs:96`, `common/src/lib.rs:107`). The plan's cost is O(6n) comparisons, O(n) time and O(n) space for the output string (`PLAN.md:161`). The code probes at most 6 counts per move and builds one string of that length (`common/src/lib.rs:91`, `common/src/lib.rs:84`).
- Edge cases: followed. The empty program, one colour, a missing `g`, whitespace and a bad byte are all planned and tested (`PLAN.md:167`, `PLAN.md:168`, `PLAN.md:179`, `PLAN.md:181`, `PLAN.md:182`, `common/src/lib.rs:210`, `common/src/lib.rs:234`, `common/src/lib.rs:240`, `common/src/lib.rs:245`).

### Planned tests

- `rearranged_rybryb` gives 32: found, passed (`PLAN.md:193`, `common/src/lib.rs:180`, `T39`).
- `rearrange_rybryb_program` gives `rrbbyy`: found, passed (`PLAN.md:194`, `common/src/lib.rs:185`, `T39`).
- `rearranged_vrvbvg` gives 33: found, passed (`PLAN.md:195`, `common/src/lib.rs:190`, `T39`).
- `rearrange_vrvbvg_program` gives [puzzle example removed]: found, passed (`PLAN.md:196`, `common/src/lib.rs:195`, `T39`).
- `rearranged_groovyyoyo` gives 55: found, passed (`PLAN.md:197`, `common/src/lib.rs:200`, `T39`).
- `rearranged_roygbv_thrice` gives [puzzle example removed]: found, passed (`PLAN.md:198`, `common/src/lib.rs:205`, `T39`).
- `rearranging_one_colour_changes_nothing` gives [puzzle example removed] and 35: found, passed (`PLAN.md:199`, `common/src/lib.rs:210`, `T39`).
- `rearranged_is_a_permutation`: found, passed (`PLAN.md:200`, `common/src/lib.rs:216`, `T39`).
- `rearranged_never_shorter_than_written`: found, passed (`PLAN.md:201`, `common/src/lib.rs:227`, `T39`).
- `empty_program_rearranges_to_nothing`: found, passed (`PLAN.md:202`, `common/src/lib.rs:234`, `T39`).
- `whitespace_is_stripped_when_rearranging` gives 32: found, passed (`PLAN.md:203`, `common/src/lib.rs:240`, `T39`).
- `invalid_instruction_rejects_rearranging` is an `Err` at offset 2: found, passed (`PLAN.md:204`, `common/src/lib.rs:245`, `T39`).

### Added tests

- None. The suite is Part 1's 9 tests plus these 12, and `cargo test` reports `21 passed` (`PLAN.md:248`, `T60`, `T72`).

### Departures

- Reported: `const PERIOD: usize = 6` and a `colour_letter` helper were added, while Part 1's `travel_distance` still writes the modulus as the literal `6` (`PLAN.md:267`, `common/src/lib.rs:25`, `common/src/lib.rs:63`, `common/src/lib.rs:54`, `T37`).
- Reported: `rearranged_distance` scores the output through `travel_distance` instead of summing the steps it chose (`PLAN.md:269`, `common/src/lib.rs:107`). The plan already says this (`PLAN.md:122`, `PLAN.md:158`), so the report calls a planned step a departure.
- Unreported: `input.txt` was missing from `/work` and was copied again, although Part 1's self-test says it was copied there (`PLAN.md:216`, `T16`, `T17`).
- Unreported: Part 1's plan keeps an absolute position `pos` that the code never had. The code carries the colour and the total only (`PLAN.md:39`, `common/src/lib.rs:43`, `common/src/lib.rs:44`).

### Gaps

- The plan does not say how the output letters are produced. The build added `colour_letter` (`PLAN.md:141`, `common/src/lib.rs:63`).
- The plan does not name the type of the modulus constant. The build used `usize` with `as u8` casts at the use sites (`PLAN.md:137`, `common/src/lib.rs:25`, `common/src/lib.rs:91`, `common/src/lib.rs:93`, `T37`).
- The plan does not say what to do when `input.txt` is absent. The build copied it (`T16`, `T17`).
- The plan does not say how to check the real answer. The build used an awk argmax over the six targets and a hand count of the loss (`PLAN.md:257`, `T56`, `T58`).

## Cues

- The multiset of colours is fixed, so only six counts and the current colour are state (`PLAN.md:107`, `PLAN.md:108`).
- From a colour, the six distances 1 to 6 map one to one onto the six colours, so there are never ties (`PLAN.md:109`, `PLAN.md:114`, `T11`).
- The thinking checked `rybryb` (32), [puzzle example removed] (33) by hand before writing the plan and tripped on a miscount of [puzzle example removed] before fixing it (`T11`).
- The real input has no `g` but does have `y`. The rig's scan of the input corrected a wrong note in its own Part 1 plan (`PLAN.md:72`, `T16`, `T62`).

## Design decisions

- Count colours, then pick the first colour along step sizes 6 down to 1 (`PLAN.md:115`, `common/src/lib.rs:91`).
- Split the API in two: `rearrange` returns the arrangement and `rearranged_distance` scores it with Part 1's walker. The plan gives the reason: the puzzle quotes two rearranged programs, and Part 1's code stays in the loop as a cross-check (`PLAN.md:120`, `PLAN.md:124`, `common/src/lib.rs:70`, `common/src/lib.rs:106`).
- Report a bad byte before spending anything, so an invalid program never gives a partial answer (`PLAN.md:132`, `common/src/lib.rs:79`).
- Label Part 2 `sorting and selection` (`PLAN.md:5`). The transcript gives no reason for the label.

## Alternatives

- Search or dynamic programming over count vectors: the plan sets it aside because the greedy choice is forced (`PLAN.md:117`).
- An independent check by argmax over colours instead of scanning step sizes was used as a cross-check only (`PLAN.md:257`, `T56`, `T58`).
- Summing the steps while choosing, instead of rescoring: kept out on purpose so the answer comes from the already-verified walker (`PLAN.md:269`, `PLAN.md:272`).
- Using `PERIOD` inside Part 1's `travel_distance`: left unchanged to keep its code and tests as they were (`T37`).

## Departures

- Two cosmetic changes reported by the rig, and one of them is in the plan (`PLAN.md:266`).
- Two unreported items: the recopied input and the Part 1 `pos` plan item (`T17`, `PLAN.md:39`).
- The rig fixed a stale line in its Part 1 plan: the input has no `g`, and the plan had said no `g` or `y` (`PLAN.md:72`, `T62`).

## Tests and self-test

- Red: against stubs, 10 passed and 11 failed. Only the empty-program test passed, since the stub already gives an empty string (`PLAN.md:242`, `T32`, `T33`).
- Green: `21 passed` (`T39`, `PLAN.md:248`).
- The binary printed `[answer]` alone. `cargo run` took 0.173 s and the bare binary 0.001 s (`T45`, `T60`, `PLAN.md:251`).
- An awk argmax gave `[answer]` and the five runs `r^244 v^134 b^243 y^176 o^153`. Part 1's walker still gives [answer] on the same input (`T58`, `T72`, `PLAN.md:255`, `PLAN.md:259`).
- The self-test also claims that [answer] is the best achievable, because the losses telescope to 5 mod 6 (`PLAN.md:261`, `PLAN.md:263`, `T58`). No test in the crate checks that claim.
- The run record shows verdict `suite-passed`, answer [answer], 240 lines of code, 454,347 tokens and 334.9 s of wall time.

## Limits

- The reason for `sorting and selection` is not shown (`T11`, `PLAN.md:5`).
- The optimality argument is in the self-test and the transcript only. The evidence holds no code or test for it (`PLAN.md:261`, `T58`).
- The run record counts 5 test runs. The transcript shows `cargo test` at `T17`, `T31`, `T38` and `T59` and `cargo run` at `T44`, and the record does not say how it counted them (`T17`, `T31`, `T38`, `T44`, `T59`).
