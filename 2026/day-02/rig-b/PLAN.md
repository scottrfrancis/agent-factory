---
principle: modular arithmetic on a cyclic sequence
category: simulation
principle_part2: greedy selection over color counts
category_part2: simulation
---

# Day 2: Fulminating Farmland — Plan

## Approach

The waypoints repeat with period 6 (`r o y g b v`), so the robot's position only
matters modulo 6: map each color to its index 0..=5 (`r`=0, `o`=1, `y`=2, `g`=3,
`b`=4, `v`=5). Starting at index 0 (red), each instruction with target index `t`
from current index `c` moves the robot to the *next* waypoint of that color, a
distance of `((t - c - 1) mod 6) + 1`, which lies in 1..=6 (a same-color
instruction costs 6, never 0). Sum the distances over the program while setting
`c = t` after each step. No need to model absolute positions.

## Input

`input.txt` is a single line of color letters (951 bytes here, letters
`r o y b v`; `g` happens not to occur but is valid) with a trailing newline.
Parse with `parse(input: &str) -> Result<Vec<Color>, String>`: trim surrounding
whitespace, then map every remaining char through `color_index(ch: char) ->
Option<u8>`; any other char (including interior whitespace) is an error naming
the char and its offset. `Color` is just `u8` in 0..=5 (a type alias).

## Data structures

- `Vec<u8>` of color indices (the program).
- A `u8` current index and a `u64` running total. Nothing else.

## Algorithm

1. `parse` the text into color indices — O(n).
2. `step_distance(from: u8, to: u8) -> u64` = `((to + 6 - from - 1) % 6) + 1`
   (computed as `(to + 5 - from) % 6 + 1` to stay unsigned).
3. `total_distance(program: &[u8]) -> u64`: fold from `cur = 0`, adding
   `step_distance(cur, t)` and setting `cur = t`.
4. `solve(input: &str) -> Result<u64, String>` = parse + total_distance.
5. The binary reads `input.txt` from the working directory, calls `solve`, and
   prints only the number.

Cost: O(n) time, O(n) memory for n = 951 — instantaneous. Max total is 6·n,
far within `u64`.

## Edge cases

- Same color as current (e.g. first `r`, or repeated `vv`) → distance 6, not 0.
- Trailing newline / surrounding whitespace (incl. `\r\n`) → trimmed.
- Empty program → total 0.
- `g` absent from the real input but must still map to index 3.
- Unknown characters → `Err`, the binary exits non-zero with a message on
  stderr (never printed to stdout).
- Uppercase is not mentioned; treat as invalid (strict).

## Tests

All in the `common` crate (no example uses a different parameter from the real
puzzle; the start is always red, so there is no extra parameter to thread).

Puzzle examples first, via `solve`:

1. [puzzle example removed] → `16`
2. [puzzle example removed] → `11`
3. [puzzle example removed] → `30`
4. [puzzle example removed] → `35`

Then supporting tests:

5. `step_distance(0, 1)` (red → orange) = `1`; `step_distance(0, 0)` (red → red)
   = `6`; per-step distances of `obbvb` are `1, 3, 6, 1, 5`.
6. `color_index` maps `r o y g b v` to `0..=5` and rejects `x`.
7. `solve("obbvb\n")` → `16` (trailing newline trimmed); `solve("")` → `0`.
8. `solve("roxgbv")` is `Err`.

## Part 2

The order of the program no longer matters, only its multiset of colors:
the program is rearranged greedily so that each move is as long as possible.

- **Input**: unchanged — `parse` gives `Vec<Color>`.
- **Data structures**: a `[u32; 6]` count of each color (built in O(n)), the
  current color `cur: u8` (starts at red, 0), the `u64` running total and,
  for the rearranged order, an output `Vec<Color>`.
