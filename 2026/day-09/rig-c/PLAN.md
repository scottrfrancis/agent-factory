---
principle: arc consistency / unit propagation on degree-two constraints
category: constraint solving
principle_part2: backtracking search with propagation and subtour elimination
category_part2: constraint solving
---

# Day 9: Peaceful Parlor — printed cost of a repaired mainboard

## The puzzle, in my words

The input is a rectangular board of characters. Each square is either blocked
(`#`) or a trace tile. A trace tile is a *piece* whose shape says which two of
its four sides (up, right, down, left) it makes electrical contact through:

| tile | contacts | base print time |
|------|----------|-----------------|
| `\|` | up, down | 2 |
| `-`  | left, right | 3 |
| `F`  | down, right | 5 |
| `7`  | down, left | 7 |
| `L`  | up, right | 11 |
| `J`  | up, left | 13 |

Two neighbouring tiles are connected exactly when both of them contact through
the side they share; a tile may never contact a blocked square or the area
outside the board. Damaged squares (`.`) have an unknown shape.

The two questions are about the total print time, where a tile's cost is its
base time multiplied by `1 + row + [puzzle example removed] * col` (both coordinates counted from
zero from the top-left corner), summed over the tiles whose shape is known.

* Part 1 works out which damaged squares are *forced* to a single shape by the
  geometric rules alone: every trace square contacts exactly two sides, blocked
  squares and the outside world contact nothing, and the shapes of the tiles
  already drawn on the board are respected.
* Part 2 adds the information gathered from the component side — the finished
  traces must form exactly one closed loop that passes over every non-blocked
  square — and so asks for the shape of every damaged square.

Restated in graph terms: take the graph whose vertices are the non-blocked
squares and whose edges join orthogonally adjacent non-blocked squares. Part 2
must choose a set of edges in which every vertex has degree exactly two and
which is connected — that is, a Hamiltonian cycle of that graph — that agrees
with the contacts implied by every tile already drawn. Once the edge set is
known, each square's shape is simply "the pair of sides it contacts through",
and the answer is the weighted sum above. Part 1 is the relaxation that keeps
only the forced consequences of the degree-two rules.

## Approach

Both parts are instances of one constraint program over the *edges* of the
board graph rather than over the tiles. The variables are the adjacency edges;
a variable is true when the two squares it joins contact each other. Each
square carries the single constraint "exactly two of my incident edges are
true", plus the hard equalities coming from the drawn tiles (their two contact
sides true, all other incident edges false), and part 2 adds "the true edges
form one cycle".

Solving is a fixpoint of local deductions, and — when the deductions stall —
depth-first search:

1. *Degree rules.* If a square already has two true edges, every other edge
   incident to it becomes false. If the number of edges that are still
   undecided equals the number of true edges it still needs, they all become
   true. If a square has fewer available edges than it needs, or more true
   edges than allowed, the branch is contradictory. A square whose two true
   edges are known has a determined shape, which is what part 1 reports.
2. *Subtour rule* (part 2). The true edges are always a disjoint union of
   paths, so an undecided edge whose two ends already lie on the same path
   would close that path into a short circuit; such an edge becomes false. Only
   an edge that closes a cycle through *all* non-blocked squares is allowed to
   close anything.
3. *Global feasibility checks* at each fixpoint, used to reject branches early:
   the graph of edges that are not yet false must still contain every square in
   one component, and — because a Hamiltonian cycle is 2-edge-connected and
   adding edges cannot create a cut — it must contain no bridge.

When every edge is decided, the deduction is complete; when it stalls, the
square with the fewest remaining ways to be completed is enumerated: each of its
possible pairs of contact sides is tried in turn, recursively propagating. The
first conflict-free leaf is the repaired board, which is then verified (single
cycle covering every non-blocked square, every drawn tile respected) and priced.

## Input

140 lines of 140 characters, one character per square, no separators. Parsing
keeps the characters in a flat row-major `Vec<char>` inside a `Board` value
that also records the width and height; helpers map a character to its pair of
contact sides and to its base time, and map a pair of contact sides back to a
character. Squares are numbered `row * width + col`; blocked squares simply
have no vertex, no piece and no incident edge. The example boards in the tests
are parsed by the same function.

## Data structures

