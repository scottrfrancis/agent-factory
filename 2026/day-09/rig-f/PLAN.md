---
principle: constraint propagation (arc consistency)
category: constraint solving
principle_part2: cycle-constrained backtracking
category_part2: constraint solving
---

# Day 9 design

## Approach

The board is a rectangular grid. Every cell is either impassable or a trace
piece, and a trace piece has exactly two connections among the four orthogonal
directions (north, east, south, west). Two connections out of four directions
give six possible piece shapes. Some pieces are given; the rest are damaged and
unknown. A connection between two adjacent cells exists only when both pieces
point at each other, and no connection may cross an impassable cell or leave the
board.

Treat each unknown cell as a variable over the six shapes and run constraint
propagation. For every cell and each of its four directions, the neighbouring
cell's current set of possible shapes determines whether a connection in that
direction is impossible (no neighbour shape points back), optional (some but
not all neighbour shapes point back), or compulsory (every neighbour shape
points back). A shape survives for a cell only if it contains all compulsory
directions and no impossible direction. Iterate until nothing changes. Since
candidate sets only shrink, the process terminates, and since every filtering
rule only removes shapes that cannot occur in any complete board, a cell left
with one shape is genuinely forced. A cell left with several shapes is
ambiguous and contributes nothing.

The requested quantity is a weighted sum over all cells whose shape is known
(given, or forced by propagation). Each shape has a base cost; the cost of a
cell is its base cost multiplied by a position weight of
`1 + row + [puzzle example removed] * column`, with zero-based row and column counted from the
top-left corner. Impassable and ambiguous cells add nothing.

## Input

A text file holding one board: equal-length lines over the eight characters
`#`, `.`, `|`, `-`, `F`, `7`, `L`, `J`. It is parsed into a row-major grid of
cells, each tagged as impassable, a fixed shape, or unknown. A library
function `common::solve` takes the whole board text as its parameter, so tests
can pass small boards; the binary passes the contents of `input.txt`.

## Data structures

- A static shape table with one entry per shape: a four-bit direction mask, a
  base cost, and a glyph.
- One candidate mask per cell: six bits, one per shape index. Impassable
  cells are marked with a sentinel and carry no candidates.
- A flat row-major vector of cells plus the row and column counts, so
  neighbours are found by index arithmetic.
- A worklist (a queue of cell indices plus in-queue flags) that drives the
  propagation.
- Results: one glyph string per row (ambiguous cells rendered as `.`) and a
  64-bit total.

## Algorithm

1. Parse the text, rejecting an empty board, ragged lines, and unknown glyphs.
   Map each trace glyph to a singleton candidate mask, `.` to all six shapes,
   and `#` to impassable.
2. Seed the worklist with every passable cell.
3. Pop a cell. For each of the four directions, inspect the neighbour:
   off-board or impassable makes the direction forbidden; otherwise take the
   union and the intersection of the direction masks of the neighbour's
   candidate shapes. The direction is forbidden if the union lacks the
   neighbour's backwards direction, compulsory if the intersection contains it,
   and optional otherwise. Keep exactly those candidate shapes that contain
   all compulsory directions and avoid all forbidden directions. An empty
   result means the board has no consistent completion.
4. If the candidate mask changed, store it and enqueue the passable neighbours.
5. When the worklist empties the sets are stable. Render every passable cell
   with a singleton set as its glyph and every other passable cell as `.`.
6. Sum base cost times position weight over all singleton cells; that total is
   the answer.

Each candidate mask can lose bits at most six times, and a change enqueues at
most four neighbours, so the total work is
`O(rows * cols * 6 * 4 * 6)` elementary operations - a few million for a
140 x 140 board - and memory is `O(rows * cols)`.

## Edge cases

- Board edges: no connection may leave the grid, which can force corner and
  side cells.
- Impassable cells: they block connections and are never scored.
- Fixed pieces must be reciprocated; a fixed piece pointing off-board or at an
  impassable cell, or any candidate set becoming empty, means no consistent
  completion exists and no answer is produced.
- Unknown cells with two compulsory directions are forced; with fewer they may
  stay ambiguous.
- Ambiguous cells contribute nothing.
- The total needs 64-bit arithmetic.
- Empty input, ragged lines, and invalid glyphs are parse failures.

## Part 2

Part 2 changes the task from finding local deductions to finding one complete
assignment. Every passable cell must occur in the same closed cycle, while
impassable cells remain outside it. The part 1 propagation remains the first
stage; its singleton cells are fixed decisions and its non-singleton cells are
the search variables.

The search recursively assigns a shape to an unresolved cell and propagates it.
At each node, two global necessary conditions supplement arc consistency.
First, the graph of all edges that are still possible in some local completion
must connect every passable cell. Second, consider the graph of definite edges:
an edge is definite when one endpoint has one shape pointing across it and the
other endpoint's surviving shapes all point back. Each connected component of
definite edges must have either zero or at least two possible edges to other
components; a component with exactly one possible exit cannot belong to the one
cycle. If it has no exits, it must contain every passable cell. These checks
detect disconnected regions and prematurely closed cycles without mistaking a
still-extendable path for a cycle.

When no unresolved cell remains, every passable cell has a known degree-two
shape and reciprocal connections. A final traversal verifies that all
passable cells lie in one component, which is therefore the requested single
closed cycle. If a branch loses a cell, disconnects the possible-edge graph,
strands a definite-edge component, or closes a cycle before all cells are
included, the branch is abandoned. The variable ordering chooses a cell with
the fewest surviving shapes, breaking ties in favour of cells beside already
resolved cells. This keeps branching near the fixed frontier rather than in
large undamaged areas.

Each search node copies the candidate array, performs at most `O(cells * 24)`
propagation work, and builds the possible-edge and definite-edge graphs in
`O(cells)` time and memory. A depth-first branch is copied back implicitly by
recursion. Backtracking is exponential in the number of unresolved cells in the
worst case, but local propagation, the global cycle conditions, and the small
real branching factor are intended to keep the actual search small. Memory is
`O(cells * branching depth)` for the recursive candidate arrays in the worst
case; the input has only one accepted assignment, so the first complete one is
returned.

Additional part 2 failures are unsatisfiable boards with disconnected trace
regions and boards whose fixed pieces make more than one separate cycle. A
fully specified valid ring needs no search. An assignment is never accepted
merely because every cell is locally consistent: connectivity and coverage of
all passable cells are required too.

## Tests

`TESTS.md` lists the concrete boards and expected values. The tests cover the
worked examples from the statement, checked both through the library function
(repaired board and total) and through the binary (stdout alone, trimmed); a
fully damaged ring around a central obstruction, which exercises edge and
obstruction blocking and cascading deductions; a one-cell board, which has no
consistent completion and must fail; and malformed input (bad glyph, ragged
lines, empty text).

For part 2, `TESTS.md` adds both worked repairs and their totals, checks that
the repaired board contains no damaged cells, and checks the same boards
through the binary because it now prints only the part 2 total. A fully
specified ring checks the no-search path. Two disjoint fixed rings check
rejection of locally consistent but globally disconnected boards. A small
board with no possible degree-two completion checks contradictory propagation.

## Self-test

`cargo test --offline` passes 18 tests: 14 library tests and 4 binary tests. The
release run on the real board completes in about 1.9 seconds and prints the
part 2 total alone with a zero exit status. A temporary independent integration
test also confirmed that fixed glyphs are preserved, every damaged trace is
repaired, every passable cell is visited by one closed degree-two loop, and an
independently recomputed weighted total matches the solver; that temporary test
and its generated files were then removed. The build followed the plan as
written; there were no departures.
