---
principle: BFS distances plus minimum-cost assignment
category: shortest path
catalog_version: unrecorded
principle_part2: A* over the product state space of synchronized automata
category_part2: shortest path
---

# Day 10, Part 2: rig-a decision record

This record covers Part 2. The Part 1 design is named only where Part 2 reused it. The transcript is the Part 2 session alone: it opens with the Part 1 crate and plan already on disk (`T2`, `T3`).

## Plan check

The Part 2 plan is the `## Part 2` section of `PLAN.md` (`PLAN.md:54-91`). Its bullets are not headed `Approach`, `Input` and so on, so each section below maps to the bullets that play its part.

### Sections

- Approach: followed. One broadcast instruction moves every robot of a region; each robot is an automaton over its own compartment's open cells and the region is their product (`PLAN.md:54-59`). The code builds one `Automaton` per robot and searches their product (`common/src/lib.rs:116-120`, `common/src/lib.rs:173-226`).
- Input: followed. The Part 1 grid parse is reused, then each robot's component is flood-filled and must hold one robot and one shelter, else an error (`PLAN.md:61-63`). The code does this in `build_automaton` and returns `Err` on any other count (`common/src/lib.rs:9-27`, `common/src/lib.rs:122-142`).
- Data structures: departed. The plan names a best-g map `FxHashMap<u128, u32>` (`PLAN.md:70`). The code uses std `HashMap<u128, u32>` (`common/src/lib.rs:195`). The step table, the distance table, the packed `u128` state and the bucket queue are as planned (`PLAN.md:64-67`, `PLAN.md:70`, `common/src/lib.rs:116-120`, `common/src/lib.rs:183-190`, `common/src/lib.rs:196`).
- Algorithm: followed, cost included. A* from the start tuple with four successors, unit cost, heuristic the maximum over robots of the distance to the shelter, goal when the heuristic is 0, and a bucket queue indexed by f (`PLAN.md:68-70`, `common/src/lib.rs:186`, `common/src/lib.rs:199-224`). The product of per-region minima is a checked `u128` (`PLAN.md:74`, `common/src/lib.rs:229-241`). The plan's cost claim is that the reachable set is far smaller than the full product and that the large two-robot region has about a million product states at most (`PLAN.md:71-73`). The transcript never counts states. What it shows is the whole real input run in 0.136 s and 0.201 s in release (`T35`, `T38`), which is consistent with the claim and does not measure it.
- Edge cases: followed. A robot may leave its shelter and return, since only the state when the heuristic reaches 0 ends the search (`PLAN.md:75-76`, `common/src/lib.rs:205-207`). A region with no robots gives 0 (`PLAN.md:77`, `common/src/lib.rs:175-177`). A region whose robots start on shelters cannot occur, as the plan says (`PLAN.md:76-77`).

### Planned tests

The plan lists them in prose (`PLAN.md:78-80`); `TESTS.md` is in no crate.

- Example region one: found as `p2_a`, passes (`common/src/lib.rs:303`, `T31`).
- Example region two: found as `p2_b`, passes (`common/src/lib.rs:305`, `T31`).
- Example region three: found as `p2_c`, passes (`common/src/lib.rs:307`, `T31`).
- The full example product: found as `p2_full`, passes (`common/src/lib.rs:309-312`, `T31`).
- The binary on the example: found as `binary_on_example`, expects 11424, passes (`day10/tests/binary.rs:3-12`, `T38`).
- A hand-made case where bumping a wall synchronizes two robots: found as `p2_bump`, passes (`common/src/lib.rs:314`, `T31`).
- An unreachable shelter: found as `p2_unreachable`, passes, but the map puts the shelter in a different compartment from the robot, so the test ends at the one-robot-one-shelter check and not in the search (`common/src/lib.rs:318`, `common/src/lib.rs:140-142`).

### Added tests

- `p2_one`, one robot one step from its shelter, expects 1, passes (`common/src/lib.rs:316`, `T31`).

### Departures

- Reported: the best-g map uses std `HashMap`, not `FxHashMap`, since the common crate has no dependencies (`PLAN.md:89-90`, `common/src/lib.rs:195`).
- Reported: the binary's example test was switched to the Part 2 product, and the binary now calls `solve2` (`PLAN.md:90-91`, `day10/src/main.rs:5`, `day10/tests/binary.rs:11`). The Part 1 `solve` stays in the library and only tests reach it (`common/src/lib.rs:100`).
- Unreported: none found. Each other point of the plan was checked against the code: the step table with stay-put on a wall, the BFS distance table, the 128-bit bound that errors, the stale-entry skip and the checked product (`PLAN.md:64-74`, `common/src/lib.rs:143-168`, `common/src/lib.rs:180-182`, `common/src/lib.rs:202-204`, `common/src/lib.rs:235`).

### Gaps

- The plan does not give the type of a local cell index. The code uses `u16`, and a component of more than 65,535 cells would wrap in the cast with no check (`PLAN.md:64-67`, `common/src/lib.rs:117`, `common/src/lib.rs:133`).
- The plan says "fixed bits per robot, enough for the largest component" and not how many. The code uses the bit length of the largest component's cell count (`PLAN.md:66-67`, `common/src/lib.rs:179`).
- The plan gives no bound on the number of states the search may visit, only that it is "far smaller" than the product (`PLAN.md:71-73`).
- The plan does not say whether the Part 1 entry point stays reachable from the binary. The self-test reports that it does not (`PLAN.md:90-91`).

