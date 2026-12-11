---
principle: min-cost bipartite assignment over BFS distances
category: dynamic programming
principle_part2: shortest synchronizing word over a product automaton, A* with pairwise pattern databases
category_part2: graph search
---

# Day 10 — Icy Expanse

## Part 1 (sequential instructions)

### Approach

Each region of the map is an independent puzzle, and the region's answer is the cheapest
way to hand every robot a distinct free goal tile. The key observation is that the
sequential, one-robot-at-a-time nature of the moves adds no cost beyond the walking
distance each robot travels: an instruction moves exactly one robot one tile, so a plan that
walks robot 1 along its whole route, then robot 2, and so on, is legal (earlier robots finish
on distinct goal tiles and never collide with the ones still moving, and the final placement
is what must be collision-free) and costs exactly the sum of the individual route lengths.
A region's problem therefore decomposes into two independent pieces:

1. a shortest-path problem — for every robot, the fewest steps to every goal tile through
   walkable terrain, solved by a breadth-first flood fill on the grid graph; and
2. an assignment problem — pair the robots with distinct goals so that the sum of the chosen
   distances is minimal.

The number of robots per region in the real input is small (at most a dozen), so the
assignment is solved exactly by a bitmask dynamic program over the set of goals already
taken, which also covers the general case of more goals than robots. The final answer is the
product of the per-region minima over all regions, accumulated in a wide integer type so the
product cannot overflow.

### Input

A plain text file: a sequence of blocks separated by runs of blank lines, with a trailing
newline. Each block is a rectangular grid of single-character cells drawn from four symbols:
an impassable obstacle, an open floor tile, a robot sitting on a floor tile, and a goal tile.
Robots only ever start on floor tiles, and the outer border of a block is obstacle in the
given data, though nothing in the solution relies on that.

Parsing produces one `Region` value per block, holding:

- `walkable: Vec<bool>` — flat, length `rows * cols`, `true` for floor, robot and goal cells;
  a row shorter than the block's widest row is obstacle-padded so the grid stays rectangular;
- `rows`, `cols`;
- `robots: Vec<usize>` and `goals: Vec<usize>` — indices `row * cols + col` of the robots and
  of the goal tiles, in reading order.

`parse_regions(text: &str) -> Vec<Region>` is the entry point; blank lines are ignored while
grouping, so one or several separator lines parse identically.

### Data structures

- `Region`: the walkability mask plus the two small index vectors above. Cells are addressed
  by one `usize` index; neighbours come from row/column arithmetic with explicit bounds
  checks, so no padding sentinel column is needed.
- `bfs_distances(region, start) -> Vec<i32>`: a flat label array of length `rows * cols`,
  `-1` meaning "not reached", allocated fresh per flood fill since there are only a handful
  of fills per region; a `VecDeque<usize>` frontiter holds the frontier.
- `cost: Vec<Vec<usize>>`: the robot × goal distance matrix with unreachable entries dropped,
  built from the flood fills and fed to the assignment.
- The DP table: a flat `Vec<usize>` of length `1 << goals` initialised to a sentinel for
  "infinite", plus a popcount helper so a state's cardinality names the robot it places next.

### Algorithm

For each region:

1. Collect the walkable mask, the robot list and the goal list.
2. For each robot, run a BFS over walkable cells (four-directional moves, unit cost) and read
   off the distance to every goal, giving `cost[r][g]`. Cost `R * O(rows * cols)` time,
   `O(rows * cols)` space per fill.
3. Solve the assignment. With `R` robots and `G` goals, `R > G` means no solution. Let
   `dp[mask]` be the minimum total cost in which the `popcount(mask)` lowest-index robots
   occupy exactly the goals selected by `mask`; the robot placed at a state is
   `k = popcount(mask)`. Sweep `mask` in increasing numeric order — a super-set is numerically
   larger than its subset, so this is a valid topological order — and relax
   `dp[mask | (1 << g)]` for each unset goal bit `g` with a finite `cost[k][g]`. The region's
   answer is the minimum `dp[mask]` over masks with exactly `R` bits set (which is
   `dp[(1 << G) - 1]` when `R == G`). Cost `O(2^G * G)` time, `O(2^G)` space.
4. If that minimum stays infinite the region is unsolvable and the run has no answer.

At the input's size — five regions, the largest roughly 4.7 thousand cells with twelve robots
— this is about 12 * 4753 cell visits plus 2^12 * 12 transitions for the biggest region, i.e.
sub-millisecond work dominated by parsing.

Finally multiply the per-region minima and print the product in base 10 with no label,
padding or surrounding text.

### Edge cases

- Blank separator lines: one or many, plus a trailing newline — handled by filtering blank
  lines while grouping rather than assuming a fixed separator.
