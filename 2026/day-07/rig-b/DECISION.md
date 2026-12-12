---
principle: dependency-driven propagation (topological evaluation of a definition graph)
category: graph search
principle_part2: Gauss-Jordan elimination of a sparse integer linear system
category_part2: constraint solving
catalog_version: unrecorded
---

## Plan check

This record covers Part 2. The plan checked is the `Part 2` section of `PLAN.md` (`PLAN.md:136`), which has its own parts for the design change, new edge cases and tests (`PLAN.md:149`, `PLAN.md:203`, `PLAN.md:218`), and the Part 2 self-test (`PLAN.md:281`). Part 1's sections stand unchanged above it and Part 1's code is still in the library (`common/src/lib.rs:191`). The section was written once, after a study of the input and before any Rust code for this part (`T29`, `T32`, `T36`).

### Sections

- `Approach`: followed. The instructions are treated as one linear system and solved exactly (`PLAN.md:146`); `build_system` turns every rule into an equation and eliminates (`common/src/lib.rs:330`).
- `Input`: followed. Parsing is unchanged (`PLAN.md:163`); `locate_exact` calls the Part 1 `parse` (`common/src/lib.rs:397`).
- `Data structures`: departed, in one detail. The row type is as planned: sorted terms, no zeros, two right-hand sides, content made primitive (`PLAN.md:165`, `common/src/lib.rs:203`, `common/src/lib.rs:243`). The pivot rows and the map from variable to pivot row are as planned (`PLAN.md:168`, `common/src/lib.rs:306`). The plan says the name table is the same one as Part 1, keyed by string slices (`PLAN.md:170`); the build keys it by owned strings (`common/src/lib.rs:305`, `common/src/lib.rs:331`).
- `Algorithm`: followed. Each new row is reduced by the pivots already present (`PLAN.md:176`, `common/src/lib.rs:354`); an empty row is redundant if its right-hand side is zero and an error otherwise (`PLAN.md:181`, `common/src/lib.rs:364`); the pivot is the term of smallest absolute coefficient, ties to the lowest id (`PLAN.md:183`, `common/src/lib.rs:372`); the new pivot is cleared from every stored row (`PLAN.md:185`, `common/src/lib.rs:383`); a query needs a one-term row whose coefficient divides both right-hand sides (`PLAN.md:187`, `common/src/lib.rs:316`, `common/src/lib.rs:321`). Arithmetic is checked, so an overflow is an error (`PLAN.md:171`, `common/src/lib.rs:263`). Cost: the plan says well under 10^6 term operations and a few milliseconds at most (`PLAN.md:191`); the binary alone ran in about 0.004 s (`PLAN.md:296`, `T58`).
- `Edge cases`: followed. A determined name that is not a lattice point is an error only when asked for (`PLAN.md:205`, `common/src/lib.rs:321`). An underdetermined name is an error only when asked for (`PLAN.md:209`, `common/src/lib.rs:316`). An inconsistency anywhere is an error (`PLAN.md:211`, `common/src/lib.rs:366`). A rule that names its own target merges into one term (`PLAN.md:214`, `common/src/lib.rs:221`).

### Planned tests

- Test 1 (Part 1), the worked example and its intermediates: found as two tests, passed (`PLAN.md:105`, `common/src/lib.rs:426`, `common/src/lib.rs:431`, `T52`).
- Test 2 (Part 1), the text's small illustration: found, passed (`PLAN.md:118`, `common/src/lib.rs:438`, `T52`).
- Test 3 (Part 1), parsing: found, passed (`PLAN.md:121`, `common/src/lib.rs:445`, `T52`).
- Test 4 (Part 1), a consistent duplicate: found, passed (`PLAN.md:123`, `common/src/lib.rs:464`, `T52`).
- Test 5 (Part 1), a conflicting duplicate: found, passed (`PLAN.md:125`, `common/src/lib.rs:470`, `T52`).
- Test 6 (Part 1), an unresolvable cycle: found, passed (`PLAN.md:129`, `common/src/lib.rs:477`, `T52`).
- Test 7 (Part 1), an odd midpoint: found, passed (`PLAN.md:131`, `common/src/lib.rs:483`, `T52`).
- Test 8 (Part 1), the binary on the real input: not found as a test. The binary now prints the Part 2 answer (`PLAN.md:133`, `PLAN.md:310`).
- Test 9, Part 1's example through the linear solver: found, passed (`PLAN.md:224`, `common/src/lib.rs:491`, `T52`).
- Test 10, a backward offset: found, passed (`PLAN.md:227`, `common/src/lib.rs:500`, `T52`).
- Test 11, a backward midpoint: found, passed (`PLAN.md:229`, `common/src/lib.rs:506`, `T52`).
- Test 12, two midpoints that share an endpoint, the pattern of the real input: found, passed (`PLAN.md:231`, `common/src/lib.rs:512`, `T52`).
- Test 13, an undetermined target: found, passed (`PLAN.md:235`, `common/src/lib.rs:523`, `T52`).
- Test 14, inconsistent instructions: found, passed (`PLAN.md:236`, `common/src/lib.rs:530`, `T52`).
- Test 15, an unrelated name that is not a lattice point does no harm: found, passed (`PLAN.md:238`, `common/src/lib.rs:537`, `T52`).
- Test 16, a target that is not a lattice point: found, passed (`PLAN.md:241`, `common/src/lib.rs:545`, `T52`).
- Test 17, rules that name their own target: found, passed (`PLAN.md:243`, `common/src/lib.rs:552`, `T52`).
- Test 18, the binary on the real input, with the shovel cross-check: not found as a test. Both were run by hand, and both gave the expected lines (`PLAN.md:245`, `T58`, `T62`).

