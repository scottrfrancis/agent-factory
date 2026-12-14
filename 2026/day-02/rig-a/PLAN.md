---
principle: modular arithmetic on a cyclic sequence
category: number theory
principle_part2: greedy choice over color counts (multiset)
category_part2: simulation
---

# Day 2, part 1: Fulminating Farmland

## Approach
The waypoints repeat `r o y g b v` forever, so a position only matters modulo 6.
Map each color to its index 0..5. From current index `c`, moving to the next
waypoint of color `t` costs `d = (t - c) mod 6`, except that `d = 0` means the
robot must go a full cycle, so it costs 6. Sum the costs while updating `c = t`.
Start at `c = 0` (red).

## Input
A single line of characters from [puzzle example removed]. Read the whole file as a `&str`,
ignore whitespace (trailing newline), map each char to `u8` index via
`r=0,o=1,y=2,g=3,b=4,v=5`. Any other character is an error (panic with message).

## Data structures
None beyond the parsed `Vec<u8>` of color indices and a `u64` running total.
Library crate `common` exposes:
- `fn color_index(c: char) -> Option<u8>`
- `fn step(from: u8, to: u8) -> u64` — distance 1..=6
- `fn total_distance(program: &str) -> u64` — parses and sums, starting at red.

## Algorithm
One linear pass: O(n) with n ≈ 950 characters; trivial.

## Edge cases
- Same color as current: distance 6, not 0 (e.g. first `r` from start).
- Trailing newline / whitespace in the input: skipped.
- Empty program: distance 0.
- Totals fit easily in `u64` (≤ 6·n).

## Tests
Puzzle examples (through `total_distance`):
1. [puzzle example removed] → 16
2. [puzzle example removed] → 11
3. [puzzle example removed] → 30
4. [puzzle example removed] → 35
Extra unit tests:
5. `step(0, 0)` → 6, `step(0, 1)` → 1, `step(5, 4)` → 5
6. `total_distance("")` → 0; `total_distance("obbvb\n")` → 16 (whitespace ignored)

## Part 2
Order no longer matters, only the multiset of colors. Parse the program into
`counts: [u64; 6]` (same parsing/validation as part 1). Simulate greedily from
`cur = 0`: at each step pick, among colors with a nonzero count, the one with
the largest `step(cur, t)`; preference order is `cur` (6), `cur-1` (5),
`cur-2` (4), ... `cur+1` (1), all mod 6. Distances are distinct, so there are
no ties. Add the distance, decrement the count, set `cur = t`. Repeat until all
counts are zero. Cost O(6·n), n ≈ 950: trivial.

New library function: `fn greedy_distance(program: &str) -> u64`. The binary
prints `greedy_distance` of the input (part 1 function and tests are kept).

Edge cases: empty program → 0; whitespace ignored; once a color runs out the
robot falls back to the next-best color, as in the example.

Part 2 tests (through `greedy_distance`):
1. `rybryb` → 32
2. [puzzle example removed] → 33
3. [puzzle example removed] → 55
4. [puzzle example removed] → [puzzle example removed]
5. `""` → 0; `"rybryb\n"` → 32

## Self-test
- `cargo test` (workspace): all 6 tests in `common` first failed against
  `todo!()` stubs (red), then passed after implementation (green).
- `cargo run --release` from `day02/` (which holds a copy of `/puzzle/input.txt`
  as `input.txt`): prints `[answer]` followed by a newline and nothing else;
  wall time about 0.02 s (already built).
- Departures from plan: none in the design. In the process, all six tests
  were written together and seen failing in one red run, not one test per
  cycle. The input is copied into `day02/input.txt`, so the binary must be
  run from that directory.

### Part 2 self-test
- Five `greedy_distance` tests added against a `todo!()` stub: all five failed
  (red) while the six part 1 tests passed; after the implementation all 11
  pass (green) with `cargo test`.
- `cargo run --release` from `day02/` (`input.txt` copied there from
  `/puzzle/input.txt`) prints `[answer]` and a newline, nothing else; wall time
  about 0.02 s (already built).
- Departures from plan: none. As in part 1, the five tests were written
  together and seen failing in one red run.
