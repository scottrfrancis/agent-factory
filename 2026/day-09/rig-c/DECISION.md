---
principle: arc consistency / unit propagation on degree-two constraints
category: constraint solving
principle_part2: backtracking search with propagation and subtour elimination
category_part2: constraint solving
catalog_version: unrecorded
---

# Day 9, Part 2: decision record for rig-c

This record covers Part 2. Rig-c is the one rig whose workspace held no code for the earlier part: the first listing of `/work` shows only the recipe files (`T5`), and the prompt does not mention earlier code ([prompt](../../../runs/day-09-part-2-i216-rig-c-r1/prompt.md)). So its `PLAN.md` is one document for both parts, with a Part 1 relaxation and a `Part 2` section (`PLAN.md:33-48`, `PLAN.md:215-234`), and its crate is a fresh build that prints the Part 2 total (`day09/src/main.rs:18-19`). No Part 1 record exists for this rig. The run record gives the answer [answer], the lines, tokens and time ([run record](../../../records/day-09-part-2-i216-rig-c-r1.jsonl)).

## Plan check

The plan is a single document. Where a section covers both parts, the bullet checks the code that serves Part 2.

### Sections

- Approach: followed. Both parts are one constraint program over the adjacencies, a fixpoint of degree rules plus a subtour rule, then global feasibility checks, then a depth-first search on the square with the fewest completions, then a verified and priced repair (`PLAN.md:50-83`). The code matches (`common/src/solver.rs:1-8`, `common/src/solver.rs:243-279`, `common/src/solver.rs:298-365`, `common/src/solver.rs:391-455`, `common/src/solver.rs:459-527`).
- Input: followed. A flat row-major `Vec<char>` in a `Board` with width and height, and one parser that the tests also use (`PLAN.md:85-93`; `common/src/board.rs:5-11`, `common/src/board.rs:24-48`).
- Data structures: departed. The plan lists `cell_edges[u][d]` and `cell_nbrs[u][d]`, per-square counters `yes[u]` and `unknown[u]`, a rollback union-find, a trail and a work list (`PLAN.md:95-116`). The code has the edge table, the union-find, the trail and the queue as planned (`common/src/solver.rs:82`, `common/src/solver.rs:22-67`, `common/src/solver.rs:88-90`), but it does not keep a neighbour table: `nbr` is a local in `new` (`common/src/solver.rs:107-119`), and the counter is named `open` (`common/src/solver.rs:86`). The squares are renumbered densely as planned (`PLAN.md:98-101`; `common/src/solver.rs:98-106`).
- Algorithm: departed, cost included. Propagation, the global check and the search are as planned (`PLAN.md:120-145`; `common/src/solver.rs:243-279`, `common/src/solver.rs:298-365`, `common/src/solver.rs:391-455`). The plan has propagation refuse, that is turn false, an edge that would close a short cycle (`PLAN.md:125-127`). In the code a closing edge in the forced-all branch is a conflict (`common/src/solver.rs:262-265`) and a closing edge made true is a conflict (`common/src/solver.rs:204-206`); undecided edges that would close a short cycle are turned false only in `global_check` (`common/src/solver.rs:300-304`). The cost claim, O(cells) per node, about a few million steps and about ten milliseconds on the real board (`PLAN.md:127-128`, `PLAN.md:143-145`), holds: the release binary took 8 ms (`T229`) and the search never guessed (`T155`).
- Edge cases: departed. Border and obstruction forcing, an isolated damaged square, a drawn tile contacting an obstruction or the outside and the closing edge are as planned (`PLAN.md:155-168`; `common/src/solver.rs:159-161`, `common/src/solver.rs:251-254`, `common/src/solver.rs:204-206`; `day09/src/main.rs:11-24`). The plan says the search confirms the repair is unique (`PLAN.md:169-171`). The binary calls `solve_and_cost`, which asks for one repair and stops at the first (`day09/src/main.rs:18`; `common/src/solver.rs:620-623`, `common/src/solver.rs:450-452`). Uniqueness is checked only in tests (`common/tests/part2.rs:39-47`, `common/tests/part2.rs:194-198`).

### Planned tests

The plan's Tests section lists coverage in prose (`PLAN.md:173-213`); `TESTS.md` is not in the crate.

