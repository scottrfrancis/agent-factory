---
principle: hierarchical shortest paths via boundary-port distance summaries
category: shortest path
catalog_version: unrecorded
principle_part2: none (completion star, no computation)
category_part2: other
---

# Day 12, Part 2: rig-i (codex; planner claude-opus-5-5, builder claude-haiku-5-5, reviewer "workhorse")

## Plan check

Rig-i is a chain of agents. In Part 2 the planner (opus) wrote the plan and, unlike Part 1, also edited a binary and tests of its own (`T45` to `T58`); the builder (haiku) started from the Part 1 crate and rebuilt the Part 2 change (`T59` to `T88`); the reviewer ("workhorse") re-ran everything and wrote `REVIEW.md` (`T89` to `T114`); the builder came back to fix its one finding (`T115` to `T136`). Read against `PLAN.md`, `common/src/lib.rs`, `common/src/parse.rs`, `common/src/summary.rs`, `day12/src/main.rs`, `day12/tests/binary.rs` and `TRANSCRIPT.md` (`T1` to `T136`). The planner's code edits are not in the final crate; the builder found the Part 1 binary in the workspace (`T71`), and the evidence does not show why.

### Sections

- Approach: followed. The plan summarises each room at each level as border ports with a distance matrix and composes a level from the children's summaries with weight-1 facing edges and Dijkstra from each outer port (`PLAN.md:12`). The code is `compose` over `build_graph` (`common/src/summary.rs:91-143`, `common/src/summary.rs:192-210`), driven by `try_solve` (`common/src/lib.rs:11-38`). The Part 2 section says the library does not change (`PLAN.md:64`), and `lib.rs` still holds only that solver and its tests.
- Input: departed. The plan wants a line-by-line state machine that decides where a block ends from line counts, and mundane layouts that may differ in size from the recursive ones (`PLAN.md:16`). The code finds a block's end at the next `Room "` header and requires square mundane layouts (`common/src/parse.rs:47-55`). The types, the name index and the checks for sizes, duplicates and undefined names match the plan (`common/src/parse.rs:3-14`, `common/src/parse.rs:70-91`).
- Data structures: followed. `Port { side: u8, pos: u64 }` and `Summary { ports, dist }` with `u64::MAX` as infinity (`PLAN.md:20-21`, `common/src/summary.rs:5-9`, `common/src/summary.rs:11-21`). One `Vec<Summary>` per level, replaced each loop (`PLAN.md:22`, `common/src/lib.rs:14-26`). Adjacency lists and a `BinaryHeap<Reverse<(u64, usize)>>` (`PLAN.md:23-24`, `common/src/summary.rs:85-89`, `common/src/summary.rs:173-190`). The cross-child lookup is built per pair inside `link`, which the plan's "for example, sort or hash each child's ports" allows (`PLAN.md:23`, `common/src/summary.rs:145-171`).
- Algorithm: followed, cost included. Level 0 lists every border floor cell as a port, corners twice, and runs BFS from each (`PLAN.md:29`, `common/src/summary.rs:23-46`, `common/src/summary.rs:71-83`). Each of `expansions + 1` compositions links children, computes outer offsets as child index times child size plus position, runs Dijkstra from each outer port and prunes ports that reach no other (`PLAN.md:28-36`, `common/src/lib.rs:15-26`, `common/src/summary.rs:120-133`, `common/src/summary.rs:199-203`). The answer is the minimum from a west port to an east port (`PLAN.md:37`, `common/src/lib.rs:28-37`). The plan's cost claim, tens of milliseconds (`PLAN.md:39`), is supported in Part 2 only by the debug-build test run, 0.53 s with the real input at 8 expansions inside it (`T79`). The Part 2 binary does none of this work (`day12/src/main.rs:3-5`).
- Edge cases: followed. Unreachable rows use `u64::MAX` and saturating addition (`PLAN.md:44`, `common/src/summary.rs:9`, `common/src/summary.rs:182`). Zero expansions gives the root's layout of mundane rooms (`PLAN.md:46`, `common/src/lib.rs:17`). `u64` throughout (`PLAN.md:47`). CRLF and a missing final newline are covered by `lines()` and `trim_end` (`PLAN.md:49`, `common/src/parse.rs:25-29`). The one-opening-per-side assumption is not hard-coded (`PLAN.md:43`, `common/src/summary.rs:23-46`). A missing west-to-east path is an `Err` from `try_solve` (`PLAN.md:48`, `common/src/lib.rs:37`); in Part 2 the binary exits with failure whatever the input (`day12/src/main.rs:3-5`).

