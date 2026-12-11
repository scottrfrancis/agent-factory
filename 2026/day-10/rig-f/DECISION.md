---
principle: grid BFS distances with minimum-cost assignment
category: shortest path
catalog_version: unrecorded
principle_part2: "not recorded: the plan has no Part 2 section and no Part 2 answer exists; the transcript explored a product of per-robot automata"
category_part2: "not recorded"
---

# Day 10, Part 2: rig-f decision record

The crate holds no Part 2 design. `PLAN.md` is the Part 1 plan, the code is the Part 1 solver, and the binary calls it (`PLAN.md:8-12`, `common/src/lib.rs:217-253`, `day10/src/main.rs:7`). The session studied the problem and then stopped on a failed model connection before it wrote any plan or code (`T74`-`T80`). The run record shows the Part 1 total [answer] as the printed answer, no tokens or cost, and "no example in the suite" as the verdict ([run record](../../../records/day-10-part-2-i396-rig-f-r1.jsonl)).

## Plan check

### Sections

Each section is marked against Part 2. The plan holds no Part 2 text, so each is `not done`. The code still follows the Part 1 plan, and the pointers show where.

- Approach: not done. The plan's approach is one robot per instruction, a distance table and a Hungarian pairing, with the structural note that each component holds one robot and one shelter (`PLAN.md:10-12`). Part 2 moves all robots with one instruction, which it does not describe. The code is the Part 1 approach (`common/src/lib.rs:217-241`).
- Input: not done. The input section is the Part 1 parse (`PLAN.md:14-16`, `common/src/lib.rs:29-85`).
- Data structures: not done. The plan lists `Region`, a distance vector, a cost matrix and the Hungarian working vectors (`PLAN.md:18-25`). The code has them and nothing for a joint state (`common/src/lib.rs:12-23`, `common/src/lib.rs:86`, `common/src/lib.rs:129`).
- Algorithm: not done, cost included. The plan's cost is `O(R x C)` for the searches and `O(R^2 S)` for the matching (`PLAN.md:27-38`). The transcript saw joint BFS on the 12-robot region reach 6.2 million states by depth 20 and keep growing, but no Part 2 algorithm was chosen (`T42`, `T47`).
- Edge cases: not done. The plan's cases are the Part 1 ones (`PLAN.md:40-48`). The transcript's Part 2 question, whether a robot blocks another, was settled by checking the structure of the input (`T12`, `T59`, `T62`).

### Planned tests

The plan lists no Part 2 test. Its Part 1 list (`PLAN.md:50-52`) is in the crate, and none was run in this session (the record shows 0 test runs).

- The three worked example regions' Part 1 minima: found, not run (`common/tests/solution.rs:41`, `common/tests/solution.rs:46`, `common/tests/solution.rs:51`).
- The product over the whole worked example: found, not run (`common/tests/solution.rs:56`).
- A corridor where both robots' nearest shelter is the same: found, not run (`common/tests/solution.rs:61`).
- Two disconnected corridors in one region: found, not run (`common/tests/solution.rs:66`).
- A robot cut off from every shelter: found, not run (`common/tests/solution.rs:71`).
- Unequal robot and shelter counts: found, not run (`common/tests/solution.rs:76`).
- Parsing of the worked example: found, not run (`common/tests/solution.rs:81`).
- The binary on the worked example: found, not run (`day10/tests/cli.rs:24`).
- The binary on an unsolvable region: found, not run (`day10/tests/cli.rs:31`).

### Added tests

- None.

### Departures

- Reported: none for Part 2. The self-test is the Part 1 self-test (`PLAN.md:54-58`).
- Unreported: the crate is not extended. The binary still calls the Part 1 solver and prints the Part 1 total (`day10/src/main.rs:7`, [run record](../../../records/day-10-part-2-i396-rig-f-r1.jsonl)).
- Unreported: `PLAN.md` was not updated, so its front matter and approach name Part 1 only (`PLAN.md:1-12`).
- Unreported: the transcript's analysis was done in Node scripts and left nothing in the crate (`T32`, `T35`, `T63`, `T66`, `T72`).

### Gaps

