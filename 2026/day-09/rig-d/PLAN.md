---
principle: arc consistency (constraint propagation)
category: constraint solving
principle_part2: Hamiltonian cycle by chronological backtracking with propagation
category_part2: constraint solving
---

# Day 9 — Peaceful Parlor

The sections *Approach* through *Edge cases* describe part 1; *Part 2* records
what the second half of the puzzle adds to that design, and *Tests* and
*Self-test* cover both parts.

## Approach

The board is a grid of cells. Every cell is either a wall (nothing may run
through it) or a connector. There are exactly six connector shapes, each of
which has exactly two exits, and the six shapes are precisely the six
two-exit subsets of the four grid directions. A connector's exit towards a
neighbour is only legal if that neighbour also has an exit back — and a wall or
the outside of the board has no exits at all, so nothing may point into either.

That makes the board a binary constraint-satisfaction problem: one variable per
cell, domain = the six shapes for a cell whose shape is unknown, a one-element
domain for a cell whose shape is already given, and no shape at all for a wall.
The only constraint is, for every pair of edge-adjacent cells, "the first exits
towards the second if and only if the second exits towards the first".

Instead of searching, we just enforce arc consistency to a fixpoint. Repeatedly
sweep the board; for each cell that is not a wall and still has more than one
candidate shape, keep a candidate only if, for each of its four directions, the
neighbour's current domain still contains a shape that matches what this
candidate wants in that direction (an exit if this candidate has one there, no
exit if it does not). A neighbour that is a wall or outside the board only ever
supports "no exit". Stop when a whole sweep removes nothing.

Because each cell holds at most six candidates and every sweep that is not the
last one deletes at least one candidate, the sweep count is bounded by
`5 · (unknown cells) + 1`, and it terminates far below that.

After the fixpoint the board is "partially repaired": a cell is known exactly
when its domain has shrunk to a single shape, and it stays unknown otherwise.
The answer is the weighted sum over the known cells only — each shape carries
its own fixed cost, multiplied by a factor that grows by one per row downwards
and by one thousand per column rightwards, starting from one in the top-left.
Walls and still-unknown cells contribute nothing.

Two properties make this small. A cell's own "exactly two exits" rule is already
baked into the domain, since all six shapes have two exits, so no separate
degree check is needed; and a neighbour whose domain has just become a singleton
is handled by the very same support test as a neighbour whose shape was given in
the input. Both halves of the neighbour relation do work: knowing a neighbour's
shape removes candidates, and knowing that a neighbour cannot carry an exit at
all (a wall, or the board edge) removes candidates too.

## Input

A rectangular text grid, one row per line, no separators, no line longer than the
others and none shorter; every character is one of the eight tile characters
(wall, unknown connector, or one of the six known connector shapes). The real
board is 140 lines of 140 characters, of which only about thirty in every thousand
are walls.
Parsing produces a `Board`: `rows: Vec<Vec<Tile>>` plus its height and width,
where

```rust
pub enum Tile { Blocked, Damaged, Known(Shape) }
pub enum Shape { NorthSouth, EastWest, SouthEast, SouthWest, NorthEast, NorthWest }
```

Trailing newlines and a possible trailing blank line are ignored; a blank line in
the middle, a ragged row, an empty board or a character outside the allowed set
is a parse error, and the program reports failure instead of guessing.

## Data structures

- `Board { rows: Vec<Vec<Tile>> }` — the parsed grid, immutable while solving.
- `domains: Vec<Vec<u8>>` — the working set during propagation: one bitmask over
  the six shapes per cell, as bits over a fixed `const [Shape; 6]` table, so bit
  `i` means "`SHAPES[i]` is still possible". Walls keep an unused entry: they are
  recognised by tile type, not by an empty mask, so a mask of `0` can only ever
  mean a contradiction.
- `const SHAPES: [Shape; 6]` with, per shape, its character, its cost and its
  exit bitmask; `enum Direction { North, East, South, West }` carrying its
  offsets, its bit and its opposite. Everything stays in registers; no allocation
  during the sweeps beyond the domain grid itself.
