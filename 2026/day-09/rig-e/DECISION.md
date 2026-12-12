---
principle: constraint propagation to a local fixpoint
category: constraint solving
principle_part2: backtracking search with arc consistency and subtour elimination
category_part2: constraint solving
catalog_version: unrecorded
---

# Day 9, Part 2: decision record for rig-e

This record covers Part 2. The crate holds both parts. The Part 1 deduction stays in `common/src/lib.rs` and a new module `common/src/part2.rs` holds the search (`common/src/lib.rs:3`, `common/src/lib.rs:254-258`). `PLAN.md` carries a Part 2 front matter and a `Part 2` section (`PLAN.md:4-5`, `PLAN.md:106-172`) and its Self-test now covers both parts (`PLAN.md:174-187`). The binary prints the Part 2 total (`day09/src/main.rs:8`). The transcript is the Part 2 session (`T2`, `T136`). The run record gives the answer [answer], the lines, tokens and time ([run record](../../../records/day-09-part-2-i216-rig-e-r1.jsonl)).

## Plan check

The Part 2 plan is `PLAN.md:106-172`: an approach, a short section on what changes, edge cases and tests. It has no separate `Input` or `Data structures` heading, so those bullets read the paragraphs that state them.

### Sections

- Approach: followed. Depth-first search over per-cell candidate masks, driven at every node by arc consistency and subtour elimination, branching on the cell with the fewest candidates and cloning the mask grid (`PLAN.md:115-142`). The module doc and `search` say the same (`common/src/part2.rs:1-12`, `common/src/part2.rs:346-370`).
- Input: followed. Parsing is untouched and `solve2` parses, repairs and scores with the Part 1 functions (`PLAN.md:146-150`; `common/src/lib.rs:97`, `common/src/lib.rs:254-258`).
- Data structures: followed. A six-bit mask per open cell, all six for a damaged cell and one bit for a known cell, and a cloned mask grid per branch (`PLAN.md:117-118`, `PLAN.md:136-139`; `common/src/part2.rs:19-20`, `common/src/part2.rs:39-70`, `common/src/part2.rs:361`). The plan does not name the `0xFF` sentinel for a blocked cell (`common/src/part2.rs:17-18`).
- Algorithm: followed, cost included. The arc-consistency filter keeps a shape only if each direction it uses leads to an open neighbour that can still connect back and each direction it avoids leads to a wall, the border or a neighbour that can still avoid connecting back (`PLAN.md:121-128`; `common/src/part2.rs:84-131`). A mask that shrinks re-queues the four neighbours (`PLAN.md:127-128`; `common/src/part2.rs:174-197`). A cycle of fully decided cells smaller than the board is a dead end (`PLAN.md:129-134`; `common/src/part2.rs:288-327`). Branching takes the cell with the fewest candidates and tries each in turn (`PLAN.md:135-139`; `common/src/part2.rs:330-370`). The plan's cost claim is O(height x width) per fixpoint, one clone per level and a shallow search (`PLAN.md:138-142`). The release run took 1.2 s (`T76`, `T122`; `PLAN.md:178-179`). Each node also scans the whole grid in `all_singletons`, `premature_loop` and `branch_cell` (`common/src/part2.rs:215-220`, `common/src/part2.rs:292-327`, `common/src/part2.rs:330-344`), and no node count was taken (`T119`).
- Edge cases: followed. An already-complete board is priced as it is, two disjoint rings are rejected by the single-loop check, blocked cells split the board, the dead-end check fires only on cycles of decided cells and minimum-candidate branching keeps the factor small (`PLAN.md:152-163`; `common/src/part2.rs:224-226`, `common/src/part2.rs:292-327`, `common/src/part2.rs:337-338`; `common/tests/part2.rs:140-155`).

### Planned tests

The plan's Part 2 test paragraph names these (`PLAN.md:165-172`). `TESTS.md` is not in the crate.