### Added tests

- None. The library holds 17 tests, the 8 from Part 1 and the 9 the plan numbers 9 to 17 (`PLAN.md:284`, `T52`).

### Departures

- Reported: names are interned through a nested function and not a closure, after a borrow error (`PLAN.md:305`, `common/src/lib.rs:332`, `T45`, `T46`).
- Reported: test 18's cross-check of the shovel was a temporary edit to the binary and not a permanent test (`PLAN.md:308`, `T59`, `T62`).
- Reported: the binary prints only the Part 2 answer (`PLAN.md:310`, `day07/src/main.rs:12`).
- Unreported: the name table owns its strings where the plan names string slices (`PLAN.md:170`, `common/src/lib.rs:305`). The behaviour is the same.

### Gaps

- A target that no line mentions. The plan lists the case and not its outcome (`PLAN.md:216`); the builder returns the same "not determined" error (`common/src/lib.rs:314`). No test covers it.
- The order in which rows enter the elimination. The plan says "for each new row" (`PLAN.md:176`); the builder takes file order (`common/src/lib.rs:339`).
- Whether the pivot coefficient stays positive after later eliminations. The plan states it as an invariant of a row (`PLAN.md:167`); the builder sets the sign once, when the row becomes a pivot (`common/src/lib.rs:377`).
- Whether the real-input check is a test or a manual run. The plan calls it a check of the binary (`PLAN.md:245`); the builder kept it out of the suite so the suite does not need the input file (`T53`, `T59`).

## Design problem

The rig first asked what the target is. It considered that the points might draw a letter and that the answer might be its centre, against the plain reading that one location carries that name (`T7`). The input has exactly one line defining the name, as a midpoint of two others (`PLAN.md:138`, `T9`), and the rig took the plain reading.

Forward propagation cannot reach it, because one of the two endpoints is never defined (`PLAN.md:140`, `T10`). The rig found the one other line that mentions that endpoint: a second definition of a midpoint whose first definition shares the other endpoint (`T12`). Two equations with one shared unknown endpoint, subtracted, say that the two remaining endpoints are equal, although the shared endpoint and the midpoint itself stay unknown (`PLAN.md:141`, `T13`).

It then measured before designing. A script counted 915 names, 811 equations, 306 names never defined, 196 names defined more than once, and a connected component around the target of 765 names and 661 equations (`T15`). An exact elimination in the script gave rank 811, 615 determined names, the target at [answer], the shovel at Part 1's value, a largest coefficient of 4, and two determined names with half-integer coordinates (`T18`, `T24`). Solving one unknown at a time in both directions resolved 297 names and not the target (`T21`, `PLAN.md:144`).

The forces it named: the step that fixes the target needs two equations combined, so no local rule finds it (`PLAN.md:145`); dense elimination over all unknowns would be heavy and exact fractions could grow (`T13`); x and y share coefficients (`PLAN.md:152`); two names are fixed at half-integers and are not on the target's path (`PLAN.md:205`); many names are free (`PLAN.md:209`).

The options it saw: backward propagation one unknown at a time (measured, not enough, `T21`); elimination modulo a prime (named, `T13`); exact rational elimination (named, `T13`); and fraction-free integer elimination on sparse rows with greatest common divisors divided out (chosen, `T16`, `PLAN.md:174`).

## Cues

