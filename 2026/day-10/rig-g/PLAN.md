## Approach

For each region, compute the shortest path (BFS) from every robot to every shelter. Then solve a minimum-cost perfect matching (assignment problem) between robots and shelters using the Hungarian algorithm (or brute-force since regions are small). Multiply the minimum costs across all regions.

## Input

Parsed as a list of regions separated by blank lines. Each region is a grid of characters: `#` (crystal), `.` (path), `@` (robot), `S` (shelter). Robots and shelters are counted to determine region size.

## Data structures

- `Region`: list of grid rows, list of robot positions, list of shelter positions.
- Distance matrix: `dist[robot_i][shelter_j]` = shortest path length (BFS) from robot i to shelter j.
- For matching: cost matrix and permutation search.

## Algorithm

1. Parse input into regions.
2. For each region:
   a. BFS from each robot to find distances to all shelters.
   b. Build a cost matrix `dist[robot_i][shelter_j]`.
   c. Solve minimum-cost perfect matching: try all `k!` permutations (k = number of robots = number of shelters). For each permutation, sum the costs and take the minimum.
   d. Record the minimum total cost for the region.
3. Multiply all region costs together.

Cost: For each region with R robots and S shelters, BFS from each robot takes O(R * W * H). Matching takes O(S! * S). Given the small region sizes, this is fast.

## Edge cases

- Regions with 1 robot and 1 shelter: trivial BFS.
- Multiple paths of same length: BFS handles naturally.
- Robots and shelters count must match (problem guarantees this).

## Tests

Tests in TESTS.md cover:
- The three example regions from the puzzle (expected: 28, 36, 48).
- Product of example regions: [puzzle example removed].
- Edge case: single robot, single shelter.
- Two robots, two shelters with a non-trivial matching.

## Self-test

6 tests passed. `cargo run --release` printed `[answer]` on the real input.