- First worked board repaired, as an exact rendered grid: found, passes (`common/tests/part2.rs:59`; `T122`).
- First worked board, price: found, passes (`common/tests/part2.rs:64`).
- Large worked board repaired, as an exact rendered grid: found, passes (`common/tests/part2.rs:77`).
- Large worked board, price: found, passes (`common/tests/part2.rs:82`).
- The tiny already-complete board with a Part 2 price equal to Part 1's: found, passes (`common/tests/part2.rs:69`).
- The arc-consistency fixpoint decides at least everything Part 1 decided: found, passes (`common/tests/part2.rs:94`).
- Single-loop verification accepts one ring: found, passes (`common/tests/part2.rs:140`).
- Single-loop verification rejects two disjoint rings: found, passes (`common/tests/part2.rs:146`).
- A contradictory board reports no solution: found, passes (`common/tests/part2.rs:157`).
- Binary on the first worked input: found, passes (`day09/tests/binary.rs:45`).
- Binary on the tiny worked input: found, passes (`day09/tests/binary.rs:52`).
- Binary on the large worked input: found, passes (`day09/tests/binary.rs:59`).

### Added tests

- `arc_fixpoint_matches_part1_on_examples`, the two fixpoints decide exactly the same cells on both examples: passes (`common/tests/part2.rs:118`).
- `solve2_end_to_end_examples`, library totals on the examples: passes (`common/tests/part2.rs:87`).
- `worked_examples_have_unique_repairs`, a count capped at 2 is 1 on each worked board: passes (`common/tests/part2.rs:164`).
- `binary_fails_silently_when_no_loop_exists`: passes (`day09/tests/binary.rs:73`).

### Departures

- Reported: the expectation that the arc-consistency fixpoint prunes strictly more cells than Part 1 on the worked boards was wrong; the two decide the same cells and only branching plus subtour pruning completes a repair, so that test was weakened to record the agreement (`PLAN.md:179-183`; `T65`, `T67`; `common/tests/part2.rs:94-137`).
- Reported: a solution counter, `count_repairs` capped at 2, was added to certify that each worked example and the real input have exactly one single-loop repair (`PLAN.md:183-185`; `common/src/part2.rs:372-398`, `common/src/part2.rs:419-424`; `T77`, `T100`).
- Reported: the sketched frontier-branching refinement was not needed (`PLAN.md:140-142`, `PLAN.md:185-187`).
- Reported: the release run solved the real board in about 1.2 s (`PLAN.md:178-179`; `T76`).
- Unreported: two public functions the plan does not name, `ac_decide` and `is_single_loop`, exist for the tests (`common/src/part2.rs:426-453`).
- Unreported: the check of the real input ran in a throwaway example that was deleted (`T85`, `T87`, `T99`, `T102`), so nothing in the crate re-checks uniqueness on the real board; only the worked boards are covered (`common/tests/part2.rs:164-169`). The Self-test says the counter certified the real input (`PLAN.md:183-185`).

### Gaps

- The plan does not say in which order the candidates of the chosen cell are tried. The builder takes the shape bits from low to high (`common/src/part2.rs:359-360`).
- It does not say how ties in the minimum-candidates rule break. The first cell in scan order wins (`common/src/part2.rs:337-338`).
- It does not say how a failed branch restores the grid. The builder clones before each candidate and puts the clone back (`common/src/part2.rs:361-366`).
- It does not say whether the binary should check that the repair is unique. The first single-loop solution is priced and nothing else is looked for (`PLAN.md:136-137`; `common/src/part2.rs:403-417`).
- It does not say how large the per-fixpoint bookkeeping is. `propagate` allocates a fresh queued grid at each call (`common/src/part2.rs:137-138`).
- It does not say how deep the recursion may go or what stops it. `search` recurses once per branch (`common/src/part2.rs:347-370`).

## Design problem

Part 2 changes the goal from the locally forced cells to every damaged cell, with all the segments forming one closed loop through every open cell, a Hamiltonian cycle of the grid graph of unblocked cells that respects the known shapes (`PLAN.md:108-113`). Forces the plan and the transcript name:

- Local degree rules satisfy two disjoint rings as well as one, so a loop check is needed beyond arc consistency (`PLAN.md:129-134`, `PLAN.md:156-158`).
- The search clones the mask grid at each level, so the branching must stay shallow (`PLAN.md:138-142`, `PLAN.md:162-163`).
- The price formula stays and is summed over the completed board (`PLAN.md:108-113`).
- The board is 140 by 140 (`PLAN.md:178`), the design "hinges on how much search is needed", and the rig wanted a measurement before trusting a guess (`T22`).
- The answer must be unique or the first find is arbitrary (`T77`).

