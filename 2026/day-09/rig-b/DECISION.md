---
principle: constraint propagation to a fixpoint (arc consistency)
category: constraint solving
principle_part2: Hamiltonian cycle by constraint propagation and backtracking
category_part2: constraint solving
catalog_version: unrecorded
---

# Day 9, Part 2: decision record for rig-b

This record covers Part 2. The crate holds both parts: the Part 1 library is kept and `solve_part2` is added beside it (`common/src/lib.rs:200-212`, `common/src/lib.rs:509-512`), the plan gains a `Part 2` section and a Part 2 self-test (`PLAN.md:4-5`, `PLAN.md:112-227`, `PLAN.md:249-275`), and the binary calls `solve_part2` (`day09/src/main.rs:11`). The transcript is the Part 2 session (`T2`, `T75`). The run record gives the answer [answer], the lines, tokens and time ([run record](../../../records/day-09-part-2-i216-rig-b-r1.jsonl)).

## Plan check

The Part 2 plan is `PLAN.md:112-227`, with its own `Data structures`, `Algorithm`, `Edge cases` and `Tests` subsections and the Part 2 self-test at `PLAN.md:249-275`. Its `Input` is Part 1's, which the plan says is reused unchanged (`PLAN.md:129-132`).

### Sections

- Approach: followed. Every non-obstruction cell is a trace on one closed loop, a Hamiltonian cycle, and the solver must find the loop and prove it unique (`PLAN.md:112-132`). The code header says the same and `solve_part2` chains parse, `complete_loop` and the Part 1 `print_time` (`common/src/lib.rs:200-208`, `common/src/lib.rs:509-512`).
- Input: followed. Part 1's parse is reused unchanged (`PLAN.md:129-132`, `PLAN.md:32-45`; `common/src/lib.rs:69-100`, `common/src/lib.rs:510`).
- Data structures: followed. Edge slots `2*i` and `2*i+1`, `deg`, `end`, `on_count`, a work stack and one cloneable state (`PLAN.md:134-149`; `common/src/lib.rs:239-246`, `common/src/lib.rs:222-232`). The plan lists `total` with the state; the code keeps it in the immutable `Board` (`common/src/lib.rs:214-219`).
- Algorithm: followed, cost included. The seven steps are all present: initialise (`PLAN.md:153-157`; `common/src/lib.rs:255-277`, `common/src/lib.rs:462-472`), set an edge on with the subtour rule (`PLAN.md:158-169`; `common/src/lib.rs:297-333`), set off (`common/src/lib.rs:283-295`), the degree rule (`PLAN.md:170-174`; `common/src/lib.rs:336-370`), global pruning by one Tarjan pass (`PLAN.md:175-179`; `common/src/lib.rs:374-427`), search with an explicit stack that stops after two solutions (`PLAN.md:180-186`; `common/src/lib.rs:476-497`) and the result (`PLAN.md:187-189`; `common/src/lib.rs:498-512`). The plan puts a clone and a Tarjan pass at each node, each O(cells) (`PLAN.md:191-194`), and the code does the same (`common/src/lib.rs:486-490`). The solve took 3.17 ms (`T60`) and the release run 0.023 s (`T64`).
- Edge cases: followed. A given trace that points off the board, at an obstruction or at a refusing neighbour is an error (`PLAN.md:204-206`; `common/src/lib.rs:298-301`). A loop closing early is caught (`PLAN.md:206-207`; `common/src/lib.rs:315-320`). No trace cells gives an error (`PLAN.md:214`; `common/src/lib.rs:457-459`). More than one completion gives an error (`PLAN.md:213`; `common/src/lib.rs:481-483`). The subtour rule leaves the final closing edge alone (`PLAN.md:215`; `common/src/lib.rs:325`).

### Planned tests

The plan's Part 2 test paragraph names these (`PLAN.md:217-227`). `TESTS.md` is not in the crate.

- First worked board repaired, compared as a board: found, passes (`common/tests/part2.rs:16`; `T64`).
- First worked board, total: found, passes (`common/tests/part2.rs:20`).
- Large worked board repaired, compared as a board: found, passes (`common/tests/part2.rs:26`).
- Large worked board, total: found, passes (`common/tests/part2.rs:30`).
- First and large worked boards through the binary: found, pass (`day09/tests/binary.rs:32`, `day09/tests/binary.rs:42`).
- Already-closed small board with the same total as Part 1, through the library and the binary: found, passes (`common/tests/part2.rs:36`, `day09/tests/binary.rs:37`).
- A unique 2 by 2 loop: found, passes (`common/tests/part2.rs:43`).
- An odd board with no loop, an error from the library and a silent failure from the binary: found, passes (`common/tests/part2.rs:50`, `day09/tests/binary.rs:52`).
- A 4 by 4 open board with several loops, an error from the library and a silent failure from the binary: found, passes (`common/tests/part2.rs:56`, `day09/tests/binary.rs:57`).
- Two given closed subloops, an error from the library: found, passes (`common/tests/part2.rs:62`).
- Two given closed subloops through the binary, empty stdout and non-zero exit: not found (`day09/tests/binary.rs:31-59`).
- A trace pointing off the board, an error from the library: found, passes (`common/tests/part2.rs:68`).
- A trace pointing off the board through the binary: not found (`day09/tests/binary.rs:31-59`).

