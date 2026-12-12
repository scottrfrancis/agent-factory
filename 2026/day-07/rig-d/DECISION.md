---
principle: memoized topological resolution of a dependency DAG
category: graph search
principle_part2: exact-rational Gauss-Jordan elimination on a sparse linear system
category_part2: constraint solving
catalog_version: unrecorded
---

## Plan check

This record covers Part 2. The plan checked is the `Part 2` section of `PLAN.md` (`PLAN.md:154`), with its parts on what changes (`PLAN.md:156`), the design (`PLAN.md:197`) and the tests (`PLAN.md:229`). Part 1's five sections stand above it (`PLAN.md:10`, `PLAN.md:31`, `PLAN.md:50`, `PLAN.md:64`, `PLAN.md:85`).

The plan has no self-test for Part 2. Its `Self-test` section still describes Part 1's run: 12 tests and Part 1's answer (`PLAN.md:283`, `PLAN.md:300`). The session was stopped by the wall clock while the rig was repairing a cross-check script, before it wrote the Part 2 entry it had announced (`T185`, `T197`). The run record holds no answer ([run record](../../../records/day-07-part-2-i140-rig-d-r1.jsonl)). The code was complete by then: all tests passed and the binary printed its line (`T184`).

### Sections

- `Approach`: followed. Every instruction becomes an equation, none is discarded, and resolution becomes elimination (`PLAN.md:171`, `PLAN.md:178`); `from_defs` builds one equation per instruction (`common/src/linear.rs:178`) and `solve_linear` runs the elimination for the target (`common/src/lib.rs:245`).
- `Input`: followed. The plan changes nothing in parsing; `solve_linear` calls Part 1's `parse_input` (`PLAN.md:219`, `common/src/lib.rs:246`).
- `Data structures`: followed. An exact rational on 128-bit integers with checked arithmetic (`PLAN.md:201`, `common/src/linear.rs:24`, `common/src/linear.rs:95`); an equation with integer terms and a pair of right-hand sides (`PLAN.md:205`, `common/src/linear.rs:139`); names interned from string slices, including names used only as operands (`PLAN.md:207`, `common/src/linear.rs:171`); a working row as a hash map from variable to rational with one right-hand side (`PLAN.md:211`, `common/src/linear.rs:155`). One signature differs: the plan writes `System::solve(axis)`, the code has `solve()` call a per-axis `reduce` twice (`PLAN.md:210`, `common/src/linear.rs:235`, `common/src/linear.rs:283`).
- `Algorithm`: followed. Rows are taken in order of increasing term count (`PLAN.md:211`, `common/src/linear.rs:301`); the pivot is the variable of the row that lives in the fewest other rows (`PLAN.md:212`, `common/src/linear.rs:312`); the row is scaled to a unit pivot and the pivot is cleared from every other row (`PLAN.md:189`, `common/src/linear.rs:316`, `common/src/linear.rs:327`); the elimination runs once per axis (`PLAN.md:188`, `common/src/linear.rs:238`). A location is known exactly when its row is the singleton of its own name (`PLAN.md:191`, `common/src/linear.rs:274`). Cost: the plan gives no operation count; it gives measured fill-in, a largest row of 6 terms and magnitudes near 5.5 x 10^5 (`PLAN.md:213`). The binary ran in about 15 ms a run (`T187`, `T188`).
- `Edge cases`: followed. The plan states them as error variants (`PLAN.md:223`): contradictory instructions (`common/src/linear.rs:350`), a target not uniquely determined (`common/src/linear.rs:393`), a target determined but fractional (`common/src/linear.rs:398`) and overflow (`common/src/linear.rs:97`). Names never defined are unknowns and not errors (`PLAN.md:208`, `common/src/linear.rs:224`).

### Planned tests