- The tile table and the position factor: found, passes (`common/tests/part1.rs:7`; `T226`).
- Part 1 total and deduced board on each statement board: found, pass (`common/tests/part1.rs:22-60`; `T226`).
- Part 2 total and complete repair on the same boards, compared shape by shape: found, pass (`common/tests/part2.rs:7-35`).
- Uniqueness of the repair on each example, asked of the search through `solve_up_to`: found, pass (`common/tests/part2.rs:39-47`).
- Every shape Part 1 forced is also in the full repair: found, passes (`common/tests/part2.rs:51-63`).
- A board that cannot be repaired gives nothing: found, passes (`common/tests/part2.rs:66-75`, `day09/tests/binary.rs:82-87`).
- The compiled program's stdout on each example, alone: found, pass (`day09/tests/binary.rs:67-80`).
- On the real input, the repair walked as one circuit with every contact reciprocated and every drawn tile kept, and its price recomputed from the shapes: found, passes (`common/tests/part2.rs:173-192`). The test reads `input.txt` from the workspace root (`common/tests/support/mod.rs:104-108`).
- On the real input, the search finds no second repair: found, passes (`common/tests/part2.rs:194-198`).
- On the real input, the search made no guesses: found, passes (`common/tests/part2.rs:201-215`).
- The real input through the compiled program, compared with the library total: found, passes (`day09/tests/binary.rs:89-107`).

### Added tests

- `real_input_is_repairable`, the real board parses as 140 by 140 and has a repair: passes (`common/tests/part2.rs:77-84`). The plan's list does not name it, and the transcript notes it was missing from `TESTS.md` (`T218`).
- `part1_leaves_the_real_board_incomplete`, the degree rules alone leave cells undecided on the real board and the full repair costs more: passes (`common/tests/part2.rs:217-228`).

### Departures

- Reported: the search never has to guess on this board; the depth-first search, trail and rollback union-find stay built and exercised, and a test asserts a guess count of zero (`PLAN.md:253-258`; `common/tests/part2.rs:201-215`; `T155`).
- Reported: cut vertices are not checked separately, only connectivity and bridges (`PLAN.md:259-262`; `common/src/solver.rs:324-361`).
- Reported: `solve_report` exists only to expose the guess count, and the solver runs on a thread with a 256 MiB stack (`PLAN.md:263-266`; `common/src/solver.rs:565-578`, `common/src/solver.rs:628-635`).
- Reported: the union-find has no path compression, so `find` is logarithmic (`PLAN.md:267-269`; `common/src/solver.rs:34-40`).
- Unreported: the neighbour table is not kept and the counter is `open` (`PLAN.md:98-101`, `PLAN.md:106-107`; `common/src/solver.rs:86`, `common/src/solver.rs:107-119`).
- Unreported: short-circuit edges are refused in `global_check`, not in propagation (`PLAN.md:125-127`; `common/src/solver.rs:300-304`).
- Unreported: the binary does not prove uniqueness (`PLAN.md:169-171`; `day09/src/main.rs:18`; `common/src/solver.rs:620-623`).
- Unreported: the plan on disk was edited after the build, in four calls (`T189`, `T201`, `T210`, `T216`), and the plan's own Self-test section was appended after the code (`T192`). The check above reads the final text.

### Gaps

- The plan does not say how the search breaks ties between squares with the same number of completions. The builder orders by completions, then by open adjacencies, and the first square wins (`common/src/solver.rs:381-384`).
- It does not say how the recursion is kept from overflowing the stack. The builder spawned a thread (`common/src/solver.rs:565-578`).
- It does not say which exit codes mean what. The builder uses 2 for an unreadable or unparsable input and 3 for no repair (`day09/src/main.rs:8`, `day09/src/main.rs:14-15`, `day09/src/main.rs:22`).
- It does not say where the real-input tests find the input. The builder reads `../input.txt` relative to the crate (`common/tests/support/mod.rs:104-108`).
- It does not say whether CRLF input is accepted. The parser trims each line (`common/src/board.rs:26`).

## Design problem

The task as the rig framed it: the board is a Hamiltonian cycle problem on the 19,000 non-obstruction squares of a 140 by 140 board, of which 5,843 carry a drawn shape and 13,157 are damaged (`T13`). Part 1's rules are a relaxation of it (`PLAN.md:41-48`). The forces:

- A drawn tile fixes exactly its own two adjacencies and cascades through degree rules (`T13`; `PLAN.md:60-68`).
- The loop rule needs a way to know quickly whether two squares are on the same path, and the way must be undone when the search backs up (`PLAN.md:108-111`).
- Hamiltonian cycle is hard in general, so the design needs a cheap necessary condition to reject branches (`PLAN.md:74-78`; `T13`).
- The search must still handle boards that deduction does not finish, such as the small examples and any unsolvable board (`PLAN.md:139-143`).
- The answer must be unique for the price to be defined (`PLAN.md:169-171`).

Options the rig saw: a transfer-matrix enumeration over a frontier, a reformulation through fully packed loops, and plain propagation with a search fallback (`T13`). It picked the last and wrote that it would find out how far propagation gets (`T13`).

## Cues

