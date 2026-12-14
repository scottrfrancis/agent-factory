---
principle: arc consistency (constraint propagation to a fixpoint)
category: constraint solving
principle_part2: Hamiltonian cycle by edge propagation and backtracking with subtour elimination
category_part2: constraint solving
---

# Day 9, part 1 — plan

## Approach

The board is a rectangular grid of cells. Each cell is an obstruction, a known
trace shape, or an unknown trace. Every trace shape is a pair of the four
compass directions (six shapes in all). The rule tying neighbours together is
symmetric: a cell connects toward a neighbour exactly when that neighbour
connects back, and nothing connects toward an obstruction or off the board.
Model each trace cell as a variable whose domain is a set of shapes (one shape
for known traces, all six for unknown ones) and each pair of orthogonal
neighbours, plus each board edge and obstruction, as a binary constraint. Run
AC-3 style arc consistency until nothing changes; a cell whose domain has
shrunk to a single shape is "deduced". Sum, over every trace cell with a
singleton domain, the shape's base cost times the position factor
`1 + row + [puzzle example removed] * col`.

## Input

Text lines of equal width, one character per cell, from the set
obstruction / the six shape glyphs / unknown. Parsed into a `Vec<Vec<Cell>>`
(rows of columns) where `Cell` is `Wall` or `Trace(u8)`; the `u8` is a 6-bit
domain mask over the shapes. Blank lines and trailing whitespace are ignored.
The real input is a 140 × 140 square.

## Data structures

- Directions N, E, S, W as indices 0..4 with `opposite(d) = (d + 2) % 4`.
- A constant table `SHAPES: [(char, dir_bits: u8, cost: u64); 6]` mapping
  `| - F 7 L J` to their connection bitmasks over N/E/S/W and base costs
  2, 3, 5, 7, 11, 13.
- The grid of domain masks (`u8` per trace cell, `None`/wall otherwise).
- A work queue (`VecDeque<(usize, usize)>`) of cells whose neighbours must be
  re-examined, with an in-queue flag grid to avoid duplicates.

## Algorithm

1. Parse; every cell starts with its domain (singleton, full, or wall).
2. For a cell `c` and direction `d`, compute what the neighbour permits:
   - off-board or wall neighbour: only "no connection" on `d`;
   - trace neighbour `n`: the set of values of `n`'s `opposite(d)` bit across
     `n`'s domain (subset of {connects, doesn't}).
   Remove from `c`'s domain every shape whose `d` bit is not in that set.
3. Seed the queue with every trace cell. Pop a cell, revise it against all
   four directions; if its domain shrank, push its trace neighbours. Repeat
   until the queue empties.
4. Sum `cost(shape) * (1 + row + [puzzle example removed] * col)` over cells whose domain has
   exactly one shape.

Each domain can shrink at most 6 times, so each cell is enqueued O(1) times
with O(1) work: about 20 000 cells, linear time, effectively instant.

## Edge cases

- Known traces that point off the board or into an obstruction: the puzzle
  implies a consistent board; if propagation empties a domain the board is
  contradictory and the binary reports failure (non-zero exit, no output).
- Unknown cells that stay ambiguous contribute nothing; walls contribute
  nothing.
- Given traces always count, even if never touched by propagation.
- Position factor uses row for the +1 steps and column for the +[puzzle example removed] steps
  (0-based), not the other way round.
- Non-square boards (one example is 3 wide) — never assume width == height.
- Totals exceed `u32`; use `u64`.

## Tests

`TESTS.md` lists the puzzle's three worked boards with their expected totals
(through the library's `solve` and through the binary), the single-corner
position-factor illustration (via a cost helper), and unit checks that the
deduced grid of the first and third examples matches the fully propagated
boards shown in the puzzle — this verifies that arc consistency alone deduces
exactly what the puzzle expects, no more and no less.

## Self-test

Part 1: 9 tests (6 library, 3 that run the binary) passed; release run about
0.02 s. Part 2: 16 tests in total (6 part 1 library, 7 part 2 library, 3 that
run the binary, which now prints the part 2 total) all pass; the release run on
the real input took about 0.01 s, with the search exhausting the tree and
finding a unique loop. Departures from the plan: none in the design; the
subtour rule is applied inside the per-cell check (a cell with one on edge
refuses an unknown edge to its own path partner) rather than right after each
join. Process note: the binary tests were not seen red for part 2, because the
failing library tests stopped the first run before they executed.

## Part 2

Part 2 asks for the one shape assignment in which every trace cell lies on a
single closed loop, i.e. a Hamiltonian cycle of the grid graph induced by the
trace cells, consistent with the given shapes; the answer is the same cost sum,
now over every trace cell. Domain arc consistency is not strong enough (it
cannot see loops), so the design switches from cell domains to edge variables.

- **Model.** One tri-state variable (unknown / on / off) per pair of
  orthogonally adjacent cells, stored in a flat `Vec<u8>` indexed
  `2*cell` (edge to the east) and `2*cell+1` (edge to the south), with
  `cell = row*width + col`. Edges touching a wall or the board edge are off
  from the start; each given shape fixes its four edges (on for its two
  directions, off for the other two). A conflict there means no solution.
- **Degree rule.** Every trace cell has exactly two on edges: with two on,
  the rest go off; when on + unknown equals two, the unknowns go on; more than
  two on or fewer than two possible is a contradiction.
- **Subtour rule.** On edges form vertex-disjoint paths. Keep, for each path
  endpoint, the cell at its other end (`partner: Vec<u32>`). Turning an edge
  on between `a` and `b` joins the paths; if `a` and `b` were already the two
  ends of one path the loop closes, which is only allowed when the number of on
  edges equals the number of trace cells (the whole board). After a join, if
  the new two endpoints are adjacent through an unknown edge, that edge goes
  off unless it would complete the full loop.
- **Search.** Propagate with a work queue of cells to a fixpoint. If edges
  remain unknown, branch on an unknown edge of the most constrained cell
  (prefer a cell with one on edge and two candidates), trying on then off.
  Every assignment (edge state and partner change) is pushed to a trail so a
  failed branch is undone by popping back to a mark, with no cloning of the
  board. The search continues after the first solution only far enough to
  learn whether a second exists; a unique solution is required, otherwise the
  binary reports failure.
- **Answer.** Read each cell's shape from its two on edges and sum
  `tile_cost` over all cells. The binary now prints this part's total.

Cost: about 19 600 cells and 39 000 edges; propagation is linear per
assignment and the puzzle's design keeps the branching shallow, so the run is
expected to take well under a second. Edge cases: a board with no trace cells
or an odd bipartite imbalance has no loop (failure); given shapes pointing at
walls or off the board are contradictions; totals need `u64`.

Tests for part 2 (in `TESTS.md`): the two worked repairs with their totals
through `solve_loop` and through the binary, the repaired boards themselves via
`repair`, the already-closed small board (whose loop total equals its part 1
total), and a tiny board with no possible single loop, which must give `None`.
