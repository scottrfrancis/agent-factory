---
principle: connected components plus BFS shortest paths
category: shortest path
catalog_version: unrecorded
principle_part2: A* on a product automaton with pairwise pattern-database heuristic
category_part2: shortest path
---

# Day 10, Part 2: rig-b decision record

This record covers Part 2. Three agents worked in turn: a planner (`T1`-`T50`), a builder (`T51`-`T141`) and a reviewer whose session never produced output (`T142`-`T149`). The run record names `claude-opus-5-5` for the plan node, `claude-haiku-5-5` for the build node and `kimi-k3` for the review node ([run record](../../../records/day-10-part-2-i396-rig-b-r1.jsonl), [run graph](../../../runs/day-10-part-2-i396-rig-b-r1/graph.json)).

## Plan check

The Part 2 plan is the `## Part 2` section of `PLAN.md` (`PLAN.md:68-137`). Its sub-sections are mapped to the named sections below.

### Sections

- Approach: followed. Parsing, the compartment labelling and the one-robot-one-shelter check are reused; each compartment becomes a machine, a map is the synchronous product, and the cost is the product-graph distance found by A* (`PLAN.md:70-82`). The code builds machines and searches their product (`common/src/lib.rs:112-119`, `common/src/lib.rs:265-315`).
- Input: followed. "Parsing, the border and byte checks ... reused unchanged" (`PLAN.md:72`). `parse_regions` is the Part 1 function (`common/src/lib.rs:23-88`).
- Data structures: departed. The plan's `PairTable` has `b: usize` and a single machine gets a table "with the same shape and `nb = 1`" (`PLAN.md:88`). The code has `b: Option<usize>` and reads `0` for a missing second machine (`common/src/lib.rs:363-375`). The code also refuses a component of more than 65,536 tiles, which the plan does not state (`common/src/lib.rs:284-289`). The `Machine` type, the packed `u64` state, the heap and the best-g map are as planned (`PLAN.md:76-89`, `common/src/lib.rs:256-262`, `common/src/lib.rs:318-338`, `common/src/lib.rs:479-480`).
- Algorithm: followed, cost included. The five steps are machines, pair tables by backward BFS over reverse edges in CSR form, a heuristic that is the maximum over tables with a prune on an unreachable entry, A*, and a checked product (`PLAN.md:91-97`, `common/src/lib.rs:395-450`, `common/src/lib.rs:463-473`, `common/src/lib.rs:481-503`, `common/src/lib.rs:131-144`). The code also folds Part 1's compartment grouping into one shared helper that `region_cost` now calls, where the plan says the Part 1 functions "stay as they are" (`PLAN.md:106`, `common/src/lib.rs:95-103`, `common/src/lib.rs:197-225`). The plan's cost is that building the one 1.3-million-state table dominates at about 0.3 s and the rest takes milliseconds (`PLAN.md:99`). The run shows the whole release binary in 0.13 s warm and the shell timing 0.236 s on one run (`PLAN.md:128`, `T117`, `T121`).
- Edge cases: followed. A wall bump is a self-loop in `next` (`common/src/lib.rs:307-311`). A robot may leave its shelter, since only the state popped at the goal ends the search (`common/src/lib.rs:485-487`). An unsolvable map is an error from the prune or an empty heap (`common/src/lib.rs:475-478`, `common/src/lib.rs:503`). A single machine gets its own table (`common/src/lib.rs:382-384`). A cost that does not fit in `u16` is an error (`common/src/lib.rs:441-443`, `common/src/lib.rs:488`, `common/src/lib.rs:498`) (`PLAN.md:111-115`).

### Planned tests

The plan lists them in prose, and `TESTS.md` is in no crate (`PLAN.md:119-123`). All pass in the one run that shows them: 28 library tests and 6 binary tests (`T113`, `T121`).

- The three example maps through `region_cost_broadcast`: found as `bc_ex1a_broadcast_cost_is_21`, `bc_ex1b_broadcast_cost_is_16` and `bc_ex1c_broadcast_cost_is_34`, pass (`common/tests/regions.rs:173`, `common/tests/regions.rs:178`, `common/tests/regions.rs:183`).
- Their product through `solve_broadcast`: found as `bc_ex1d_solve_broadcast_is_11424`, passes (`common/tests/regions.rs:188`).
- Their product through the binary: found as `ex1d_binary_prints_11424`, passes (`day10/tests/cli.rs:91`).
- A single robot equals its BFS distance: found as `bc_ex2b_single_robot_is_bfs_distance`, passes (`common/tests/regions.rs:201`).
- The floor-only compartment: found as `bc_ex2c_floor_only_compartment_is_ignored`, passes (`common/tests/regions.rs:206`).
- A robot waits against a wall: found as `bc_ex2d_robot_waits_against_wall`, passes (`common/tests/regions.rs:211`).
- The cost is the maximum, not the sum: found as `bc_ex4a_cost_is_max_of_robots_not_sum`, passes (`common/tests/regions.rs:216`).
- A robot dragged off its path must catch up: found as `bc_ex4b_robot_dragged_off_path_must_catch_up`, passes (`common/tests/regions.rs:221`).
- Several regions with trailing newlines: found as `bc_ex2e_several_regions_with_extra_trailing_newlines`, passes (`common/tests/regions.rs:226`).
- CRLF input: found as `bc_ex2f_crlf_line_endings`, passes (`common/tests/regions.rs:232`).
- An unsolvable mirror corridor map is an error: found as `bc_ex4c_unsolvable_mirror_corridors_is_an_error`, passes (`common/tests/regions.rs:246`).
- Part 1's invariant failures through the Part 2 entry point: found as `bc_ex3a_two_robots_in_one_compartment_is_an_error` and `bc_ex3b_robot_without_goal_in_its_compartment_is_an_error`, pass (`common/tests/regions.rs:252`, `common/tests/regions.rs:259`).
- The real-input regression value: found as `real_input_binary_prints_regression_answer`, passes in the build's run; it reads `input.txt` from the workspace root, which is not in the crate (`day10/tests/cli.rs:129-136`, `T81`, `T121`).

