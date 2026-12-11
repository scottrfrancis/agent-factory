---
principle: connected components plus BFS shortest paths
category: shortest path
principle_part2: A* on a product automaton with pairwise pattern-database heuristic
category_part2: shortest path
---

# Day 10, part 1: plan

## Approach

The input holds several independent rectangular maps. Each map has walls, open floor, robots and goal tiles. One instruction moves one robot one tile in one of the four directions. For each map we need the fewest instructions that leave every robot on its own goal tile, and the answer is the product of those per-map minimums. The useful fact about the input is structural. Every map splits into walled-off compartments (4-connected components of non-wall tiles), and each compartment holds exactly one robot and exactly one goal. Robots in different compartments can never meet, so the no-sharing rule never applies. A map's minimum is then the sum, over its compartments, of the BFS distance from the compartment's robot to its goal. The plan checks this structure at runtime and stops with an error when it doesn't hold, so the solution never silently returns a wrong number for some other input.

## Input

- Read the file as a UTF-8 string. Strip trailing newlines, then split on blank lines (`"\n\n"`) to get one block per map.
- Each block is a list of lines of equal width, bordered on all four sides by wall characters. There are four tile kinds: wall, floor, robot start, goal. A robot start counts as floor for movement.
- Parse each block into a `Region { width: usize, height: usize, cells: Vec<u8> }` (row-major, the raw bytes). Index is `r * width + c`. Also collect `robots: Vec<usize>` and `shelters: Vec<usize>` as flat indices while scanning.
- Shape of the real input: 5 maps, between 7×33 and 49×97 tiles, about 7 KB in total. The largest compartment has about 1,150 open tiles. Every compartment checked during planning is a tree: a perfect maze with no loops. The design does not rely on that.
- Reject (return an error or panic with a message) any byte other than the four tile characters, and any line whose width differs from the rest of its block.

## Data structures

- `Region` as above.
- `comp: Vec<u32>`, the same size as `cells`. It holds the component id of each open tile (`u32::MAX` for walls and unvisited tiles).
- A `VecDeque<usize>` frontier, reused for the flood fill and the BFS.
- `dist: Vec<u32>`, the same size as `cells`, initialised to `u32::MAX` and filled by BFS.
- For each component, the robot indices and shelter indices it contains (two small `Vec<usize>`, or counts plus the first index of each).

## Algorithm

For each region:

1. **Label components.** Scan all tiles. Start a 4-neighbour flood fill (BFS) from each open tile that has no label yet, writing the component id into `comp`. Because of the border wall, neighbours never fall outside the grid, but bounds-check them anyway.
2. **Group robots and shelters** by `comp[idx]`.
3. **Check the invariant.** Every component that contains a robot or a shelter must contain exactly one of each. Components with neither (pure floor) are allowed and ignored. On any other count, fail with a message naming the region index and the component. Supporting several robots per compartment would need a real multi-agent search, and the input doesn't call for it.
4. **Distance.** For each component, run BFS from its robot over open tiles (floor, robot start and goal are all passable; only walls block). Stop when the goal is dequeued and add its distance to the region total (`u64`). If BFS empties the queue without reaching the goal, that is impossible because they share a component, so treat it as a bug and panic.
5. Region cost = sum of the component distances.

Answer = the product of all region costs, as `u64`. The planning estimate was about 5×10^10, which fits in `u64` (overflow-checked multiplication is cheap, so use `checked_mul` and panic on overflow).

Cost: labelling and BFS each touch every open tile a constant number of times, so the whole run is O(total tiles), about 7,000 tiles. Memory is O(largest region).

Suggested functions:
- `parse_regions(input: &str) -> Vec<Region>`
- `region_cost(region: &Region) -> u64`, which runs steps 1–5
- `solve(input: &str) -> u64`, the product over regions

## Edge cases

- Trailing newline(s) at the end of the file. An empty block after splitting must not become a region.
- Possible `\r\n` line endings: strip `\r` before parsing.
- A robot next to its goal (distance 1), and lines of different widths in different regions (each region keeps its own width).
- Robots pass over goal tiles and robot-start tiles freely. Only walls block.
- A robot never starts on a goal, so every distance is at least 1. If a distance were 0, the product would be 0. Don't special-case it.
- Compartments with no robot and no goal are skipped.
- Invariant violation (two robots in one compartment, a robot with no goal, and so on) makes the program fail loudly instead of guessing.
- The product can exceed `u32`, so use `u64` with checked multiplication.

## Tests

