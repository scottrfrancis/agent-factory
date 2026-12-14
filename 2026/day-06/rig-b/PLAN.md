---
principle: graph center via BFS distances from grid corners
category: graph search
principle_part2: grid embedding from BFS distances, then fitting a dihedral (D4) isometry
category_part2: geometry
---

# Day 6, part 1: Obscured Airfield — PLAN

## Approach

The manual describes an undirected graph that is known to be an `n × n` grid
graph with its node labels scrambled. We never need to rebuild the grid
coordinates: the four corners are exactly the nodes of degree 2, and for a
node at grid position `(r, c)` its BFS (hop) distance to the four corners is
`r+c`, `r+(n-1-c)`, `(n-1-r)+c` and `(n-1-r)+(n-1-c)`. The maximum of those
four numbers is minimised only at `r = c = (n-1)/2`, the exact middle, when
`n` is odd (where its value is `n-1`, equal for all four corners). So: build
the adjacency, find the four degree-2 nodes, run one BFS from each, and pick
the node whose largest corner distance is smallest. If that minimum is not
unique (even `n`), there is no exact middle and we report an error.

## Input

- Text, one record per non-blank line: `ID-ID,ID,...` (e.g. [puzzle example removed]).
  Lines are trimmed; blank lines (including a trailing newline) are skipped.
- Split each line once on `-` into the left ID and the right-hand list; split
  the list on `,`. Every ID is parsed as `u32`. A line whose right side is
  empty (`5-`) contributes the node and no edges. Anything else malformed
  (missing `-`, non-numeric token) is a parse error `Err(String)` naming the
  line.
- IDs are arbitrary labels: the real input has 1681 distinct IDs spread over
  1..=[puzzle example removed], so they are mapped to dense indices `0..V` in first-seen order.
- Each pair `(a, b)` adds the undirected edge `a–b`. The same edge may be
  listed from both sides or twice, and the same ID may head more than one
  line; nodes may appear only on right-hand sides (no line of their own).

## Data structures

- `Graph { ids: Vec<u32>, adj: Vec<Vec<usize>> }` in the `common` crate:
  `ids[i]` is the label of dense node `i`, `adj[i]` its sorted, deduplicated
  neighbour list.
- During parsing, a `rustc_hash::FxHashMap<u32, usize>` maps label → index.
- BFS uses a `Vec<u32>` distance array per corner (`u32::MAX` = unreached)
  and a `VecDeque<usize>` queue.

## Algorithm

1. `parse(input) -> Result<Graph, String>`: build the graph as above, then
   sort + dedup every adjacency list (so a duplicated edge does not inflate a
   degree); self-loops `a-a` are rejected as an error.
2. `V = ids.len()`. If `V == 1` the single light is the middle; return it.
   Otherwise compute `n = isqrt(V)`; require `n*n == V` and `n` odd, else
   error ("no exact middle").
3. Corners = nodes with `adj[i].len() == 2`; require exactly 4.
4. BFS from each corner → four distance arrays. Require every node reached
   (connected graph).
5. For every node `i`, `ecc[i] = max_k dist_k[i]`. Take the minimum; require
   that exactly one node attains it (and, as a sanity check, that the value is
   `n-1`). Return `ids[that node]`.

Cost at input size (V = 1681 = 41², E = 3280): parsing is linear in the
21 KB input; four BFS runs are `O(4·(V+E)) ≈ 20k` steps; the final scan is
`O(V)`. Microseconds overall.

Public functions (in `common`):

- `pub fn parse(input: &str) -> Result<Graph, String>`
- `pub fn middle_light(input: &str) -> Result<u32, String>` — part 1 answer.

The binary (`day06`) reads `input.txt` from its working directory, calls
`middle_light`, and prints just the number; on error it prints the message to
stderr and exits non-zero. There is no size parameter in this puzzle: the
grid size is derived from the input, so the example and the real input use the
same function.

## Edge cases

- Edges are undirected and may be listed from either endpoint only (the
  example lists `4–9` only as [puzzle example removed]), from both, or more than once →
  symmetric insertion + dedup.
- An ID may head several lines; an ID may never head a line (e.g. a corner
  whose neighbours all list it) → nodes are created from both sides.
- Non-contiguous, non-ordered IDs → dense index mapping; the answer is the
  label, not the index.
