---
principle: accumulator-machine interpretation
category: simulation
principle_part2: inverse interval propagation
category_part2: data structures
---

# Plan: Warehouse Locator, Parts 1 and 2

## Approach

The input is a straight-line program for a one-register machine. The register starts at a fixed item
number and every instruction is executed exactly once, in file order; no instruction transfers
control, so a single forward pass computes the result. Each instruction either adds a constant to the
register or subtracts the register from a constant, and an instruction may carry a guard that
compares the register against a constant with a strict inequality. The solution is therefore a small
parser plus a linear interpreter. The parser turns each source line into a typed instruction; the
interpreter folds the instructions over the initial register value, applying an instruction only when
its guard is absent or true. Arithmetic is done in a wide signed integer type with checked
operations so an unexpected value cannot silently wrap.

## Input

The file is a sequence of lines, one instruction per non-empty line; blank lines are ignored. Every
instruction line has this shape: the register name, an `=`, then one of two expressions, optionally
followed by a guard. The two expressions are either the register plus a signed integer constant, or
a signed integer constant minus the register. A guard is the keyword `if`, the register name, a
comparison operator (`<` or `>`), and a signed integer constant. Whitespace separates the tokens.
Constants are parsed into `i128`; the register value is also `i128`. The real file holds on the
order of a couple of hundred instructions and constants whose magnitudes fit comfortably in 64 bits,
but the wider type plus checked arithmetic costs nothing and removes overflow as a concern.

## Data structures

- `Op`: an enum with one variant per expression form, `Add(i128)` for register-plus-constant and
  `SubFrom(i128)` for constant-minus-register.
- `Cond`: an enum with `Lt(i128)` and `Gt(i128)` variants for the two strict guards.
- `Instr`: an `Op` plus an `Option<Cond>`.
- `Program`: a `Vec<Instr>`, kept in source order.
- The running state is a single `i128` accumulator; no other mutable state exists.

## Algorithm

1. Read the whole input file as a string. If it cannot be read, fail.
2. Split it into lines, trim each, skip empties, and parse each remaining line into an `Instr`.
   Parsing walks the whitespace-separated tokens: check the fixed leading tokens, read the
   constant in the chosen expression form, then optionally read the four guard tokens. Any
   unexpected token, missing token, or unparsable constant is a parse error.
3. Fold: start with the accumulator equal to the given item number. For each instruction in order,
   evaluate the guard if present (strict `<` or `>` against the current accumulator); if it is
   absent or true, apply the operation with checked arithmetic; otherwise leave the accumulator
   unchanged.
4. Print the final accumulator.
   Parsing is O(total input length); interpretation is O(number of instructions) time and O(1)
   auxiliary space beyond the instruction vector.

## Edge cases

- Blank or whitespace-only lines, including a missing final newline.
- Negative constants in either expression form and in guards.
- Both strict comparisons: a register exactly equal to the guard's constant makes the instruction a
  no-op, because neither `<` nor `>` holds.
- Guards on either instruction form, and instructions with no guard.
- Repeated or contradictory guards in sequence; each instruction is independent and evaluated
  against the current value.
- Malformed input, non-integer constants, or arithmetic overflow: these are reported as errors, and
  the binary prints nothing to standard output and exits with a non-zero status rather than
  emitting a guessed answer.
- The real puzzle's item number is a fixed constant used by the binary; library callers may pass any
  initial value.

## Tests

`TESTS.md` lists the tests. The library-level tests exercise the accumulator operations with a
caller-supplied starting value, the strictness of both guards, parsing of negative constants, and
repeated execution of a guarded instruction. The binary-level tests write a program to a temporary
working directory, run the binary there, and compare its trimmed standard output with the expected
location value; one such test uses the puzzle's worked example and another cross-checks the binary
against the library on the real input. The example's starting item number equals the real puzzle's,
so the same binary path is exercised.

## Part 2

### Approach

The second question reverses the data flow: the desired item number is a single possible final
register value, and the answer is the number of initial register values that reach it. Running the
program separately on every integer is impossible because the domain is unbounded. Instead, maintain
the exact set of register values at one program point as a sorted collection of disjoint closed
integer intervals. Start with the singleton set containing the desired final value and process the
instructions from last to first. At each step, replace the current set by its complete preimage under
that instruction. The final cardinality is the requested count.

