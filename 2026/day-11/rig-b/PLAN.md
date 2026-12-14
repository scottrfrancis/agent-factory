---
principle: straight-line program interpretation
category: simulation
principle_part2: interval-set preimage of a piecewise affine map
category_part2: data structures
---

# Day 11, part 1: plan

## Approach

The input is a short program for a machine with a single integer register.
Only two operations exist: add a constant to the register, or replace the
register with a constant minus the register. Either one can carry a guard
that compares the register with a constant, using less-than or greater-than.
The program has no jumps or loops, so it runs once, top to bottom. Parse each
line into a small instruction record, set the register to the fixed starting
value the puzzle gives, apply every instruction in order (skipping any whose
guard fails), and report the final register value. No cleverness is needed.
The only real risk is integer width: literals reach about 1.4 × 10^14, so
the register must be a 64-bit signed integer.

## Input

The input is plain text with one instruction per line (170 lines) and a
trailing newline. Skip blank lines. Every line matches exactly one of these
shapes, where `N`, `X` and `Y` are signed decimal integers (a negative value
has a leading `-`):

- `acc = acc + N`: add. A negative addend is written as `+ -N`, never as `- N`.
- [puzzle example removed]: reflect.
- either shape followed by ` if acc < Y` or ` if acc > Y`: a guard.

Parse it like this:

1. If the line contains ` if acc `, split it there. The text after the split
   is an operator character (`<` or `>`), a space, and the integer `Y`. That
   gives `Guard::Lt(Y)` or `Guard::Gt(Y)`. With no guard, use `None`.
2. Strip the `acc = ` prefix from the rest.
3. If what's left starts with `acc + `, parse the remainder as `N`. That gives
   `Op::Add(N)`.
4. Otherwise what's left ends with ` - acc`. Parse the part before it as `X`.
   That gives `Op::Sub(X)`, meaning X − acc.
5. A line that matches none of these is an error. Return it through `Result`
   and don't skip it silently.

Types:

- `enum Op { Add(i64), Sub(i64) }`
- `enum Guard { Lt(i64), Gt(i64) }`
- `struct Instr { op: Op, guard: Option<Guard> }`
- `fn parse(text: &str) -> Result<Vec<Instr>, ParseError>`

## Data structures

- `Vec<Instr>`: the program, in file order.
- A single `i64`: the accumulator.

Nothing else is needed. The run keeps no memory or history.

## Algorithm

1. `parse` the input into `Vec<Instr>`.
2. Call `run(program: &[Instr], start: i64) -> i64`:
   - Set `acc = start`.
   - For each instruction, test the guard against the current `acc`:
     `Lt(y)` means `acc < y`, `Gt(y)` means `acc > y`, and no guard always
     passes. Comparisons are strict.
   - If the guard passes, apply the operation: `Add(n)` sets `acc = acc + n`
     and `Sub(x)` sets `acc = x - acc`.
   - Return `acc`.
3. Part 1 is `run(&program, [puzzle example removed])`. The starting item number is fixed in the
   puzzle text. Keep it as a named constant, not as an input.

Cost: one pass over the program, O(L) time and O(L) memory with L = 170.
That is effectively instant.

Overflow: the largest literal is about 1.4 × 10^14. Each step adds or
subtracts at most one literal, so after 170 steps |acc| stays under about
2.5 × 10^16. That is far below the i64 limit of about 9.2 × 10^18. Use
`checked_add`/`checked_sub` anyway. If one ever fails, it signals a parse bug
and should panic rather than wrap.

## Edge cases

- A guard compares the register value from just before the instruction it
  is attached to, never the result of that instruction.
- Guards are strict. If `acc == Y`, neither `<` nor `>` passes, so the
  instruction is skipped. The puzzle's own illustration depends on this:
  once the register reaches the bound, re-running the guarded add does
  nothing.
- Negative numbers can appear in all three positions: the addend after
  `acc + `, the constant before `- acc`, and the guard constant.
- The constant in the reflect form can be negative, which gives lines like
  `acc = -123 - acc`. The parser must not read its leading `-` as the
  operator.
- The register can go negative partway through the run.
- There are no jumps, so no loops and no termination issues.
- Ignore the trailing newline and any blank lines.

