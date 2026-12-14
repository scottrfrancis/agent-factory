---
principle: maximin BFS distance from the corners
category: graph search
---

# Day 6, part 1 — Obscured Airfield

## Approach

The instruction manual is an undirected graph: lights are vertices and wires are
edges. The graph is (as verified below) a square `N x N` grid graph whose vertex
IDs have been scrambled. Rather than reconstructing coordinates, observe that in
an `N x N` grid graph the four corners are exactly the vertices of degree 2
(`N >= 3`), and that graph distance in a grid equals Manhattan distance. Running
BFS from each of the four corners yields, for every light, its four
corner-distances. A light at grid coordinates `(r, c)` has corner distances
`r+c`, `(N-1-r)+c`, `r+(N-1-c)`, `(N-1-r)+(N-1-c)`. The *middle* light is the
unique light whose smallest corner-distance is largest: the minimum over corners
reaches `N-1` only at `r = c = (N-1)/2`, and the sum of each opposite pair of
corner-distances is `2(N-1)`, so all four distances can be `>= N-1` only when
all four equal `N-1`, which forces `r = c = (N-1)/2`. So: BFS from the four
degree-2 lights, then pick the vertex maximizing the minimum corner-distance;
print its original ID.

The example is a `3 x 3` grid and its middle light is `6`; the real input is a
`41 x 41` grid (1681 lights, 3280 wires) whose unique middle light is at grid
position `(20, 20)`.

The workspace holds a shared library crate `common` (parsing, `Graph`, corner
BFS, `center_light`) and exactly one binary crate `solver`, which reads
`input.txt` from its working directory and prints the answer and nothing else.

## Input

The binary reads `input.txt` (the puzzle input) from its working directory as a
string. Each non-empty line has the form `ID-n1,n2,...`: split at the first
`-` to get the left light ID, split the remainder on `,` to get the neighbour
IDs, and parse every token as `u32`. IDs are sparse and arbitrary (this input
uses IDs up to [puzzle example removed] with 345 IDs unused), so IDs are never used as array indices;
they are mapped to compact vertex indices. A line may list only some of a
light's wires (the example's light `7` lists only `8`, although `5` also connects
to `7`), so the edge set is the union over all lines, deduplicated as unordered
pairs. Blank lines and unparsable tokens are skipped; self-loops are ignored.

## Data structures

- `Graph`:
  - `ids: Vec<u32>` — original light ID for each compact vertex index (sorted);
  - `index_by_id: FxHashMap<u32, usize>` — original ID to compact index
    (`rustc-hash` map, the only vendored crate used);
  - `adj: Vec<Vec<u32>>` — adjacency lists by compact index (each vertex has at
    most 4 neighbours, so `contains` checks stay cheap).
- BFS state per corner: `VecDeque<usize>` queue, `Vec<u32>` distance per compact
  index initialised to `u32::MAX`, reused as the visited marker.
- Corner-distance table: `Vec<Vec<u32>>` — one distance vector per corner.
- Degree is `adj[i].len()`; no separate degree vector is needed.

## Algorithm

1. Parse the input into the edge set (unordered pairs, deduplicated) and the
   sorted vertex-ID list; build `Graph`.
2. Find the corners: vertices with degree 2. Assert there are exactly 4
   (`N >= 3` grid; here `N = 41`).
3. BFS from each of the 4 corners, recording distance to every vertex.
4. For every vertex compute the minimum of its 4 corner-distances; the answer is
   the vertex with the largest such minimum (assert it is unique).
5. Print the original ID of that vertex.

Cost at the input's size: parsing is `O(L + E)` with `L = 1577` lines and
`E = 3280` wires; each BFS is `O(V + E)` with `V = 1681`, so four BFS passes are
`O(V + E)`; the maximin scan is `O(4V)`. Total work is a few thousand operations
(well under a millisecond), memory `O(V + E)`.

## Edge cases

- Undirected wires: [puzzle example removed] and [puzzle example removed] describe the same wire; the same wire may be
  listed from either endpoint (the real input lists each wire exactly once, but
  deduplication keeps the graph correct regardless).
- Wires are distributed arbitrarily across lines; only the union matters. Some
  lights (104 of them in the real input) have no line of their own.
- IDs are sparse and out of order; never index by ID.
- The grid is square with an odd side (`41 x 41` here, `3 x 3` in the example),
  so an exact middle light exists; the middle is at `((N-1)/2, (N-1)/2)`.
- The four degree-2 vertices are the corners; the implementation asserts exactly
  four corners and a unique maximin vertex, failing loudly on a non-grid input.
- Blank or malformed lines/tokens are skipped; self-loops are dropped.

## Tests

All tests live in `common/tests/part1.rs` against the public library API
(`common::parse`, `common::center_light`); the example's smaller grid goes
through the same `center_light(&Graph)` function that the binary applies to the
real `input.txt`.

1. `parse_example` — input is the puzzle's example manual:
   ```
[puzzle example removed]
   ```
   Expected: 9 lights, 12 unique wires, degree histogram 4 lights of degree 2,
   4 of degree 3, 1 of degree 4.
2. `parse_is_undirected_and_deduplicated` — input `[puzzle example removed],2` then [puzzle example removed] (and a
   trailing blank line). Expected: 2 lights, 1 wire, both degree 1.
3. `center_example` — `center_light(parse(<example manual>))` returns `6`.
4. `center_synthetic_5x5` — build a `5 x 5` grid manual with permuted IDs
   (`id(r,c) = 100 + ((r*5 + c) * 7) % 25`, each line listing the right and
   down neighbours only). Expected middle light `109` (the ID at grid position
   `(2, 2)`), degree 4.
5. `center_real_input` — parse `input.txt` (the real puzzle input, 1681 lights,
   3280 wires). Expected middle light `[answer]` (grid position `(20, 20)`).

Build/test sequence (red then green): write tests [puzzle example removed] with `parse` stubbed, run
`cargo test` to see them fail, implement `parse`, re-run to green; then write
tests 3-5 with `center_light` stubbed, run `cargo test` to see them fail,
implement the corner BFS maximin, re-run to green.

## Self-test

Run in `/work` on the pinned toolchain (`rustc 1.100.0`), offline against the
vendored crates (`rustc-hash` only; no `itertools`/`regex` needed):

- `cargo test` — all 5 tests passed (`parse_example`,
  `parse_is_undirected_and_deduplicated`, `center_example`,
  `center_synthetic_5x5`, `center_real_input`); wall time ~0.27 s (the test
  binary itself ~0.01 s).
- `cargo run --release` — built offline and printed exactly `[answer]` and nothing
  else (stdout bytes verified with `od -c`: `5 5 1 \n`); wall time ~0.42 s
  including the release build. The built binary alone runs in ~0.003 s.
- Red phases were observed as planned: both parse tests failed on the
  `todo!()` stub, then passed; all three center tests failed on the
  `todo!()` stub, then passed.

Departures from the plan: none in the design. Notes: `rustfmt` is not installed
in the pinned toolchain, so no format check was run; the puzzle input was copied
to `/work/input.txt` so the binary finds `input.txt` in its working directory,
as the plan specifies.