### Added tests

- `bc_ex2a_adjacent_goal_is_1`: passes (`common/tests/regions.rs:196`).
- `bc_ex4i_product_of_three_regions`: passes (`common/tests/regions.rs:238`).
- `ex2e_binary_prints_12`: passes (`day10/tests/cli.rs:99`).
- `ex2f_binary_prints_12_for_crlf_input`: passes (`day10/tests/cli.rs:107`).
- `ex4c_binary_prints_nothing_and_fails_when_unsolvable`: passes (`day10/tests/cli.rs:115`).
- `ex3a_binary_prints_nothing_and_fails_on_invariant_violation`: passes (`day10/tests/cli.rs:122`).

### Departures

- Reported: errors are `Result<_, String>` and the binary prints them to stderr and exits non-zero (`PLAN.md:130`, `common/src/lib.rs:127`, `day10/src/main.rs:16-19`). Carried from Part 1.
- Reported: parsing groups non-empty lines instead of splitting on a double newline (`PLAN.md:131`, `common/src/lib.rs:23-38`). Carried from Part 1.
- Reported: a border check was added (`PLAN.md:132`, `common/src/lib.rs:74-80`). Carried from Part 1.
- Reported: the regression test runs the binary on the workspace copy of the input (`PLAN.md:133`, `day10/tests/cli.rs:129-136`).
- Reported: the red step was never seen on an assertion, since the first run failed to compile, and the binary tests were not run red (`PLAN.md:134`, `T102`, `T103`).
- Reported: `lib.rs` was written in one pass for both parts (`PLAN.md:135`, `T104`, `T105`).
- Reported: no `#[cfg(test)]` unit tests, only integration tests (`PLAN.md:136`, `common/tests/regions.rs:1`).
- Unreported: the single-machine table is a `PairTable` with `b: None`, where the plan has `b: usize` (`PLAN.md:88`, `common/src/lib.rs:363-368`). The builder's thinking notes it (`T118`), but the self-test does not.
- Unreported: Part 1's compartment grouping was moved into a shared `compartments` helper that `region_cost` calls, where the plan says the Part 1 functions stay as they are (`PLAN.md:106`, `common/src/lib.rs:95-103`, `T118`).
- Unreported: a component of more than 65,536 tiles is refused (`common/src/lib.rs:284-289`).

### Gaps

- The plan bounds one table by the largest component, about 1.3 million states, and gives no bound on a table in general. A pair of large components would make a table of the product of their sizes, and the 65,536-tile guard does not bound that (`PLAN.md:94`, `common/src/lib.rs:397-398`).
- The plan offers either a `HashMap<usize, u16>` or a reused `Vec<u16>` for local ids (`PLAN.md:93`). The builder used a `Vec` (`common/src/lib.rs:271-279`).
- The plan offers two places for the real input, a copy in the workspace or `/puzzle/input.txt` (`PLAN.md:107`). The builder copied it (`T81`).
- The expected values of the hand-made tests come from the planner's prototype, so the plan gives no independent check of them (`PLAN.md:121-123`, `T46`).

## Design problem

Part 2 makes the moves shared. One instruction goes to every robot of a map, a robot facing a wall stays, and the map's cost is the shortest word that leaves all robots on their shelters at once (`PLAN.md:70-72`). The plan names these forces:

- **Size of the product.** The real input has a map with 12 compartments of 17 tiles, which the plan says puts the reachable product beyond memory, and a prototype BFS ran over a minute on it without finishing (`PLAN.md:82`). The planner's count was about 5.8e14 joint positions for that map (`T13`).
- **Two shapes at once.** The largest maps have only two or three machines, but those machines have up to about 1,150 tiles each (`PLAN.md:82`). One design has to cover both.
- **The costs no longer add.** Robots run in lockstep, and bumping a wall is the only way to move one robot relative to another (`PLAN.md:72`).
- **Unsolvable maps.** Two mirror-image corridors cannot both be satisfied, so the search needs a way to say so (`PLAN.md:113`).
- **Cases the examples leave out.** A robot may leave its shelter and return, a single-machine map, and a floor-only compartment (`PLAN.md:112`, `PLAN.md:114`).