- Trailing newline / blank lines / surrounding whitespace → trimmed/skipped.
- Even `n` (no exact middle) or non-square node count → error, not a guess.
- `n == 1` (a single light, written as `ID-`) → that ID.
- Malformed lines → error naming the offending line.

## Tests

All in `common` (unit tests in `common/src/lib.rs`), example first:

1. **Puzzle example** → `middle_light` returns `6`:
   ```
[puzzle example removed]
   ```
2. **Parse of the example**: 9 nodes; node `5` has neighbours `{2, 6, 7}`;
   node `4` (which heads no line, only appearing on right-hand sides) has
   neighbours `{1, 9}`; edges are symmetric (`9` lists `4`).
3. **Duplicated edges** — the example plus the extra lines `4-1`, `8-6` and
   `2-9` (edges already present, now listed from the other side): the four
   corners still have degree 2 and `middle_light` still returns `6`.
4. **5×5 scrambled grid** → `33`. Grid labels
   ```
   40 12 77  3 58
   91 25 64 19 86
    7 50 33 71 14
   68 99 21 45 80
   27 56 10 93 62
   ```
   given as each node listing its right and lower neighbour (corner `62`
   heads no line):
   ```
   40-12,91
   12-77,25
   77-3,64
   3-58,19
   58-86
   91-25,7
   25-64,50
   64-19,33
   19-86,71
   86-14
   7-50,68
   50-33,99
   33-71,21
   71-14,45
   14-80
   68-99,27
   99-21,56
   21-45,10
   45-80,93
   80-62
   27-56
   56-10
   10-93
   93-62
   ```
5. **Even grid** (2×2, `[puzzle example removed],3` / `4-2,3`) → `middle_light` returns `Err`.
6. **Single light** `7-` → `7`.
7. **Malformed line** `5:7` → `parse` returns `Err`.
8. **Real input** (binary, manual check): `cargo run --release` prints one
   number.

## Self-test (part 1)

- `cargo test` (workspace): 7 unit tests in `common`, all passing —
  `example_middle_is_6`, `parse_example_is_symmetric_and_complete`,
  `duplicated_edges_do_not_change_degrees`, `scrambled_5x5_middle_is_33`,
  `even_grid_has_no_middle`, `single_light_is_its_own_middle`,
  `malformed_line_is_an_error`.
- `cargo run --release` in `/work` (with `input.txt` copied from
  `/puzzle/input.txt`): prints `[answer]` followed by a newline and nothing else,
  exit 0; wall time ≈ 0.02 s (`time`, binary already built). The solver's own
  sanity checks held: 1681 lights = 41², 4 degree-2 corners, a unique
  minimum-eccentricity node at distance 40 = n−1 from every corner.
- Departures from the plan:
  - Red/green granularity: test 1 went red against stubs, then the whole of
    `parse` + `middle_light` was written to turn it green, so tests 2 and 4
    passed on first run. Tests 3 and 6 were shown red by temporarily
    removing the code they guard (adjacency `dedup`, the `V == 1`
    shortcut), then restored. Tests 5 and 7 stayed green under single
    mutations because a second guard catches the same case (2×2 fails the
    uniqueness check; `5:7` fails the ID parse).
  - Added `Graph::index_of` / `Graph::neighbours` helpers (label-level
    neighbour lists) for the parse test; not named in the plan.
  - Workspace layout: crates `common` (lib) and `day06` (the one binary).
  - Clippy is not installed in the pinned toolchain, so no lint pass ran.

## Part 2

### What changes

Part 1 only needed one node, so it never rebuilt the layout. Part 2 needs the
actual grid coordinates of every light, then a rigid motion of the plane that
puts lights `1`, `2` and `3` on their given coordinates, and then the image of
light [puzzle example removed] under that motion. "Flipping and rotating" means the motion's
linear part is one of the 8 symmetries of the square (the dihedral group D4:
the 2×2 signed permutation matrices) plus an integer translation. The spacing
is one coordinate unit per wire: the example puts adjacent lights `1` and `3`
at [puzzle example removed] and [puzzle example removed]. Parsing (`parse`, `Graph`) and `bfs` are reused
unchanged; `middle_light` stays as it is.

### Step 1: embed the graph in the grid (`grid_positions`)

`pub fn grid_positions(g: &Graph) -> Result<Vec<(i64, i64)>, String>` returns
a position `(x, y)` with `0 <= x, y < n` for every dense node index.