## Design problem

Part 2 turns the per-robot walk of Part 1 into a shared word. One instruction moves every robot of a region the same way, and a robot facing a wall stays put. The shortest word that leaves all robots on shelters at once is the answer for a region, and the product over regions is the answer (`PLAN.md:54-59`). The forces the plan and the transcript name:

- **Product of automata.** The compartments are walled apart, so the robots never meet and each is a deterministic automaton over its own cells. The state of a region is the tuple of positions (`PLAN.md:57-59`).
- **Size.** The plan says a dozen small compartments would make the full product huge (`PLAN.md:71-72`). The transcript printed the whole input before any change (`T5`, `T6`), but not a count of states.
- **Wall bumps.** A move that hits a wall is a no-op for that robot, so the sum of the robots' own distances is not the answer (`PLAN.md:78-80`).
- **Cases the examples leave out.** A robot that reaches its shelter early may be moved off again, a region with no robots, and a region that does not have one robot and one shelter per compartment (`PLAN.md:61-63`, `PLAN.md:75-77`).

The only option the plan names is A* over the product state with a heuristic from per-robot distances (`PLAN.md:68-70`). It names no plain BFS, no bidirectional search and no pair heuristic.

## Cues

- The Part 2 plan says the robots "sit in walled compartments of their own, so they never meet" (`PLAN.md:57-59`). The transcript shows the rig reading the full input and the Part 1 test file before writing the plan update (`T5`, `T6`, `T8`, `T9`). The thinking entries are withheld, so which feature of the input led to which choice is not shown (`T7`, `T10`).
- Part 2 reuses the Part 1 grid parse and adds a flood fill per robot (`PLAN.md:61-63`, `common/src/lib.rs:122-137`).

## Design decisions

- **A*, with a bucket queue indexed by f.** The edge cost is 1 and the heuristic changes by at most 1 per step, so f never decreases along a path and buckets work in place of a heap (`PLAN.md:68-70`, `common/src/lib.rs:196-224`).
- **The heuristic is the largest single-robot distance.** It is admissible, since the word must solve each robot alone, and consistent, since one instruction changes each robot's distance by at most 1 (`PLAN.md:68-70`, `common/src/lib.rs:186`). The plan states both properties and does not weigh a stronger heuristic.
- **The distance table is a BFS from the shelter over the step table.** Plain moves are reversible, so the graph is undirected and one search from the shelter gives every distance (`common/src/lib.rs:156-168`).
- **Pack the state into one `u128`.** The width per robot is the bit length of the largest component, and the code errors when the total passes 128 bits (`PLAN.md:66-67`, `common/src/lib.rs:179-182`).
- **Refuse any other shape.** A compartment without exactly one robot and one shelter is an error, and the binary prints nothing on error (`PLAN.md:61-63`, `common/src/lib.rs:140-142`, `day10/src/main.rs:7`).
- **Tests before code.** The six new tests were seen failing on a stub before the implementation went in (`T22`, `T24`, `T30`, `T31`).

## Alternatives

- **Plain BFS over the product.** Not mentioned in the plan or the visible transcript. The plan's size remark about "a dozen small compartments" is its only reason to want pruning (`PLAN.md:71-73`).
- **A stronger heuristic, such as exact distances for pairs of robots.** Not mentioned. The whole real input ran in about 0.2 s with the single-robot heuristic, so the evidence shows no need for one (`T35`, `T38`).
- **Fxhash for the state map.** Planned, then replaced by the std map because the crate has no dependencies and speed was ample (`PLAN.md:89-90`).
- **Keeping Part 1's matching.** Dropped for Part 2: with one robot per compartment there is no choice of pairing (`PLAN.md:61-63`).

## Departures

- The std `HashMap` for the planned `FxHashMap` (`common/src/lib.rs:195`).
- The binary and its example test now answer Part 2, so the crate cannot print the Part 1 value (`day10/src/main.rs:5`, `day10/tests/binary.rs:11`).
- Nothing else departs from the Part 2 plan.

## Tests and self-test

The self-test reports 15 tests, 14 in the library and 1 on the binary, all passing, and about 0.2 s for the release run on the real input (`PLAN.md:88-91`). The transcript agrees. The red run on a stub shows 6 of the 14 library tests failing, and `p2_unreachable` already passing on the stub; the stub body is cut from the transcript, so why is not shown (`T23`, `T24`). The green run shows 14 library tests and the binary test passing (`T31`). The release run printed [answer] in 0.136 s, then 0.201 s on a second run through `cargo run` (`T35`, `T38`). The run record gives the same answer, 323 lines of code, 225,738 tokens and 93.6 s of wall time ([run record](../../../records/day-10-part-2-i396-rig-a-r1.jsonl)).

## Limits

- Every thinking entry is withheld by the harness, so why the single-robot heuristic was judged enough is not shown (`T1`, `T4`, `T7`, `T10`, `T14`).
- The plan's claim about about a million states in the two-robot region is not measured in the transcript (`PLAN.md:71-73`).
- `TESTS.md` and `SELFTEST.md` are in no crate, so the planned tests are read from the plan's prose (`PLAN.md:78-80`, `T19`, `T39`).
- `input.txt` is in no crate, so the answer cannot be rerun from the evidence.
- The Part 1 reasoning, its red step and its run are not in this transcript.
- The record lists `category_own_part2` as empty; the plan's front matter gives the category.