- `Repair { tiles: Vec<Vec<Tile>> }` — the solved board: the deduced
  shape of every cell whose domain became a singleton, `None` for walls and for
  cells that stayed ambiguous.

## Algorithm

1. Parse characters into `Tile`s, checking that every row has the width of the
   first and that the board is non-empty. `O(cells)`.
2. Seed `domains`: all six bits for `Damaged`, `1 << index` for `Known`, unused
   for `Blocked`. `O(cells)`.
3. Fixpoint sweeps, until one removes nothing. For each non-wall cell whose mask
   has two or more bits, rebuild the mask: candidate `s` survives iff for every
   direction `d` the neighbour in that direction supports what `s` wants there,
   where support means
   - outside the board, or a wall → only "no exit" is supported;
   - another cell with mask `m` → "exit" is supported iff some shape in `m`
     exits back towards us, and "no exit" is supported iff some shape in `m`
     does not.
   A candidate therefore costs four neighbour checks over at most six shapes
   each, so `O(1)`, and a sweep is `O(cells)` with a small constant.
   If a mask ever becomes empty the board is self-contradictory: fail.
4. Read out `Repair` from the masks: singleton → its shape, anything else →
   unknown. `O(cells)`.
5. Score known cells: add `cost(shape) · (1 + row + 1000 · col)` with zero-based
   row and column. `O(cells)`.

Cost at the real size (19 600 cells): a sweep is about 4.7 × 10⁵ shape tests,
and the real board reaches its fixpoint in 18 sweeps — under 10⁷ primitive
operations, a few milliseconds. The arithmetic fits `u64` easily: the largest
position factor here is about 1.4 × 10⁵, so the largest per-cell product is
below 2 × 10⁶ and the total lands near 10¹⁰.

## Edge cases

- Cells on the border can never exit off the board, which alone can pin down a
  corner or an edge cell.
- Nothing may exit into a wall, so a cell whose wall and edge sides leave it
  exactly two open sides has its shape forced.
- An unknown cell must become some connector: it may never turn into a wall, so
  its domain is all six shapes, never seven.
- A given cell is never revised — its domain is a singleton from the start, and
  propagation only ever trims its neighbours.
- Solving is idempotent, and on a board with no unknown cells it does nothing at
  all: the score of an already-complete board is just the weighted sum of its
  tiles.
- Cells whose domain stays ambiguous after the fixpoint stay unknown and are left
  out of the total: the puzzle asks for a partial repair, not a full one. A board
  where nothing at all can be deduced scores only its given tiles.
- Propagation order could in principle change how much is deduced. It does not
  here: removals are monotone, so the fixpoint is the same set regardless of
  sweep order, and the stronger support test (whole current domain) agrees with
  a weaker one that only consults neighbours already pinned to one shape on every
  example and on the real input.
- Malformed input (empty, ragged, stray character) is an error: the binary prints
  nothing and exits non-zero rather than printing a number for a board it could
  not read.

## Part 2

Part 1 stops wherever the local constraints run out; part 2 insists that the leftover
cells are filled in too, and that *all* the traces on the board form one closed
circuit. Three things follow, and they are the whole of the new design.

First, nothing is left out: an unknown cell must become some trace, so the circuit
passes through **every** non-obstruction cell exactly once. Second, every cell meets
the circuit in exactly two places, which the six shapes already guarantee. Third, the
circuit is connected, which is the one property no cell can see on its own.

Restated in graph terms: the non-obstruction cells are vertices, edge-adjacent
non-obstruction cells share an edge, and a repaired board is exactly a *Hamiltonian
cycle* of that graph that agrees with every tile the input already fixes. That is the
useful lens — the question is no longer which shape goes where but which of at most
four edges at each cell the circuit travels along. It is NP-hard in general, so the
design is propagation for everything that follows locally plus search for the rest,
with the global property used to kill wrong branches early.

State stays the shape domains of part 1 — a six-bit mask per cell — because they
already encode both "exactly two exits" and "agrees with the neighbour or not", and
because a mask is one byte that is trivial to save and restore.

Three changes to the design:

