---
principle: shortest path on grid with bipartite matching
category: shortest path
---

# Day 10: Icy Expanse — Part 1

## Approach

The input contains multiple regions separated by blank lines. Each region is a grid with walls (`#`), paths (`.`), robots (`@`), and shelters (`S`). For each region, we need to move every robot to a distinct shelter using the minimum total number of steps. This is a minimum-cost assignment problem: compute the shortest path distance from each robot to each shelter, then find the minimum-cost matching. Since the grid is small enough that BFS gives us distances, and we need to assign each robot to a unique shelter, we use minimum-cost perfect matching (or equivalently, try all permutations for small counts).

## Input

The input is a text file containing multiple regions. Each region is a rectangular grid of characters. Regions are separated by blank lines. The grid contains:
- `#` — wall (impassable)
- `.` — path (traversable)
- `@` — robot starting position (on a path tile)
- `S` — shelter (traversable destination)

## Data structures

- `Region`: a struct holding a `Grid` (2D vector of tile types), plus lists of robot positions and shelter positions.
- `Grid`: 2D `Vec<Tile>` where `Tile` is an enum (Wall, Path, Robot, Shelter).
- For BFS: a distance map from each robot to each shelter, stored as a 2D array indexed by robot index and shelter index.
- For matching: since the number of robots/shelters per region is small (≤10 typically), we can use brute-force permutation or a recursive search with pruning.

## Algorithm

1. **Parse** the input into regions. Split on blank lines, then parse each region's grid.
2. **For each region**:
   a. Find all robot positions and shelter positions.
   b. Verify the number of robots equals the number of shelters.
   c. **BFS** from each robot to compute shortest distances to all shelters. This gives a distance matrix `dist[robot_idx][shelter_idx]`.
   d. **Find minimum-cost perfect matching**: try all permutations of shelter assignments to robots, sum the distances for each assignment, and pick the minimum total. For n robots, this is O(n! × n).
3. **Multiply** the minimum total steps for each region together.
4. **Print** the product.

Cost per region: O(R × W × H) for BFS (R robots, W width, H height), and O(n! × n) for matching where n = number of robots. The grids are small enough that this is very fast.

## Edge cases

- Robots and shelters may be at different counts? The puzzle guarantees they match.
- Some robots may be unreachable from some shelters (but the puzzle guarantees a solution exists).
- Large regions with many robots — use efficient BFS and matching.

## Tests

Tests in TESTS.md cover:
1. The three example regions from the puzzle with their expected minimum steps (28, 36, 48).
2. The product of the three examples ([puzzle example removed]).
3. Edge cases: single robot/single shelter, disconnected regions.

## Self-test

4 tests run, all passed. `cargo run --release` on the full input completed in under 5 seconds, printing the answer alone.
