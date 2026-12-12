---
principle: arc consistency (constraint propagation to a fixpoint)
category: constraint solving
principle_part2: Hamiltonian cycle by edge propagation and backtracking with subtour elimination
category_part2: constraint solving
catalog_version: unrecorded
---

# Day 9, Part 2: decision record for rig-a

This record covers Part 2. The crate holds both parts: `PLAN.md` keeps the Part 1 sections and adds a Part 2 section and front matter (`PLAN.md:4-5`, `PLAN.md:94-138`), the library gains a module `circuit` (`common/src/lib.rs:140-141`) and the binary prints the Part 2 total (`day09/src/main.rs:6`). The transcript is the Part 2 session only (`T2`, `T33`). The run record gives the answer [answer], the lines, tokens and time ([run record](../../../records/day-09-part-2-i216-rig-a-r1.jsonl)). The Part 1 record is the earlier chapter's evidence; here Part 1 matters only as the base the plan extends.

## Plan check

The Part 2 plan is the section at `PLAN.md:94-138`; Part 1's `Input` section at `PLAN.md:25-31` is what it extends. The plan has no separate `Input`, `Data structures`, `Algorithm` or `Edge cases` headings for Part 2, so each bullet below reads the matching paragraphs of the Part 2 section.

### Sections

- Approach: followed. Part 2 asks for one closed loop over all trace cells, domain arc consistency cannot see loops, so the model moves from cell domains to edge variables (`PLAN.md:94-102`). The code is an edge solver with propagation and a trail (`common/src/circuit.rs:1-2`, `common/src/circuit.rs:17-29`) wired in through `solve_loop` (`common/src/lib.rs:140-141`).
- Input: departed. The plan reuses the Part 1 board and says nothing of a second parse (`PLAN.md:25-31`, `PLAN.md:94-102`). The Part 2 solver re-reads the text itself into a `Vec<Vec<char>>`, drops blank lines, checks row width and rejects an unknown glyph (`common/src/circuit.rs:173-182`, `common/src/circuit.rs:220`), and does not use the Part 1 `parse` (`common/src/lib.rs:32-47`).
- Data structures: departed. The plan has a flat `Vec<u8>` of tri-state edges indexed `2*cell` and `2*cell+1`, edges touching a wall or the border set off from the start, a `partner: Vec<u32>` and a trail (`PLAN.md:102-107`, `PLAN.md:111-113`, `PLAN.md:121-123`). The code has the flat edge vector and the trail as planned (`common/src/circuit.rs:23`, `common/src/circuit.rs:26`, `common/src/circuit.rs:208`), but a wall or border edge is not stored as off: an adjacency table holds `None` there (`common/src/circuit.rs:19-20`, `common/src/circuit.rs:187-201`), and `partner` is a `Vec<usize>` (`common/src/circuit.rs:24`).
- Algorithm: departed, cost included. Degree rule, subtour rule, propagation by a queue, branching on the most constrained cell with on tried before off, and a stop at a second solution are all as planned (`PLAN.md:108-125`; `common/src/circuit.rs:95-121`, `common/src/circuit.rs:122-130`, `common/src/circuit.rs:132-169`). The one change is where the subtour rule runs: the plan applies it right after each join (`PLAN.md:114-117`), the code applies it in the per-cell check, where a cell with one on edge turns off an unknown edge to its own path partner (`common/src/circuit.rs:111-112`). The cost claim is linear propagation per assignment and a run well under a second (`PLAN.md:129-131`). The release binary ran in 0.010 s (`T26`). `choose` scans every cell at every search node (`common/src/circuit.rs:134-146`), a per-node cost the plan does not state.
- Edge cases: followed. A given shape pointing off the board or at a wall is a contradiction (`PLAN.md:129-133`; `common/src/circuit.rs:224`). A board with no loop gives `None` (`PLAN.md:131-133`; `common/src/circuit.rs:184`, `common/src/circuit.rs:244`, `common/tests/part2.rs:14`). The odd-parity case is not checked outright; the search exhausts the tree and finds no loop. Totals are `u64` (`PLAN.md:133`; `common/src/lib.rs:25`).

### Planned tests

`TESTS.md` is not in the crate (`T33`). The plan's Part 2 test paragraph names what it holds (`PLAN.md:135-138`).

