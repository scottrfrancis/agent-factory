---
principle: modular arithmetic step distance
category: simulation
principle_part2: greedy max-distance instruction selection over a multiset
category_part2: sorting and selection
---

# Day 2: Fulminating Farmland — Part 1

## Approach

The waypoints form an infinite sequence of colors repeating with period 6:
`r o y g b v` at positions `0, 1, 2, 3, 4, 5, 6, ...`; position `i` has color
index `i mod 6`. The robot starts at position `0` (a red waypoint). Each
instruction in the program names a color; the robot moves forward to the
smallest position `j > current` with `color(j)` equal to that color, and the
traveled distance accumulates each such step. Because the pattern is periodic,
each step length is closed-form: with target color index `t` and current
position `i`, the step is `((t - (i mod 6)) mod 6)`, except that a `0` residue
means the next waypoint of the same color is one full period away, i.e. `6`.
Simulate the program once, summing steps.

## Input

`input.txt` contains the program: ASCII characters from the set
`{r, o, y, g, b, v}`, possibly with surrounding whitespace/trailing newline.
Parse by trimming whitespace and mapping each remaining byte to a color index
`0..=5` (`r→0, o→1, y→2, g→3, b→4, v→5`). Real input is a single line of
~950 characters.

## Data structures

- `colors: Vec<u8>` — target color index per instruction.
- Two scalars during the run: `pos: u64` (current waypoint index) and
  `total: u64` (accumulated distance). No containers needed beyond the
  parsed instruction list.

## Algorithm

In `common::solve(colors: &[u8]) -> u64` (pure simulation, start position and
period fixed by the puzzle):

1. `pos = 0`, `total = 0`.
2. For each target `t`:
   - `delta = (t + 6 - (pos % 6)) % 6` (arithmetic on `u64`);
   - if `delta == 0`, set `delta = 6`;
   - `pos += delta`; `total += delta`.
3. Return `total`.

Cost: `O(n)` time for `n` instructions, `O(1)` extra space beyond the parsed
input — trivial for `n ≈ 10^3`.

Parsing helper `common::parse(input: &str) -> Vec<u8>` in the binary crate's
library path or `common`: maps bytes, rejects unknown characters (only
whitespace trimming is tolerated).

## Edge cases

- Instruction equal to the current color (e.g. `r` while on red): step is `6`,
  not `0` — "the very next waypoint of the indicated color" is strictly ahead.
- Trailing newline / surrounding whitespace in the file: trimmed.
- Long programs: `u64` distances are far beyond any possible overflow.
- Empty program: distance `0`.

## Tests

All in `common` (`src/lib.rs` unit tests), calling `solve` on parsed strings:

1. Puzzle walkthrough: program [puzzle example removed] → `16` (steps 1, 3, 6, 1, 5).
2. Example: [puzzle example removed] → `11` (first step 6, then five steps of 1).
3. Example: [puzzle example removed] → `30`.
4. Example: [puzzle example removed] → `35` (same-color repeats each cost 6 minus the first
   landing on violet: 5 + 6·5).
5. Empty program → `0`.
6. Single instruction `r` → `6` (same-color-from-start edge case).

The binary `day02` reads `input.txt` from its working directory, parses with
`common::parse`, prints `solve(&colors)` and nothing else. No differing
parameters between examples and the real puzzle (period and start are fixed),
so no parameterized function is needed.

# Day 2: Fulminating Farmland — Part 2

## Approach

The instructions may now be freely rearranged; only the *multiset* of
instruction colors matters, not their order in the file. The rearrangement
rule is greedy: at every move, use the still-unused instruction whose color
takes the robot furthest from its current position. The key observation is
that from a waypoint of color `c` (i.e. `pos mod 6`), the six colors' step
lengths are a permutation of `1..=6`: color `c` is `6`, `c-1` is `5`,
`c-2` is `4`, ..., `c-5` is `1` (indices mod 6). Distinct colors never tie,
so the best instruction is always *uniquely* determined: scan `k = 0..=5`,
the first color `(c + 6 - k) mod 6` with a nonzero remaining count is the
greedy pick, worth distance `6` for `k = 0` and `6 - k` otherwise. Moving
to a color-`t` waypoint sets the new current color to `t`. No tie-breaking
or lookahead is required, and the puzzle's "rearrangement" is exactly this
greedy simulation (verified against all three part-2 examples by hand:
`rybryb` → 32, [puzzle example removed] → 33, [puzzle example removed] → 55, and the walkthrough of
[puzzle example removed] → [puzzle example removed]).