- The puzzle's loop requirement, restated as a degree-two spanning connected subgraph, a Hamiltonian cycle that agrees with every drawn tile (`PLAN.md:37-48`).
- The counts of the real input, 600 obstructions, 5,843 drawn tiles and 13,157 damaged ones, which suggest propagation from many fixed tiles (`T13`).
- The worked repairs in the puzzle, which the rig checked its position formula against and uses in the tests (`T13`; `common/tests/part2.rs:13-35`).
- The rejected value in the prompt, which turned out to equal the degree-rule total on the real board: 7,983,854,902 (`T155`, `T156`).

## Design decisions

- Variables on the adjacencies, not the tiles, so one program serves Part 1 and Part 2 (`PLAN.md:52-58`; `common/src/solver.rs:1-8`). Part 1 runs it without the loop rule (`common/src/solver.rs:581-590`).
- Degree rules with counters `yes` and `open`, constant time per change (`PLAN.md:106-107`; `common/src/solver.rs:243-279`).
- A rollback union-find over the true adjacencies, union by size and no path compression, so a short loop is found without scanning and the structure can be rewound (`PLAN.md:108-111`; `common/src/solver.rs:22-67`).
- A trail of `(edge, old state)` so a branch undoes exactly its own changes (`PLAN.md:112-114`; `common/src/solver.rs:88`, `common/src/solver.rs:212-231`).
- A global check at every fixpoint: reject short-circuit edges, then one lowlink pass over the not-false graph for connectivity and bridges (`PLAN.md:74-78`, `PLAN.md:130-133`; `common/src/solver.rs:298-365`).
- Branch on the square with the fewest completions, enumerating each pair of contact sides (`PLAN.md:135-139`; `common/src/solver.rs:369-387`, `common/src/solver.rs:420-444`).
- Verify before pricing: walk the cycle and check it visits every square (`PLAN.md:147-150`; `common/src/solver.rs:459-527`).
- Run the solver on a thread with a large stack (`common/src/solver.rs:565-578`).

## Alternatives

- A transfer-matrix or fully-packed-loop formulation was considered and set aside as probably overkill (`T13`).
- Doubt that a Hamiltonian cycle over 19,000 squares would be tractable was settled by trying propagation first and adding search only if it stalled (`T13`).
- A separate check for cut vertices, which the Self-test says was left out because it proved unnecessary; the plan's Algorithm names only connectivity and bridges (`PLAN.md:74-78`, `PLAN.md:259-262`).
- A diagnostic test showed the search is not needed on this board: zero guesses, 1,881 squares undecided by Part 1 alone (`T154`, `T155`). The search code was kept anyway (`PLAN.md:253-258`).

## Departures

The build left its plan in the data structures, the place where short loops are refused, the uniqueness check in the binary and a revised plan text. See `Plan check`, `Departures`. The result was not affected: the printed total is [answer] and the checks pass (`T229`, `T226`).

## Tests and self-test

- The plan's Self-test reports 26 tests, 7 for the degree-rule repair, 14 for the full repair and 5 that run the program, a whole suite well under a second and a release run of about 10 ms (`PLAN.md:236-249`).
- The transcript agrees: a clean rebuild ran 5, 7 and 14 tests, all passing (`T226`), and the release binary ran in 8 ms and printed one line of digits (`T229`). The Part 1 tests were seen failing before the solver, 6 of 7 (`T84`). A bug in the cycle walk made every Part 2 call fail at first (`T107`, `T108`); after the fix the Part 2 tests passed at once, which the rig doubted and checked by running the binary (`T117`, `T118`).
- The run record gives gate path consensus, 1,225 lines, 6,447,150 tokens (78,012 output, 6,282,454 of the total cached), 1,156.8 s wall time, 78 tool calls, model `coder` through litellm in the pi harness, cost reported as 0, `plan_first` and `red_first` true; the last event is `compaction_start` ([run record](../../../records/day-09-part-2-i216-rig-c-r1.jsonl)).

## Limits

- The record's last event is a compaction, so the context was compacted at least once; the transcript does not mark where.
- The plan was revised after the build (`T189`, `T201`, `T210`, `T216`). The text the rig first wrote (`T19`) is visible only as the write call and not as the diff, so the original Plan check cannot be made.
- The real-input tests read `input.txt` from the workspace root, which is not in the crate, so they cannot be rerun from the evidence (`common/tests/support/mod.rs:104-108`).
- The 5,843 and 13,157 counts and the "1,881 undecided" count come from transcript output, not from a file in the crate (`T13`, `T155`).
- `TESTS.md` and `SELFTEST.md` are not in the crate (`T22`, `T231`).
- Each harness counts tokens its own way; this total is cached input in the main and is not comparable with a claude-code total.