* `Board`: `width`, `height`, `Vec<char>` — the immutable parsed board.
* Per non-blocked square `u`: `cell_edges[u][d]` — the id of the incident edge
  in direction `d`, or none for a blocked/out-of-board neighbour; and
  `cell_nbrs[u][d]` — the neighbouring square id. Non-blocked squares are
  renumbered densely into `0..n` so these tables are compact vectors.
* One `Vec<u8>` of edge states, `Unknown` / `Yes` / `No`, with at most two
  edges per adjacent pair (each edge stored once, created for the right-hand
  and downward neighbour of each square), and a per-edge record of its two end
  squares.
* Running counters per square: `yes[u]` and `unknown[u]`, updated in O(1) per
  state change, so the degree rules are O(1) per change.
* A rollback union-find (`parent`, `size`, history stack, union by size, no
  path compression) over the squares holding only the *true* edges: this gives
  "are these two squares already on the same path" and "how long is that path"
  for the subtour rule, and it can be rewound cheaply when search backtracks.
* A trail (`Vec<(edge_id, old_state)>`) recording every assignment so a branch
  can undo exactly the changes it made; a search node saves `(trail.len(),
  dsu.len())` and rewinds to it.
* A work list of squares whose incident states changed, so propagation
  re-examines only what is affected.

## Algorithm

*Parse* — O(cells).

*Propagation* (`propagate`) — pop a square from the work list, apply the degree
rules; every assignment pushes the squares at both ends of the affected edge
back onto the list, so the loop runs until nothing changes. Assignments are
cheap (counter arithmetic); the union-find is updated only when an edge becomes
true, and an edge that would close a cycle shorter than the whole board is
refused (turned false) instead. Cost: each edge changes state at most twice per
search node, so O(cells) work per node, and the same per edge examined.

*Fixpoint checks* (`global_check`) — one scan of all undecided edges rejecting
those whose ends are already connected (subtour), then one DFS of the
not-yet-false graph for connectivity and bridges. O(cells) per call, called
once per fixpoint (per search node).

*Search* — at a fixpoint, if undecided edges remain, pick the undecided square
with the fewest feasible pairs of still-possible contact sides, and recurse on
each candidate pair (`choose`/`search`). The branching factor is at most 6 and
usually 2 or 3, and each branch is immediately followed by full propagation.
On this input the degree rules, the subtour rule and the connectivity check
together decide every adjacency, so the search never actually has to guess and
the whole repair is one cascade of deductions; the search remains as the
fallback for boards where deduction stalls, and it is what proves the repair is
the only one. Overall the run touches each adjacency a couple of times, a few
million elementary steps: the release binary answers the real board in about ten
milliseconds.

*Pricing* — after a solution is found, walk the cycle from any square to confirm
it visits every non-blocked square exactly once and returns home, read each
square's shape off its two true contact sides, and sum
`base(shape) * (1 + row + [puzzle example removed] * col)` in `u64`. Pricing is O(cells). Part 1's
price skips squares whose shape propagation has not determined.

## Edge cases

* Squares on the border have fewer than four neighbours: a corner damaged
  square has exactly two possible contact sides, hence is forced at once.
* A damaged square orthogonally adjacent to a blocked square, or to the board's
  edge, on two sides is likewise forced to the single remaining pair.
* A blocked square that isolates a damaged square (or a pair of them) makes the
  board unsolvable; the degree rules detect it as a contradiction and the
  program prints nothing and exits non-zero.
* A drawn tile whose contact side points at a blocked square or off the board
  makes the board unsolvable; same treatment.
* The very last edge of the solution does close a cycle: it must be accepted
  exactly when the path it closes contains every non-blocked square, and
  rejected otherwise.
* A board with no damaged squares at all needs no search at all: the drawn
  tiles already decide every edge.
* Two different repairs could in principle have different prices; the solver
  verifies the found repair is a single spanning cycle, and the search confirms
  the repair is unique, so the reported price is unambiguous.

## Tests

`TESTS.md` lists them, with the inputs and expected results. Coverage and
reason:

* The tile table and the position factor, so a mistaken base time or a mistaken
  `1 + row + [puzzle example removed] * col` cannot slip through.
* Part 1 on each of the statement's boards: its total, priced by `part1_cost`,
  and its deduced board compared shape by shape with the partially repaired
  board the statement prints. Those two checks together pin the degree rules
  down: the totals alone would still allow over-deducing a square and
  under-deducing another.
