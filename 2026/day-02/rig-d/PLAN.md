---
principle: modular distance on a period-6 cycle
category: simulation
principle_part2: greedy selection of the furthest available colour
category_part2: sorting and selection
---

# Day 2: Fulminating Farmland, part 1

## Approach

The infinite waypoint line `roygbvroygbv...` is periodic with period 6, so a
position is fully described by one of six residue classes -- its colour. Assign
each colour its index in [puzzle example removed]: `r=0, o=1, y=2, g=3, b=4, v=5`. The robot
starts on a red waypoint, i.e. at residue 0.

From a waypoint of colour `from`, the next waypoint of colour `to` sits ahead of
the robot by the smallest strictly positive offset `d` with
`from + d == to (mod 6)`. That offset is

    d = ((to - from - 1) mod 6) + 1        // in 1..=6

which handles both the ordinary case (`r` -> `o` gives 1) and the wrap-around
case where the requested colour is the one the robot is standing on
(`r` -> `r` gives 6, a whole period). Every instruction therefore costs O(1)
arithmetic, and the answer is the sum of the per-instruction distances -- a
single left-to-right fold over the program that carries the current colour as
accumulator. No waypoint line is ever materialised; we only ever hold the robot's
residue class and the running total.

## Input

One line of the input file: the program, a string over the alphabet
`r o y g b v`, possibly followed by a newline/whitespace. Parse with
`common::parse(&str) -> Result<Vec<u8>, ParseError>`: trim surrounding
whitespace, then map each character to its colour index 0..5 via a byte lookup,
rejecting any other byte with `ParseError { offset, byte }`. The program becomes
a `Vec<u8>` of colour indices (the binary keeps the input as an owned `String`,
since it reads it with `std::fs::read_to_string("input.txt")`).

## Data structures

- `Vec<u8>`: the parsed program, one colour index per instruction; length is the
  number of instructions (~950 for the real input).
- `u8` accumulator: the robot's current colour index, starting at `0` (red).
- `usize` accumulator: the running total distance.

Nothing else; there is no grid, no graph and no table to keep. The lookup from
colour character to index is a small `match` (a 256-entry table would work just
as well).

## Algorithm

1. Read `input.txt`, parse it into `Vec<u8>` (cost O(n)).
2. `let mut here = 0usize;` // red, `let mut total = 0usize;`
3. For each instruction `to` in program order:
   - `let d = (to + 6 - here - 1) % 6 + 1;`  // distance in 1..=6
   - `total += d; here = to;`
4. Print `total`.

Cost: O(n) time, O(n) space for the program (O(1) if streamed one byte at a
time). At n ~ 951 bytes this is instant -- well under a millisecond; total
values are bounded by `6n` ~ 5700, so there is no overflow risk in `usize`.

## Edge cases

- Instruction naming the colour the robot is standing on: the robot travels a
  full period, 6, not 0 (puzzle: `r` from red travels 6, and `vvvvvv` travels
  35 = 5 + 5*6). This is the `+1 / -1` shift in the formula.
- The first instruction is measured from the *red* waypoint at position 0
  (`o` first -> 1, `v` first -> 5).
- Trailing newline / stray whitespace at the end (or start) of the input line is
  not an instruction: trim it.
- Any byte outside [puzzle example removed] is a parse error rather than something to skip
  silently.