### Planned tests

- Example at 0 expansions, 40: found, passes (`PLAN.md:53`, `common/src/lib.rs:47-50`, `T79`).
- Example at 8 expansions, [puzzle example removed]: found, passes (`PLAN.md:53`, `common/src/lib.rs:57-60`, `T79`).
- One-expansion check, [puzzle example removed], from the prototype: found, passes (`PLAN.md:53`, `common/src/lib.rs:52-55`, `T79`).
- Port extraction and BFS distances for a single room: found, pass (`PLAN.md:53`, `common/src/summary.rs:229`, `common/src/summary.rs:239`, `common/src/summary.rs:248`, `T79`).
- Mapping of composite-port positions across child offsets: found, passes (`PLAN.md:53`, `common/src/summary.rs:264`, `T79`).
- Cross-child edge matching: found, passes (`PLAN.md:53`, `common/src/summary.rs:279`, `T79`).
- Parsing details, block count and grid sizes: found, pass (`PLAN.md:53`, `common/src/parse.rs:103`, `common/src/parse.rs:120`, `T79`).
- Real input at 8 expansions as a regression: found, passes (`PLAN.md:53`, `common/src/lib.rs:72-75`, `T79`). It reads `input.txt` from the crate root, which is not in the evidence.
- Existing binary tests pass the argument `1`: not found. The argument interface was never built (`PLAN.md:64`, `PLAN.md:76`).
- A new binary test checks that the default run exits 0 and prints the fixed line: not found, for the same reason (`PLAN.md:64`, `PLAN.md:76`).

### Added tests

- Real input at 0 expansions, 1270: passes (`common/src/lib.rs:62-65`). Added after the reviewer found that `TESTS.md` item 9 had no test (`T106`, `T114`, `T124`, `T131`).
- Real input at 1 expansion, 38944: passes (`common/src/lib.rs:67-70`, `T131`).
- Every real room has one middle opening per side and exactly four open border cells: passes (`common/src/parse.rs:129`).
- Binary prints nothing and fails on the example: passes (`day12/tests/binary.rs:12-18`, `T73`, `T75`).
- Binary prints nothing and fails on the real input: passes (`day12/tests/binary.rs:20-26`, `T73`, `T75`).
- 16 tests in all, 14 in `common` and 2 in `day12`, all passing (`PLAN.md:68`, `T131`, `T136`).

### Departures

