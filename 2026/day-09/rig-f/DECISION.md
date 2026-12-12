---
principle: constraint propagation (arc consistency)
category: constraint solving
principle_part2: cycle-constrained backtracking
category_part2: constraint solving
catalog_version: unrecorded
---

# Day 9, Part 2: decision record for rig-f

This record covers Part 2. The crate holds both parts in one library file: the Part 1 `solve` stays and `solve_part2`, `passes_cycle_pruning` and `search` are added (`common/src/lib.rs:62-78`, `common/src/lib.rs:277-462`). `PLAN.md` carries the Part 2 front matter and a `Part 2` section (`PLAN.md:4-5`, `PLAN.md:98-159`) and its Self-test covers both parts (`PLAN.md:161-170`). The front matter key that Part 1 left malformed as `+principle` is now a plain `principle` key (`PLAN.md:2`; `T32`). The binary prints the Part 2 total (`day09/src/main.rs:5`). The run record gives the answer [answer], the lines, tokens and time ([run record](../../../records/day-09-part-2-i216-rig-f-r1.jsonl)).

## Plan check

The Part 2 plan is `PLAN.md:98-159` and the Self-test `PLAN.md:161-170`. Part 2 states what changes and keeps Part 1's `Input` and `Data structures`, so those bullets check Part 1's sections as Part 2 reuses them.

### Sections

- Approach: followed. Part 1 propagation stays as the first stage, its singleton cells are fixed and the rest are search variables; the search assigns a shape, propagates, and abandons a branch that fails a global condition (`PLAN.md:100-126`). The code propagates, then searches (`common/src/lib.rs:72-78`, `common/src/lib.rs:419-462`).
- Input: followed. The same board text goes to `parse`, which rejects an empty board, ragged lines and unknown glyphs (`PLAN.md:38-44`, `PLAN.md:61`; `common/src/lib.rs:103-145`).
- Data structures: followed. One candidate mask per cell with a sentinel for an obstruction, a flat row-major vector, a worklist with in-queue flags, and, for Part 2, per-node recursive candidate arrays with possible-edge and definite-edge structures built in O(cells) (`PLAN.md:46-57`, `PLAN.md:128-134`; `common/src/lib.rs:59-60`, `common/src/lib.rs:103-122`, `common/src/lib.rs:147-152`, `common/src/lib.rs:244-247`, `common/src/lib.rs:294-307`, `common/src/lib.rs:451`).
- Algorithm: departed, cost included. The two global conditions, a connected graph of possible edges and, for each component of definite edges, zero or at least two exits, are as planned (`PLAN.md:106-116`; `common/src/lib.rs:304-332`, `common/src/lib.rs:336-397`). The variable order, fewest candidates then most resolved neighbours, and a candidate array copied per branch are as planned (`PLAN.md:123-126`, `PLAN.md:128-130`; `common/src/lib.rs:423-455`, `common/src/lib.rs:464-477`). The plan ends with "a final traversal verifies that all passable cells lie in one component" (`PLAN.md:118-122`). The code has no such traversal. When no cell is unresolved, `search` returns the candidates right after `passes_cycle_pruning` (`common/src/lib.rs:419-422`, `common/src/lib.rs:443-445`), and the zero-exit rule of that pruning, which rejects a component that is not every passable cell (`common/src/lib.rs:392`), takes the place of the traversal. The plan's cost, O(cells x 24) propagation and O(cells) graphs per node with exponential worst case (`PLAN.md:128-136`), is borne out only as a run time: the plan's Self-test gives about 1.9 s and the first release run took 2.3 s (`PLAN.md:163-166`; `T64`).
- Edge cases: followed. A fixed piece pointing at an obstruction or off the board, an empty candidate set, empty or ragged input and a bad glyph are failures; two fixed rings and a disconnected board are rejected; a fully specified ring needs no search (`PLAN.md:84-96`, `PLAN.md:138-142`, `PLAN.md:156-159`; `common/src/lib.rs:186`, `common/src/lib.rs:218`, `common/src/lib.rs:419-422`; `common/src/lib.rs:615-660`).

### Planned tests

The plan lists the tests in prose (`PLAN.md:144-159`); `TESTS.md` is not in the crate.