- *Part 2 propagates arc-wise.* A search node must propagate one assumption and then
  take it back, so part 2 runs on an arc queue (AC-3) instead of part 1's whole-board
  sweeps, which stay exactly as they were: revising a cell against one neighbour is a
  single table lookup — the table says, for a direction and a neighbour mask, which of
  the six shapes that neighbour could answer, with an extra row for "the neighbour is an
  obstruction or the board edge" — and only the neighbours of a cell whose mask shrank
  are queued. A node then costs about the size of the region the assumption affects
  instead of the whole board. The fixpoint is the same set of masks as part 1's sweeps,
  since removals are monotone either way.
- *Two global invariants are checked once propagation has settled.* An edge is
  *forced* at a cell if every shape left there uses it; arc consistency makes such
  edges mutual, so forced edges form disjoint paths and rings over the board. A ring
  that leaves some non-obstruction cell off is a closed circuit of its own and can
  never become the single circuit the part asks for, so that branch is dead. And the
  still-*possible* edges — those some remaining shape uses — must leave all
  non-obstruction cells in one component, or no single circuit can cover them. Both
  are linear scans over the board with buffers allocated once and reused.
- *Search.* Take the non-obstruction cell with the fewest shapes still possible
  (fewest possible edges as tie-break, then row-major, so the search works through one
  cluster before touching the next), try each of its remaining shapes, propagate,
  check, recurse; on failure restore every mask from a trail of `(cell, previous
  mask)` pairs recorded since the branch and try the next shape. When no cell has a
  choice left the board is complete, and the completion is *verified* — the used edges
  must be one cycle through every non-obstruction cell — rather than trusted.

Cost at the real size: the board is 140 × 140 with 19 000 non-obstruction cells, and
part 1's propagation leaves 1881 of them undecided. Those split into about 226
four-connected clusters, the largest 67 cells and most far smaller, separated by cells
that are already pinned down, so an assumption saturates its own cluster and stops.
Propagation per node is proportional to the cells it changed; the two invariant checks
and the scan that picks the next cell are the only per-node whole-board work, and each
is a linear pass with reused buffers. That is a few million cheap operations even with
thousands of nodes, so the solve is comfortably sub-second, and memory is a handful of
flat arrays indexed row-major (open flag, mask, four neighbour indices with a sentinel
for "nothing can ever connect", trail, queue, and scratch space for the union–find,
degrees, per-component counts and visited stamps).

Scoring does not change at all: with every cell pinned down, part 1's weighted sum
simply runs over all non-obstruction cells, since the repaired board has no unknowns
left to skip.

The edge cases this part adds:

- A board with nothing undecided — a finished ring — must be accepted as its own
  answer with no search, so the "already complete" path is checked before any branch.
- The invariants must not reject a *correct* board: the full circuit is a ring, so the
  ring test only fires when a ring misses a cell, and the connectivity test only fires
  when the possible edges genuinely fall apart.
- Tiles that admit no single circuit at all — an isolated cell, an odd split of the
  board, a given tile that forces a small ring — are a failure: the binary prints
  nothing and exits non-zero instead of pricing a board that cannot exist.
- The completion is chosen by search, so the answer is only right if the circuit is
  determined; the tests confirm on the small boards that the search finds exactly one
  completion, and the real board's completion is checked for consistency with every
  tile the input gave.

## Tests

`TESTS.md` holds the concrete inputs and expected outputs; what is covered and
why:

- The three worked boards from the statement drive the solver end to end. Two of
  them check the deduced board as a whole, so the test sees *which* cells got
  pinned down — including the ones deliberately left unknown — and not just a
  total that could come out right by luck; all three check the printed total,
  which is the number the puzzle asks for and which exercises the cost table,
  the row and column factors, and the exclusion of walls and unknowns.
- One worked board has no unknown cell at all, isolating the scoring from the
  propagation: any propagation bug leaves it untouched.
- The scoring helper and the position factor are checked on their own, on a small
  complete ring and on a tall narrow board, because the 1000-per-column term is
  easy to swap with the row term and a swapped pair would still look plausible on
  a square board.
- Shape facts (exits per shape, opposite direction, character round-trip, cost
  table) are checked directly: the propagation reads nothing else, and a wrong
  exit set for one corner shape would silently mislead every neighbouring
  deduction.