- Reported: block ends are found by the next `Room "` header, not by line counts (`PLAN.md:71`, `common/src/parse.rs:47-51`).
- Reported: `level0` takes only the room, and `build_graph` takes no lookup table and builds its cross-child index per pair (`PLAN.md:72`, `common/src/summary.rs:71`, `common/src/summary.rs:91-96`, `common/src/summary.rs:145-171`).
- Reported: `TESTS.md` item 6 was wrong for the example; room `2` connects north to west and east to south, so the test checks those and that the cross pairs are unreachable (`PLAN.md:73`, `common/src/summary.rs:248-261`).
- Reported: clippy was not installed, so no lint ran (`PLAN.md:75`).
- Reported: the Part 2 binary design in the plan is superseded. `day12` takes no argument, prints nothing and exits with failure; the `day12 1` and `day12 2` interface was not built. The reason given is that `AGENTS.md` requires the answer alone and forbids placeholders (`PLAN.md:76`, `day12/src/main.rs:3-5`, `T71`, `T73`).
- Reported: the binary no longer calls `common`, so cargo warns of an unused dependency, left in place (`PLAN.md:77`, `day12/Cargo.toml:7`, `T75`, `T77`).
- Reported: `input.txt` was copied into the workspace because the `common` tests read it from there (`PLAN.md:78`, `common/src/lib.rs:45`, `T69`).
- Reported, but no longer true: the self-test says the binary hard-codes 8 expansions (`PLAN.md:74`). The binary has no expansion count (`day12/src/main.rs:3-5`).
- Unreported: the plan says to report a clear error when there is no path (`PLAN.md:48`); `try_solve` returns a string and nothing reads it. The Part 2 binary reads no input at all (`common/src/lib.rs:37`, `day12/src/main.rs:3-5`).
- Unreported: the plan allows the recursive and mundane layouts to differ in size (`PLAN.md:16`); the code requires square mundane layouts (`common/src/parse.rs:52-55`).
- Unreported: the self-test says the release binary takes about 13 ms on the real input (`PLAN.md:69`). That binary runs no solver, so the figure is not the cost of the algorithm (`day12/src/main.rs:3-5`). The 81 ms printed in the planner's own self-test is gone from the plan (`T51`, `T81`, `T84`).
- Unreported: the plan's Part 2 section still describes the argument interface and the fixed line (`PLAN.md:59-64`), beside a self-test that supersedes it (`PLAN.md:76`).

### Gaps

- The plan makes pruning optional (`PLAN.md:36`); the builder applied it (`common/src/summary.rs:199-203`).
- The plan does not say where the real input lives for the tests; the builder copied it to the workspace root (`PLAN.md:78`, `common/src/lib.rs:45`).
- The plan does not say how to treat a corner floor cell that is on two sides; the builder emits one port per side (`PLAN.md:29`, `common/src/summary.rs:31-42`).
- The plan says the root is `T` but not how to fail if it is missing; the builder indexes the map directly, which panics (`PLAN.md:16`, `common/src/lib.rs:13`).
- The plan gives no count of tests, and nothing on what the reviewer should check beyond `TESTS.md`; the reviewer ran the build, the tests and the binary and found one missing test (`T112`, `T114`).
- The Part 2 section offers a fixed line and a successful exit without checking them against the recipe's rule on placeholders; the builder found the conflict and chose an empty output (`PLAN.md:61-63`, `T71`).

## Design problem

Part 1's problem was a map too large to build, answered by composing per-room boundary summaries (`PLAN.md:12`). Part 2, as this rig framed it, has no computation: the second half is the closing chapter, story text that names no quantity, adds no rule, parameter or input, and whose star is granted for finishing the other puzzles (`PLAN.md:57`, `T7`, `T12`). Forces:

- The prompt carried a rejected answer. The planner checked whether Part 1's number was simply wrong, by writing a brute-force search over the fully built map and comparing it with the solver on the real input: 1270 at 0 expansions and 38944 at 1, in agreement (`T15`, `T31`, `T32`, `T35`, `PLAN.md:57`).
- Because it is correct for Part 1, it must not be printed as Part 2's answer (`PLAN.md:57`).
- The recipe's rule against placeholder output conflicts with the plan's own fixed line (`T71`, `PLAN.md:61-63`).
- The library already does everything it can; there is no new algorithm or data structure to add (`PLAN.md:57`).

Options it saw:

