---
principle: modular arithmetic on a cyclic color sequence
category: other
principle_part2: greedy choice in a cyclic state system
category_part2: simulation
---

# Approach

Represent the repeating colors [puzzle example removed] by indices `0` through `5`, with the robot initially at red (`0`). For each instruction, the distance to the next waypoint of the requested color is the smallest positive integer equivalent to the difference between the target and current indices modulo `6`. Thus a same-color instruction costs `6`, not `0`. Process instructions in order, add each cost to a running total, and update the current index to the target index.

# Input

The binary reads all of `input.txt` as a `String`, removes surrounding ASCII whitespace (including the trailing newline), and passes the remaining program as a `&str` to `common::travel_distance`. The puzzle guarantees that every remaining byte is one of `r`, `o`, `y`, `g`, `b`, and `v`. The function maps each byte to a `u8` waypoint index.

# Data structures

- The input `String` owns the program text.
- A `u64` accumulates the total distance and is large enough for any realistic puzzle input (each instruction adds at most `6`).
- `u8` values hold the current and target waypoint indices.
- No intermediate waypoint sequence or other growing collection is needed; the work is constant-space beyond the input.

# Algorithm

1. Set `current = 0` (red) and `total = 0`.
2. For each instruction, map its color to `target` in `0..=5`.
3. Compute `step = (target - current).rem_euclid(6)`, interpreting the difference as signed integers so the modular calculation handles both forward and wrapping travel.
4. Replace a computed `0` with `6`, because the robot must travel to the next occurrence of the requested color.
5. Add `step` to `total` and set `current = target`.
6. After all instructions, return `total`.

For a program of `n` instructions, this takes `O(n)` time and `O(1)` auxiliary space. The output is a single decimal integer followed by the binary's newline.

# Edge cases

- An empty program (or a whitespace-only input file) returns `0`.
- A first instruction of `r` costs `6`; any other first instruction uses its forward distance from red.
- Repeating the current color costs `6` for every instruction, as in `vvvvvv`.
- Requests that wrap from violet back toward red use the positive residue, never a negative distance.
- The final line ending is not an instruction. Other characters are outside the puzzle's guaranteed input contract.

# Tests

All examples call the parameterized library function `common::travel_distance(program: &str)`, and the binary calls the same function with the real program from `input.txt`.

- [puzzle example removed] returns `16`, covering the worked example and several wrapping moves.
- [puzzle example removed] returns `11`, covering one step to every other color and a full-cycle return to red.
- [puzzle example removed] returns `30`, covering repeated backward-looking requests that each wrap forward.
- [puzzle example removed] returns `35`, covering five units to reach violet initially and six units for every subsequent violet.
- An empty program returns `0`.

# Self-test

- `PATH=/usr/local/cargo/bin:$PATH cargo test --offline` passed all five integration tests in the `common` crate (0.18 seconds for the successful test build and run). There are no unit or documentation tests.
- `PATH=/usr/local/cargo/bin:$PATH cargo run --release --offline` read the 950-instruction `input.txt`, printed `[answer]`, and produced exactly one numeric output line. The timed run took 0.170 seconds including compilation.
- An independent Node.js calculation using the same cyclic successor rule also produced `[answer]` and matched the release output.
- The build used the installed Rust 1.100.0 toolchain offline and no external crates. There were no departures from the design; the workspace contains the shared `common` library and only the `day02` binary.

# Part 2

## Approach

Use the Elves' greedy rule directly: at every move, select the remaining color whose next waypoint is farthest ahead of the robot's current color. This avoids enumerating rearrangements. The cyclic distance rule from Part 1 still defines the cost of a selected color, but the program no longer supplies the move order; the remaining color counts and the current position determine it.

## Input

The binary continues to read `input.txt` as a `String`, trims surrounding ASCII whitespace, and passes the remaining program to a new parameterized library function, `common::rearranged_travel_distance(program: &str)`. The function maps each of the six permitted color bytes to its waypoint index and counts it. The original character order is irrelevant after counting. Invalid colors remain outside the guaranteed input contract.

## Data structures

- A `[usize; 6]` array holds the number of unused instructions for each color, indexed in [puzzle example removed] order.
- A `u64` accumulates the total distance.
- A `usize` tracks how many instructions remain, and a `u8` holds the current waypoint index.
- The scan over the six candidate colors uses scalar values only; no rearranged `String` or list of moves needs to be constructed.

## Algorithm

1. Count the occurrences of each color and set `current = 0` (red), `total = 0`, and `remaining` to the program length.
2. While `remaining > 0`, examine each color with a positive remaining count. Compute its positive forward distance as `(target - current).rem_euclid(6)`, replacing zero with `6`. Choose the candidate with the largest distance. The distances to the six distinct colors are distinct, so no tie-breaking rule is needed.
3. Add the selected distance to `total`, decrement that color's count and `remaining`, and set `current` to the selected color.
4. Return `total` after every instruction has been used exactly once.

For `n` instructions, counting is `O(n)` and at most `6n` candidate distances are considered, so the total time is `O(n)` and auxiliary space is `O(1)`. The binary now prints this function's result instead of the Part 1 result, while `common::travel_distance` and its tests remain unchanged.

## Edge cases

- An empty or whitespace-only program returns `0`.
- The initial red position does not imply that red is always chosen: it is used only if a red instruction remains.
- Exhausting the current color makes the greedy scan fall back to the best remaining color rather than reusing an instruction.
- Selecting the current color, when available, always costs `6`; selecting a color one place behind it costs `5`.
- Counts are decremented independently of position, ensuring each original instruction is used exactly once.
- The trailing newline in `input.txt` is not counted as an instruction.

## Tests

The examples call the parameterized function `common::rearranged_travel_distance(program: &str)`; the binary calls the same function with the full program from `input.txt`.

- `rybryb` returns `32`, covering the worked greedy rearrangement `rrbbyy`, including fallback after red is exhausted.
- [puzzle example removed] returns `33`, covering the worked rearrangement `rvvvbg` and a later five-unit fallback.
- [puzzle example removed] returns `55`, covering uneven counts and repeated greedy choices.
- [puzzle example removed] returns [puzzle example removed], covering a longer mixed program.
- An empty program returns `0`.

## Self-test

- The red build ran after adding the five Part 2 integration tests and failed with an unresolved import for `common::rearranged_travel_distance`, confirming that the tests preceded the implementation.
- `PATH=/usr/local/cargo/bin:$PATH cargo test --offline` then passed all ten integration tests: the five original Part 1 tests and five new Part 2 tests. The successful test rebuild and run took 0.14 seconds.
- `PATH=/usr/local/cargo/bin:$PATH cargo run --release --offline` read the 950-instruction input and printed `[answer]`. A subsequent timed warm run took 0.020 seconds; the redirected output contained exactly one line and five bytes (`[answer]` followed by one newline).
- An independent Node.js scan that visited candidates in decreasing distance order also produced `[answer]`.
- The build used the pinned installed toolchain offline, with no external crates. It follows the planned counts-and-greedy-scan design without departures.