- Deduction is also checked locally — a cell pinned by the board edge and a cell
  pinned by a wall beside it — so the two ways a neighbour can be absent each
  have their own small case rather than only appearing inside the big boards.
- Parsing is checked for a good board, a ragged board, a stray character and an
  empty input; the last three must be errors, since the binary has to refuse
  rather than guess.
- The binary itself is run as a process on each example input written into a
  throwaway directory, with its standard output compared trimmed against the
  expected number alone (no label, no punctuation), and on empty input, where it
  must print nothing and exit non-zero.

For part 2 the same worked boards are run end to end again, now to a *complete*
board: the two boards that had undecided cells check the whole finished grid, so a
test sees which shape each leftover cell took, not just a total, and all three check
the printed total, including the board that was already finished and must come out
unchanged from part 1. One of those boards also has its completions counted, to show
the circuit there is forced rather than merely the first one the search happened to
find. The finished boards are checked structurally as well — one cycle, every
non-obstruction cell on it, every tile the input gave still in place — since a total
can look right while the loop beneath it is two loops. Boards that admit no single
circuit at all (two separate rings, a given tile that forces a small ring inside a
larger field, and two open cells that cannot be joined at all) must fail rather than
print a number, and the binary is run on the first of those to check that it prints
nothing and exits non-zero. A small board with a one-cell-wide pinch tests that a
corridor the circuit must pass through twice is handled, which is where a search without
the no-early-ring rule wanders. And the completion counter is checked against small open
rectangles, where the number of circuits a grid graph holds is known independently — one
for a 2 × 2 and a 2 × 4, two for a 3 × 4, six for a 4 × 4 — which is the only test that
shows the search is *complete* as well as sound: the counts come out exactly, so nothing
was pruned that should have survived. The same checks run against the real board,
structurally only — one circuit, every non-obstruction cell on it, every given and every
part 1 deduction left where it was, the price recomputed independently from the finished
grid, and the enumeration capped at two finding a single circuit — because a number can
be self-consistent and still be the price of the wrong loop.

## Self-test

`cargo test --offline` on the workspace runs the 38 tests the two parts call for — 30
against the library API, 2 checks of the real board and 6 that start the binary as a
child process — and all 38 pass; a warm run takes about 6.4 s, nearly all of it the
real-board check running unoptimised, and a clean build of the whole workspace under a
second.
`cargo test --release --offline` runs the same 38 in 1.5 s and is where the second
real-board test does its work: enumerating the circuits the real board admits, capped at
two, finds exactly one, so the finished board is forced rather than merely found.
`cargo build --release --offline --all-targets` is warning-free. `cargo run --release
--offline` on the real board prints the answer alone in **0.64 s** of wall time for the
binary itself — eleven bytes on standard output, nothing on standard error, exit status
zero — and on a board whose traces cannot form one circuit it prints nothing and exits
non-zero. What ran and what it printed is recorded in `SELFTEST.md`; the answer is kept
out of this document.

The build follows the plan. Notes on departures. Part 1's `repair` keeps its whole-board
sweeps — the plan suggested replacing them with the arc queue, but the sweeps are what
part 1 was measured with and they agree with the queue's fixpoint, so only part 2 uses
the queue — and its support test consults a neighbour's whole current domain, that is
full arc consistency; the singleton-only variant mentioned under *Edge cases* was a
development cross-check on the examples and the real board and is not in the shipped
code. Part 1's `Repair` also grew `ambiguous_count`, so a test can assert that the
leftover cells really are the ones the published boards leave blank, and `height`/`width`
for symmetry with `Board`; parsing reports which row or character it rejected, which only
changes the message on standard error. In part 2 the `Shape` mask queries that the
neighbour-answer, possible-edge and forced-edge tables need became public, and those three
tables over the 64 domain masks were left implicit in the plan. Two API members exist for
the tests rather than for the answer: `Repair::is_single_circuit`, which walks a finished
loop so that a completion is verified instead of trusted, and `Board::count_circuits`,
which says whether a board's circuit is forced or merely found. And the real board now
lives at the workspace root as `input.txt`, so the binary can be run from there; the test
that checks it structurally reads it from the puzzle directory and says so rather than
failing when the file is not there.