- **Key fact**: from color `c`, `step_distance(c, t)` takes the six distinct
  values 6, 5, 4, 3, 2, 1 for `t = c, c−1, c−2, c−3, c−4, c−5` (mod 6). So the
  preference order from `c` is `(c + 6 − k) % 6` for `k = 0..6` — same color
  first, then backwards around the cycle. Distances are distinct, so there are
  never ties and the greedy choice is unique.
- **Algorithm**: `rearrange(program: &[Color]) -> Vec<Color>`: count colors;
  repeat n times: scan the preference list from `cur`, take the first color
  `t` with `count[t] > 0`, decrement it, push `t`, set `cur = t`. The total is
  then `total_distance(&rearranged)` (reusing part 1), wrapped as
  `solve_part2(input: &str) -> Result<u64, String>`. Cost: O(6n) ≈ 5.7k steps
  for n = 951 — instant. Max total 6n, fits in `u64`.
- **Binary**: now prints `solve_part2` instead of `solve`; part 1 functions and
  tests stay.
- **Edge cases**: empty program → 0 / empty rearrangement; colors missing from
  the program (`g` and others) are simply skipped by the count check; the
  start is red even if no `r` is in the program; whitespace trimmed as in
  part 1; invalid chars still `Err`.
- **Tests** (in `common`, puzzle examples first, via `solve_part2`; no example
  uses a different parameter):
  1. `rybryb` → `32`
  2. [puzzle example removed] → `33`
  3. [puzzle example removed] → `55`
  4. [puzzle example removed] → [puzzle example removed]
  5. `rearrange` of `rybryb` is `rrbbyy`, and of [puzzle example removed] is [puzzle example removed] (the
     orders the puzzle shows).
  6. `rearrange` keeps the multiset (sorted output equals sorted input) on
     [puzzle example removed].
  7. `solve_part2("")` → `0`; `solve_part2("rybryb\n")` → `32`;
     `solve_part2("rxb")` is `Err`.

## Self-test

- Workspace: `/work` with crates `common` (library + all tests) and `day02`
  (the only binary). `input.txt` was copied from `/puzzle/input.txt` into `/work`.
  Pinned toolchain 1.100.0, offline; no external crates turned out to be needed.
- `cargo test`: 8 passed, 0 failed (the 4 puzzle examples, step distances,
  color mapping, whitespace/empty, invalid char).
- `cargo run --release` in `/work`: prints `[answer]` followed by a newline, nothing
  else on stdout, exit 0. Wall time ≈ 0.03 s (release build already compiled,
  ≈ 0.2 s to build).
- Cross-check: an independent awk one-liner using the same formula on
  `input.txt` also gives `[answer]`.
- Departures from the plan:
  - Red/green: test 1 ([puzzle example removed] → 16) failed against `todo!()` stubs, and making
    it pass required the whole (general) implementation, so tests 2–8 passed on
    their first run. To show they can fail, I briefly planted a bug (same-color
    step costs 0, not 6): 5 of the 8 tests failed, then I reverted it.
  - Otherwise built exactly as planned. `clippy` and `python3` aren't installed,
    so there was no lint pass.

### Part 2 self-test

- `input.txt` was missing from `/work` despite the part 1 note above, so it was
  copied again from `/puzzle/input.txt` (color counts: r 244, o 153, y 176,
  g 0, b 243, v 134).
- Red: the 7 part 2 tests were added against `todo!()` stubs for `rearrange`
  and `solve_part2`; `cargo test` → 8 passed, 7 failed.
- Green: after implementing `rearrange` + `solve_part2`, `cargo test` → 15
  passed, 0 failed (part 1's 8 plus part 2's 7).
- `cargo run --release` in `/work` (binary now calls `solve_part2`): prints
  `[answer]` followed by a newline, nothing on stderr, exit 0. Wall time ≈ 0.02 s
  (release build ≈ 0.2 s).
- Cross-check: an independent awk greedy simulation on `input.txt` also gives
  `[answer]` (the upper bound is 6 · 951 = 5706).
- Departures from the plan: none in the design. As in part 1, a single
  implementation made all the new tests pass at once, since every test runs
  through `rearrange`.