- First worked board through `solve_loop`, expecting its Part 2 total: found, passes (`common/tests/part2.rs:7`; `T23`).
- Second worked board (the large one) through `solve_loop`: found, passes (`common/tests/part2.rs:9`; `T23`).
- First worked board through the binary: found, passes (`day09/tests/binary.rs:12`; `T29`).
- Large worked board through the binary: found, passes (`day09/tests/binary.rs:14`; `T29`).
- Repaired first board through `repair`: found, passes (`common/tests/part2.rs:8`; `T23`).
- Repaired large board through `repair`: found, passes (`common/tests/part2.rs:10-12`; `T23`).
- Already-closed small board through `solve_loop`, total equal to its Part 1 total: found, passes (`common/tests/part2.rs:13`; `T23`).
- Already-closed small board through the binary: found, passes (`day09/tests/binary.rs:13`; `T29`).
- A tiny board with no possible single loop gives `None`: found, passes (`common/tests/part2.rs:14`; `T23`).

### Added tests

- `tiny_loop`, a 2 by 2 open board whose only loop is `F7` over `LJ`, total 20060: passes (`common/tests/part2.rs:15`; `T23`). The plan names no 2 by 2 board.

### Departures

- Reported: the subtour rule runs inside the per-cell check, not right after each join (`PLAN.md:88-90`; `common/src/circuit.rs:111-112`; `PLAN.md:114-117`).
- Reported: the binary tests were not seen failing before the code, since the failing library tests stopped the first run (`PLAN.md:90-92`; `T20`, `T29`; `T33`).
- Unreported: the Part 2 solver parses the text itself and does not reuse the Part 1 parser (`common/src/circuit.rs:173-182`; `PLAN.md:25-31`).
- Unreported: edges that face a wall or the border are absent from the adjacency table instead of stored as off, and `partner` is `usize` instead of `u32` (`common/src/circuit.rs:19-20`, `common/src/circuit.rs:24`, `common/src/circuit.rs:187-201`; `PLAN.md:104-107`, `PLAN.md:113`).
- Unreported: a board with fewer than four trace cells is rejected at once (`common/src/circuit.rs:183-185`); the plan names only a board with none (`PLAN.md:131-132`).

### Gaps

- The plan does not say which unknown edge of the chosen cell to branch on. The builder takes the first in direction order (`common/src/circuit.rs:148`).
- It does not say how ties between equally constrained cells break. The first cell in scan order wins (`common/src/circuit.rs:142-145`).
- It does not say how deep the recursion may go or what to do about the stack. `search` recurses once per branch with no guard (`common/src/circuit.rs:150-169`).
- It does not separate "no loop" from "more than one loop" in the result. Both are `None` and the binary exits 1 (`common/src/circuit.rs:244-246`, `day09/src/main.rs:8`).
- It does not say how the queue is seeded. The builder seeds every trace cell after the given shapes are applied (`common/src/circuit.rs:215-239`).
- It does not say whether the new solver shares the Part 1 parser. The builder wrote a second parse (`common/src/circuit.rs:173-182`).

## Design problem

Part 2 asks for the one completion of the board in which every trace cell lies on a single closed loop, a Hamiltonian cycle of the grid graph whose vertices are the non-obstruction cells, consistent with the given shapes (`PLAN.md:96-98`). The forces the plan names:

- Domain arc consistency cannot see a loop, so Part 1's design is not enough (`PLAN.md:99-100`).
- A loop closed early is a dead end; only the closing edge of the whole board may close one (`PLAN.md:111-117`).
- The board has about 19,600 cells and 39,000 edges, so each assignment must cost little and a failed branch must be undone cheaply (`PLAN.md:121-123`, `PLAN.md:129-130`).
- The answer must be unique, otherwise the run fails (`PLAN.md:123-125`).
- The prompt told the rig the Part 1 total was rejected for Part 2 (`T33`), so the old propagation could not be the whole design.

The plan names one design, edge variables with propagation and backtracking (`PLAN.md:102-127`). The only option it sets aside by name is staying with cell domains (`PLAN.md:99-100`).

## Cues

- The statement of the loop requirement, one closed loop through every trace cell, is restated as a Hamiltonian cycle on the grid graph (`PLAN.md:96-98`).
- The requirement of a single answer becomes the rule that the search must find exactly one loop (`PLAN.md:123-125`; `common/src/circuit.rs:151-153`, `common/src/circuit.rs:244`).
- The two worked repairs become library and binary tests with their repaired boards (`PLAN.md:135-137`; `common/tests/part2.rs:7-12`).
- The rejected Part 1 value in the prompt tells the rig the Part 1 total does not answer Part 2 (`T33`).