## Input

Identical to part 1: `common::parse` maps `input.txt` (trimmed) to a
`Vec<u8>` of color indices. Part 2 only consumes the counts, but the parse
is unchanged.

## Data structures

- `count: [u64; 6]` — remaining instructions per color, built from the
  parsed list.
- Scalars: `c: u64` (current color, i.e. `pos mod 6`) and `total: u64`.
  The absolute position is never needed: a step's length and the next color
  depend only on `c` and the chosen target color.

## Algorithm

In `common::solve_part2(colors: &[u8]) -> u64`:

1. Tally `count[t]` for each instruction; `c = 0`, `total = 0`.
2. Loop:
   - for `k in 0..6u64`, let `t = (c + 6 - k) % 6`; take the first `t`
     with `count[t] > 0`. Its distance is `6` when `k == 0`, else `6 - k`.
   - if no color has a nonzero count, break.
   - `count[t] -= 1; c = t; total += distance`.
3. Return `total`.

Cost: `O(6n) = O(n)` time (6 probes per instruction), `O(1)` space beyond
the counts — trivial for `n ≈ 950`.

Part 1's `solve` stays untouched; the binary now prints `solve_part2`.

## Edge cases (part 2)

- Instruction of the current color remaining: worth 6, always the greedy
  pick while its count lasts (the `k = 0` probe). After switching to a new
  color `t`, all remaining `t` instructions cost 6 each until exhausted —
  the simulation handles this naturally.
- Empty program: distance `0`.
- Single color only (e.g. all `v`): first step is the cross-color distance,
  every later step is 6 — part 2 coincides with part 1 then.
- Input order is irrelevant: only counts feed the algorithm.

## Tests (part 2)

In `common`, calling `solve_part2(&parse(program))`:

1. Walkthrough: `rybryb` → `32` (greedy yields `rrbbyy`: 6+6+4+6+4+6).
2. Example: [puzzle example removed] → `33` (greedy yields `rvvvbg`).
3. Example: [puzzle example removed] → `55`.
4. Example: [puzzle example removed] → [puzzle example removed].
5. Edge: empty program → `0`.
6. Edge: [puzzle example removed] → `35` (matches part 1 when rearrangement is a no-op).

No differing parameters between examples and the real puzzle, so
`solve_part2` takes no extra parameter. The binary `day02` reads
`input.txt`, parses with `common::parse`, prints `solve_part2(&colors)`
and nothing else.

## Self-test

- `cargo test --offline`: first run red (6/6 failed on `unimplemented!()`
  stubs), then green after implementing `parse` and `solve` — all 6 tests
  pass, including the four puzzle examples ([puzzle example removed]→16, [puzzle example removed]→11,
  [puzzle example removed]→30, [puzzle example removed]→35).
- `cargo run --release --offline` in `/work` (with `input.txt` copied from
  `/puzzle/input.txt`): prints `[answer]` and nothing else (`od -c` shows exactly
  `3 5 8 2 \n`); wall time ~0.19 s including the build, the run itself is
  instantaneous (O(n), n = 950 instructions).
- Cross-check: an independent AWK implementation of the same recurrence on
  `/puzzle/input.txt` also yields `[answer]`.
- Departures from the plan: none. No external crates were needed, so the
  vendored `itertools`/`regex`/`rustc-hash` go unused; the vendor
  source-replacement config is still wired up in `.cargo/config.toml`.

### Part 2 (added)

- `cargo test --offline`: first run red (6/6 new part-2 tests failed on the
  `unimplemented!()` stub while the 6 part-1 tests stayed green), then
  green after implementing `solve_part2` — all 12 tests pass, including
  the four puzzle examples (`rybryb`→32, [puzzle example removed]→33, [puzzle example removed]→55,
  [puzzle example removed]→[puzzle example removed]) and the edge cases.
- `cargo run --release --offline` in `/work` (binary `day02`, with
  `input.txt` copied from `/puzzle/input.txt`): prints `[answer]` and nothing
  else (`od -c` shows exactly `5 6 9 5 \n`); wall time ~0.18 s including
  the build step, the run itself is instantaneous (O(6n), n = 950).
- Cross-check: an independent AWK implementation of the greedy counting
  algorithm on `/puzzle/input.txt` also yields `[answer]`.
- Departures from the plan: none. `solve` (part 1) remains in `common`;
  the binary now prints `solve_part2`. No external crates used.