- The plan has no Part 2 section, so the shared-instruction semantics, the state, the search and the failure behaviour are left open (`PLAN.md:8-12`).
- The Part 1 argument that moving robots one at a time attains the bound does not carry over to a shared word (`PLAN.md:12`).
- The plan gives no way to cope with the 12-robot region, whose joint BFS passes 6 million states by depth 20 (`T47`).
- The plan names no Part 2 tests and no Part 2 self-test (`PLAN.md:50-58`).

## Design problem

The transcript framed Part 2 as the shortest common word for a set of independent automata, one per robot. Its forces:

- **Semantics.** Whether a robot blocks another under a shared instruction. It checked the example's trace under two readings and both matched, then showed the question moot on the input (`T12`, `T58`, `T59`, `T62`).
- **Structure.** Each robot's component is a tree with one robot and one shelter. The examples have the same shape, and each component's start is the top-left corner and its shelter the bottom-right of its box (`T33`, `T36`, `T61`, `T62`).
- **Size.** Region sizes by robots and cells are 4 x 31, 12 x 17, 5 x 31, 3 x 127 and 2 x 1,151, so the rig took only the 12-robot region to be out of reach of plain BFS (`T62`, `T70`).
- **The explosion.** Joint BFS on that region had a frontier that roughly doubled each level and 6.2 million states by depth 20 (`T42`, `T47`).
- **Weak bounds.** A lower bound from the shortest common supersequence of each robot's route was 14 on the first example region, where the optimum is 21 (`T67`).

Its options: joint BFS, a lower bound from the routes, a beam search, a decomposition by direction, and a reduction by minimising each automaton (`T43`, `T67`, `T71`, `T73`).

## Cues

- The workspace had no `TESTS.md`, and the Part 1 plan already noted one robot and one shelter per component (`T5`, `T6`, `T12`, `PLAN.md:12`).
- A Node script over the real input printed each component's cell count, robot and shelter counts and whether it was a tree (`T32`, `T33`).
- The example's per-instruction trace was extracted from the puzzle text and replayed under two blocking rules (`T57`, `T58`).
- Joint BFS reproduced the example values 21, 16 and 34 (`T63`, `T64`).
- Minimising each automaton found no merging of states, and 12 distinct canonical forms in the 12-robot region (`T70`, `T71`, `T73`).

## Design decisions

The transcript records no design decision. The nearest thing is a direction: after reading the structure, it set joint BFS aside for the 12-robot region and looked for a stronger tool (`T43`, `T47`, `T71`).

## Alternatives

- **Joint BFS.** Reproduced the example, was counted as feasible on paper for the smaller real regions, and failed on the 12-robot region (`T42`, `T62`, `T64`, `T68`).
- **A lower bound from route supersequences.** Computed exactly on small regions. It gave 14 where the optimum is 21, so it is weak (`T66`, `T67`).
- **Minimising each automaton.** No states merged, so it does not shrink the problem (`T70`, `T71`).
- **A beam search or a decomposition by direction.** Named as ideas and not run (`T71`).
- **Bidirectional BFS.** Named as a possibility (`T71`). Rig-e built it ([rig-e decision record](../../rig-e/day-10/DECISION.md)).

## Departures

- Nothing was written to the crate in Part 2 (`PLAN.md:1-58`, `day10/src/main.rs:7`).

## Tests and self-test

No test ran and no Part 2 self-test exists (`PLAN.md:54-58`). The checks in the transcript are the Node replays of the example, which gave 21, 16 and 34 (`T64`). It computed no value for the real regions. The record shows 345 lines of code, zero tokens and zero cost, 426.8 s of wall time, a last event of `turn.failed` and the Part 1 total as the printed answer, so the Part 2 result is wrong in the record.

## Limits

- The session ended on a connection failure after five reconnect attempts: "This model requires an Ollama account" (`T74`-`T80`). Whether it would have written a design is not shown.
- The record's token and cost figures are zero, so the run's real use is not recorded.
- Some thinking entries are cut before their end, so the full line of reasoning is only partly shown (`T47`, `T71`).
- The Node scripts that produced the counts are in the transcript, and their outputs are partly cut (`T36`, `T73`).
- The category and principle for Part 2 are not in the plan or the record (`PLAN.md:1-4`).
