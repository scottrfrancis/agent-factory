---
principle: constraint propagation to a local fixpoint
category: constraint solving
principle_part2: backtracking search with arc consistency and subtour elimination
category_part2: constraint solving
---

# PCB trace deduction — plan

A damaged printed-circuit board must be partially repaired. The board is a rectangular
grid; each cell is either blocked, a working trace segment whose shape is known, or a
damaged segment whose shape is unknown. Trace segments come in six shapes: a straight
vertical pair, a straight horizontal pair, and four corners. Every segment conducts in
exactly two of the four orthogonal directions, and a connection in some direction is only
valid if the neighbouring cell exists, is not blocked, and connects back. The task is to
decide every damaged cell whose shape is forced by these rules, then price the repair:
each decided cell costs a per-shape base price multiplied by a position factor that grows
with the cell's row index (by one per row) and column index (by a large stride per
column). Undamaged original segments count toward the price; blocked cells and damaged
cells that stay ambiguous do not.

## Approach

Local constraint propagation to a fixpoint. A damaged cell's candidate set starts as all
six shapes and is pruned by what is visible around it: a direction is *required* when an
already-decided neighbour connects into the cell, and *forbidden* when the neighbour is
off the board, blocked, or an already-decided trace that does not connect back. A shape
stays a candidate exactly when it contains every required direction and no forbidden one.
When a single candidate survives, the cell is decided; that decision is published and
starts pruning its neighbours in turn. Because pruning is monotone (deciding a cell only
shrinks other cells' candidate sets), the fixpoint reached is independent of evaluation
order. After the fixpoint, sum `base_price(shape) * position_factor(row, col)` over all
decided cells — those known from the start and those deduced.

## Input

The input is plain text: one line per board row, one ASCII character per cell. Nine
characters can appear: one for a blocked cell, one for a damaged cell, one for the
vertical segment, one for the horizontal segment, and four letters for the corner
segments. Blank trailing lines are ignored. Every line must have the same width and every
character must be one of the nine; otherwise parsing fails. Parsing produces a
`Vec<Vec<Cell>>` where `Cell` is `Blocked` or `Open { shape: Option<Shape> }` — `Some`
for originally known segments, `None` for damaged ones — plus the grid dimensions.
`Shape` is a six-variant enum carrying a two-bit-pair direction mask.

## Data structures

- `Grid { cells: Vec<Vec<Cell>>, height, width }`; cells addressed by `(row, col)`.
- Direction masks as `u8` bit flags (up/right/down/left one bit each), so each shape's
  connections are a mask with exactly two bits set.
- A worklist queue (`VecDeque<(usize, usize)>`) of damaged-cell coordinates awaiting
  re-evaluation, seeded once with all damaged cells.

## Algorithm

1. Parse the grid (fails hard on unknown characters or ragged rows).
2. Repeatedly pop a damaged cell from the worklist and compute:
   - `required`: directions in which an in-bounds **decided** neighbour includes the
     back-connection in its shape;
   - `forbidden`: directions that leave the board, hit a blocked cell, or hit a
     **decided** neighbour whose shape lacks the back-connection;
   - candidates: the shapes whose mask contains all of `required` and none of
     `forbidden`.
   If exactly one candidate remains, decide the cell and enqueue its still-damaged
   orthogonal neighbours. A newly decided cell goes to the back of no queue itself — it
   only triggers enqueues — and each cell is decided at most once, so the loop
   terminates. Cost: every enqueue is caused by a decision or the initial seed, each
   popped evaluation inspects at most 4 neighbours against 6 shapes, so total work is
   O(height × width) evaluations, each O(1); trivial for a board in the low hundreds of
   cells per side.
3. Price: fold over all cells, adding `base_price(shape) * (1 + row + STRIDE * col)` for
   every decided cell and nothing for blocked or undecided cells; `base_price` is a small
   per-shape table of six values and `STRIDE` is the column weight from the rules. Use
   64-bit arithmetic: the position factor alone on a board this size exceeds 32-bit
   range when multiplied up.
4. Print the total and nothing else. If parsing fails, print nothing and exit non-zero.

## Edge cases

- Corner cells have only two in-bounds directions, border cells three; a damaged cell
  there is forced to the matching corner shape when both remaining directions are free.
- A blocked neighbour forbids a direction exactly like a decided neighbour that does
  not connect back.
- A damaged cell whose neighbours are all still damaged has no constraints yet and must
  not be guessed; it stays undecided unless later decisions force it.
- A cell could end up with zero surviving candidates (locally impossible); leave it
  undecided rather than guessing — valid puzzle boards imply this never blocks the
  forced cells.
- Chains: deciding one cell may force the next only after intermediate cells are
  decided, hence the worklist rather than a single sweep.
- The answer must fit 64 bits; the position factor uses a per-column stride of [puzzle example removed].
- Ragged input or an unknown glyph is a hard error: no output, non-zero exit.

## Tests

`TESTS.md` pins, in order: the rules' small worked board (both the exact partially
repaired grid the deduction must reach and its repair price), a second tiny board that is
already fully known and is priced without any deduction, the large worked board (exact
repaired grid plus price), the position-factor arithmetic checks (unit square, and the
long thin board corner from the rules), isolated unit tests for each deduction rule
(corner forcing, blocked-neighbour forcing, two-connectors forcing), and end-to-end runs
of the compiled binary on each worked example comparing its trimmed stdout to the
expected price. The deduction tests compare rendered grids, not just totals, so a wrong
propagation order or a missing constraint shows up as a board diff.

