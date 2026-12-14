---
principle: constraint propagation to a fixpoint (arc consistency)
category: constraint solving
principle_part2: Hamiltonian cycle by constraint propagation and backtracking
category_part2: constraint solving
---

# Day 9 — plan

## Approach

The board is a rectangular grid. Each cell is an obstruction, a known trace
shape, or an unknown ("damaged") trace. Every trace joins exactly two of its
four sides, and a link only counts when both cells agree: a side that faces
the board edge or an obstruction can never be linked. A trace's shape is
therefore one of the six 2-subsets of {N, E, S, W}, which I store as a 4-bit
mask. Deduction is local propagation. For an unknown cell, each side is
*on* (the neighbour is a known trace that points back), *off* (board edge,
obstruction, or a known trace that does not point back) or *open* (the
neighbour is still unknown). If two sides are on, the cell is exactly those
two. If two sides are off, it is exactly the other two. Otherwise more than
one shape is still possible. Each newly fixed cell can unlock its unknown
neighbours, so a worklist runs this rule until nothing changes. This is the
same as full arc consistency over the shape domains. With six shapes made of
all 2-subsets, a cell's live domain is always "every 2-subset consistent with
its side states". Its projection onto one side is forced only when two sides
are already on or two are already off, so domain-level reasoning cannot
deduce more than the simple rule. Finally, each known or deduced trace adds
its base print time times a position factor: 1, plus its row index, plus
[puzzle example removed] times its column index.

## Input

UTF-8 text with one row per line, all rows the same width (140 × 140 in the
real input, but nothing assumes a square or a fixed size). There is an
optional trailing newline, and `\r` is stripped. Each character becomes a
`Cell`:

- `#` → `Cell::Obstruction`
- `.` → `Cell::Unknown`
- `|` `-` `F` `7` `L` `J` → `Cell::Trace(mask: u8)`, with N=1, E=2, S=4,
  W=8, so `|`=N|S, `-`=E|W, `F`=E|S, `7`=S|W, `L`=N|E, `J`=N|W.

Blank lines are skipped. Ragged rows or any other character give a parse
error (`Result<Grid, String>`).

## Data structures

- `Grid { width, height, cells: Vec<Cell> }`, row-major, indexed
  `r * width + c`.
- `Cell` enum as above. Deduction rewrites `Unknown` cells into `Trace`.
- `VecDeque<usize>` worklist of cell indices to re-examine.
- Constant tables: direction offsets, `opposite(d)`, and a lookup from mask
  to base print time (`|`2, `-`3, `F`5, `7`7, `L`11, `J`13).

## Algorithm

1. Parse into `Grid`.
2. `deduce(&mut Grid) -> Result<(), String>`: push every `Unknown` index.
   Pop one. If it is no longer `Unknown`, skip it. Otherwise classify its
   four sides as on, off or open:
   - out of bounds → off
   - obstruction → off
   - `Trace(m)` → on if `m` has `opposite(d)`, else off
   - `Unknown` → open

   Let `on` and `off` be the masks. If `popcount(on) > 2` or
   `popcount(off) > 2`, the board is contradictory, so return an error. If
   `popcount(on) == 2`, set the cell to `Trace(on)`. Else if
   `popcount(off) == 2`, set it to `Trace(0b1111 & !off)`. When a cell
   becomes fixed, push its in-bounds `Unknown` neighbours. Each cell is
   fixed at most once and pushed at most four times after that, so the
   cost is O(cells): about 20 thousand cells and well under a millisecond.
3. `print_time(&Grid) -> u64`: sum `base(mask) * (1 + r + [puzzle example removed] * c)` over
   all `Trace` cells. Use `u64`: one cell can cost up to about 1.8 million,
   and the total can pass `u32`.
4. `solve(&str) -> Result<u64, String>` chains parse, deduce and sum. The
   binary reads `input.txt`, prints the number alone, and on any error
   prints nothing to stdout and exits non-zero.

## Edge cases

- The board edges count as "no link". The corners alone force shapes.
- Obstructions never link, and they print for free.
- Known (undamaged) traces count toward the total. They are trusted as given
  and never rewritten.
- Unknown cells that stay ambiguous add nothing.
- One side on and one off leaves two shapes, so nothing is fixed. Stopping
  only when two sides agree is exactly right.
- Contradictions (three or more sides forced the same way) mean the input is
  invalid. Report an error rather than guessing.
- Non-square boards: row and column must not be swapped in the position
  factor. The column carries the ×[puzzle example removed].
- Totals beyond 32 bits.
- Trailing newline or CRLF line endings.

## Tests