### Added tests

- `p2_no_traces`, an all-obstruction board is an error: passes (`common/tests/part2.rs:74`). The plan names the case among its edge cases (`PLAN.md:214`) but not in its test list.
- `p2_subtour_rule`, a 2 by 2 loop beside an unreachable open strip is an error: passes (`common/tests/part2.rs:80`).

### Departures

- Reported: the first build applied the subtour rule to the edge it had just set when a path was two cells long; the 2 by 2 and closed-board tests caught it and the fix forbids only an unknown joining edge (`PLAN.md:258-261`; `T46`, `T47`, `T49`; `common/src/lib.rs:325-331`).
- Reported: given traces that close a small loop are rejected at initialisation with a message about a blocked side, not about an early loop (`PLAN.md:262-266`; `T56`).
- Reported: failed-literal probing, the plan's fallback, was not needed (`PLAN.md:197-199`, `PLAN.md:267-268`; `T60`).
- Reported: one binary test, the already-closed board, passed before the switch to Part 2 because its two totals are equal (`PLAN.md:269-271`).
- Reported: a throwaway test, not kept, walked the completed board to confirm one loop through every trace that keeps every given trace (`PLAN.md:272-274`; `T59`, `T60`).
- Reported: the binary reads `/work/input.txt` (`PLAN.md:275`).
- Unreported: the plan asks for the error cases, among them two given closed subloops and a trace off the board, to fail silently through the binary (`PLAN.md:224-227`); the binary tests cover the odd board, the ambiguous board and a lone unknown cell, not those two (`day09/tests/binary.rs:46-59`).
- Unreported: the binary reads `input.txt` from its working directory, not the absolute path the self-test names (`day09/src/main.rs:4`; `PLAN.md:275`).

### Gaps

- The plan does not say which unknown side to branch on at the chosen cell. The builder takes the first in direction order (`common/src/lib.rs:447`).
- It does not say how ties in the branching key break. The first cell in scan order wins (`common/src/lib.rs:441-445`).
- It does not bound the memory of the explicit stack. Both siblings of every open branch stay on it as full states of about 100 KB (`PLAN.md:148-149`; `common/src/lib.rs:490-496`).
- It does not say what the articulation check does for fewer than three cells. The builder skips it below three (`common/src/lib.rs:417`, `common/src/lib.rs:426`).
- It does not give the message a caller sees for each failure. The builder wrote one message per case and the binary prints it to stderr (`common/src/lib.rs:287`, `common/src/lib.rs:301`, `common/src/lib.rs:318`, `day09/src/main.rs:16-19`).

## Design problem

Every non-obstruction cell must become a trace and the traces must form one closed loop that keeps every edge the given traces imply and no edge they rule out; the solver must find the loop and prove it the only one, else report an error (`PLAN.md:114-121`). The forces the plan and the transcript name:

- Part 1 reasons about shapes; a loop is a property of edges, so the state becomes an edge variable (`PLAN.md:125-132`).
- About 20,000 cells and 39,000 edges, so a full propagation is O(cells) and each node of a search costs a clone and a connectivity pass (`PLAN.md:191-194`). The real board has 19,000 trace cells (`T60`).
- A loop closed early is a dead end; premature cycles must be spotted cheaply and undone cheaply (`PLAN.md:141-145`).
- A Hamiltonian cycle is 2-connected, so a cut vertex or an unreachable cell in the graph of non-off edges kills a branch (`PLAN.md:175-179`).
- Uniqueness must be proved by exhausting the tree (`PLAN.md:195-197`).

Options seen: a clone per branch against an undo trail (`PLAN.md:148-149`), path-end partners against a union-find (`PLAN.md:141-145`), articulation pruning (`PLAN.md:175-179`), and failed-literal probing as a fallback (`PLAN.md:197-199`). The first thought in the transcript was also a pure-loop puzzle with a connectivity check and a bridge deduction, which the rig did not want to over-engineer (`T11`).

## Cues

