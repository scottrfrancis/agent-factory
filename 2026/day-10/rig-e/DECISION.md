---
principle: minimum-cost bipartite assignment over shortest-path distances
category: graph search
catalog_version: unrecorded
principle_part2: "not recorded: the plan has no Part 2 section; the transcript's prototype used bidirectional BFS over the product of per-robot automata"
category_part2: "not recorded"
---

# Day 10, Part 2: rig-e decision record

The crate holds no Part 2 design. `PLAN.md` is the Part 1 plan, the code is the Part 1 solver, and the binary calls it (`PLAN.md:6-29`, `common/src/lib.rs:192-228`, `day10/src/main.rs:16`). The Part 2 session explored the problem with throwaway programs and ended at its last tool result, which printed the right Part 2 total but was never written into the crate (`T71`). The run record shows the printed answer was [answer], the Part 1 value, with the verdict "no example in the suite" and 0 test runs ([run record](../../../records/day-10-part-2-i396-rig-e-r1.jsonl)).

## Plan check

### Sections

Each section is marked against Part 2. The plan holds no Part 2 text, so each is `not done`. The code still matches the Part 1 plan, and the pointers show that.

- Approach: not done. The plan's approach is one robot moving at a time, summed, with a Hungarian pairing (`PLAN.md:16-23`). Part 2 moves every robot at once, which this approach does not describe. The code still implements the Part 1 approach (`common/src/lib.rs:1-12`, `common/src/lib.rs:192-211`).
- Input: not done. The input section describes the Part 1 parse and has no Part 2 change (`PLAN.md:31-42`). The code is the Part 1 parse (`common/src/lib.rs:36-93`).
- Data structures: not done. The plan lists a distance grid, a cost matrix and the Hungarian working vectors (`PLAN.md:44-54`). The prototypes used a mixed-radix packed state and hash maps from the vendored `rustc-hash`, and none of that is in the plan or the library (`T64`, `T43`, `common/src/lib.rs:14`).
- Algorithm: not done, cost included. The plan's algorithm and its cost, BFS per robot plus `O(n^2 m)` matching, are the Part 1 ones (`PLAN.md:56-75`, `common/src/lib.rs:97-188`). The transcript measured the Part 2 cost: plain joint BFS hit its cap on two of the five regions, and the bidirectional search took 22.6 s on the 12-robot region (`T40`, `T71`). None of it reached the crate.
- Edge cases: not done. The Part 1 cases stand (`PLAN.md:77-92`). Part 2 cases, such as a blocked robot staying in place, appear only in the transcript's thinking (`T18`, `T60`).

### Planned tests

The plan lists no Part 2 test. Its Part 1 test list (`PLAN.md:94-102`) is in the crate, and none of it was run in this session (the record shows 0 test runs).

- The three worked example mazes against their Part 1 minima: found, not run (`common/tests/api.rs:67`, `common/tests/api.rs:73`, `common/tests/api.rs:79`).
- The whole example through `solve`: found, not run (`common/tests/api.rs:86`).
- The whole example through the binary: found, not run (`day10/tests/cli.rs:52-56`).
- A one-step solve: found, not run (`common/tests/api.rs:92`).
- A maze whose optimum is not each robot's nearest shelter: found, not run (`common/tests/api.rs:98`).
- Unreachable shelters: found, not run (`common/tests/api.rs:104`).
- The binary's failure mode: found, not run (`day10/tests/cli.rs:60-64`).

### Added tests

- None. The three tests beyond the plan, `blank_line_tolerance`, `more_shelters_than_robots` and `ragged_rows_err`, are from the Part 1 build and not run here (`common/tests/api.rs:110`, `common/tests/api.rs:123`, `common/tests/api.rs:129`).

### Departures

- Reported: none for Part 2. The self-test is the Part 1 self-test and says nothing of Part 2 (`PLAN.md:104-114`).
- Unreported: the crate is not extended. The binary still calls the Part 1 `solve`, so it prints the Part 1 total (`day10/src/main.rs:16`, [run record](../../../records/day-10-part-2-i396-rig-e-r1.jsonl)).
- Unreported: `common/Cargo.toml` gained a `rustc-hash` dependency for a prototype, and no library code uses it (`common/Cargo.toml:8`, `T50`, `T51`, `T52`, `common/src/lib.rs:14`).
- Unreported: the prototype files were written inside the workspace under `common/examples` and are not in the crate (`T33`, `T36`, `T56`, `T62`, `T66`).
- Unreported: `PLAN.md` was not updated although its front matter has no Part 2 principle (`PLAN.md:1-4`).

### Gaps