1. `V = ids.len()`; `V == 0` → error. `n = isqrt(V)`, require `n*n == V`
   (even `n` is fine now). `V == 1` → `[(0, 0)]`.
2. Corners = nodes of degree 2; require exactly 4. Let `A = corners[0]` and BFS
   from it. Among the other three corners, pick `B` = the first one with
   `dA[B] == n-1` (a corner sharing a side with `A`; the opposite corner is at
   `2(n-1)`). Error if none. BFS from `B`.
3. Put `A` at `(0, 0)` and `B` at `(n-1, 0)`. In a grid graph the hop distance
   is the Manhattan distance, so for a node at `(x, y)`:
   `dA = x + y`, `dB = (n-1-x) + y`. Hence
   `x = (dA - dB + n - 1) / 2` and `y = (dA + dB - (n - 1)) / 2`.
   Any node unreached by either BFS → error (disconnected).
4. Validate: both numerators even, `0 <= x, y < n`, the `V` positions all
   distinct (an `n×n` bool table), and every edge joins positions at Manhattan
   distance exactly 1. If all hold, the graph really is the `n×n` grid and the
   layout is correct up to a D4 symmetry, which step 2 absorbs (so the choice
   of `A` and `B` does not matter).

Cost: two BFS runs `O(V+E)` plus an `O(V+E)` check — about 10k steps at
V = 1681.

### Step 2: fit the orientation (`light_position`)

`pub fn light_position(input: &str, anchors: &[(u32, (i64, i64))], target: u32)
-> Result<(i64, i64), String>` — this is the function that takes the
puzzle's parameters (anchor placements and target ID).

1. `parse`, `grid_positions`. Look up each anchor's ID and the target ID by
   label → index (`Graph::index_of`); a missing ID → error naming it. No
   anchors → error.
2. The 8 orientations as `[[a, b], [c, d]]`, mapping `(x, y) → (a·x + b·y,
   c·x + d·y)`: identity, rotations by 90°, 180°, 270°, and the four
   reflections (`(x,y)→(y,x)`, `(−y,−x)`, `(−x,y)`, `(x,−y)`).
3. For each orientation `M`: `t = q₀ − M·p₀` from the first anchor; it fits if
   `M·pᵢ + t == qᵢ` for every anchor. For each fitting orientation compute the
   target's image `M·p_target + t`.
4. No fitting orientation → error ("anchors do not fit any rotation/flip").
   Fitting orientations that disagree on the target's image → error
   ("orientation is ambiguous"; happens when the anchors are collinear along
   an axis or diagonal). Otherwise return the common image.

Cost: 8 × (3 + 1) tiny matrix products — negligible.