## Tests

`TESTS.md` lists the tests, in this order:

1. The worked example program run from the puzzle's starting value. This
   checks end to end that parsing and both operations with guards are
   correct.
2. Single-instruction checks taken from the puzzle's illustrations: an add
   with a negative addend, a reflect, and a guarded add that fires once and
   is then blocked at the equality boundary. Each one isolates a single piece
   of the semantics: the `+ -N` spelling, the X − acc order, and strict
   comparison.
3. Parser checks for negative constants in each position, and an error on a
   malformed line. A sign mistake there would make the run quietly produce a
   wrong number.
4. A part 1 run on the real input. Record the answer once it is confirmed.
   It is a regression guard for later refactors, especially part 2.

All tests call `run(program, start)` with an explicit start value, so they
are not tied to the constant used for part 1.

## Self-test

- Tests: 30 in total. 17 in `common/tests/part1.rs` (TESTS.md T1 to T15, plus
  the parser checks), 10 in `common/tests/part2.rs` (TESTS.md P1 to P8, with
  P3b and P5b), and 3 in `day11/tests/cli.rs` (example through the binary,
  malformed input, real input).
- Run time: `cargo test` runs the part 2 suite in about 1.8 s in the debug
  build (P7 and P8 run the full preimage pass on the real input); the CLI suite
  about 0.3 s. `cargo run --release` about 20 ms.
- Departures from the plan:
  - Error path: the binary prints nothing to stdout on a parse or read error,
    exits 1, and writes the diagnostic to stderr.
  - Input file: `/puzzle/input.txt` is copied to `/work/input.txt`, since the
    binary reads `input.txt` from its working directory. The library tests read
    the same copy via `../input.txt`.
  - `fire_range` returns a plain interval instead of `Option`: a guard's fire
    piece is never empty, so an `Option` would only add an unreachable branch.
  - Normalisation sorts and merges in place with `Vec::dedup_by`, not a
    hand-written merge loop. The two buffers are still reused and swapped.
  - T15 (real input, part 1 value) lives in `common/tests/part1.rs`, as the part
    2 plan prescribes. The binary no longer prints the part 1 value.
  - Added a CLI test that runs the worked example through the binary, as
    AGENTS.md requires for examples the binary can run.

## Part 2

### What changes

The program is now read backwards: instead of running it on one value, find
every integer start value (negatives included, no lower or upper bound) that
the unchanged program maps to the fixed target, and report how many there are.
The target is the same constant as part 1's start; keep it as its own named
constant `PART2_TARGET: i64`. Parsing, `Instr` and `run` stay exactly as they
are. Only a new backward pass is added, and the binary switches to printing
the part 2 count instead of the part 1 value.

Running the program forward on candidates is hopeless: the solutions are
spread over a range of roughly 3 × 10^14 integers. Instead, each instruction
is a piecewise map of the integers with two pieces. On its *fire* region (the
guard holds, or the whole line for an unguarded instruction) it is `a + n` or
`x − a`; on its *pass* region (the guard fails) it is the identity. Both pieces
are injective, so the preimage of an interval under one instruction is at most
two intervals. Start from the single-point set `{target}` and pull it back
through the instructions from last to first. The set stays a finite union of
bounded intervals the whole time, and the answer is its total length.

### Types and functions

- Interval: `(i64, i64)`, inclusive `lo..=hi`, always `lo <= hi`.
- Interval set: `Vec<(i64, i64)>`, sorted by `lo`, pairwise disjoint, and with
  no two intervals touching (`next.lo > prev.hi + 1`) after normalising.
- `fn fire_range(guard: Option<Guard>) -> Option<(i64, i64)>` and
  `fn pass_range(guard: Option<Guard>) -> Option<(i64, i64)>`, each one
  inclusive range or none:

  | guard     | fire range            | pass range            |
  |-----------|-----------------------|-----------------------|
  | none      | `i64::MIN..=i64::MAX` | none (empty)          |
  | `Lt(y)`   | `i64::MIN..=y-1`      | `y..=i64::MAX`        |
  | `Gt(y)`   | `y+1..=i64::MAX`      | `i64::MIN..=y`        |

  The two ranges partition the integers, and the boundary value `y` itself
  always belongs to the pass range (strict comparison). `y ± 1` cannot
  overflow because guard constants are below 10^15. The sentinels
  `i64::MIN`/`i64::MAX` are only ever used inside `max`/`min` when
  intersecting; no arithmetic touches them.