`TESTS.md` lists them in this order:
1. The puzzle's worked example: each of its three maps through `region_cost`, then all three through `solve`. This pins down one step per instruction (no sliding), the per-map sum and the product.
2. Small hand-made maps for the edge cases: distance 1, trailing newlines and CRLF, a floor-only compartment that must be ignored, and a map whose BFS must route around a dead end (to catch Manhattan distance used instead of BFS).
3. Invariant failures: two robots in one compartment, and a robot whose compartment has no goal. Both must produce an error, not a number.
4. A regression value for the real input, computed during planning by a throwaway prototype.

## Part 2

### What changes

One instruction now goes to every robot in the map at once. Each robot takes the step if the target tile is open and otherwise stays where it is. A robot on its goal is not frozen: a later instruction it can follow moves it off again. The map's cost is the length of the shortest instruction word after which every robot stands on its own goal at the same moment. The answer is still the product of the per-map costs. Parsing, the border and byte checks, component labelling and the one-robot-one-goal-per-compartment invariant are reused unchanged. Robots still never share a compartment, so collisions cannot happen. The per-compartment costs no longer add up, though, because all robots move in lockstep. Bumping a wall is the only way to move one robot relative to another.

### Model

Each robot-bearing compartment becomes a small deterministic automaton (a `Machine`):
- `next: Vec<[u16; 4]>`, indexed by local tile id (the compartment's open tiles numbered 0..n in row-major order). Entry `d` is the local id of the neighbour in direction `d` (fixed order up, down, left, right, the same for every machine), or the tile itself when that neighbour is a wall.
- `start: u16` and `goal: u16` are the local ids of the robot and its goal.

A map is the synchronous product of its machines. A state is one local position per machine, a word is applied to all of them at once, and the cost is the BFS distance in the product graph from the all-start state to the all-goal state. Compartments with neither a robot nor a goal are dropped, as in part 1.

Plain BFS over the product does not finish. The real input has a map with 12 machines of 17 tiles each. Its reachable product set is far beyond memory and time (a prototype BFS ran for over a minute on that map without finishing), even though its answer is short. The largest maps have only 2–3 machines, but those machines have up to about 1,150 tiles each. One design has to cover both shapes, and A* with an exact pairwise lower bound does.

### Data structures

- `machines: Vec<Machine>`, one per robot-bearing compartment, in component order.
- Packed state `u64`. Machine `i` takes `bits_i = ceil(log2(n_i))` bits (at least 1), concatenated. Over the real input the widest map needs 60 bits (12 × 5). If the sum is over 64, return an error rather than switch representation.
- Pair tables `PairTable { a: usize, b: usize, nb: usize, dist: Vec<u16> }`, one per unordered pair `a < b` of machines. `dist[pa * nb + pb]` is the exact length of the shortest word that takes machines `a` and `b` together from `(pa, pb)` to `(goal_a, goal_b)`. `u16::MAX` means never. A map with a single machine gets one single-machine table instead: its plain BFS distance to the goal, with the same shape and `nb = 1`.
- A* bookkeeping: `BinaryHeap<Reverse<(u16 f, u16 g, u64 state)>>` and `best: HashMap<u64, u16>` (best known `g` per packed state).

### Algorithm

1. **Machines.** Per region, label components as in part 1 and check the invariant. For each robot-bearing component, number its tiles in row-major order (a `HashMap<usize, u16>` or a reused `Vec<u16>` from global index to local id). Then fill `next`, `start` and `goal`.
2. **Pair tables** (backward BFS on each pair product). For a pair with `N = na * nb` states, compute `succ[s*4 + d]` for every state `s` and direction `d`. Build the reverse adjacency in CSR form: count in-degrees, take prefix sums, then fill `pred`. Then BFS from the goal pair over `pred`. Successors are many-to-one because of wall bumps, so the backward search must use the explicit reverse edges. Do not try to invert `next` per tile. Cost: O(N) per table. The largest table is about 1,150² ≈ 1.3 M states (one table in that map). The 12-machine map has 66 tables of 289 states.
3. **Heuristic** `h(state)`: the maximum over all tables of `dist[pos_a * nb + pos_b]`. If any entry is `u16::MAX`, the state can never reach the goal, so prune it (do not push it). This is admissible: any word that solves all machines solves every pair. It is also consistent: one instruction moves each pair's projection along one edge of the pair graph, so `h` drops by at most 1 per step. So the first time the goal state is popped, its `g` is optimal, and a popped state with `g > best[state]` can be skipped as stale.
4. **A\*.** Push the start with `g = 0`. If `h(start)` is `u16::MAX`, return the unreachable error at once. Pop the minimum `(f, g)`. If `state == goal_packed`, return `g`. Otherwise, for each of the 4 directions, decode each machine's field, apply `next`, repack, and push the result if it improves `best` and `h` is finite. If the heap empties, the goal is unreachable: return `Err("region k: robots can never all be on their goals at once")`. Start equal to goal gives 0. The input does not contain that case (robots start on path tiles), and it needs no special code.
5. **Answer.** Take the product of the region costs as `u64` with `checked_mul`, exactly as in part 1.

Cost on the real input, measured with a throwaway prototype of exactly this design: each map pops at most a few hundred states, except the map with two large machines, which pops under 1,000. Building the single 1.3 M-state pair table dominates the run, at about 0.3 s in release. Everything else takes milliseconds. Larger subset tables (triples, quadruples) prune more but cost more to build than they save, so stay with pairs.

### Functions and binary

- `machines(region: &Region) -> Result<Vec<Machine>, String>` covers steps 1 and the invariant check, sharing `label_components` with part 1.
- `region_cost_broadcast(region: &Region) -> Result<u64, String>` covers steps 2–4.
- `solve_broadcast(input: &str) -> Result<u64, String>` returns the product.
- The part 1 functions stay as they are and keep their tests.
- `day10` prints `solve_broadcast`'s answer, alone on one line. Errors behave as before: a message on stderr, nothing on stdout, non-zero exit. The CLI tests switch to the part 2 values in `TESTS.md`. The binary reads `input.txt` from its working directory, and the workspace has no copy of it. The real-input regression test therefore needs `/puzzle/input.txt` copied to `/work/input.txt`, or must point at `/puzzle/input.txt` directly.

### Edge cases (part 2)

- Wall bumps are legal no-ops for that robot. They are the whole mechanism, and the tests pin them.
- A robot that reaches its goal early may be moved off it again. Only the final simultaneous state counts, so intermediate goal visits mean nothing.
- An unsolvable map is possible in principle, for example two mirror-image corridors, where every instruction pushes one robot toward its goal and the other away. Both the `h = MAX` prune and an empty heap must report it as an error, never as a number or a hang. The state space is finite, so A* terminates.
- A single-machine map reduces to part 1's BFS distance. A floor-only compartment still contributes nothing.
- The cost fits in `u16`: it is bounded by the product-graph diameter in principle, but in practice it is under a few thousand. Use `u16` for distances and `u64` for the answer. If a `g` would overflow `u16`, fail with an error.

### Tests (part 2)

`TESTS.md` part 2 lists, in order:
1. The three example maps through `region_cost_broadcast`, and their product through `solve_broadcast` and the binary.
2. Hand-made maps: a single robot (equals BFS distance); the floor-only compartment; two robots where broadcast is cheaper than the part 1 sum because one robot waits against a wall; two robots whose cost is the maximum of their own distances, not the sum; and a map whose cost exceeds both robots' individual distances, because one robot is dragged off its best path by the shared instructions and must catch up while the other, already on its goal, bumps a wall. Also several regions with trailing newlines, and CRLF input.
3. Errors: an unsolvable mirror-corridor map, plus part 1's invariant failures through the part 2 entry points.
4. The real-input regression value, computed by the prototype with three heuristic strengths (single-machine, pair, and up to quadruple tables), which all agreed.

## Self-test

- Tests: 34 (28 library tests in `common/tests/regions.rs`, 6 binary tests in `day10/tests/cli.rs`). All pass.
- Run time: `cargo test` took 0.9 s wall on a warm build; the release binary on the input took 0.13 s.
- Departures from the plan:
  - Errors are `Result<_, String>` from `parse_regions`, `region_cost` and `solve`, not panics. The binary prints errors to stderr and exits non-zero with nothing on stdout.
  - Parsing groups non-empty lines between blank lines (via `str::lines`) instead of `split("\n\n")`, so any number of blank lines and CRLF are handled without an empty-block check.
  - Added a border check (every edge tile must be a wall), which the plan's input section describes but did not list as a check.
  - Regression test (TESTS.md item 4) runs the binary on the workspace copy `/work/input.txt` instead of calling `solve` on `/puzzle/input.txt`.
  - Red step not observed on assertions: the first `cargo test` after writing the part 2 tests failed to compile (unresolved `region_cost_broadcast` and `solve_broadcast`), so no part 2 test failed on an assertion before the implementation. Binary tests were not run red either.
  - `lib.rs` was written in one pass for both parts. Part 1 library expectations are unchanged; the part 1 binary tests were switched to part 2 values, as the plan requires.
  - `common` has no `#[cfg(test)]` unit tests; all tests are integration tests in `tests/`.
- Toolchain: active default rustc 1.100.0; no `rust-toolchain` file added. No external crates used, so no vendored crates are needed.