The options the planner saw: plain BFS over the product, which it measured and set aside; a bidirectional BFS and A*, which it weighed in thinking (`PLAN.md:82`, `T19`); and A* with exact distances over small groups of robots as the heuristic, which it chose (`PLAN.md:82`, `PLAN.md:95`).

## Cues

- The planner counted state-space sizes per map first: about 923 thousand for the smallest, 5.8e14 for the 12-compartment map, 2.9e7 for the middle one (`T13`).
- A throwaway prototype showed plain BFS finishing the small maps and not the 12-machine one, even though that map's answer is short (`T13`, `T22`, `PLAN.md:82`).
- The planner then framed pattern databases: exact distances over a subset of robots, whose maximum is an admissible heuristic (`T19`).
- It tried heuristics of three strengths, single machine, pairs and up to quadruples, and all gave [answer], so it chose pairs for being simple and fast (`T22`, `T25`, `PLAN.md:99`, `PLAN.md:123`).

## Design decisions

- **A* with a pair-table heuristic.** The maximum over exact pair distances is admissible, since any word that solves all machines solves every pair, and consistent, since one instruction moves each pair along one edge (`PLAN.md:95`, `common/src/lib.rs:452-455`).
- **Backward BFS over explicit reverse edges.** Wall bumps make successors many-to-one, so predecessors cannot be derived tile by tile (`PLAN.md:94`, `common/src/lib.rs:393-394`, `common/src/lib.rs:411-427`).
- **Stay with pairs.** The plan says triples and quadruples prune more but cost more to build than they save (`PLAN.md:99`).
- **Prune a state whose heuristic is infinite.** An unreachable pair entry means the state can never reach the goal (`PLAN.md:95`, `common/src/lib.rs:467-469`, `common/src/lib.rs:495-497`).
- **A packed `u64` state, with an error above 64 bits.** The plan computes 60 bits for the widest real map and refuses to switch representation (`PLAN.md:87`, `common/src/lib.rs:335-337`).
- **Keep the Part 1 invariant check.** A map that breaks the one-robot-one-shelter shape is an error, so the program never gives a number for it (`PLAN.md:72`, `common/src/lib.rs:215-221`).
- **Plan and build were split across agents.** The plan was written with a prototype of exactly this design, and the build was told to take its value as unverified and run its own (`T50`, `T74`).

## Alternatives

- **Plain BFS over the product.** Measured and set aside: over a minute on the 12-machine map without finishing (`PLAN.md:82`).
- **Bidirectional BFS.** Weighed against A* in thinking, with no measurement shown (`T19`).
- **Triple and quadruple tables.** The plan says they cost more to build than they save, and a prototype run agreed on the answer for all strengths (`PLAN.md:99`, `PLAN.md:123`, `T25`).
- **Merging identical compartments.** Raised in thinking while sizing the map and not carried into the plan (`T13`).
- **Switching to a wider state.** Refused in the plan for a map over 64 bits (`PLAN.md:87`).

## Departures

- The single-machine table and the shared compartment helper differ from the plan and are not in the self-test (`common/src/lib.rs:95-103`, `common/src/lib.rs:363-368`).
- The 65,536-tile limit is new (`common/src/lib.rs:284-289`).
- The red step was by compile failure only (`T103`).
- The binary and its tests now answer Part 2 (`day10/src/main.rs:11`, `day10/tests/cli.rs:91`).

## Tests and self-test

The self-test reports 34 tests, 28 in `common/tests/regions.rs` and 6 in `day10/tests/cli.rs`, all passing, `cargo test` at 0.9 s warm and the release binary at 0.13 s (`PLAN.md:127-128`). The transcript agrees: 28 and 6 passing, 0.898 s for the test run and 0.130 s for the binary (`T113`, `T121`). A separate release run printed [answer] in 0.236 s (`T117`). The run record gives that answer, 826 lines of code, 1,402,707 tokens and 561.8 s of wall time ([run record](../../../records/day-10-part-2-i396-rig-b-r1.jsonl)). The reviewer session ends in repeated stream failures with no output (`T142`-`T149`), so no independent review exists for Part 2.

## Limits

- The prototype that produced the regression value is in the transcript only, and its source is deleted at the end of the plan session (`T11`, `T47`).
- Per-map costs of 31, 25, 38, 70 and 537 come from the planner's own multiplication, not from a re-run in the crate (`T22`, `T118`).
- `input.txt`, `TESTS.md` and `SELFTEST.md` are in no crate. The regression test reads a workspace copy that is not in the crate, so it cannot be rerun from the evidence (`day10/tests/cli.rs:129-136`).
- The plan's claim that each map pops at most a few hundred states is from the prototype and is not measured on the built crate (`PLAN.md:99`).
- Which model wrote which entry is stated by the run record only; the transcript's thinking is visible for plan and build and does not name them (`T1`, `T51`).
- Whether a single-robot heuristic would have been fast enough is not shown in this crate. Rig-a's run suggests it was on this input ([rig-a decision record](../../rig-a/day-10/DECISION.md)).