- `fn preimage(program: &[Instr], target: i64) -> Vec<(i64, i64)>`: the
  normalised set of all start values `s` with `run(program, s) == target`.
- `fn count_preimage(program: &[Instr], target: i64) -> u64`: the sum of
  `hi - lo + 1` over `preimage`. Use `u64`; the count does not fit in 32 bits.
  Compute each length as `(hi - lo) as u64 + 1`.

Put all of this in `common/src/lib.rs` next to `run`.

### Algorithm

1. `set = vec![(target, target)]`.
2. For each instruction from the last one to the first:
   - `next` starts empty. For every `(a, b)` in `set`:
     - Pass piece: intersect `(a, b)` with `pass_range(guard)`; if non-empty,
       push it. These values skip the instruction and are already in the set.
     - Fire piece: invert the operation on the interval, *then* intersect the
       result with `fire_range(guard)`, and push it if non-empty. The guard is
       tested on the value before the instruction, which is the inverted
       value, so the intersection must happen after inverting, never before.
       - `Add(n)`: `(a - n, b - n)`.
       - `Sub(x)`: `(x - b, x - a)`. A reflection flips the interval, so the
         endpoints swap roles.
       Use `checked_sub` and panic on overflow; with |target| tiny and 170
       literals each under 1.5 × 10^14, endpoints stay below about 2.5 × 10^16.
   - Normalise `next`: sort by `lo`, then merge any interval whose `lo` is
     `<= prev.hi + 1` into the previous one (`prev.hi = max(prev.hi, hi)`).
   - `set = next`. Reuse two buffers and swap them rather than allocating a
     new `Vec` per instruction.
3. Part 2 is `count_preimage(&program, PART2_TARGET)`.
4. `main` prints that one number and nothing else, keeping part 1's error
   handling (stderr diagnostic, exit 1, empty stdout).

Why no overlap can occur: the pass and fire ranges are disjoint, and each
piece is injective, so the preimages of disjoint intervals are disjoint.
Merging therefore only joins neighbours; it never double-counts. Sorting is
still needed so the merge sees neighbours next to each other.

Cost: every instruction at most doubles the interval count. On the real input
(170 instructions, 84 of them guarded) the set peaks at about 1.9 × 10^5
intervals, so the whole pass is about 170 sorts of up to 4 × 10^5 elements:
tens of milliseconds and a few MB.

### Edge cases

- Unguarded instruction: the pass range is empty, so every value must come
  from the operation's inverse. A bug that keeps the identity piece for an
  unguarded line silently inflates the count.
- The boundary `y` of a guard is a pass value, for both `<` and `>`.
- The inverse of an add on a guarded line is filtered by the guard on the
  inverted value, not on the current value.
- Reflection reverses interval orientation; an implementation that keeps
  `(x - a, x - b)` produces `lo > hi` and drops it.
- Location IDs may be negative and must not be clamped at zero.
- The preimage may be empty (count 0); the target may also be its own
  preimage through pass pieces.
- The answer is always finite: the preimage of a finite set under a map
  whose pieces are injective is finite.
- The binary must print the part 2 count, not the part 1 value. A run that
  still printed part 1's value was already rejected once.

### Tests

`TESTS.md` lists P1 to P9. P1 is the puzzle's example (count and the exact
set). P2 to P5 are one- and two-line programs that pin each rule above: the
strict boundary going backwards, an empty preimage, an unguarded reflect, and
reflect orientation producing two-element intervals. P6 is a brute-force
cross-check of `preimage` against `run` over a window around the example.
P7 is a property check on the real input: both endpoints of every interval
run to the target and the values just outside do not, which proves each
interval is correct and maximal without enumerating 10^14 values. P8 is the
real answer, and P9 updates the binary tests, which must now print the part 2
count. Part 1's tests T1 to T14 stay and keep passing; T15 moves from the CLI
to a library test of `run` on the real input.