Both operations are affine and invertible when active. For an addition of `c`, an output `q` comes
from input `q-c`; for a constant-minus-register operation with constant `c`, it comes from input
`c-q`. Reflection reverses interval order, while addition preserves it. A guarded instruction also
has an identity branch for inputs on the other side of the guard. The preimage is therefore the
union of the transformed active-side inputs and the unchanged inactive-side inputs. Both branches
are intersected with their strict input domains before being unioned.

### Input

Part 2 uses the same parsed `Program` as part 1. The desired final register value is an `i128`; the
binary supplies the real puzzle's fixed item number. No additional input format or parameter is
introduced.

### Data structures

- `Interval`: a nonempty closed integer range `[lo, hi]`, with `i128` endpoints.
- `IntervalSet`: a `Vec<Interval>` sorted by increasing lower endpoint, with no overlapping or
  adjacent intervals. Adjacency is merged because consecutive integer ranges have no gap and must
  contribute only one interval to later operations.
- `IntervalSet` exposes iteration over its ranges and a checked cardinality method. It does not
  enumerate individual register values, so large ranges cost the same as small ones.

### Algorithm

1. Build the initial `IntervalSet` containing only the desired item number.
2. Visit instructions in reverse source order. Let `Q` be the set of values after the current
   instruction.
3. If the instruction has no guard, apply its inverse affine map to every interval in `Q`.
4. If it has a guard, produce two collections. For the inactive branch, keep only the parts of `Q`
   whose values fail the guard; these values are unchanged by the instruction. For the active
   branch, apply the inverse affine map to `Q`, then retain only inputs satisfying the guard. A
   strict upper bound excludes the threshold itself; likewise, a strict lower bound excludes its
   threshold.
5. Normalize the union: sort by lower endpoint, merge every pair that overlaps or touches at
   consecutive integers, and discard empty ranges. Sorting is needed because branch images can
   interleave, and reflection reverses order.
6. After all instructions have been processed, sum the interval lengths with checked arithmetic and
   report the total. An empty set reports zero.

With `n` instructions and at most `k` intervals at any one point, each instruction handles at most
`2k` candidate intervals. Sorting gives `O(n*k*log(k))` time and `O(k)` auxiliary space. Conditional
instructions can increase the interval count, so the worst case grows exponentially with `n`; this
is intrinsic to the exact set representation. The real program's interval count remains practical.

### Edge cases

- Negative register values and negative operation constants. Reflection must produce the new
  endpoints in increasing order even when all values are negative.
- Equality with a guard threshold belongs to the inactive branch for both strict comparisons.
- A desired output can be unreachable, yielding an empty set and a count of zero.
- Active and inactive branches can produce equal, overlapping, or adjacent inputs. Normalization
  must deduplicate overlaps and merge adjacency without double-counting.
- Arithmetic or cardinality outside the supported integer ranges is an error, not a wrapped or
  truncated answer. The binary then prints nothing and exits unsuccessfully.
- The worked example uses the same program and item number, so both the exact library set and the
  binary's complete output can be tested directly.

### Tests

The part 2 library tests cover the worked program's exact set of initial values, both inverse affine
maps, both strict guard directions, negative values, an unreachable target, empty sets, branch
adjacency, and exhaustive forward cross-checks on small programs. The binary example test checks the
second answer, another test compares the real binary output with the library, and the failure test
ensures that a missing input produces no standard output.

## Self-test

- Tests: 17 total, all passing — 8 part 1 library integration tests, 6 part 2 library integration
  tests, and 3 binary integration tests. Coverage includes both worked answers, both operation forms,
  both strict guards, negative values, unreachable targets, interval merging, exhaustive forward
  cross-checks on small programs, overflow, malformed input, and the binary's real output.
- Timing with the cached pinned toolchain: `cargo test` about 0.80 s and a cached
  `cargo run --release` about 0.07 s. `SELFTEST.md` records the exact commands and output.
- Output validation: the successful binary prints one decimal value followed by a newline and
  writes nothing to standard error. A separate arbitrary-precision implementation reproduces the
  worked set and real count; sampled interval endpoints and interiors also pass forward evaluation.
- Departures from the plan: none in the algorithm or data structures. The `rustfmt` component is
  unavailable in the offline toolchain, so formatting was checked manually.