- The worked examples through the library, repaired board and total: found, pass (`common/src/lib.rs:496`, `common/src/lib.rs:540`, `common/src/lib.rs:555`; `T89`).
- The worked examples through the binary, stdout alone: found for the Part 2 totals, which is all the binary now prints (`day09/tests/binary.rs:23`, `day09/tests/binary.rs:39`; `PLAN.md:154-157`).
- A fully damaged ring around an obstruction: found, passes (`common/src/lib.rs:629`).
- A one-cell board has no completion: found, passes (`common/src/lib.rs:637`).
- Malformed input, a bad glyph, ragged lines and empty text: found, pass (`common/src/lib.rs:647`, `common/src/lib.rs:652`, `common/src/lib.rs:657`).
- Both Part 2 repairs and their totals: found, pass (`common/src/lib.rs:518`, `common/src/lib.rs:585`).
- The repaired board contains no damaged cells: found only as an equality with a fully resolved board, with no assertion of its own (`common/src/lib.rs:518-538`, `common/src/lib.rs:585-613`).
- A fully specified ring checks the no-search path: found, passes (`common/src/lib.rs:547`).
- Two disjoint fixed rings are rejected: found, passes (`common/src/lib.rs:615`).
- A small board with no degree-two completion: found, passes (`common/src/lib.rs:621`).

### Added tests

- `binary_prints_part2_example2_total`, the already-complete ring through the binary: passes (`day09/tests/binary.rs:31`).
- `binary_prints_nothing_and_fails_without_input`: passes (`day09/tests/binary.rs:47`).
- `fixed_piece_pointing_at_obstruction_is_an_error`: passes (`common/src/lib.rs:642`). The plan names the case among its edge cases (`PLAN.md:89-91`), not in its test prose.

### Departures

- Reported: none in the design. The Self-test says the build followed the plan as written (`PLAN.md:169-170`).
- Reported: a temporary integration test confirmed the repaired real board keeps every fixed glyph, repairs every damaged trace, forms one closed loop over every passable cell and matches an independently recomputed total; it and its output files were removed (`PLAN.md:166-169`; `T65`, `T69`, `T77`, `T79`).
- Unreported: the plan's final traversal for single-component connectivity is absent; the pruning's zero-exit rule carries it (`PLAN.md:118-122`; `common/src/lib.rs:392`, `common/src/lib.rs:443-445`).
- Unreported: the plan names "possible edge" and "definite edge" graphs built in O(cells) (`PLAN.md:128-130`); the code does not build graphs but evaluates the two predicates on the fly during a breadth-first walk over per-cell union and intersection masks (`common/src/lib.rs:244-275`, `common/src/lib.rs:294-307`).
- Unreported: the formatting check was not possible, because `rustfmt` is not installed in the offline toolchain (`T85`, `T87`); the plan's Self-test does not say so.

### Gaps

- The plan does not say how many branches the search will take, only that it is exponential in the worst case and that the real branching is small (`PLAN.md:130-134`). No count was taken.
- It does not say how a failing propagation inside a branch is treated. The builder skips the candidate and tries the next (`common/src/lib.rs:451-455`).
- It does not say in which order the candidate shapes of the selected cell are tried. The builder goes from the lowest shape bit (`common/src/lib.rs:447-450`).
- It does not say whether a second solution should be looked for. The plan says the input has one and returns the first complete assignment (`PLAN.md:134-136`; `common/src/lib.rs:456-460`).
- It does not say whether the search may be recursive or how deep it may go (`PLAN.md:130-134`; `common/src/lib.rs:419-462`).
- It does not say how obstruction cells enter the possible-edge graph. The builder gives them empty masks and skips them (`common/src/lib.rs:286-290`, `common/src/lib.rs:304`).

## Design problem

Part 2 changes the task from local deduction to one complete assignment: every passable cell lies on the same closed cycle, obstructions stay outside it, and Part 1's singleton cells are fixed decisions (`PLAN.md:100-105`). The forces:

- Local rules accept an assignment that is locally consistent but made of several loops or disconnected parts, so global conditions are needed (`PLAN.md:106-116`, `PLAN.md:138-142`).
- The real board has about 13 thousand damaged cells, and the rig did not know how many propagation would settle; it expected to need a search, doubted that a naive one would be small, and meant to measure after writing the plan (`T32`, `T44`).
- Each node copies the candidate array and does O(cells) work, so the branching must stay near the decided frontier (`PLAN.md:123-134`).
- The input has one accepted assignment (`PLAN.md:134-136`).
- The prompt gave a rejected total; the rig suspected it was the Part 1 total submitted again and chose not to assume so (`T32`).

Options the transcript weighs: an edge selection model with a degree-two constraint per cell and an exact-cover search, a path-building depth-first search that adds edges and keeps degrees at two, and the shape-domain search that the plan adopted (`T32`). Trail-based undo against copying is raised and copying chosen as simpler (`T44`).

## Cues

- The loop requirement as a single closed cycle through every passable cell, "an assignment is never accepted merely because every cell is locally consistent" (`PLAN.md:138-142`).
- The existing Part 1 candidate masks, with their union and intersection read, which supply the definite and possible edges of the new conditions (`PLAN.md:106-116`; `T44`).
- The worked repairs in the puzzle, which become library and binary tests (`PLAN.md:154-157`; `common/src/lib.rs:518-538`, `day09/tests/binary.rs:23-44`).
- The count of damaged cells on the real board, which made the rig expect real branching (`T32`).