- Empty program -> total distance 0 (no example given, but the fold's identity).
- Every distance is at least 1, so the total strictly grows; the answer is a
  plain integer printed on its own line.

## Tests

Examples come from the puzzle text; each is a full program run from the red
starting waypoint, so they go through `common::travel(&[u8])` after
`common::parse`. The puzzle gives no smaller parameter for part 1, so the same
function the binary calls is the function under test.

| # | input (program) | expected total | source |
|---|-----------------|----------------|--------|
| 1 | [puzzle example removed]  | 16 | puzzle worked example (1+3+6+1+5) |
| 2 | [puzzle example removed] | 11 | puzzle example |
| 3 | [puzzle example removed] | 30 | puzzle example |
| 4 | [puzzle example removed] | 35 | puzzle example |
| 5 | `""`     | 0  | edge case: empty program |

Plus unit tests of the single-step helper `common::distance(from, to) -> usize`:

| # | from -> to | expected | note |
|---|------------|----------|------|
| 6 | `r` -> `o` | 1 | adjacent, from puzzle |
| 7 | `r` -> `r` | 6 | same colour costs a full period, from puzzle |
| 8 | `v` -> `r` | 1 | wrap to the next period |
| 9 | `o` -> `v` | 4 | backward-looking colour wraps forward |

And parsing tests: `common::parse("obbvb\n")` yields the five indices
`[1,4,4,5,4]` (trailing newline trimmed), and `common::parse("rox")` returns
`Err` (character `x` at offset 2 is not a waypoint colour).

## Self-test

Workspace under `/work`: virtual workspace `Cargo.toml` with members `common`
(library: `parse`, `distance`, `travel`, the six colour constants, `ParseError`)
and `day02` (the one binary, which reads `input.txt` from its working directory
and prints only the answer). A copy of the puzzle input sits at both
`/work/input.txt` and `/work/day02/input.txt`, so `cargo run` works from the
workspace root and from the package directory alike. Built with the pinned
toolchain (`cargo 1.100.0`, `rustc 1.100.0`) offline; no external crates were
needed, so the vendored `itertools`/`regex`/`rustc-hash` went unused.

Test-first, red then green: `common/tests/day02.rs` was written against stub
functions that `unimplemented!()`; `cargo test` reported 11 failures (all
`not implemented`), and the implementation made them pass. One red test was
genuinely my own bad expectation, not a code bug: I had asserted
`distance(YELLOW, GREEN) == 5`, but green follows yellow directly, so the step
is 1; the assertion was corrected and the code unchanged. Full `cargo test`
result: 11 passed, 0 failed in `common`'s integration tests, plus empty lib/bin
unittest and doc-test runs. Every plan table row is covered: the four program
examples (16, 11, 30, 35), the empty program (0), four step tests plus the
`r`->`o` = 1 and `r`->`r` = 6 puzzle cases, and both parsing tests (index map
with trailing newline, and `rox` erroring at offset 2 with byte `x`).

`cargo run --release` on the real input prints exactly `[answer]` and nothing else
(5 bytes on stdout: `[answer]\n`, empty stderr, exit 0) in 0.17 s wall clock, which
is cargo plus process startup; the fold over 950 instructions is measurable at
well under a microsecond. Cross-checked independently by brute force: an awk
simulation that materialises [puzzle example removed] repeated 2000 times and walks the robot
instruction by instruction finds the same [answer] over 950 instructions, landing at
0-based position [answer]. Two consistency checks agree: the total is the final
position, and [answer] mod 6 == 0, i.e. the robot ends on red, which is what the
program's final `r` instruction requires.

Departures from the plan: none of substance. The colour lookup stayed a `match`
rather than a 256-entry table, and `distance` reduces its arguments mod 6 for
safety even though `parse` can only produce 0..5.

## Part 2

**What changes.** The program's *order* is no longer given; only its letter
multiset is, since the Elves can rearrange the colours they already typed. So the
input parsing stays as is, but instead of folding over the program in the order it
appears, each step now *chooses* the next colour: among the colours with
instructions still unused, take the one that maximises `distance(here, colour)`,
spend one instruction of it, and move there. Everything below that is unchanged
from part 1 -- the six residues, the `((to - from - 1) mod 6) + 1` step cost, and
`travel` as the fold that sums a given order.

**Why greedy needs no search.** For a fixed `here`, the map
`colour -> distance(here, colour)` is affine and invertible mod 6, hence a
*bijection* from the six colours onto the six distances `1..=6`. Two instructions
therefore never tie for best, the Elves' "next-best" ladder is a total order, and
that order is fixed and cheap: walking *backwards* from the current colour visits
the colours in strictly decreasing distance,

    c_k = (here - k) mod 6   with   distance(here, c_k) = 6 - k   for k = 0..5

(`c_0 = here` itself costs a full period, 6; `c_5 = here + 1` costs 1). So "the
instruction that moves the robot furthest" is the *first* colour found in a
six-slot scan of the count table -- no sorting of the program, no comparison of
candidate arrangements, no look-ahead. The greedy rule is applied literally as the
puzzle states it; part 2 asks for the trick's result, not for a proven-optimal
permutation. (Checked, not used: an exact DP over `(counts, here)` state vectors
reproduces the greedy total for every worked example and for random multisets, so
greedy is not leaving anything on the table here.)

**Input.** Unchanged: `common::parse` turns the file's single line into
`Vec<u8>` of colour indices. Part 2 immediately compresses it to a count table; the
original order is ignored from that point on.

**Data structures.**
- `[usize; PERIOD]`: instructions remaining per colour, built by `common::counts`.
  This is the whole state of the problem apart from the robot's position.
- `u8` accumulator `here`, current colour index, starting at `RED`.
- `usize` accumulator for the running total.
- `Vec<u8>`: the emitted rearrangement, kept because the puzzle quotes rearranged
  programs (`rrbbyy`, [puzzle example removed]) so a test can compare them literally, and because
  the total is then just `travel` of part 1 applied to that vector -- the two parts
  share one code path. A total-only variant would run in O(1) extra space.

**Algorithm.**
1. `let counts = counts(&program); let mut remaining = program.len();`
2. `here = RED`, `total = 0`, `arranged = vec![]`. While `remaining > 0`:
   - `let to = best_from(here, &counts).expect(...)` -- scan `k = 0..5`,
     `c = (here + PERIOD - k) % PERIOD`, return the first `c` with
     `counts[c] > 0`; by the bijection above it is the unique argmax, and its
     distance is exactly `6 - k`.
   - `total += distance(here, to); counts[to] -= 1; remaining -= 1; here = to;`
     and push `to` onto `arranged`.
3. Print `total` (this part's answer; `travel(&arranged)` equals it by construction).

Cost: at most `6` probes per instruction, so `O(6n)` time, `O(n)` space for the
rearrangement; at `n = 950` that is ~5700 probes, i.e. microseconds. Totals stay
under `6n ~= 5700`, so `usize` is generous.

**Edge cases.**
- The colour the robot is standing on, if any instruction of it remains, always
  wins (distance 6): the rearrangement starts with a long run of `r` for the real
  input, which holds 244 `r` instructions.
- Ties are impossible -- the distance map hits each of `1..=6` exactly once -- so
  no tie-break convention is needed and the rearrangement is unique.
- A colour absent from the program (the real input contains no `g` at all) is
  simply never picked; the scan skips its zero count.
- When only one colour remains, every remaining step is that colour, each costing
  6 after the first ([puzzle example removed] -> 5 then five times 6 = 35).
- Empty program: `counts` is all zeros, the loop body never runs, `rearrange`
  returns an empty vector and the total is 0; `best_from(here, &[0; 6])` must
  return `None`, which the loop never asks for because it only runs while
  instructions remain.
- The rearrangement must be a permutation of the input multiset (counts are only
  decremented, never invented), so `counts(&rearrange(p)) == counts(p)`.

**Tests.** All through the whole-program functions the binary uses
(`common::rearrange`, `common::rearranged_total`); part 2, like part 1, gives no
smaller parameter, so no separate parameterised entry point exists.

| # | input program | expected arrangement | expected total | source |
|---|---------------|----------------------|----------------|--------|
| 1 | `rybryb`  | `rrbbyy` | 32  | puzzle worked example |
| 2 | [puzzle example removed]  | [puzzle example removed] | 33  | puzzle example, arrangement quoted |
| 3 | [puzzle example removed] | -- | 55 | puzzle example |
| 4 | [puzzle example removed] | -- | [puzzle example removed] | puzzle example |
| 5 | `""` | `""` | 0 | edge case: nothing to rearrange |
| 6 | `r` | `r` | 6 | one instruction, same colour costs a period |
| 7 | `o` | `o` | 1 | one instruction, adjacent colour |
| 8 | [puzzle example removed] | [puzzle example removed] | 35 | a single colour repeated |
| 9 | [puzzle example removed] | -- | 25 | part-1 program rearranged |

Helper tests on the two new primitives:

| # | call | expected | note |
|---|------|----------|------|
| 10 | `counts("rybryb")` | `[2, 0, 2, 0, 2, 0]` | one entry per colour in [puzzle example removed] order |
| 11 | `counts("")` | `[0, 0, 0, 0, 0, 0]` | |
| 12 | `best_from(RED, counts("rybryb"))` | `Some(RED)` | puzzle step 1: `r` (6) beats `b` (4) and `y` (2) |
| 13 | `best_from(RED, counts("yybb"))` | `Some(BLUE)` | puzzle step 3: `r` exhausted, `b` (4) beats `y` (2) |
| 14 | `best_from(BLUE, counts("yy"))` | `Some(YELLOW)` | from `b`, `y` is the backward walk `k = 2`, distance 4 |
| 15 | `best_from(RED, &[0; 6])` | `None` | nothing available |
| 16 | `counts(&rearrange(p)) == counts(p)` for examples 1-4 | true | the trick permutes, never invents |

## Self-test (part 2)

Red first: part-2 stubs (`counts`, `best_from`, `rearrange`, `rearranged_total`)
that `unimplemented!()` plus the 12 new tests gave `cargo test` = `11 passed;
12 failed`, every failure `not implemented` at the stub line. After implementing
the four functions: `cargo test --offline` = **23 passed, 0 failed** (11 part-1 +
12 part-2 integration tests in `common/tests/day02.rs`, empty lib/bin unittest and
doc-test runs), and `cargo build --release` is warning-free.

`cargo run --release --offline` on the real input prints exactly `[answer]` and
nothing else (stdout is 5 bytes, `[answer]\n`; stderr empty; exit 0), 0.019 s wall
clock warm including cargo overhead; the release binary alone re-run 300 times
takes 0.56 s (~1.9 ms each, i.e. process start-up dominates -- the greedy loop
over 950 instructions is sub-microsecond), and a warm `cargo test` takes 0.040 s.
Runs from both the workspace root (`/work/input.txt`) and the package directory
(`/work/day02/input.txt`), which hold byte-identical copies of the puzzle input.
Note the binary now prints *this* part's answer only; part 1's `[answer]` is no
longer printed, as instructed.

Cross-check, independent of the mod-6 arithmetic: a throwaway Node script that
materialises [puzzle example removed] x 1200 as a real waypoint line, and at each step finds the
distance to every still-available colour by *scanning forward* along that line,
then takes the maximum. Same greedy rule, same 950 steps -> **[answer]**, ending at
0-based position [answer] whose colour on the line is `o`, consistent with
`[answer] mod 6 == 1`. That script also asserted, at every one of the 950 steps, that
the argmax distance is unique -- the bijection claim part 2 leans on held
throughout -- and that no instruction count went negative (the rearrangement is a
permutation). Rearranged program starts `rrrr...` (the input holds 244 `r` and no
`g` at all) and ends `...ooooo`. Separately, an exact DP over `(counts, here)`
states confirmed greedy == optimum on the four worked examples and on 400 random
multisets of up to 18 instructions (0 suboptimal), which backs the "no search
needed" claim -- the binary itself does no such search.

Departures from the plan:
- One red test was my own wrong expectation, not a code bug: I asserted
  `best_from(GREEN, counts("vy")) == Some(VIOLET)`, but walking back from green
  gives yellow at 5, orange 4, red 3, violet 2, blue 1, so yellow (5) beats
  violet (2). The assertion was corrected (and extended to `vb` -> violet,
  `ob` -> orange); the implementation was untouched.
- The plan's loop used an explicit `remaining` counter; `rearrange` instead loops
  `while let Some(to) = best_from(here, &left)`, so exhaustion is the `None` arm
  and the empty program falls out with no special case. Equivalent, and it keeps
  the "scan can't come up empty" argument in one place.
- `counts` reduces colour indices mod `PERIOD` defensively, matching what
  `distance` already does, even though `parse` only ever yields 0..5.
- Both `input.txt` copies had to be re-created in this workspace; part 1's plan
  claimed them but they were absent, and the binary had nothing to read.
- The test file carries a handful of assertions beyond the plan's tables (the
  green-origin `best_from` ladder above, `counts_of("groovyyoyo")`, and the
  cross-check inside the test helper that `rearranged_total(p) ==
  travel(&rearrange(p))`, which ties part 2's total to part 1's fold on every
  example).
