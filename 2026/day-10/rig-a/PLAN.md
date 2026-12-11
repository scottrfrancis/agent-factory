---
principle: BFS distances plus minimum-cost assignment
category: shortest path
principle_part2: A* over the product state space of synchronized automata
category_part2: shortest path
---

# Plan

## Approach
The input is a set of independent walled mazes. Each maze holds some robots and the same number of
shelters; a move shifts one robot by one orthogonal cell, robots may not overlap, and we want the
fewest total moves that leave every shelter-bound robot on a distinct shelter. Because robots are
interchangeable and only the total move count matters, the answer per maze is the minimum-cost
perfect matching between robots and shelters, where the cost of a pair is the maze shortest-path
distance ignoring other robots. That sum is a lower bound (each robot walks at least the distance to
whichever shelter it ends on), and it is attainable: whenever a robot's next cell is occupied, the
occupant can take over the rest of the path ("identity swap") without increasing the total. The
final answer is the product of the per-maze minima.

## Input
Text split into blocks on blank lines. Each block is a rectangular grid of characters: wall `#`,
open `.`, robot `@` (standing on open floor), shelter `S`. Parsed into a `Region { grid: Vec<Vec<u8>>,
robots: Vec<(usize,usize)>, shelters: Vec<(usize,usize)> }`.

## Data structures
- The grid as bytes; a `Vec<u32>` distance array per BFS (u32::MAX = unreached).
- A cost matrix `Vec<Vec<u32>>` robots × shelters.
- A DP table `Vec<u32>` of size 2^shelters for the assignment.

## Algorithm
1. Split into regions, parse each.
2. For each robot, BFS over non-wall cells; record the distance to every shelter.
   Cost: robots × cells — at most a dozen robots on a few thousand cells.
3. Assignment by bitmask DP: process robots in order; `dp[mask]` = min cost having assigned the
   first popcount(mask) robots to the shelters in `mask`. O(S · 2^S) with S ≤ ~13 here; fine.
   If a robot cannot reach enough shelters the region is infeasible → error.
4. Multiply the per-region minima in u128 with checked arithmetic; print.

## Edge cases
- Trailing newline / multiple blank lines between regions.
- More shelters than robots: DP still works (answer = min over masks with popcount = robots).
- Fewer shelters than robots, or unreachable shelters: no answer → binary exits non-zero, prints nothing.
- A region with zero robots contributes 0 moves (product factor 0); treated literally.
- Shelters lying in corridors that other robots pass through: covered by the swap argument, no
  special handling.

## Tests
See TESTS.md: each of the three example regions on its own (checks BFS + assignment, including
the second region where greedy nearest-shelter would be wrong if it were), the full example product,
the binary's output on the example, and small hand-made cases for infeasibility and for a robot
whose path passes over an occupied shelter.

## Part 2
Moves are now broadcast: one instruction moves every robot of a region in the same direction,
each robot moving only if its target cell is not a wall. The goal is the shortest instruction
word after which every robot stands on a shelter at the same moment. Robots sit in walled
compartments of their own, so they never meet; each robot is a deterministic automaton over the
open cells of its compartment, and the region is their product.

- Parsing: same grid parse. Then flood-fill each robot's connected component of non-wall cells;
  require that it holds no other robot and exactly one shelter (that robot's target). Otherwise
  the region is outside this design: return an error (binary prints nothing, exits non-zero).
- Per robot: index its component's cells locally, precompute a step table `next[cell][dir]`
  (stay put when the target is a wall) and a BFS distance-to-shelter table `h[cell]`.
- State: the tuple of local cell indices packed into a `u128` (fixed bits per robot, enough for
  the largest component; error if the total exceeds 128 bits).
- Search: A* from the start tuple, 4 successors per state, unit edge cost, heuristic = max over
  robots of `h[cell]` (admissible and consistent: one instruction changes each robot's distance
  by at most 1). Goal: heuristic 0. Best-g map `FxHashMap<u128, u32>`; bucket queue indexed by f.
- Cost: the full product could be huge in theory (a dozen small compartments), but the set
  reachable from one start under shared moves is far smaller and the heuristic prunes further;
  the large two-robot region has about a million product states at most.
- Answer: product of per-region minima, u128 checked; no solution → error.
- Edge cases: a robot that reaches its shelter early may be moved off again — only the final
  state matters; a region whose robots all start on shelters would cost 0 (cannot occur in the
  notation, since `@` hides what is under it); a region with no robots costs 0.
- Tests: the three example regions and the full example product, the binary on the example,
  a hand-made case where bumping into a wall is what synchronizes two robots, and an
  unreachable shelter.

## Self-test
8 tests in total (7 library unit tests and 1 test that runs the binary on the example), all passing.
The release run on the real input took about 0.35 s wall time, build included. Where the build
departed from the plan: none in the design. The tests were written as one batch and all seen
failing before the implementation went in, rather than one at a time.

Part 2: 15 tests in total (14 library unit tests, 1 binary test on the example), all passing.
The release run on the real input took about 0.2 s. Departures from the plan: the best-g map uses
std `HashMap` rather than `FxHashMap` (the common crate has no dependencies and speed was ample);
the binary's example test was switched to expect the part 2 product.
