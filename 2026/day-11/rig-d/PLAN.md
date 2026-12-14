---
principle: single-pass interpretation of a guarded single-register machine
category: simulation
principle_part2: piecewise-affine symbolic execution of the whole program
category_part2: constraint solving
---

# PLAN — Advent of Code [puzzle example removed], Day 11 ("Sprawling Warehouse")

## Approach

The logistics software is a straight-line program over one integer register with
two instructions and optional guards. Part 1 is a direct simulation: parse the
instruction list, start the accumulator at the given item number, execute every
line once from top to bottom, report the final accumulator.

The instruction set is small enough to see what the program *is*, which is what
part 2 needs. Each line is a function on the accumulator that is either the
identity (guard fails) or one of two affine maps, `a -> a + X` and `a -> X - a`,
chosen by a guard that tests the accumulator value *before* the line runs. Both
maps have slope `+1` or `-1`, and a guard `acc < Y` / `acc > Y` is — written in
terms of the value the line started with, which is itself `s*x + c` — a threshold
test on `s*x + c`, i.e. a half-line in the input domain. So the whole program is
a piecewise-affine function `F(x) = s*x + c` with `s` in `{+1, -1}`, over a
partition of the integer line into intervals. Part 2 builds that partition
symbolically and then inverts `F` piece by piece to collect every input whose
output is the target.

## Puzzle rules (contract, taken from puzzle.md)

State: one register `acc`, an integer. Instructions:

- `acc = acc + X` -> `acc := acc + X`
- [puzzle example removed] -> `acc := X - acc`

Optional guard appended to any instruction, evaluated **before** the instruction
runs, against the accumulator's current value:

- [puzzle example removed] -> execute only when `acc < Y`
- [puzzle example removed] -> execute only when `acc > Y`

A failing guard makes the instruction a no-op; execution continues with the next
line. No branching, no looping, no other state: strictly one pass, top to bottom.
`X` and `Y` may be negative.

Part 1 asks for `F(item_number)`. Part 2 reveals the program actually maps a
location ID to the item number stored there, so it asks for the number of
location IDs `l` (any integer, negatives included) with `F(l) = target`.

## Input

One instruction per non-blank line, nothing else: one of the two instruction
bodies with an optional guard (` if acc ` followed by `< Y` or `> Y`) appended.
The parser accepts exactly the six shapes

`acc = acc + X`, `acc = acc + X if acc < Y`, `acc = acc + X if acc > Y`,
[puzzle example removed], `acc = X - acc if acc < Y`, `acc = X - acc if acc > Y`

and rejects anything else. It produces `Vec<Instr>` where

```
Instr { op: Op, cond: Option<Cond> }
Op   = Add(i128) | SubtractFrom(i128)      // a + X   | X - a
Cond = Lt(i128)  | Gt(i128)                // acc < Y | acc > Y
```

Constants are read as `i128` (the real input's literals reach ~1.4e14 and
compositions reach ~1e16, far inside `i128`) with no inner whitespace allowed.
Parsing is hand-rolled: split off the guard at the first ` if acc ` separator,
then match the body against the two instruction prefixes. A second guard
separator therefore makes the line unparseable instead of being silently
accepted. The real input is 170 non-blank lines, all instances of the six
shapes, and its blank-line-free layout means line numbers equal instruction
indices.

## Data structures

- `Vec<Instr>` — the parsed program, indexed by line.
- Part 1 keeps no state beyond a single `i128` accumulator.
- Part 2: `Vec<Piece>`, the current partition of the input domain, in increasing
  order, non-overlapping and covering all of the integers:

  ```
  Piece { lo: Option<i128>, hi: Option<i128>, slope: Slope, off: i128 }
  // inclusive bounds; None lo = -inf, None hi = +inf
  // on this interval the whole program so far computes F(x) = slope*x + off
  Slope = Pos | Neg                          // +1 | -1
  ```

  `Option` bounds rather than sentinel extremes keep the two unbounded outer
  intervals honest and make accidental arithmetic on "infinity" impossible.
  Adjacent pieces with the same `(slope, off)` are merged after each instruction
  so the list stays small.
- Arithmetic uses `checked_add`/`checked_sub` throughout; an overflow panics
  naming the offending instruction instead of wrapping silently.

## Algorithm

Part 1, `run(program, start) -> i128`: one pass over the instructions; per line
test the guard against the current accumulator, apply the op if it holds,
otherwise skip the line. Cost `O(n)` time, `O(1)` extra space (`n = 170` here).

Part 2, `locations(program, target) -> Vec<i128>`: symbolic forward evaluation.

1. Start with one piece, `(-inf, +inf)` with `slope = +1`, `off = 0`: the
   identity map on the location ID.
2. For each instruction walk the piece list. On a piece the map built so far is
   `f(x) = s*x + c`. The guard's truth set is `{x : s*x + c < Y}` or
   `{x : s*x + c > Y}`; because `s = +/-1` this is exactly a half-line `x <= t`
   or `x >= t` for the integer threshold `t` obtained by rearranging (strict
   inequality, so the boundary itself belongs to the false side):

   | guard  | `s = +1`        | `s = -1`        |
   |--------|-----------------|-----------------|
   | `< Y`  | `x <= Y - c - 1`| `x >= c - Y + 1`|
   | `> Y`  | `x >= Y - c + 1`| `x <= c - Y - 1`|

   Intersect that half-line with the piece: it covers the piece (op applies to
   all of it), covers none of it (identity), or cuts it into a truth side and a
   false side, emitted left to right. An unguarded instruction always takes the
   "covers everything" path, so it never splits anything.