- Ragged blocks: a shorter row is obstacle-padded instead of panicking.
- More goals than robots: the answer is a minimum over masks of cardinality `R`, so surplus
  goals may stay empty; a surplus goal cut off from every robot is harmless, while a goal
  every robot needs and none reaches is fatal.
- More robots than goals, or no assignment of reachable pairs: no valid placement exists, the
  library returns `None`, and the binary prints nothing and exits non-zero instead of emitting
  a partial or guessed product.
- Zero robots in a region: the empty assignment is free, and a factor of zero would wipe the
  product, so such a region is skipped from the product (the real input has robots everywhere;
  this only guards a degenerate block).
- Unit and duplicate distances, ties in the assignment: irrelevant, since only the total is
  kept, and a robot one step from a goal is an ordinary input.
- Multiplication overflow: a 128-bit accumulator keeps five region values from wrapping.

### Tests

`TESTS.md` holds the concrete cases. They cover: the three worked regions of the puzzle
statement individually, pinning the flood-fill distances and the assignment independently of
the file reader; those three regions as one multi-region file through the product function,
which checks the multiplicative combination; the same file through the compiled binary,
comparing trimmed standard output with the published figure, so parsing, printing and the
working-directory handling are exercised end to end; a single-region run through the binary;
parser checks on the statement's example for block count, block dimensions and robot/goal
counts; an asymmetric corridor in which greedily taking the nearest goal is provably worse
than the true optimum, which fails for any per-robot-minimum shortcut and is the test that
forces a genuine assignment solver; a region with surplus goals including one isolated behind
obstacles, pinning that only robots must be matched; and an unreachable-goal region that must
yield no answer. The statement's example is smaller than the real input, so its tests run
through the general per-region and product functions rather than any fixed-size code path,
while the binary reads whatever `input.txt` sits in its working directory.

## Part 2 (broadcast instructions)

### Approach

One instruction now goes to every robot of a region at once, and a robot takes that step only if
the target tile is walkable; a robot that cannot move simply stands where it is. The object being
minimised is no longer a set of routes but a *word* over the four instructions, and a word succeeds
when, applied from the start configuration, it leaves every robot standing on a shelter at the same
moment. Parking is not sticky: robots keep obeying instructions while sheltered and will walk out of
a shelter if told to, so only the word's final configuration counts.

That makes each region a deterministic-automaton problem. A robot's position is a pure function of the
word read so far, so a region is the product of one small automaton per robot — states are cells, the
alphabet is the four instructions, the transition is "step if you can, otherwise stay" — and the
accepting set is the configurations with every robot on a shelter. The shortest accepting word is
found by searching that product as an unweighted graph.

Two observations keep the product small enough to search.

1. *The robots' pockets are disjoint.* In the worked example and in the real input every connected
   component of walkable terrain holds exactly one robot and exactly one shelter, so robots in
   different components can never meet, block each other or compete for a shelter; the only coupling
   left between them is the shared word. That lets each robot's coordinate be renumbered inside its
   own component — a handful of bits — so the whole joint state packs into one machine word even for
   a dozen robots, and it means the occupancy question never arises for the real data. The design
   does not assume the property: components holding several robots or several shelters go through the
   same search, with the collision checks that implies. Only the bit budget would be at risk.

2. *A heuristic built from exactly solvable subproblems.* Breadth-first search over the product is
   hopeless at a dozen robots: the reachable set grows by a factor of several per instruction, and the
   twelve-robot region alone reaches a hundred million states. So the search is A*, and its heuristic
   is the maximum over a family of relaxations of the remaining task. For a single robot the fewest
   instructions that would bring it from its present cell to *a* shelter is just the flood-fill
   distance, computable by one multi-source fill per pocket. For a *pair* of robots the exact answer
   to the two-robot version of the whole problem is available as a table: run a backward fill from the
   states in which both are parked, over the pair's product, which costs the product of the two pocket
   sizes. Deleting robots cannot make the task harder, so every such value is a lower bound on what
   the full region still needs, and the maximum of lower bounds is one too. Because a single
   instruction moves any robot at most one tile, each table entry changes by at most one per
   instruction: the heuristic is consistent, a dequeued state already carries its optimal cost, and
   the first accepting state dequeued ends the search with the minimum.

Two cheap extra reductions: an instruction that moves no robot at all leaves the state untouched and
can never appear in a shortest word, so it is not expanded; and a state whose pair table says a pair
can *never* both get home is pruned outright, which is what makes unsolvable regions terminate.

The per-region minima are multiplied exactly as in part 1.

### Input

Unchanged: the same blocks of grids, parsed by the same `parse_regions` into the same `Region` values.
Part 2 reads nothing from the file that part 1 did not already read; only the notion of a legal move
and of a solved region changes, and both are properties of the solver, not of the reader.

### Data structures