- The puzzle gives no example for this part, so every Part 2 test is hand-built or reuses Part 1's example (`PLAN.md:220`).
- The one defining line of the target and its undefined endpoint (`PLAN.md:139`, `PLAN.md:140`).
- The pair of midpoint definitions that share an endpoint (`PLAN.md:141`). The plan builds test 12 on this pattern (`PLAN.md:231`).
- The script's count that coefficients never exceeded 4 (`PLAN.md:172`, `T18`). It supports integer rows without big numbers.
- The two half-integer names (`T24`). They led to the rule that only the name asked for must be a lattice point, and to dropping Part 1's eager error on an odd midpoint (`PLAN.md:207`, `T25`).
- The script's rank equal to the number of rules (`PLAN.md:212`). It shows the real input holds no contradiction, so treating one as an error costs nothing.

## Design decisions

- Model each rule as one equation with at most three terms and a two-component right-hand side (`PLAN.md:151`, `common/src/lib.rs:343`).
- Keep rows as sorted lists of integer terms, so combining two rows is a merge (`T25`, `common/src/lib.rs:267`).
- Stay in integers. A row is replaced by a multiple of itself minus a multiple of the pivot row, then divided by the greatest common divisor of all its numbers (`PLAN.md:177`, `common/src/lib.rs:260`, `common/src/lib.rs:298`).
- Eliminate incrementally and keep the stored rows fully reduced, so one pass over a new row's pivot variables is enough (`PLAN.md:179`, `common/src/lib.rs:360`).
- Choose the pivot with the smallest absolute coefficient to limit growth (`PLAN.md:184`, `common/src/lib.rs:375`).
- A name is determined exactly when it is a pivot and its row has one term (`PLAN.md:159`, `common/src/lib.rs:316`).
- Scan all pivot rows for each new pivot and keep no index of occurrences, because the size is small (`T25`, `common/src/lib.rs:383`).
- Errors only for the name asked for, except inconsistency, which is always an error (`PLAN.md:207`, `PLAN.md:211`).

## Alternatives

- Backward propagation, one unknown at a time. The script resolved 297 names and left the target unknown (`T21`); the plan gives the reason, that the key step needs two equations at once (`PLAN.md:144`).
- Elimination modulo a prime. Named as appealing against fraction growth (`T13`). The rig moved to fraction-free integers once the script showed small coefficients (`T16`, `T18`); the evidence gives no further reason.
- Solving only the component around the target. Considered, since most of the system is irrelevant (`T13`). The plan eliminates all rules; the component held 661 of the 811 equations (`T15`).
- A permanent test on the real input. Weighed and set aside as fragile (`T53`, `T59`).

## Departures

The build follows the plan in approach, input, algorithm and edge cases. The one difference in data structures is the key type of the name table, which the self-test does not mention (`PLAN.md:170`, `common/src/lib.rs:305`). The reported departures are a borrow-checker change, a manual cross-check and the binary's switch to Part 2 (`PLAN.md:304`).

## Tests and self-test

- Red: the nine Part 2 tests failed against stubs, the eight Part 1 tests passed (`T39`, `T41`, `PLAN.md:286`).
- One build failed on a borrow error (`T45`); the run record counts one failed build ([run record](../../../records/day-07-part-2-i140-rig-b-r1.jsonl)).
- Green: 17 passed, 0 failed (`T52`, `PLAN.md:284`).
- Mutation check: four guards were disabled one at a time, the one-term check, the lattice check, the inconsistency check and the back-elimination. Each turned two Part 2 tests red, and the code was restored (`T62`, `PLAN.md:289`).
- Release run on the real input: stdout is exactly `[answer]` and a newline, exit code 0, 0.049 s through cargo and about 0.004 s for the binary alone (`T58`, `PLAN.md:293`).
- Cross-checks: the linear solver gives Part 1's shovel on the real input (`T62`, `PLAN.md:298`), and the answer matches the exploration script (`T18`, `T60`).
- No warnings from build or test (`T66`).
- Run record: 524 lines of code, 507,420 tokens (21,163 output), 201.1 s wall time, 6 test runs, 1 failed build, verdict consensus, answer [answer], model claude-opus-5-5 on the pi harness ([run record](../../../records/day-07-part-2-i140-rig-b-r1.jsonl)).

## Limits

- The exploration scripts lived outside the workspace and are not in the crate (`PLAN.md:300`); the counts of 915, 811, 306, 196, 615 and 297 rest on `T15`, `T18` and `T21`.
- input.txt is not in the crate, so no count and no answer can be rerun.
- The transcript gives the thinking as summaries. Why fraction-free integers were preferred to a prime field is not argued; the summaries show only the order of the two ideas (`T13`, `T16`).
- The overflow guard was never triggered and no test triggers it (`common/src/lib.rs:208`).
- The catalog version is not in the evidence.