- The plan has no Part 2 section, so the semantics of a shared instruction, the state, the search and the failure behaviour are all left open (`PLAN.md:6-29`).
- The Part 1 argument that the collision rule adds no moves rests on one robot moving at a time (`PLAN.md:16-29`). The plan gives no replacement, and the transcript settled it for the real input by showing that every robot sits in its own component with one shelter (`T63`, `T64`).
- The plan gives no way to cope with a state space of about 5.8e14 positions for 12 robots in 17-cell components (`T35`).
- The plan names no Part 2 tests and no Part 2 self-test (`PLAN.md:94-114`).

## Design problem

The Part 2 problem, as the transcript framed it, is the shortest word that parks every robot of a region at once. The rig's forces, from its own work:

- **Semantics.** It first asked whether robots block each other when one instruction moves them all and read the example's moves to settle it (`T18`, `T59`, `T60`).
- **Size.** The five regions have 4, 12, 5, 3 and 2 robots, with components of 31, 17, 31, 127 and 1,151 cells, so the joint spaces are about 9.2e5, 5.8e14, 2.9e7, 2.0e6 and 1.3e6 positions (`T30`, `T35`).
- **Structure.** Every robot's component is disjoint from the others and holds exactly one shelter and no stray shelter, so the goal is one tuple and robots never interact (`T63`, `T64`).
- **What plain search does.** Joint BFS solved regions 1, 4 and 5 and hit its cap on regions 2 and 3 (`T40`).

Its options: joint BFS, which failed on two regions, bidirectional BFS, which it built, and A* with pattern databases, named as a fallback (`T40`, `T64`).

## Cues

- The workspace held a finished Part 1, with no `TESTS.md` (`T4`, `T18`).
- The robot counts per region, 4, 12, 5, 3 and 2, and the 12-robot region in 7 rows (`T30`, `T31`).
- A first prototype reproduced the example's Part 2 values 21, 16 and 34 and the product 11424 under the rule that robots do not interact (`T59`, `T60`).
- The structure check, one shelter per robot component and no stray shelters, made the goal unique and bidirectional search possible (`T63`, `T64`).

## Design decisions

- **Treat the robots as independent automata.** The structure check shows they never meet, so each is a transition table over its own cells (`T63`, `T64`).
- **Search backward as well as forward.** The goal is one tuple, so a backward search from it is possible, with up to two predecessors per robot and direction (`T60`, `T64`).
- **Key the state in a packed integer with a fast hash.** The thinking proposes a mixed-radix key and a hash map from the vendored `rustc-hash`, and adds the dependency to the crate (`T50`, `T51`, `T64`, `common/Cargo.toml:8`).
- **Cross-check the search against joint BFS where that finishes.** The bidirectional run printed forward and bidirectional results side by side for each region (`T71`).

None of these decisions reached `PLAN.md` or the library.

## Alternatives

- **Joint BFS.** Built first and set aside for the 12-robot region (`T36`, `T40`).
- **Search over robot subsets with exact sub-distances.** Named in the thinking as a fallback if the region proved infeasible, and not built (`T64`).
- **A Part 1-style pairing.** Not considered for Part 2. The Part 1 design stayed in the crate.

## Departures

- The Part 2 session left the Part 1 plan, code and binary as they were, and added an unused dependency (`PLAN.md:1-114`, `day10/src/main.rs:16`, `common/Cargo.toml:8`).
- The prototype's per-region results, 31, 25, 38, 70 and 537, and their product [answer], appear only as a tool result (`T71`).

## Tests and self-test

No test ran in this session (the record shows 0 test runs) and no Part 2 self-test exists (`PLAN.md:104-114`). The only checks are the prototype's own: the example regions gave 21, 16 and 34 and the product 11424, and the real regions gave 31, 25, 38, 70 and 537 with product [answer] (`T59`, `T71`). For regions 1, 3, 4 and 5 the forward search agreed with the bidirectional one, and for region 2 the forward search returned no result (`T71`). The record shows 937 lines of code, 722,658 tokens and 434.8 s of wall time for the run. Its printed answer, [answer], is the Part 1 value, so the rig's Part 2 result is wrong in the record although its transcript computed the right number.

## Limits

- The transcript ends at a tool result with no closing message (`T71`). Why the session stopped is not shown. The record gives its last event as `agent_end` and shows no error.
- The category and principle for Part 2 are not in the plan or the record (`PLAN.md:1-4`).
- The prototypes' source is in the transcript only, and the source of the program behind the final run is not shown in the transcript (`T66`).
- `input.txt` is in no crate. The per-region minima rest on the prototype's output (`T71`).
- Some thinking entries are cut in the transcript, so the full reasoning for the bidirectional design is not shown (`T64`).