## Part 2

Part two changes the goal: instead of stopping at the locally forced cells, every
damaged segment must be decided, and the completed board's segments must form exactly
one closed loop that visits every open cell — a Hamiltonian cycle of the grid graph of
unblocked cells that respects the originally known shapes. The price formula is
unchanged; it is now summed over the entire repaired board, which no longer contains
undecided cells.

### Approach for part 2

Model each open cell by a bitmask of its candidate shapes (six bits; knowingly intact
cells start as a single bit, damaged cells as all six). The solver is depth-first
search over cell assignments, driven by two mechanisms at every node:

- **Arc consistency.** A candidate shape is feasible at a cell only if each direction
  it connects in leads to an in-bounds open neighbour that still has a candidate
  connecting back, and each direction it does not connect in leads to a blocked or
  off-board neighbour, or to an open neighbour that still has a candidate avoiding
  the back-connection. Filtering a cell's mask to its feasible shapes and re-queueing
  the four neighbours whenever a mask shrinks gives a worklist fixpoint. This subsumes
  the part-one rule (a singleton mask is a decided cell; the part-one deduction only
  ever followed such forced choices), and an empty mask is a contradiction.
- **Subtour elimination.** Decided cells pin down *required* edges of the final
  graph. Because every segment has exactly two connectors, required edges form a
  union of disjoint paths and cycles, and any cycle in them can never be extended
  (its cells are fully decided). A cycle covering fewer than all open cells is
  therefore a dead end to prune; one covering all of them is the solution.

When the fixpoint leaves undecided cells and no dead end, branch on the open cell
with the fewest remaining candidates: clone the mask grid, pin the cell to one
candidate, recurse, and try the next candidate on failure. The first single-loop
solution found wins. Each fixpoint is O(height × width) cheap bitmask work, and each
recursion level holds one O(height × width) clone of the mask grid, so a shallow
search is fast at the real input's size. If the search space turns out deep, the
next refinement would be branching on frontier cells adjacent to already-decided
segments rather than anywhere on the board.

### What changes and what stays in part 2

Parsing, the shape tables, position-factor pricing and the failure contract
(no output, non-zero exit) are untouched. The part-one deduction routine stays for
its own tests; a new `solve2` in the shared crate runs the search above and prices
the fully decided board, failing when no single-loop completion exists. The binary
now prints the part-two answer.

### Edge cases for part 2

- A board with nothing to repair may already be a single loop: it is priced as-is.
- Two disjoint closed rings satisfy every local degree rule but are not one loop;
  the single-loop verification must reject them, and if no other assignment exists
  the solver fails rather than pricing them.
- Blocked cells split the board; the loop simply threads around them and never
  touches them.
- The dead-end check only fires on cycles of fully decided cells; a path whose ends
  merely approach each other is fine while it can still grow.
- Recursion clones the whole mask grid per branch, so the minimum-candidates choice
  matters: it keeps the branching factor at 2–5 and the search shallow.

### Tests for part 2

`TESTS.md` adds: both worked boards from the rules fully repaired (compared as exact
rendered grids, then as prices), the tiny already-complete board whose part-two price
matches part one's, unit checks that the arc-consistency fixpoint decides at least
everything part one decided, single-loop verification accepting one ring and
rejecting two disjoint rings, a contradictory board reporting no solution, and
end-to-end runs of the binary on each worked input expecting the part-two totals.

## Self-test

Whole suite: 33 tests, all passing (`examples` 10, `rules` 6, `part2` 12,
`binary` 5; the lib unit-test harnesses are empty), running in about a tenth of a
second compiled. The release binary solved the real 140x140 input in ~1.2 s and
printed the answer line alone. Departures from the plan for part 2: the published
expectation that the arc-consistency fixpoint would prune strictly more cells than
part one on the worked boards turned out wrong — the two fixpoints decide exactly
the same cells there, and only branching plus subtour pruning completes a repair —
so that test was weakened to record the agreement instead. A solution counter
(`count_repairs`, capped at 2) was added on top of the plan to certify that each
worked example, and the real input, admits exactly one single-loop repair; the
shallow search that resulted never needed the sketched frontier-branching
refinement. Part one still follows its plan with no departures.