3. Apply the op to the truth side: `Add(X)` leaves `slope` and adds `X` to `off`;
   `SubtractFrom(X)` flips `slope` and replaces `off` with `X - off`. The false
   side keeps its `(slope, off)` unchanged. Merge neighbours whose
   `(slope, off)` pairs agree.
4. After the last instruction solve `s*x + c = target` on each piece:
   `x = target - c` for `s = +1`, `x = c - target` for `s = -1`. Because
   `s != 0` each piece yields at most one integer candidate, and because the
   pieces partition the integer line the candidates from different pieces are
   automatically distinct, so the answer is the number of pieces whose candidate
   lies inside their own interval. The parts also return the collected values
   sorted.

Cost: `O(p)` per instruction where `p` is the current piece count, `O(n*p)` total
plus an `O(p)` final scan and an `O(p log p)` sort. Each instruction can at worst
double the piece count, so the worst case is exponential, but for real programs
most thresholds fall outside a piece (no split) and identical neighbours merge;
the measured peak for the real input (recorded in the Self-test section) is a few
hundred pieces, so the run takes milliseconds and needs no extra pruning.

## Edge cases

- A guard whose threshold lies outside a piece: that piece is not split and
  either takes the op or keeps its map; no empty interval is ever emitted.
- The outer intervals stay unbounded forever (`None` bounds), so arbitrarily
  negative and arbitrarily large location IDs are considered — part 2 explicitly
  allows negative IDs.
- A piece's unique candidate may sit exactly on an interval boundary; boundary
  membership is inclusive on both sides, while a strict `acc < Y` guard excludes
  `acc == Y` (part 1's repeated guarded-increment fixture pins that).
- Empty program is valid: `F` is the identity, so part 1 returns the start value
  unchanged and part 2 reports exactly one location, the target itself.
- Because `slope` is always `+1` or `-1` and never `0`, no piece contributes more
  than one solution and the answer is always finite.
- Huge and negative literals on both sides of a guard must not overflow or
  truncate (`i128`, checked arithmetic).
- Blank lines are ignored; lines that are not one of the six shapes are errors
  carrying a 1-based line number.

## Tests

Listed with their inputs and expected values in `TESTS.md`: the puzzle's worked
fixtures for the two instructions and the two guard forms, the six parser shapes
plus a set of malformed lines, the puzzle's worked example program for part 1 and
for part 2 (its complete list of location IDs, not merely the count),
hand-computed one- and two-line programs for the inversion including a negative
and a huge-magnitude answer, a brute-force cross-check of `locations` against
`run` over a window of inputs for several small generated programs, the
round-trip property on the real input (every reported location really evaluates
to the target), a coverage check that no location in a wide window is missed, and
the real input's part 1 and part 2 values. Part 2 is exercised through
`locations(program, target)` and `location_count(program, target)`, which take
the target as a parameter; the binary uses the puzzle's target.

## Part 2

Nothing in the parser or in part 1's interpreter changes: the same `Vec<Instr>`
feeds both. Added is the symbolic-evaluation module of the Algorithm section —
`Piece`, `Slope`, `forward_pieces`, `locations`, `location_count` — plus the two
extra front-matter fields, and the binary switches from printing
`run(program, item)` to printing `location_count(program, target)` for the same
hard-copy item number, which part 2 reads as the map's *output* instead of its
input. Part 1's evaluator is kept and used by the tests as the independent
verifier of the inversion: every reported location must really evaluate to the
target when the program is run on it, and every location in a scanned window
that evaluates to the target must be reported. That pair of checks catches sign
errors, off-by-one threshold errors and misread guards, which are the ways this
design fails silently.

Layout change recorded for honesty: the workspace was restructured into a cargo
workspace with a `common` crate (input reading plus the print-the-answer-only CLI
wrapper shared by the days) and the single binary in a `day11` crate, as the
recipe requires; part 1's library and integration tests moved into `day11`
unchanged apart from the shared-crate dependency.

## Self-test

See `SELFTEST.md` for the exact commands and what each printed. Summary:
`cargo test --workspace` runs the whole suite green and `cargo run --release` on
the puzzle input prints a single line, the number of location IDs producing the
hard-copy item number. The part 2 answer is deliberately not written in this
file. Deviations from the plan: none in the algorithm; the measured peak piece
count for the real input (asserted by a test to stay well clear of the
exponential worst case) meant no pruning heuristic was needed, and
`cargo clippy` remains unavailable offline, substituted by a
`-D warnings` build (see below).

## Outcome / deviations from part 1 (recorded after implementation)

- Empty source (`""`, or only blank lines) is a *valid* empty program
  (`Ok(vec![])`); unparseable non-blank lines are errors carrying 1-based line
  numbers.
- `cargo clippy` cannot run here: the `clippy` component is not installed for
  toolchain 1.[puzzle example removed].0 and `rustup component add clippy` fails (no network).
  Substituted with `RUSTFLAGS="-D warnings" cargo build --all-targets`. So
  "clippy clean" is NOT verified — it is unavailable offline.
- Part 1 was verified two ways: a manual top-to-bottom trace of the puzzle's
  worked example (guard evaluated against the pre-instruction accumulator; one
  re-read was needed because a strict `<` guard on a value equal to the
  threshold does not fire), and an independent one-pass reimplementation of the
  same rules written from the plan rather than from the Rust code, which
  reproduced the same final accumulator on the real input. That value is the
  part 1 answer and lives only in the tests.

## Non-goals

No stdin streaming, no trait/generic abstraction over instruction sets, no
error-swallowing `unwrap_or`, no BigInt crate (checked `i128` arithmetic does not
overflow here), no search over unbounded location IDs (the inversion enumerates
the domain exactly, which is why brute force over any window is only a check and
never the method).
