---
principle: grid BFS distances with minimum-cost assignment
category: shortest path
---

# Day 10, part 1 — solution design

## Approach

Model each region as an unweighted graph: every cell that is not solid crystal is a vertex, and orthogonally adjacent open cells are joined by a unit edge. One instruction slides one robot across one such edge, so the number of instructions a robot needs to reach a given shelter is a shortest-path distance, computed by breadth-first search. A shelter holds one robot, so the cost of a region is the minimum, over all ways of pairing robots with distinct shelters, of the sum of the paired distances — a minimum-cost assignment, solved with the Hungarian algorithm. The final value is the product of the region costs.

The regions of this input have a helpful shape: the open cells fall into connected components, and each component contains exactly one robot and one shelter. The assignment is therefore forced (only the diagonal of the cost matrix is finite), and optimality is immediate: every robot must finish on the single shelter its component contains, so it needs at least its shortest-path distance, and moving the robots one at a time inside mutually disjoint components attains that bound. The assignment step is kept as the general mechanism, so an input whose areas hold several robots and shelters would still be paired correctly.

## Input

One text file named `input.txt` in the working directory of the binary, with LF newlines. Blank lines separate regions; each region is a rectangular block of rows of equal length over the alphabet `#` (solid crystal, impassable), `.` (path), `@` (robot, standing on a path tile) and `S` (shelter). Parsing splits the text on blank-line separators (whitespace-only lines count as blank), drops empty chunks, and stores each region as `Vec<Vec<char>>`; robot and shelter coordinates are collected in row-major order into vectors of `(row, column)` pairs. A region is well formed when all its rows have the same length and it contains equally many robots and shelters; otherwise the input is rejected and no answer is produced.

## Data structures

- `Pos = (usize, usize)` — row and column of a cell.
- `Region { grid: Vec<Vec<char>>, robots: Vec<Pos>, shelters: Vec<Pos> }` — one parsed region.
- BFS workspace — a flat `Vec<i64>` of distances of size `rows * cols` (`-1` marks unvisited) and a `VecDeque<usize>` queue of flattened cell indices `row * cols + col`.
- `cost: Vec<Vec<i64>>` — robot-by-shelter matrix of shortest distances; `INF = 1 << 40` marks an unreachable pair.
- Hungarian workspace — potentials `u: Vec<i64>` (length rows + 1) and `v: Vec<i64>` (length columns + 1), match `p: Vec<usize>` (row matched to each column), `way: Vec<usize>`, `minv: Vec<i64>` and `used: Vec<bool>`, all 1-based.
- The running product is a `u64`, updated with checked multiplication.

## Algorithm

For each region, in order:

1. Run a breadth-first search from each robot over open cells (any character other than `#`), recording the distance of every reachable cell. Cost `O(rows * cols)` per robot; with `R` robots and `C` open cells this is `O(R * C)`.
2. Fill the cost matrix: entry `(i, j)` is the distance from robot `i` to shelter `j`, or `INF` if the shelter is not reachable from that robot.
3. Solve the minimum-cost assignment with the rectangular Hungarian algorithm (`O(R^2 * S)` for `R` robots and `S >= R` shelters). Declare the region unsolvable when a row has no finite entry, when the algorithm cannot find a finite augmenting path, or when an assigned cost is `INF`.
4. The region cost is the assignment total.

Multiply the region costs with checked `u64` multiplication and print the product alone. Any read, parse, feasibility or overflow failure makes the binary print nothing and exit with a non-zero status.

At the input's size — five regions, the largest 49 rows by 97 columns (about 4.8k cells), 26 robots in total — the searches touch about 130k cells and the largest cost matrix is 12 by 12, so the whole computation is far below one second.

## Edge cases

- Robots and shelters must pair up per region; unequal counts leave no perfect assignment and are rejected.
- A robot that cannot reach any shelter (isolated component, or cut off by crystal) makes its matrix row all `INF`; the region is then unsolvable.
- `@` tiles are passable path tiles, so searches may cross a robot's starting cell.
- A trailing newline at end of file and whitespace-only separator lines are tolerated.
- Ragged rows within one region are rejected; the input is rectangular per region.
- A robot that already stands on a shelter would cost 0; the input does not contain one, but the distance search handles it.
- The product must not overflow `u64`; checked multiplication guards against silent wraparound.

## Tests

`TESTS.md` gives the concrete cases. The library tests check each worked example region's minimum, the product over the whole worked example, a synthetic corridor in which both robots' nearest shelter is the same one (a greedy nearest-shelter sum is invalid and the assignment must send one robot past it to the other shelter), a region made of two disconnected corridors (several components inside one region), an unsolvable region with a robot cut off from every shelter, a region with unequal robot and shelter counts, and parsing of the worked example into its regions. The binary's integration tests run the built executable on a temporary working directory holding an `input.txt`: one run uses the worked example and requires stdout, trimmed, to equal the expected product with a zero exit status; another uses the unsolvable region and requires empty output with a non-zero exit status.

## Self-test

`cargo test` over the whole workspace passes 11 tests (9 library tests in `common`, 2 integration tests of the `day10` binary) with 0 failures; a cached run takes about 0.05 s and a run that includes compilation about 0.3 s. `cargo run --release` on the real `input.txt` prints one line and nothing else, with empty stderr and exit status 0; the release build plus run takes about 0.4 s cold, and the built binary alone about 0.001 s. The binary was also run from a directory without `input.txt`: it printed nothing and exited with status 1, as required.

Departures from the plan: the implementation additionally rejects an input containing no regions at all, instead of returning the product of an empty list; the rest of the build follows the plan. The formatter component is not installed in the offline toolchain, so formatting was reviewed by hand.
