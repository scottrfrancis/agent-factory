---
principle: modular distance on a period-6 cycle
category: simulation
catalog_version: unrecorded
principle_part2: greedy selection of the furthest available colour
category_part2: sorting and selection
---

# Day 2, Part 2: rig-d decision record

The run record is [day-02-part-2-i39-rig-d-r1.jsonl](../../../records/day-02-part-2-i39-rig-d-r1.jsonl). The catalog version is not in the evidence, so the front matter marks it unrecorded. This record checks the Part 2 section of the plan (`PLAN.md:145`). Part 1's `parse`, `distance` and `travel` are reused unchanged (`common/src/lib.rs:30`, `common/src/lib.rs:49`, `common/src/lib.rs:57`).

## Plan check

### Sections

- Approach: followed. The plan picks, among the colours still unused, the one that maximises the distance, and argues that the distance map is a bijection onto 1 to 6, so there are no ties and no search (`PLAN.md:147`, `PLAN.md:156`, `PLAN.md:163`). The code walks backwards from the current colour and takes the first with a count (`common/src/lib.rs:79`, `common/src/lib.rs:87`).
- Input: followed. `parse` is unchanged and the result is compressed at once to a count table (`PLAN.md:174`, `common/src/lib.rs:101`, `common/src/lib.rs:71`).
- Data structures: departed. The plan lists `[usize; PERIOD]` counts, a `u8` `here`, a `usize` running total and a `Vec<u8>` of the arrangement (`PLAN.md:179`, `PLAN.md:181`, `PLAN.md:182`, `PLAN.md:183`). The code has the counts, `here` and the vector, and has no running total: the total comes from `travel` over the vector (`common/src/lib.rs:101`, `common/src/lib.rs:102`, `common/src/lib.rs:[puzzle example removed]`, `common/src/lib.rs:115`).
- Algorithm: departed in form, same cost. The plan loops while `remaining > 0`, adds `distance(here, to)` to a total, and prints the total (`PLAN.md:189`, `PLAN.md:195`, `PLAN.md:197`). The code loops `while let Some(to) = best_from(...)` and scores the vector with `travel` (`common/src/lib.rs:104`, `common/src/lib.rs:115`). The plan's cost is at most 6 probes per instruction, O(6n) time and O(n) space (`PLAN.md:199`). The code has the same cost: 6 probes in `best_from` and one vector of the program's length (`common/src/lib.rs:89`, `common/src/lib.rs:[puzzle example removed]`).
- Edge cases: followed. The standing colour wins while it lasts, no ties, a missing `g` is skipped, one colour left costs 6 each, an empty program gives `None` and 0, and the arrangement is a permutation (`PLAN.md:204`, `PLAN.md:207`, `PLAN.md:209`, `PLAN.md:211`, `PLAN.md:213`, `PLAN.md:217`). The tests cover them (`common/tests/day02.rs:126`, `common/tests/day02.rs:137`, `common/tests/day02.rs:174`, `common/tests/day02.rs:179`).

### Planned tests

The plan lists 16 rows in two tables (`PLAN.md:224`, `PLAN.md:238`). The suite maps them to 12 test functions.

- Rows 1 and 2, `rybryb` as `rrbbyy` and 32, and [puzzle example removed] as [puzzle example removed] and 33: found, passed (`PLAN.md:226`, `PLAN.md:227`, `common/tests/day02.rs:106`, `common/tests/day02.rs:111`, `T64`).
- Rows 3 and 4, [puzzle example removed] as 55 and [puzzle example removed] as [puzzle example removed]: found, passed (`PLAN.md:228`, `PLAN.md:229`, `common/tests/day02.rs:116`, `common/tests/day02.rs:121`, `T64`).
- Row 5, empty program: found, passed (`PLAN.md:230`, `common/tests/day02.rs:126`, `T64`).
- Rows 6 and 7, `r` as 6 and `o` as 1: found as `part2_single_instructions`, passed (`PLAN.md:231`, `PLAN.md:232`, `common/tests/day02.rs:131`, `T64`).
- Row 8, [puzzle example removed] as 35: found, passed (`PLAN.md:233`, `common/tests/day02.rs:137`, `T64`).
- Row 9, [puzzle example removed] rearranged as 25: found, passed (`PLAN.md:234`, `common/tests/day02.rs:142`, `T64`).
- Rows 10 and 11, `counts` of `rybryb` and of the empty program: found as `counts_tally_by_colour`, passed (`PLAN.md:240`, `PLAN.md:241`, `common/tests/day02.rs:147`, `T64`).
- Rows 12 to 14, `best_from` on three planned cases: found in `best_from_prefers_the_furthest_available_colour`, passed (`PLAN.md:242`, `PLAN.md:243`, `PLAN.md:244`, `common/tests/day02.rs:154`, `T64`).
- Row 15, `best_from` with no instructions is `None`: found, passed (`PLAN.md:245`, `common/tests/day02.rs:174`, `T64`).
- Row 16, `counts(&rearrange(p)) == counts(p)`: found as `rearrangement_preserves_the_multiset`, passed on six programs, two more than planned (`PLAN.md:246`, `common/tests/day02.rs:179`, `T64`).

### Added tests