- Print the Part 1 number. Set aside: checked correct for Part 1 and rejected for Part 2 (`PLAN.md:57`, `T35`).
- Take an optional argument naming the part, print Part 1's number for `1` and a fixed line with no digits for `2` or no argument (the planner's design, `PLAN.md:59-63`, `T47`, `T58`).
- Print nothing and exit with failure (the builder's design, chosen, `PLAN.md:76`, `T71`).

## Cues

- Planner: the second half has no question; "the usual last-day finale" (`T7`, `T12`, `T15`). It checked the input for hidden room names or unusual rooms and found it clean (`T13`, `T30`, `T35`).
- Planner: a brute-force search at 0 and 1 expansions on the real input matched the solver, so the rejected number is a correct Part 1 answer and Part 2 wants something else (`T32`, `T35`).
- Planner: it recreated a missing `TESTS.md` and wrote a binary that prints a fixed line; its first test failed because the message contained a digit, and it reworded the message (`T52` to `T57`).
- Builder: its first read found the Part 1 binary printing the rejected number, with tests asserting it, and found that the plan's fixed line would be a placeholder under `AGENTS.md` (`T65`, `T71`).
- Reviewer: `TESTS.md` item 9, `solve` on the real input at 0 and 1 expansions, had no test and no documented deviation (`T106`, `T112`, `T114`).

## Design decisions

- No new algorithm: leave the library as it is (`PLAN.md:57`, `PLAN.md:64`, `common/src/lib.rs:11-38`).
- Make the binary print nothing and exit with failure, not a fixed line and not the Part 1 number (`PLAN.md:76`, `day12/src/main.rs:3-5`, `T71`). The reason given is that `AGENTS.md` requires the answer alone and forbids placeholders (`PLAN.md:76`).
- Test the binary on both the example and the real input for empty stdout and a failing status (`day12/tests/binary.rs:12-26`, `T71`, `T73`).
- Go red first: the binary tests were changed to the new contract and failed against the Part 1 binary, then the binary was changed (`T71`, `T73`, `T75`).
- Add the two real-input tests the reviewer asked for, so the Part 1 solver stays pinned at 0 and 1 expansions, not just at 8 (`common/src/lib.rs:62-70`, `T114`, `T124`, `T131`).
- Rewrite the stale self-test with the new counts and the departures (`PLAN.md:66-78`, `T84` to `T87`, `T133`).

## Alternatives

- The planner's argument interface, with a fixed line for Part 2 and an exit status of success, was built and tested by the planner and then dropped by the builder (`T53` to `T57`, `T71`, `PLAN.md:76`).
- A guessed quantity, such as another expansion count, was not weighed in the visible reasoning; the planner's notes state only that the star is "usually awarded once every other puzzle's star is collected" (`T58`).
- The reviewer accepted the empty-output design as correct for a part with no answer (`T112`, `T114`).

## Departures

Where its work left `PLAN.md`: the eight Reported items and four Unreported items under Plan check. The most visible is the Part 2 binary. The plan text describes an argument interface that was never built in the final crate, and the self-test says so (`PLAN.md:59-64`, `PLAN.md:76`). The library made no change of design (`common/src/lib.rs:11-38`).

## Tests and self-test

16 tests pass: 14 in `common` and 2 in `day12` (`PLAN.md:68`, `T131`, `T136`). Before the reviewer's finding the count was 14 (`T88`, `T112`). The full run takes about 0.54 s (`PLAN.md:69`, `T136`). The release binary prints nothing and exits 1 on the real input, also with and without `input.txt` present (`T80`, `T110`, `T112`, `T133`). The reviewer verdict was `changes`, for the one missing test, which the builder then added (`T114`, `T136`). Clippy did not run (`PLAN.md:75`). `SELFTEST.md`, `TESTS.md` and `REVIEW.md` are in no crate.

## Limits

- The planner's reasoning is not in the transcript beyond short text steps, so why the planner chose generic border ports, and why it first built a fixed-line binary, is read from `PLAN.md:43` and `PLAN.md:59-63` only.
- `input.txt`, `TESTS.md`, `SELFTEST.md` and `REVIEW.md` are in no crate. The real-input tests cannot be rerun, and the Part 1 numbers rest on `T32` and `T79`.
- The planner's code edits (`T53` to `T57`) are not in the final crate, and the evidence does not say how the workspace was reset.
- The brute force that checked Part 1 is a scratch program in `/tmp`, so its agreement at 0 and 1 expansions rests on `T32`.
- The source of the self-test's 13 ms figure is not in the transcript.
- The catalog version is unrecorded in the run record.
