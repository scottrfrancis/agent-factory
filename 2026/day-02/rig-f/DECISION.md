---
principle: modular arithmetic on a cyclic color sequence
category: other
catalog_version: unrecorded
principle_part2: greedy choice in a cyclic state system
category_part2: simulation
---

# Day 2, Part 2: rig-f decision record

The run record is [day-02-part-2-i39-rig-f-r1.jsonl](../../../records/day-02-part-2-i39-rig-f-r1.jsonl). The catalog version is not in the evidence, so the front matter marks it unrecorded. This record checks the Part 2 sections of the plan (`PLAN.md:59`). Part 1's `travel_distance` and its five tests are unchanged (`common/src/lib.rs:1`, `PLAN.md:83`).

## Plan check

### Sections

- Approach: followed. The plan uses the Elves' greedy rule directly, choosing the remaining colour with the farthest next waypoint, and enumerates no rearrangement (`PLAN.md:63`). The code picks the largest step among the colours with a count (`common/src/lib.rs:46`, `common/src/lib.rs:52`).
- Input: followed. The binary trims the text and passes it to the new `rearranged_travel_distance`, which counts each colour; a bad colour is outside the contract (`PLAN.md:67`, `day02/src/main.rs:3`, `common/src/lib.rs:25`, `common/src/lib.rs:34`).
- Data structures: followed. The plan has a `[usize; 6]` count, a `u64` total, a `usize` remaining and a `u8` current, and no rearranged `String` or list (`PLAN.md:71`, `PLAN.md:72`, `PLAN.md:73`, `PLAN.md:74`). The code has the same four (`common/src/lib.rs:25`, `common/src/lib.rs:39`, `common/src/lib.rs:40`, `common/src/lib.rs:41`).
- Algorithm: followed, cost included. The plan counts, then while `remaining > 0` computes each candidate's distance with `rem_euclid(6)`, 0 read as 6, takes the largest, adds it, decrements and moves (`PLAN.md:78`, `PLAN.md:79`, `PLAN.md:80`). The code does so with a strict `>` comparison (`common/src/lib.rs:43`, `common/src/lib.rs:50`, `common/src/lib.rs:52`, `common/src/lib.rs:58`). The plan's cost is O(n) time with at most 6n candidates and O(1) space (`PLAN.md:83`). The code does 6 candidate checks per move and keeps only scalars and the array (`common/src/lib.rs:46`).
- Edge cases: followed. The empty program gives 0, red is chosen only if a red instruction remains, an exhausted colour falls back, and counts are decremented on use (`PLAN.md:87`, `PLAN.md:88`, `PLAN.md:89`, `PLAN.md:91`). The code skips zero counts and decrements the pick (`common/src/lib.rs:47`, `common/src/lib.rs:59`). The empty case is tested (`common/tests/rearranged_travel_distance.rs:24`).

### Planned tests

- `rybryb` gives 32: found as `worked_rearrangement`, passed (`PLAN.md:98`, `common/tests/rearranged_travel_distance.rs:4`, `T34`).
- [puzzle example removed] gives 33: found as `violet_rearrangement`, passed (`PLAN.md:99`, `common/tests/rearranged_travel_distance.rs:9`, `T34`).
- [puzzle example removed] gives 55: found as `uneven_color_counts`, passed (`PLAN.md:100`, `common/tests/rearranged_travel_distance.rs:14`, `T34`).
- [puzzle example removed] gives [puzzle example removed]: found as `repeated_color_cycle`, passed (`PLAN.md:101`, `common/tests/rearranged_travel_distance.rs:19`, `T34`).
- Empty program gives 0: found as `empty_program`, passed (`PLAN.md:102`, `common/tests/rearranged_travel_distance.rs:24`, `T34`).

### Added tests

- None. The suite is Part 1's 5 tests in `travel_distance.rs` plus these 5, so 10 integration tests passed (`PLAN.md:107`, `common/tests/travel_distance.rs:4`, `T34`).