- The requirement of one loop through every cell, read as a Hamiltonian cycle on the grid graph of non-obstruction cells (`PLAN.md:114-117`; `T11`).
- The requirement of a single answer, read as "find a loop and also prove it is the only one" (`PLAN.md:119-121`).
- The two worked completions in the puzzle, which become board and total tests (`PLAN.md:219-221`; `common/tests/part2.rs:3-7`).
- The rejected Part 1 value given in the prompt, which `T57` and `T75` check the new answer against.
- The density of unknown cells in the real input, which the rig counted before planning (`T11`, `T12`).

## Design decisions

- Edge variables, two slots per cell, so the north and west sides are read from neighbouring cells (`PLAN.md:134-139`; `common/src/lib.rs:222-232`).
- The degree rule alone reproduces Part 1's deductions (`PLAN.md:173-174`; `common/src/lib.rs:336-370`), so Part 1's shape propagation is not run for Part 2. The plan gives the reason in its own words: Part 2 reasons about edges.
- `end` holds, for each path end, the cell at the other end, so a premature cycle is found in constant time. The plan states why not a union-find: it would be hard to undo (`PLAN.md:141-145`; `common/src/lib.rs:308-323`).
- The whole state is one `Clone` struct of about 100 KB and the search clones it at a branch instead of keeping a trail (`PLAN.md:148-149`; `common/src/lib.rs:239-246`, `common/src/lib.rs:490`).
- A Tarjan pass at each node rejects a branch whose non-off graph misses a cell or has an articulation point (`PLAN.md:175-179`; `common/src/lib.rs:374-427`, `common/src/lib.rs:486-488`).
- The search prefers a path end with the fewest unknown sides (`PLAN.md:180-184`; `common/src/lib.rs:431-449`) and runs on an explicit stack so the depth is not limited by the thread stack (`PLAN.md:184-186`; `common/src/lib.rs:477-478`).
- It stops at a second solution and reports an error, never a guess (`PLAN.md:213`; `common/src/lib.rs:479-484`).
- The answer reuses Part 1's `print_time` on the completed grid (`PLAN.md:129-132`; `common/src/lib.rs:499-511`).

## Alternatives

- Failed-literal probing, named as the fallback if the search proved slow (`PLAN.md:197-199`). It was not needed: propagation, the articulation check and the DFS finished in milliseconds (`PLAN.md:267-268`; `T60`).
- A union-find for premature cycles, set aside because it is hard to undo (`PLAN.md:144-145`).
- An undo trail, set aside for cloning the 100 KB state at each branch (`PLAN.md:148-149`). The transcript does not show a comparison.
- Carried from Part 1: a throwaway one-step lookahead fixed more cells than plain propagation on the real input and on the large worked board, where the puzzle's own deduced board leaves them unknown, which settled that "deduce" means local propagation to a fixpoint (`PLAN.md:241-247`). The Part 2 transcript does not repeat that experiment.
- A global-inference reading, such as checkerboard parity, was weighed in the first thoughts and not built (`T11`); the parity case is left to the search (`PLAN.md:210-212`).

## Departures

The build left its plan in one logic detail, fixed after the first run (`T46`, `T49`), and in the error text for early loops. See `Plan check`, `Departures`. The final code matches the plan's steps.

## Tests and self-test

- The Part 2 self-test reports 31 tests, 13 Part 1 library, 12 Part 2 library and 6 binary, all passing, a solver run of about 3 ms including the exhaustive search that proves the loop unique, and a release run of about 0.02 s (`PLAN.md:249-256`).
- The transcript agrees. The tests were written before the code and failed to compile (`T28`, `T30`); stubs made them fail at run time (`T33`, `T44`); after the fix of `T49` they passed (`T52`); the last run shows 13, 12 and 6 passing (`T64`). The throwaway check confirmed one loop through 19,000 cells and the total (`T59`, `T60`).
- The run record gives gate path consensus, 705 lines, 660,675 tokens (27,822 output), 254.7 s wall time, 24 tool calls, one failed build, model claude-opus-5-5 in pi, `plan_first` and `red_first` true ([run record](../../../records/day-09-part-2-i216-rig-b-r1.jsonl)).

## Limits

- The transcript's thinking entries read as summaries of the reasoning, not as its full text, so the weighing of clone against trail is not shown beyond the plan's sentence (`PLAN.md:148-149`).
- No search-node count was taken, so the claim that the articulation check keeps the tree small (`PLAN.md:195-197`) rests on the 3 ms run (`T60`), not on a count.
- `TESTS.md` is not in the crate (`T23` wrote it), so the test list rests on `PLAN.md:217-227` and the files.
- `input.txt` is not in the crate (`T75` mentions the copy), so the answer cannot be rerun from the evidence.
- The failed build in the record is the compile failure of the red step (`T30`); the record does not say so.