* Part 2 on the same boards: the total from `solve_and_cost`, and the complete
  repair compared shape by shape with the repaired board the statement prints.
  These are the checks that the extra constraint is the right one — a repair of
  several smaller loops, or a loop that abandons a damaged square, would price
  differently.
* Uniqueness of the repair on each example board, asked of the search directly
  (`solve_up_to`), so a price cannot depend on which repair happened to be found
  first.
* That every shape part 1 forced is also the shape the full repair gives, which
  is what makes the two parts one consistent model rather than two programs.
* A board that cannot be repaired, which must report nothing rather than a
  number.
* The compiled program's own stdout on each example, which is the only test that
  the answer is printed alone, with no label or punctuation, and that a board
  without a repair exits non-zero with empty output.
* On the real input, three further checks that do not reuse the solver's own
  bookkeeping: the repair is walked as a single circuit over every non-blocked
  square with every contact reciprocated by the neighbour on the other side and
  never pointing at an obstruction or off the board, its price is recomputed
  from the shapes alone, and the search finds no second repair. A last test
  checks the search made no guesses, so the repair really is a consequence of
  the deduction rules rather than of a lucky choice.

The real input is also run through the compiled program, and its single line of
digits is compared with the library's own total. Every example board is
*smaller* than the real 140 x 140 input, so the tests drive the
board-parameterised entry points `part1_cost(&Board)`, `part1_board(&Board)`,
`solve_board(&Board)`, `solve_and_cost(&Board)` and `solve_up_to(&Board, max)`
and never a hard-coded board size; the binary always parses its own `input.txt`.

## Part 2

Nothing about the representation changes; part 2 only strengthens the
constraint set and asks for a complete assignment.

* Part 1 propagates the degree rules only. Part 2 additionally requires the
  true edges to form one cycle, which is enforced by the subtour rule (an edge
  may close a cycle only when that cycle already spans every non-blocked
  square), by the global connectivity/bridge checks, and — when deduction is
  not enough — by depth-first search over the fewest-choice square. The subtour
  rule needs the rollback union-find, and search needs the trail, so those are
  the two new data structures over part 1.
* The output changes from "sum over the squares whose shape is forced" to "sum
  over every non-blocked square", since all of them are determined.
* Every shape part 1 deduced is still deduced in part 2 (the extra constraints
  only remove possibilities), so part 2's price is the part 1 price plus the
  contribution of the remaining squares; the tests check both independently.
* Uniqueness is checked by asking the search for several repairs: the rules
  decide every adjacency without guessing, so the search returns exactly one and
  the price is well defined.

## Self-test

Command suite: `cargo test --offline` over the whole workspace, then
`cargo run --release --offline` in the workspace root, which reads the real
`input.txt` from the working directory.

* 26 tests, all passing: 7 for the degree-rule repair, 14 for the full repair
  (including the three that interrogate the real input: single spanning circuit,
  price recomputed from the shapes, uniqueness), and 5 that run the compiled
  program and look at its stdout. The whole suite finishes in well under a
  second of test time; the release binary repairs and prices the real board in
  about 10 ms, the same program in a debug build in about 60 ms.
* The program prints one line of digits and nothing else, and exits non-zero
  with empty output on a board that cannot be repaired.

Where the build departed from the plan:

* The plan expected the search to do some real work; on this board the
  deduction rules alone decide every adjacency, so the guess count is zero. The
  depth-first search, the trail and the rollback union-find are still built and
  exercised (they are how uniqueness is established on smaller boards and how a
  harder board would be handled), but the guess counter stays at zero here, and
  a test asserts it.
* The global feasibility check implements the connectivity and bridge parts of
  the plan's "2-edge-connected" requirement; cut vertices are not checked
  separately, because they turned out to be unnecessary and the two checks
  already cost one traversal.
* One extra public entry point, `solve_report`, exists only to expose the guess
  count for that assertion; and the solver deliberately runs on a spawned thread
  with a 256 MiB stack, so the recursion depth of the search can be as large as
  the board without overflowing.
* The union-find keeps no path compression (rollback forbids it), which the plan
  said; the resulting `find` is logarithmic rather than near-constant, and it
  does not matter at this size.