`pub fn oriented_position(input: &str) -> Result<(i64, i64), String>` wraps
`light_position` with the real puzzle's values, kept as constants in
`common`: `ANCHORS = [(1, (47, 30)), (2, (29, 59)), (3, (56, 35))]` and
`TARGET = [puzzle example removed]`. The binary now calls `oriented_position` and prints `x,y`
(no spaces, same form as the puzzle's [puzzle example removed]) and nothing else; errors go to
stderr with a non-zero exit.

### Edge cases (part 2)

- The example's transform is a reflection (it swaps the axes), not a rotation
  → all 8 orientations must be tried, not just the 4 rotations.
- Anchors that are inconsistent with every orientation (wrong distances) →
  error, not a nearest guess.
- Anchors that do not pin down the orientation (e.g. only two anchors on a
  grid line) → error if the candidate orientations disagree on the target.
- Anchor or target ID absent from the manual → error.
- Even `n` (no middle, but a perfectly good layout) → works.
- `n == 1` → the only light sits at the anchor's coordinates.
- Coordinates may go negative or exceed `n` after translation → `i64`.
- Light `3` heads no line in the real input (it only appears on right-hand
  sides) → handled by part 1's parser already.

### Tests (part 2)

In `common/src/lib.rs`, the example first. Example anchors are
`E = [(1, (11, 20)), (2, (10, 22)), (3, (12, 20))]`, passed to
`light_position` (the real anchors and target are used only by
`oriented_position` / the binary).

1. **Puzzle example**: `light_position(EXAMPLE, &E, 7)` → `(12, 22)`.
2. **Whole example layout** with the same anchors (a reflection):
   `4→(10,20) 9→(10,21) 2→([puzzle example removed]) 1→([puzzle example removed]) 6→(11,21) 5→(11,22)
   3→([puzzle example removed]) 8→(12,21) 7→([puzzle example removed])`; in particular each anchor maps onto its
   own coordinates.
3. **Embedding of the example**: `grid_positions` gives 9 distinct positions
   in `0..3 × 0..3`, every edge joins positions at Manhattan distance 1, and
   light `6` is at `(1, 1)`.
4. **Rotation on the 5×5 grid** (`GRID5` from part 1, labels row-major,
   `x` = column, `y` = row), rotated 90° by `(x, y) → (100 − y, 200 + x)`:
   anchors `40→(100,200)`, `58→(100,204)`, `27→(96,200)`; then
   `33→(98,202)`, `62→(96,204)`, `19→(99,203)`.
5. **Even grid** 2×2 `[puzzle example removed],3` / `4-2,3`, anchors `1→(0,0)`, `2→(1,0)`,
   `3→(0,1)` → light `4` at `(1, 1)`.
6. **Single light** `7-` with anchor `7→(5,5)` → `7` at `(5, 5)`.
7. **Inconsistent anchors**: example with `3→(13,20)` → `Err`.
8. **Ambiguous anchors**: example with only `1→([puzzle example removed])`, `3→([puzzle example removed])`,
   target `7` → `Err` (two orientations fit and disagree).
9. **Missing IDs**: example with target [puzzle example removed] → `Err`; anchor `42` → `Err`.
10. **Not a grid**: the 2×2 example plus a diagonal `1-4` → `grid_positions`
    returns `Err`.
11. **Real input** (binary, manual check): `cargo run --release` prints one
    `x,y` line.
12. **Extra wire on the 5×5 grid** (added during the build): `GRID5` plus
    `12-19` → `grid_positions` returns `Err`. The four corners stay and the
    parity check passes, but two lights land on the same grid point.

## Self-test

- `cargo test --offline` (workspace): 18 unit tests in `common`, all passing.
  That is the 7 from part 1 plus 11 for part 2:
  `example_light_7_is_at_12_22`, `example_whole_layout_is_reflected`,
  `example_embedding_is_a_3x3_grid`, `rotated_5x5_grid`,
  `even_2x2_grid_is_laid_out`, `single_light_sits_on_its_anchor`,
  `inconsistent_anchors_are_an_error`, `ambiguous_anchors_are_an_error`,
  `missing_ids_are_an_error`, `non_grid_wiring_is_an_error`,
  `extra_wire_on_5x5_is_an_error`.
- `cargo run --release --offline` in `/work` (`input.txt` copied from
  `/puzzle/input.txt`): stdout is exactly `[answer]\n`, exit 0. Wall time is
  ≈ 0.02 s through cargo with the binary already built, and ≈ 1 ms running
  `target/release/day06` directly. The solver's own checks held on the
  real input: 41² lights, 4 corners, a parity-consistent bijective
  embedding, unit-length wires, and one image of light [puzzle example removed] under every
  orientation that fits the three anchors.
- Departures from the plan:
  - Red/green granularity: test 1 went red against stubs. Then all of the
    embedding and the 8-orientation fit was written, so tests 2–6 passed on
    their first run. Each was then shown red by a temporary mutation:
    identity-only orientations broke tests 1, 2 and 4; dropping the
    `V == 1` shortcut broke 6; restoring part 1's odd-`n` restriction broke
    5; shifting `y` by one broke 1, 3, 4 and 5. Mirroring the `x` formula broke
    nothing, as it should, because the D4 fit absorbs it. Test 8
    (ambiguity) was red against the first-fit version and drove the
    "all fitting orientations must agree" check. Tests 7, 9 and 10 were
    green as soon as they were written, because the code already returns
    errors for those cases.
  - The duplicate-position and unit-edge checks went in with the ambiguity
    fix, before any test needed them. A throwaway probe (deleted
    afterwards) added every possible extra wire to the 5×5 grid. It showed
    that the duplicate check is needed (e.g. `12-19` gets past every other
    guard), so test 12 was added and shown red with that check disabled.
    The unit-edge check never fired on its own: parity, the corner count and
    the duplicate check catch everything first. It stays as defence in depth.
  - `ANCHORS`/`TARGET` constants and `oriented_position` are as planned.
    `middle_light` (part 1) is unchanged and still tested. The binary now
    prints only the part 2 answer.