- Test 1 (Part 1), `puzzle_example`: found, passed (`PLAN.md:110`, `common/src/lib.rs:323`, `T184`).
- Test 2 (Part 1), `parses_three_instruction_forms`: found, passed (`PLAN.md:122`, `common/src/lib.rs:330`, `T184`).
- Test 3 (Part 1), `nested_midpoints`: found, passed (`PLAN.md:127`, `common/src/lib.rs:359`, `T184`).
- Test 4 (Part 1), `file_order_irrelevant`: found, passed (`PLAN.md:130`, `common/src/lib.rs:366`, `T184`).
- Test 5 (Part 1), `cycle_reported`: found, passed (`PLAN.md:132`, `common/src/lib.rs:376`, `T184`).
- Test 6 (Part 1), `unknown_reference_reported`: found, passed (`PLAN.md:134`, `common/src/lib.rs:385`, `T184`).
- Test 7 (Part 1), `real_input_yields_single_coord_pair`: found, passed (`PLAN.md:136`, `day07/tests/real_input.rs:4`, `T184`).
- Test 8 (Part 1), `every_instruction_line_parses`: found, passed (`PLAN.md:140`, `day07/tests/real_input.rs:26`, `T184`).
- Test 9 (Part 1), the two restatement tests: found, passed (`PLAN.md:143`, `day07/tests/real_input.rs:15`, `day07/tests/real_input.rs:38`, `T184`).
- Test 10 (Part 1), `restatement_conflicts_detects_contradictions`: found, passed (`PLAN.md:147`, `common/src/lib.rs:394`, `T184`).
- Test 11 (Part 1), `pinned_answer`: found, passed (`PLAN.md:151`, `day07/tests/real_input.rs:49`, `T184`).
- Test 12, `pinned_only_by_redundancy`: found, passed (`PLAN.md:235`, `common/src/linear.rs:491`, `T169`).
- Test 13, `fraction_is_reported_not_truncated`: found, passed (`PLAN.md:247`, `common/src/linear.rs:502`, `T169`).
- Test 14, `underdetermined_target_reported`: found, passed (`PLAN.md:250`, `common/src/linear.rs:513`, `T169`).
- Test 15, `contradictions_are_reported`: found, passed (`PLAN.md:252`, `common/src/linear.rs:521`, `T169`).
- Test 16, `rational_arithmetic_is_exact`: found, passed (`PLAN.md:255`, `common/src/linear.rs:535`, `T169`).
- Test 17, `linear_solver_agrees_with_chain_resolver`: found as two tests, one on the example and one on the real input; both passed (`PLAN.md:258`, `common/src/linear.rs:558`, `day07/tests/real_input.rs:125`, `T169`, `T184`).
- Test 18, `real_x_yields_single_coord_pair`: found, passed (`PLAN.md:262`, `day07/tests/real_input.rs:64`, `T184`).
- Test 19, `restatements_are_what_pin_x`: found, passed (`PLAN.md:265`, `day07/tests/real_input.rs:75`, `T184`).
- Test 20, `pinned_values_satisfy_every_pinned_equation`: found, passed, with a weaker bound than planned. The plan asks that at least 700 equations be re-verified; the test asks for 400, after the first run found 511 (`PLAN.md:269`, `day07/tests/real_input.rs:104`, `T164`).
- Test 21, `most_of_the_reachable_map_is_pinned`: found, passed (`PLAN.md:271`, `day07/tests/real_input.rs:112`, `T184`).
- Test 22, `pinned_answer_part2`: found, passed (`PLAN.md:274`, `day07/tests/real_input.rs:134`, `T164`).

### Added tests

- `restatements_are_what_pin_x_in_a_microcosm`, a small hand-built version of test 19 in the library: passed (`common/src/linear.rs:580`, `T169`). The plan does not list it.

### Departures

- Reported: none for Part 2. The plan's list of departures is Part 1's (`PLAN.md:302`), and no Part 2 self-test was written.
- Unreported: the bound in test 20 was lowered from 700 to 400. The rig noted that the plan's text should be updated too, and the plan still says 700 (`T164`, `PLAN.md:270`, `day07/tests/real_input.rs:104`).
- Unreported: test 22 was written with the answer already in it, taken from the Perl prototypes, and passed on its first run (`T161`, `T164`). The plan says it was added after the self-test established the value (`PLAN.md:275`), and there is no Part 2 self-test.
- Unreported: one test was added beyond the list (`common/src/linear.rs:580`), and test 17 was split in two (`common/src/linear.rs:558`, `day07/tests/real_input.rs:125`).
- Unreported: the `Self-test` section was left describing Part 1, with 12 tests and Part 1's answer, while the suite holds 25 tests and the binary prints Part 2's answer (`PLAN.md:283`, `PLAN.md:300`, `T170`, `day07/src/main.rs:5`).
- Unreported: `solve` takes no axis argument (`PLAN.md:210`, `common/src/linear.rs:235`).