- `Direction`: the four instructions, with a small index used for array subscripts.
- `Pocket`: one connected component of walkable cells, holding
  `cell_at` (local index → region cell index), `transition[dir][local]` (local → local, the identity
  where the step is blocked), `predecessors[local]` (the local cells a single instruction leads into,
  which is what a backward fill needs, and which includes the cell itself where it is blocked),
  `is_shelter`, and `to_shelter[local]`, the fewest instructions a lone robot would need from that
  cell, from a multi-source fill along `predecessors` from the shelters.
- `Problem`: per robot the pocket it lives in and its start coordinate in that pocket's numbering; the
  shift and mask that pack the joint state into a `u128`; the list of robot pairs sharing a pocket
  (the collision checks, empty when every pocket is alone); and the pair tables.
- `PairTable`: two robot indices plus the width of the second pocket and a flat `u16` array indexed
  `local_i * width + local_j`, holding the fewest instructions that park both robots, or the "never"
  sentinel.
- A*: a max-heap keyed `(u32::MAX - f, g, state)`, which pops smallest `f` and, among equal `f`, the
  deepest `g` — the deeper tie-break keeps the search narrow; a `HashMap<state, g>` of best costs
  seen, whose mismatch marks a stale heap entry; and a `HashMap<state, (state, Direction)>` of parents
  so the winning word can be rebuilt and replayed against the raw grid.

### Algorithm

Per region:

1. Flood the walkable cells into components and attach the robots and shelters to them. Every
   component that holds a robot becomes a pocket; a robot whose component holds no shelter, or a
   component holding more robots than shelters, makes the region unsolvable. Cost `O(cells)`.
2. Width per robot = `ceil(log2(pocket size))`; if the widths do not sum to at most 128 bits the joint
   state cannot be packed and the region is reported as unsolvable rather than silently truncated.
3. Build the pair tables from the cheapest pair upwards while the accumulated size stays inside a cell
   budget (16 Mi entries). Pairs that do not fit are dropped, which only weakens the heuristic.
   Cost `Σ_{i<j} |pocket_i| · |pocket_j|` time and space.
4. Run A* from the packed start state; expand the four instructions, drop the no-op and the moves that
   would put two robots of one pocket on the same tile, and stop at the first accepting state
   dequeued. Rebuild the word from the parent map. Cost `O(expansions × robots)` time,
   `O(expansions)` space.
5. Multiply the region's word length into the running product, in a 128-bit accumulator.

At the input's size — five regions, pockets of 17 to 1151 cells, two to twelve robots per region — the
pair tables come to about 1.4 million entries in total, and A* dequeues a few thousand to about a
hundred and twenty thousand states per region: roughly a fifth of a second for the whole file. The
twelve-robot region alone reaches a hundred and thirty million states under plain breadth-first
search, which took ninety seconds and several gigabytes when it was written first; that is what made
the heuristic a requirement rather than a refinement, and it is also the cross-check the heuristic
search's answers were confirmed against.

### Edge cases

- *Several robots in one component:* supported. The state keeps one coordinate per robot and a move
  whose result puts two robots of the same component on one tile is dropped, carrying part 1's
  occupancy rule over. Since all robots step in the same direction, two robots can never trade tiles
  in one instruction and no robot can pass diagonally through another, so distinctness of the
  post-move configuration is the whole rule. Robots in different components are never compared — and
  cannot collide.
- *Several shelters in one component:* legal. A pocket accepts any of its shelter cells, the single-robot
  heuristic uses the nearest one, and a pair table accepts every combination of shelter cells, which is
  a relaxation and therefore still a lower bound.
- *A robot with no shelter in its component, or more robots than shelters in one component:* no word can
  work; the region is `None` and the run prints nothing and fails.
- *A region that part 1 can solve and part 2 cannot:* the search exhausts the product and reports `None`.
  This is a real case, not a theoretical one: in a corridor, a robot can only absorb instructions it is
  blocked from, which is against a wall, and two robots whose shelters lie on opposite sides can each
  need the other's blocked direction.
- *A shelter that has to be left and re-entered:* no special case; shelters are ordinary walkable cells
  of the automaton, which is exactly the puzzle's rule.
- *A pair that can never both get home:* its table entry is the "never" sentinel, and a state whose
  heuristic is infinite is pruned instead of expanded.
- *No robots:* the empty word, length zero, left out of the product as in part 1.
- *Too many robots to pack:* guarded by the bit budget above, not assumed away.
- *Word length:* costs are `u32`, orders of magnitude beyond the longest word the input can produce.

### Tests