## Design decisions

- One tri-state variable per pair of adjacent cells, so degree and loop constraints are stated on edges (`PLAN.md:102-107`; `common/src/circuit.rs:5-7`, `common/src/circuit.rs:23`). The plan gives the reason: a cell domain cannot see a loop (`PLAN.md:99-100`).
- The degree rule: two on edges turn the rest off; when on plus unknown is two, the unknowns turn on; more than two on or fewer than two possible is a failure (`PLAN.md:108-110`; `common/src/circuit.rs:95-121`).
- A `partner` array holds, for each path endpoint, the cell at the other end, so a join and a premature loop are found in constant time (`PLAN.md:111-116`; `common/src/circuit.rs:36-39`, `common/src/circuit.rs:69-84`). A loop that closes is allowed only when the on edges equal the trace cells (`common/src/circuit.rs:73-76`).
- Every change goes on a trail that a failed branch pops, so the board is never cloned (`PLAN.md:121-123`; `common/src/circuit.rs:11-15`, `common/src/circuit.rs:40-48`, `common/src/circuit.rs:160-168`).
- The search branches on the cell with the fewest choices, preferring one that already has an on edge, and tries on before off (`PLAN.md:118-121`; `common/src/circuit.rs:132-149`, `common/src/circuit.rs:160`).
- The search goes on after the first solution only to learn whether a second exists, and the run fails unless there is exactly one (`PLAN.md:123-125`; `common/src/circuit.rs:151-153`, `common/src/circuit.rs:244-246`).
- The price is read from each cell's two on edges through the Part 1 cost function over all cells (`PLAN.md:126-127`; `common/src/circuit.rs:281-289`).

## Alternatives

The plan names one rejected option: keeping Part 1's cell domains, which cannot express a loop (`PLAN.md:99-100`). It does not weigh a union-find against the `partner` array, a cloned board against the trail beyond the clause "no cloning of the board" (`PLAN.md:121-123`), or any global pruning such as a connectivity test. The transcript's reasoning is withheld (`T1`, `T4`, `T9`, `T12`, `T15`, `T18`, `T21`, `T24`, `T27`, `T30`), so no other alternative is visible.

## Departures

The code departs from the plan in where the subtour rule runs, in a second parse, in how wall edges and `partner` are stored and in an extra size guard. See `Plan check`, `Departures`. None changes the result: the binary prints [answer] and the suite passes (`T26`, `T29`).

## Tests and self-test

- The plan's Self-test reports 16 tests, 6 Part 1 library, 7 Part 2 library and 3 binary, all passing, a release run of about 0.01 s on the real input and a search that exhausts the tree and finds a unique loop (`PLAN.md:82-92`).
- The transcript agrees. The first Part 2 run shows 6 of 7 new library tests failing before the code (`T20`), the next run shows 7 passing (`T23`), and the last run shows 6, 7 and 3 passing (`T29`). The release run printed [answer] in 0.010 s (`T26`).
- The run record gives gate path consensus, 463 lines, 186,208 tokens (12,364 output), 117.4 s wall time (model time 114.75 s), 11 tool calls, model claude-opus-5-5 in claude-code, `plan_first` and `red_first` true ([run record](../../../records/day-09-part-2-i216-rig-a-r1.jsonl)).

## Limits

- Every thinking entry is withheld (`T1`, `T4`, `T9`, `T12`, `T15`, `T18`, `T21`, `T24`, `T27`, `T30`). Why the rig chose a `partner` array over a union-find, why it chose no global pruning and why it expected a shallow search is not shown.
- The plan does not record how many search nodes the real board needed, and the transcript shows no count. The claim that the run is fast rests on the 0.010 s run (`T26`).
- `TESTS.md` is not in the crate and the transcript says it was missing and was rewritten (`T33`), so the test list rests on `PLAN.md:135-138` and the test files.
- `input.txt` is not in the crate (`T25` copies it in), so the answer cannot be rerun from the evidence.
- The 463-line figure is the run record's. It cannot be rebuilt from the files, which hold 448 source lines in `common/src/lib.rs`, `common/src/circuit.rs` and `day09/src/main.rs` and 43 more in the three test files, and the record does not say which it counts.