- None as test functions. The suite is Part 1's 11 tests plus the 12 above, and `cargo test` reports 23 passed (`PLAN.md:253`, `T64`).
- Extra assertions inside planned tests, reported by the rig: the green-origin `best_from` ladder, `counts_of("groovyyoyo")`, and a check in the helper that `rearranged_total(p) == travel(&rearrange(p))` (`PLAN.md:295`, `common/tests/day02.rs:101`, `common/tests/day02.rs:149`, `common/tests/day02.rs:162`).

### Departures

- Reported: one red test was the rig's own wrong expectation, `best_from(GREEN, "vy")` as violet; yellow is 5 away and violet 2. The assertion was fixed and the code was not (`PLAN.md:282`, `common/tests/day02.rs:165`, `T58`, `T59`).
- Reported: the loop is `while let Some(to) = best_from(...)` and not a `remaining` counter, so the empty program needs no special case (`PLAN.md:287`, `common/src/lib.rs:104`).
- Reported: `counts` reduces indices mod `PERIOD` as a defence (`PLAN.md:291`, `common/src/lib.rs:74`).
- Reported: both `input.txt` copies were missing and were re-created (`PLAN.md:293`, `T66`, `T69`).
- Reported: assertions beyond the plan's tables (`PLAN.md:295`).
- Unreported: the plan accumulates `total += distance(here, to)` in the loop, and the code has no accumulator and scores with `travel` (`PLAN.md:195`, `common/src/lib.rs:115`).
- Unreported: the plan, written at `T30`, says the DP check held "for random multisets". The random check ran later, at `T101`, to make the claim true (`PLAN.md:170`, `PLAN.md:172`, `T30`, `T99`, `T101`, `T102`).

### Gaps

- The plan does not say how the red state is made. The build added `unimplemented!()` stubs for the four new functions (`PLAN.md:250`, `T32`, `T33`).
- The plan does not say how the binary handles a read or parse error. The binary uses `expect`, so it panics (`day02/src/main.rs:4`, `day02/src/main.rs:5`).
- The plan does not say what happens when `input.txt` is absent. The build copied it into two places (`PLAN.md:262`, `T66`, `T69`).
- The plan does not name the independent check. The build wrote a Node script, because `python3` was missing (`T15`, `T17`, `T20`, `T76`, `PLAN.md:267`).

## Cues

- The multiset is all that is given, and each move picks the furthest available colour (`PLAN.md:147`, `PLAN.md:150`).
- The puzzle quotes two rearranged programs, so the rig wanted the vector to compare them literally (`PLAN.md:183`, `T13`).
- The real input has 244 `r` and no `g`, so the arrangement starts with a long run of `r` (`PLAN.md:205`, `PLAN.md:209`, `T77`).
- A hand check of [puzzle example removed] first looked wrong, and the rig found it had miscounted the letters (`T13`).

## Design decisions

- Walk backwards from the current colour so the first colour with a count is the unique furthest, with no comparison and no tie-break (`PLAN.md:160`, `PLAN.md:166`, `common/src/lib.rs:79`, `common/src/lib.rs:89`).
- Keep the arrangement as a `Vec<u8>` so the share of code with Part 1 is one path, `travel` over the vector, and so the quoted programs can be tested (`PLAN.md:183`, `PLAN.md:185`, `common/src/lib.rs:114`).
- Make `best_from` a separate function returning an `Option`, and test it alone (`common/src/lib.rs:87`, `common/tests/day02.rs:154`).
- Label Part 2 `sorting and selection`. The thinking weighs the category list and picks it because a selection is made at each step (`PLAN.md:5`, `T25`).
- Print only Part 2's answer, as the task asked (`PLAN.md:264`, `day02/src/main.rs:6`, `T13`).

## Alternatives

- Searching or dynamic programming over `(counts, here)`: checked but not used. The DP matched greedy on the examples and on 400 random multisets (`PLAN.md:170`, `PLAN.md:276`, `PLAN.md:278`, `T24`, `T102`).
- A total-only variant: the plan says it runs in O(1) extra space and was not chosen, for the two reasons above (`PLAN.md:186`).
- A loop with a `remaining` counter: replaced by `while let` (`PLAN.md:190`, `common/src/lib.rs:104`).

## Departures

- The code scores through `travel` and has no total accumulator (`common/src/lib.rs:115`).
- The loop ends on `None`, not on a counter (`common/src/lib.rs:104`).
- A test expectation was corrected, not the code (`T58`, `T59`).

## Tests and self-test

- Red: the 12 new tests failed with `not implemented` and Part 1's 11 passed (`PLAN.md:250`, `T50`, `T51`).
- Green: 23 passed (`PLAN.md:253`, `T64`).
- The binary printed `[answer]\n` with empty stderr and exit 0, in 0.019 s through `cargo run` (`PLAN.md:257`, `T73`).
- A Node script that builds [puzzle example removed] x 1200 and scans forward gave `[answer]`, ending on orange at position [answer], and the argmax distance was unique at all 950 steps (`PLAN.md:267`, `PLAN.md:272`, `T77`).
- The run record shows verdict `suite-passed`, answer [answer], 274 lines of code, tokens recorded as 0, and 501.1 s of wall time.

## Limits

- The record's token count is 0, so the token use is not known.
- The DP and the 400-multiset check are in throwaway scripts under `/tmp`, not in the crate. Only the transcript shows them (`T24`, `T101`, `T102`).
- The record counts 9 test runs and 78 turns. The record does not say what they are in the transcript's terms.
- The run record gives `coder` as the model, and the evidence does not show what sits behind the name.