`TESTS.md` lists them. The three worked boards from the puzzle come first.
For two of them the puzzle also shows the fully deduced board, so the tests
check the deduced grid cell by cell as well as the total. The total alone
could hide errors that cancel out. The single-tile print-time example checks
the position factor's orientation (row ×1, column ×[puzzle example removed]) and the base time
for `J`. Small hand-made boards cover all-obstruction input (total 0), a lone
unknown cell (a contradiction, so an error), and a ragged or invalid
character (a parse error). Binary tests run the built executable in a
temporary directory holding each example as `input.txt` and compare the
trimmed stdout with the expected total. They also check that a bad input
gives empty stdout and a non-zero exit. No example uses a different parameter
from the real puzzle, so there is no extra parameterised function.

## Part 2

Now every non-obstruction cell must be a trace, and together they must
form one closed loop: a Hamiltonian cycle on the grid graph whose vertices
are the non-obstruction cells. The loop must use every edge implied by the
original traces and no edge they rule out. The answer is the print time of
the completed board, with the same weights and position factor as part 1.
The puzzle promises one answer, so the solver must find a loop and also
prove that it is the only one. If there is no loop or more than one, it
reports an error and prints nothing.

### What changes in the design

Part 1 reasons about cell shapes. Part 2 reasons about **edges**. Each
pair of orthogonally adjacent trace cells shares an edge whose state is
`Unknown`, `On` (the loop crosses it) or `Off`. Sides that face the board
edge or an obstruction are permanently `Off`. A cell's shape is just the
set of its `On` sides once it has exactly two. Part 1's code (parse,
shape table, `print_time`) is reused unchanged. Part 2 adds a
`LoopSolver` alongside it, plus `solve_part2(&str) -> Result<u64, String>`,
which the binary now calls.

### Data structures (part 2)

- `edges: Vec<u8>`, two slots per cell: slot `2*i` is the edge to the east
  of cell `i`, slot `2*i+1` the edge to the south. A cell's north side is
  the south slot of the cell above, and its west side is the east slot of
  the cell to the left. Values: 0 Unknown, 1 On, 2 Off.
- `deg: Vec<u8>`, the number of `On` sides per cell.
- `end: Vec<u32>`, path-end partners. A loop under construction is a set
  of disjoint paths. For a cell at either end of a path, `end[x]` is the
  cell at the other end. An isolated cell is its own partner. This is the
  usual constant-time trick for spotting premature cycles without a
  union–find that would be hard to undo.
- `on_count` (number of `On` edges) and `total` (number of trace cells).
- A `Vec<usize>` work stack of cells whose degree rule must be rechecked.
- The whole state is one `Clone` struct of about 100 KB. The search
  clones it at a branch point instead of keeping an undo trail.

### Algorithm (part 2)

1. **Initialise.** Every edge between two trace cells is `Unknown`, and
   every other side is `Off`. For each originally given trace, set its two
   sides `On` and the other two `Off`. A given trace that points at the
   board edge, at an obstruction, or at a neighbour that refuses the link
   is a contradiction.
2. **Set an edge `On` (a–b).** If the edge is `Off`, that is a
   contradiction. If it is already `On`, do nothing. If `deg[a]` or
   `deg[b]` is already 2, that is a contradiction. Let `ea = end[a]` and
   `eb = end[b]`. If `ea == b`, the edge closes a cycle. That is allowed
   only if this is the last edge (`on_count + 1 == total`). Otherwise it is
   a contradiction. If it is not a cycle, join the paths:
   `end[ea] = eb`, `end[eb] = ea`. **Subtour rule:** if `ea` and `eb` are
   adjacent and the edge between them is `Unknown`, and the loop is not
   yet one edge from complete, set that edge `Off`. Push `a` and `b` for a
   degree recheck.
3. **Set an edge `Off`.** If the edge is `On`, that is a contradiction.
   Push both cells.
4. **Degree rule**, run on each popped cell until the stack is empty.
   Count its `On` and `Unknown` sides. More than 2 `On`, or fewer than 2
   `On` plus `Unknown`, is a contradiction. Exactly 2 `On` turns the rest
   `Off`. Exactly 2 `On` plus `Unknown` turns the unknowns `On`. This
   rule alone reproduces part 1's deductions.
5. **Global pruning** at each search node after propagation. Run one
   iterative Tarjan DFS over the graph of non-`Off` edges. Every trace
   cell must be reachable, and there must be no articulation point
   (when `total ≥ 3`), because a Hamiltonian cycle is 2-connected.
   Either failure means a dead branch. Cost: O(cells).