Options the plan names: branch anywhere on the board, or only on frontier cells next to decided segments (`PLAN.md:140-142`).

## Cues

- The loop requirement, restated as a Hamiltonian cycle over unblocked cells respecting the known shapes (`PLAN.md:108-113`).
- The existing Part 1 candidate-mask model, which the plan extends instead of replacing: a singleton mask is a decided cell (`PLAN.md:126-128`).
- The worked repairs in the puzzle, which become exact-grid and price tests (`PLAN.md:165-168`; `common/tests/part2.rs:59-84`).
- The rejected value in the prompt, which `T101` finds equal to the Part 1 score of the real input.

## Design decisions

- Keep one mask per cell and extend the Part 1 rule to arc consistency, so the new filter subsumes the old one (`PLAN.md:121-128`; `common/src/part2.rs:84-131`).
- Seed the first fixpoint from every open cell and each later one from the neighbours of the pinned cell (`common/src/part2.rs:133-172`).
- Prune a node when the decided cells already form a closed cycle that is not the whole board (`PLAN.md:129-134`; `common/src/part2.rs:288-327`, `common/src/part2.rs:354-356`).
- Accept a leaf only when the singletons form one cycle over every open cell (`PLAN.md:131-134`; `common/src/part2.rs:215-226`, `common/src/part2.rs:351-353`).
- Branch on the undecided cell with the fewest candidates, which the plan says keeps the factor at 2 to 5 (`PLAN.md:162-163`; `common/src/part2.rs:330-344`).
- Clone the grid for each candidate and restore it on failure (`PLAN.md:136-139`; `common/src/part2.rs:361-366`).
- Add a capped solution counter, after the first answer, to check uniqueness (`T77`; `common/src/part2.rs:372-398`).

## Alternatives

- Frontier branching, only on cells next to decided segments, kept as the next refinement if the search proved deep (`PLAN.md:140-142`). Not built because the shallow search was enough (`PLAN.md:185-187`).
- A different category, `graph search`, was weighed against `constraint solving` and dropped in favour of the second (`T22`).
- Experiment before design: the rig first meant to write a scratch program to measure search depth, then chose to commit to backtracking with arc consistency and subtour pruning and measure afterwards (`T22`).
- A solution that checks uniqueness inside the binary was not chosen; the counter is exposed as a library function and a test only (`common/src/part2.rs:419-424`; `common/tests/part2.rs:164-169`).

## Departures

The build left its plan in one expectation about how much the fixpoint prunes, in an added solution counter and in two helper functions. See `Plan check`, `Departures`. None changes the printed answer [answer] (`T76`, `T118`).

## Tests and self-test

- The Self-test reports 33 tests, all passing: `examples` 10, `rules` 6, `part2` 12 and `binary` 5, a suite of about a tenth of a second, and a release run of about 1.2 s that prints the answer alone (`PLAN.md:174-179`).
- The transcript agrees. The first new run had 10 of 11 Part 2 tests passing, with the failing one the pruning expectation (`T64`, `T65`). The last runs show 10, 12, 6 and 5 passing (`T122`), and the output is the number and a newline (`T118`). The throwaway counter printed the Part 1 score [answer] and a solution count of 1 on the real board (`T100`).
- The run record gives gate path consensus, 1,048 lines, 1,750,906 tokens (39,333 output), 505.6 s wall time, 47 tool calls, model kimi-k3 through litellm in the pi harness, `plan_first` and `red_first` true ([run record](../../../records/day-09-part-2-i216-rig-e-r1.jsonl)).

## Limits

- The transcript shows no count of search nodes. The rig asked itself how deep the search was and chose not to instrument it (`T119`). So the plan's word "shallow" and the 1.2 s run are not tied to a number of branches.
- The cause of the gap between this run time, 1.2 s, and the 0.003 to 0.01 s of the edge-based rigs is not measured here. The code clones the grid and scans it at every node (`common/src/part2.rs:215-220`, `common/src/part2.rs:292-344`, `common/src/part2.rs:361`); that is a reading of the code, not a profile.
- The plan was edited after the build, in a call that rewrote its Self-test (`T129`); `TESTS.md` is not in the crate.
- The check of the real board's uniqueness was a throwaway (`T85`, `T102`); only its printed output is evidence (`T100`).
- `input.txt` is not in the crate, so the answer cannot be rerun from the evidence.