### Gaps

- Cost. The plan gives measured fill-in and no bound on the work (`PLAN.md:213`). The builder's pivot choice counts, for each candidate variable, the rows that contain it by scanning all rows (`common/src/linear.rs:356`).
- Ties. The plan orders rows by term count and picks the variable in the fewest other rows (`PLAN.md:211`) but does not say how ties fall; the builder uses a stable sort and the lowest variable index (`common/src/linear.rs:301`, `common/src/linear.rs:309`).
- A target pinned on one axis only. The plan's criterion is stated per axis (`PLAN.md:188`); the builder reports the target as unpinned if either axis lacks a value (`common/src/linear.rs:394`).
- A target that no line mentions. The builder reuses Part 1's unknown-name error (`common/src/linear.rs:392`).
- What the binary does on an error. The plan says the binary calls the solver (`PLAN.md:220`); the builder lets it panic through `expect` (`day07/src/main.rs:5`).

## Design problem

The rig started from what Part 1 had done. Its Part 1 walks backward from the target through one definition per name, keeping the first definition of a repeated name. Following the new target that way reaches only 8 locations, and 4 of them are never defined anywhere, so the walk ends on an unknown name with no anchor in sight (`PLAN.md:160`, `T44`, `T45`). The rig also notes that a demand-driven walk refuses cycles, and the target's neighbourhood closes up only if one may solve for an operand (`PLAN.md:165`).

Before settling on a reading it checked others. It plotted the 233 resolved points to see whether they draw a shape, and they do not (`T56`, `T57`). It checked that the input holds only the three line forms, so there is no hidden text (`T59`, `T60`).

It then measured the linear reading. Propagation one unknown at a time, in both directions, pins 297 names and not the target (`T86`, `T87`). Elimination modulo a prime gives rank 811, 104 free variables per axis, 615 names pinned on each axis, Part 1's answer for the shovel and a value for the target (`T96`). The component that contains the target has 765 names and 661 equations (`T84`). The same result came out under four different primes (`T104`).

The decisive measurement is about the repeated names. Re-solving with only the first definition of each name, which is Part 1's view of the input, leaves the target a free variable; with all 811 instructions it is pinned (`T101`, `T102`, `PLAN.md:175`). The 202 lines that Part 1 threw away are what make Part 2 solvable (`PLAN.md:172`).

The forces it named: the solver must work on the whole instruction set, not a spanning tree of it (`PLAN.md:176`); the answer must be exact so it can be asserted as an integer and not rounded (`PLAN.md:203`); no big-integer crate is available, so the arithmetic must fit machine integers (`T96`); and "known" needs a criterion that does not depend on a walk reaching an anchor (`PLAN.md:193`).

The options it saw for the arithmetic: fraction-free integer elimination, set aside because the entries are minors of the matrix and could be huge; a prime field plus some independent exact argument, set aside because the argument for uniqueness is subtle; and rationals on 128-bit integers with checked operations, chosen after a Perl prototype showed that no numerator or denominator exceeds 547,840 (`T96`, `T98`, `T99`).

## Cues

- The target's line and the four undefined names within three steps of it (`PLAN.md:161`).
- A name defined twice as a midpoint with one shared endpoint (`PLAN.md:166`, `T38`).
- The count of restatements, 811 lines for 609 names (`PLAN.md:172`, `PLAN.md:266`).
- The prototype's result that first definitions alone leave the target free (`T101`). The plan turns it into test 19 (`PLAN.md:265`).
- The small magnitudes in the exact prototype (`T98`). They license 128-bit rationals.
- The sparse result of elimination, rows of at most 5 or 6 terms (`T96`). It licenses hash-map rows and a full scan per pivot.

## Design decisions