6. **Search.** If `on_count == total`, the loop is complete: record a
   solution. Otherwise pick a branching edge. Prefer a path end
   (`deg == 1`) with the fewest `Unknown` sides. If there is none, take any
   cell with the fewest `Unknown` sides. Use the first `Unknown` side of
   that cell. Branch on `On` (in a clone) and then `Off` (in place). The
   DFS uses an explicit stack, so depth is not limited by the thread
   stack. Stop after two solutions.
7. **Result.** Exactly one solution: turn each cell's `On` sides into a
   mask and sum `print_time` as in part 1. Zero solutions, two solutions or
   a board with no trace cells: `Err`.

Cost: propagation is amortised O(1) per edge change, so a full
propagation is O(cells), about 20 thousand cells with about 39 thousand
edges. Each search node costs one clone and one Tarjan pass, O(cells).
The given traces (about a third of the cells) and the subtour rule should
fix most of the loop by propagation alone. Proving uniqueness means
exhausting the remaining tree, and the articulation check keeps that tree
small. Fallback if the search turns out slow: failed-literal probing.
For each `Unknown` edge, set it `On` in a clone and propagate. A
contradiction proves it `Off`, and the probes repeat until nothing
changes.

### Edge cases (part 2)

- A given trace that points off the board or into an obstruction, or two
  adjacent given traces that disagree: no loop, so `Err`.
- Given traces that already close a loop smaller than the whole board:
  caught by the closing check in step 2.
- Board already complete: zero search nodes, and the answer equals the
  part 1 total.
- An odd number of trace cells, or unequal checkerboard colours: a grid is
  bipartite, so there is no loop. The search exhausts the tree and
  returns `Err`.
- More than one completion: `Err`, never a guess.
- No trace cells at all: there is no circuit, so `Err`.
- The subtour rule must not forbid the final closing edge.

### Tests (part 2)

The two worked completions from the puzzle are checked as full boards and
as totals, both through the library and through the binary. The
already-closed small board must give the same total as in part 1. Small
hand-made boards cover the cases above: a unique 2×2 loop, an odd board
with no loop, a 4×4 open board with several loops (ambiguous), two given
closed subloops, and a trace pointing off the board. Each must give an
`Err` from the library and, through the binary, empty stdout and a non-zero
exit. Part 1's tests stay as library tests. The binary tests switch to
part 2's expected values, because the binary now prints part 2.

## Self-test

- 17 tests: 13 library tests in `common/tests/examples.rs` and 4 binary
  tests in `day09/tests/binary.rs`. All pass. `cargo test` takes about
  0.04 s once built. `cargo run --release` on the real input takes about
  0.05 s of wall time (the binary itself runs in about 2 ms) and prints one
  integer alone.
- Departures from the plan:
  - I added one test that `TESTS.md` did not list: a round-trip of the
    shape table (character ↔ mask).
  - The binary contradiction test also checks for empty stdout and a
    non-zero exit.
  - I ran a throwaway diagnostic that I did not keep. A one-step lookahead
    (try each candidate shape and propagate) would fix more cells than
    plain propagation, both on the real input and on the larger example.
    The puzzle's expected board and total for that example leave those
    cells unknown. That confirms the plan's reading: "deduce" means local
    propagation to a fixpoint, not global inference. The design was not
    changed.

### Part 2 self-test

- 31 tests: 13 part 1 library tests, 12 part 2 library tests in
  `common/tests/part2.rs`, and 6 binary tests, which now expect part 2's
  values. All pass. `cargo test` takes about 0.05 s once built.
  `cargo run --release` on the real input takes about 0.02 s of wall time.
  The solver runs in about 3 ms, including exhausting the search to prove
  that the loop is unique. It prints one integer alone.
- Departures from the plan:
  - My first build also applied the subtour rule to the edge it had just
    set, when a path was only two cells long. The 2×2 and closed-board
    tests caught this. The fix makes the code do what the plan says: the
    rule forbids only an `Unknown` joining edge.
  - Given traces that close a small loop are rejected during
    initialisation. The subtour rule turns the closing side `Off` before
    the last given trace asks for it. The result (`Err`) is as planned,
    but the error message talks about a blocked side, not about an early
    loop.
  - Failed-literal probing was not needed: propagation, the articulation
    check and the DFS finish in milliseconds.
  - One binary test (the already-closed board) passed before the switch to
    part 2, because its part 1 and part 2 totals are equal. The other two
    example tests showed the red step.
  - A throwaway test, not kept, walked the completed real board on its own
    to confirm one loop through every trace cell that keeps every given
    trace.
  - The binary reads `/work/input.txt`, a copy of the puzzle input.