The part-2 cases in `TESTS.md` cover, in order: each of the three worked regions of the statement at
its broadcast value, with one of them additionally checked by replaying the word the solver returns on
the raw grid, so the answer is tied to a concrete plan rather than to a number; the three regions as a
single file through the broadcast product function; the statement's own instruction-by-instruction
trace of one region, every snapshot, replayed through the simulator, which pins "step if you can,
otherwise stay", "a sheltered robot still obeys" and "a shelter is just a floor tile" all at once; a
case that asserts a robot does walk out of a shelter it was standing on and that the same region ends
with all its robots parked; a lone robot, whose broadcast answer must equal its part-1 answer; two
robots sharing a corridor, where the optimum has one of them absorb instructions it cannot follow
while the other walks, so the answer is larger than either walking distance; a same-component pair in
which one robot standing in another's way lengthens the optimum, which fails for any model that lets
robots share a tile; a region solvable in part 1 that has no broadcast word at all; the
no-shelter-in-component and more-robots-than-shelters regions; and the robot-free region.

Finally a cross-check: the A* result is compared against a second, independently written breadth-first
solver over tuples of raw region cells, on the statement's three regions and on a few dozen
deterministically generated small random grids, with the pairs of answers required to agree including
the unsolvable ones, and with a floor on how many of the random cases are solvable so the comparison
cannot pass vacuously. The statement's regions are far smaller than the real input, so all of these go
through the general per-region and product functions rather than any fixed-size path; the binary keeps
reading whatever `input.txt` sits in its working directory. Because the binary now prints the broadcast
answer, the part-1 expectations for the binary are replaced by part-2 ones and the part-1 library tests
are untouched.

## Self-test

33 tests, all passing: the 13 part-1 library tests in `common/tests/regions.rs`, the 17 part-2
library tests in `common/tests/broadcast.rs`, and the 3 binary tests in `day10/tests/cli.rs`, all
listed in `TESTS.md`. Both parts were built red first against stubs — for part 2 that meant 17
panicking library tests and two binary tests printing part 1's figures where part 2's were wanted. A
clean `cargo test --no-fail-fast` takes 1.4 s including compilation, with no warnings; the release
binary (`cargo run --release` from `day10`, which is where `input.txt` sits) solves the real input in
about 0.2 s — twenty consecutive runs measured 4.19 s in total, dominated by the region whose two
pockets of 1151 cells need a 1.3-million-entry pair table — and its whole stdout is the answer
followed by one newline, nothing else. Details in `SELFTEST.md`.

Where the build departed from the plan:

Part 1:

- The bitmask DP's "infinite" is a `usize::MAX` sentinel constant rather than an `Option`
  table, which keeps the relaxation a plain integer comparison.
- A region with more than 30 shelters is reported as unsolvable, an explicit guard on the
  mask width that the plan only implied. The real input is far inside that bound.
- `Region::neighbours` collects up to four indices into a small vector instead of returning a
  lazy iterator chain; on degenerate or ragged blocks that keeps the bounds tests in one place
  and makes underflow in the index arithmetic impossible. The allocation is trivially small and
  did not show up in the timing.
- The binary also exits silently when `input.txt` is missing, where the plan only described the
  unsolvable-region exit.
- No external crate was needed, so `common` depends on nothing.
- The example grids live in one fixture module shared by both test targets, so the binary tests
  and the library tests read the same text.
- `region_costs` is pinned only on the distances the statement states outright (each robot to
  its own shelter), since the other off-diagonal entries are not given and inventing them would
  make the test tautological once the flood fill exists.
- One throwaway check, kept out of the test suite, confirmed on the real input that no shelter
  tile is ever a transit point, so parking a robot on its shelter cannot lengthen another
  robot's route; this backs the claim in `Approach` that sequential moves cost nothing extra.

Part 2:

- The pair table answers the *collision-free* two-robot problem even for two robots sharing a pocket,
  where the true two-robot answer would also have to respect occupancy. Ignoring that constraint can
  only shorten the table's values, so the heuristic stays admissible; the note in `Approach` calls the
  table "exact" in the sense of exact-for-the-relaxation.
- The pocket numbering convention that local cell 0 is a shelter is a convenience the plan did not
  ask for; the accepting test still reads `is_shelter`, so nothing depends on it.
- The public surface grew two functions the plan only implied: `broadcast_plan` hands back the word
  rather than only its length, and `simulate` / `simulate_step` replay a word against the raw grid.
  Both exist for the tests — one of them replays the statement's own trace — and `broadcast_plan`
  additionally carries a `debug_assert` that replays whatever it returns, so every test run checks
  its own plans end with every robot parked.
- The unreachable-pair sentinel doubles as an early exit: a start state whose heuristic is already
  "never" returns without searching, which is how the impossible-corridor case terminates.
- The plain breadth-first search that cross-checks the heuristic on the real input is not part of the
  shipped code; inside the suite the cross-check runs against a second solver written in the test
  file itself, on cases small enough for it.