- A new module beside Part 1's code, which stays untouched (`PLAN.md:199`, `common/src/lib.rs:10`).
- Multiply the midpoint rule by two, so every input coefficient is an integer and fractions appear only through elimination (`PLAN.md:186`, `common/src/linear.rs:190`).
- Exact rationals with checked operations, so an overflow is an error and never a wrong number (`PLAN.md:202`, `common/src/linear.rs:119`).
- Full row reduction, each pivot cleared from all other rows, so the singleton row is the whole criterion for "known" (`PLAN.md:189`, `common/src/linear.rs:324`).
- A fill-reducing order: shortest rows first, then the variable present in the fewest other rows (`PLAN.md:211`, `common/src/linear.rs:297`).
- One elimination per axis over a shared system (`PLAN.md:188`, `common/src/linear.rs:238`).
- Four distinct errors for the four ways to have no answer (`PLAN.md:223`, `common/src/lib.rs:53`).
- A checker that substitutes every pinned value back into every equation whose names are all pinned (`PLAN.md:217`, `common/src/linear.rs:416`).
- Keep Part 1's resolver as an independent method for the shovel and test that the two agree (`PLAN.md:220`, `day07/tests/real_input.rs:125`).
- A helper that keeps only first definitions, used by a test to show that the restatements are what pin the target (`common/src/linear.rs:463`, `day07/tests/real_input.rs:80`).

## Alternatives

- Part 1's walk with the new target. It ends on undefined names (`PLAN.md:162`).
- Propagation one unknown at a time. Measured at 297 names, target not reached (`T86`).
- A shape drawn by the points. Plotted and dismissed (`T57`).
- Fraction-free elimination and a prime field. Both weighed in one passage and set aside for the reasons given under `Design problem` (`T96`).
- Solving both axes in one pass with a two-part right-hand side. The plan notes the shared matrix and chooses to run the elimination twice (`PLAN.md:188`); the evidence gives no reason.

## Departures

The code follows the Part 2 design. What left the plan is in the tests and in the record of the work: a lowered bound, an added test, a split test, an answer pinned before the Rust code had produced it, and a self-test that was never written (`PLAN.md:270`, `common/src/linear.rs:580`, `T161`, `PLAN.md:283`). None of it is reported, because the place where it would be reported does not exist.

## Tests and self-test

- Red: with the new functions stubbed, 7 Part 2 unit tests failed and Part 1's 7 passed (`T147`, `T148`).
- The implementation needed two compile fixes (`T151`, `T152`).
- First green run but one: test 20 failed on its bound, 511 equations against a planned 700 (`T164`).
- Green: 25 tests, 14 in the library and 11 on the real input, 0 failed (`T169`, `T170`, `T184`).
- Release run on the real input: prints `[answer]` from both working directories; the bytes are the answer and a newline; 200 runs took 3.0 s, about 15 ms each (`T184`, `T187`, `T188`).
- Cross-checks outside the build: Perl prototypes over a prime field under four primes and over exact rationals give the same target and the same shovel (`T98`, `T104`); a rewritten Perl script reports 615 names pinned per axis, rank 811 and no contradiction (`T193`). The script's last part, a substitution check with random free values, was broken when the run stopped (`T194`, `T197`).
- There is no Part 2 self-test in the plan (`PLAN.md:277`).
- Run record: 1041 lines of code, token counts recorded as 0, 2700.5 s wall time, 6 test runs, verdict stopped: WallClock, no answer recorded, model coder on the claude-code harness ([run record](../../../records/day-07-part-2-i140-rig-d-r1.jsonl)).

## Limits

- The transcript carries no times, so the evidence does not show how the 2700 seconds were spent.
- The Perl prototypes and the cross-check script are not in the crate; their results rest on `T96`, `T98`, `T101`, `T104` and `T193`.
- input.txt is not in the crate, and the tests on the real input include it at compile time (`day07/tests/real_input.rs:65`), so the suite cannot be rerun from the evidence.
- The harness had no file-writing tool; the rig created files through the shell (`T114`, `T115`). Some tool results in the session carry text the rig could not place (`T121`, `T127`).
- The run record holds no token counts for this run.
- The run record names the model `coder`; nothing shows what stands behind the name.
- The catalog version is not in the evidence.