## Design decisions

- Keep Part 1's propagation as the first stage and as the engine inside each branch (`PLAN.md:100-105`; `common/src/lib.rs:72-78`, `common/src/lib.rs:453-455`).
- Test connectivity of the graph of possible edges, an edge being possible when both cells can point at each other, so a disconnected region fails at once (`PLAN.md:106-111`; `common/src/lib.rs:253-260`, `common/src/lib.rs:304-332`).
- Test each component of definite edges, an edge being definite when one endpoint has one shape across it and the other's shapes all point back; a component with fewer than two exits that is not the whole board fails (`PLAN.md:111-116`; `common/src/lib.rs:262-275`, `common/src/lib.rs:336-397`). The plan's reason is that a component with one exit cannot belong to the one cycle and one with none must hold every cell (`PLAN.md:112-115`).
- Branch on a cell with the fewest candidates, preferring cells beside resolved ones, to stay near the fixed frontier (`PLAN.md:123-126`; `common/src/lib.rs:423-441`, `common/src/lib.rs:464-477`).
- Copy the candidate array per branch and let recursion discard it (`PLAN.md:128-132`; `common/src/lib.rs:451-452`). The rig took copying as simpler than undo (`T44`).
- Return the first complete assignment (`PLAN.md:134-136`; `common/src/lib.rs:443-445`).
- Print only the Part 2 total (`PLAN.md:154-157`; `day09/src/main.rs:5-8`).

## Alternatives

- Edge selection as variables with an exact-cover search, and a path-building search that adds edges at degree two: weighed in the same entry, which says once "I'll choose edges" and then comes back to backtracking on ambiguous cells while maintaining domains (`T32`). The plan adopts shape domains, with Part 1's propagation as the first stage (`PLAN.md:100-105`). The transcript does not say why the rig came back to domains.
- Trail-based change tracking against copying the candidate array: copying accepted as simpler, with the cost stated (`T44`; `PLAN.md:128-134`).
- Treating Part 1's answer as the answer for Part 2: the rig suspected the rejected value was Part 1's and solved Part 2 anyway (`T32`); its own answer differs from it (`T64`, `T65`).
- A real-input test kept in the crate was weighed and not kept: it would cost seconds in a debug build and risk the answer in a test (`T65`, `T80`).

## Departures

The build left its plan in one step, the final traversal, which the pruning replaces. See `Plan check`, `Departures`. The result is unaffected: the printed total is [answer] (`T64`) and an independent test agrees (`T77`).

## Tests and self-test

- The Self-test reports 18 tests, 14 library and 4 binary, all passing, a release run of about 1.9 s printing the Part 2 total alone with exit status zero, and the temporary independent test that was then removed (`PLAN.md:161-170`).
- The transcript agrees. The new tests failed to compile first (`T43`), the API was added (`T46`), a type error and unused parameters were fixed (`T49`, `T50`), and the suite passed (`T56`, `T57`). The first release run took 2,319 ms and printed [answer] (`T64`). The temporary test passed in 9.1 s in a debug build (`T77`). The last test run shows 14 library tests (`T89`).
- The run record gives gate path consensus, 668 lines, 1,129,669 tokens (22,684 output; 1,106,985 input, 1,031,040 of it cached), 181.0 s wall time, 34 tool calls, model glm-5.4 through litellm in codex, `plan_first` and `red_first` true ([run record](../../../records/day-09-part-2-i216-rig-f-r1.jsonl)).

## Limits

- No count of search nodes was taken, so the run time of 1.9 to 2.3 s cannot be tied to a number of branches. The code allocates the possible-edge and definite-edge structures anew at every node (`common/src/lib.rs:281-307`, `common/src/lib.rs:336-345`); how much of the run time that explains is not measured.
- The thinking entries of this transcript are terse and fragmentary, and the weighing of alternatives in them is read as it stands (`T32`, `T44`).
- The reason the rig turned from edge variables back to shape sets is not shown; the entry that weighs them reads as a list of options without a verdict (`T32`, `T44`).
- The temporary real-input test and its output files were deleted (`T79`, `T82`), so only the transcript shows that it passed (`T77`).
- `TESTS.md` and `SELFTEST.md` are not in the crate; the test list rests on `PLAN.md:144-159` and the code.
- `input.txt` is not in the crate (`T60` copies it), so the answer cannot be rerun from the evidence.
- A claim at `T90` that the real board has 18,140 traces was corrected in the same entry to 19,000; the transcript is not clean on that figure.