### Departures

- Reported: the red build failed with an unresolved import of `rearranged_travel_distance`, not with a failing assertion (`PLAN.md:106`, `T30`).
- Reported: the self-test says there were no departures from the counts-and-scan design (`PLAN.md:110`).
- Unreported: `input.txt` was not in `/work` and was copied before the run (`T35`, `T37`, `PLAN.md:108`).

### Gaps

- The plan does not say how the red state is made. The build wrote the five tests first and let the import fail (`T17`, `T30`).
- The plan does not say whether to share the byte-to-index mapping with Part 1. The build repeated the `match` in the new function (`common/src/lib.rs:6`, `common/src/lib.rs:27`, `T31`).
- The plan does not say how a tie is broken. It says there are none, and the code's strict `>` would keep the lower index (`PLAN.md:79`, `common/src/lib.rs:52`).
- The plan does not say how the timed run is measured. The build tried `/usr/bin/time` and a temp file, then a shell `time` block (`T41`, `T42`, `T49`, `PLAN.md:108`).

## Cues

- The program no longer sets the order, so the remaining colour counts and the current position set it (`PLAN.md:63`).
- Distances to six different colours are distinct, so no tie rule is needed (`PLAN.md:79`, `T14`).
- The thinking checked `rybryb` (32) and [puzzle example removed] by hand and counted the colours of [puzzle example removed] before writing the plan (`T14`).
- The task asked for a plan before code, so the rig took care not to write solution code until the plan was done (`T14`, `T16`).

## Design decisions

- Compare all candidate distances with `rem_euclid` and keep the largest, which is Part 1's step rule reused. This differs from the backwards scan that other rigs use (`PLAN.md:79`, `common/src/lib.rs:50`, `common/src/lib.rs:52`).
- Build no vector and keep only scalars and a count array (`PLAN.md:74`, `common/src/lib.rs:25`).
- Copy the mapping rather than refactor Part 1. The thinking weighs a shared helper and chooses a surgical change that leaves Part 1 untouched (`T31`).
- Keep Part 1's function and tests, and point the binary at the new function (`PLAN.md:83`, `day02/src/main.rs:3`).
- Label Part 2 `simulation` (`PLAN.md:5`). The thinking writes the label down and gives no reason (`T14`).

## Alternatives

- Enumerating rearrangements: the plan sets it aside, because the rule is a local policy (`PLAN.md:63`, `T14`).
- A shared `color_index` and `forward_distance` helper: weighed, then dropped for a small diff (`T31`).
- A proof of optimality: considered, then left out, because the puzzle states the local rule (`T14`).
- A same-colour regression test such as [puzzle example removed]: considered and not added, so the suite stays at five (`T14`).

## Departures

- None in the design. The only difference is process: the red state is a compile error (`PLAN.md:106`, `T30`).

## Tests and self-test

- Red: a compile error, an unresolved import (`T30`, `PLAN.md:106`).
- Green: 10 integration tests passed in 0.14 s (`T34`, `PLAN.md:107`).
- The release run printed `[answer]`; a warm run took 0.020 s and wrote one line of five bytes (`T38`, `T50`, `PLAN.md:108`).
- An independent Node scan in decreasing distance order also gave `[answer]` (`T50`, `PLAN.md:109`).
- The run record shows verdict `suite-passed`, answer [answer], 105 lines of code, 324,262 tokens and 140.8 s of wall time.

## Limits

- The thinking entries are terse, so the reasons for the category and the choice not to share the mapping are partly inferred from what the code does (`T14`, `T31`).
- The transcript cuts the command of the independent check, so only its result is shown (`T49`, `T50`, `PLAN.md:109`).
- The first entry warns that the model metadata for `glm-5.4` was not found (`T1`).
- The record counts 4 test runs and 1 turn. The record does not say what these are in the transcript's terms (`T34`).
