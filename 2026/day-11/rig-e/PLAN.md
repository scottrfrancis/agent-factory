---
principle: straight-line program interpretation
category: simulation
principle_part2: piecewise-affine preimage counting
category_part2: other
---

# Approach

The puzzle gives a small program in a two-instruction language over a single
integer register. Running it is a pure left-to-right walk: parse every line
into one instruction, start the register at the given seed value, and apply
each instruction in order, honoring its optional guard. There is no branching,
looping or memory beyond the register, so the whole task reduces to careful
parsing plus a fold over the instruction list. The subtle points are the two
asymmetric instruction shapes (one adds an operand to the register, the other
subtracts the register *from* the operand) and the fact that a guard compares
the register *before* the instruction would run.

# Input

The input is a text file with one instruction per line (about 170 lines).
Each line has the shape:

```
acc = acc + X [if acc OP Y]
acc = X - acc [if acc OP Y]
```

where `X` and `Y` are signed decimal integers (possibly negative, written with
an explicit sign), `OP` is `<` or `>`, and the `if ...` suffix is optional.
Every line parses to an `Instruction { op, condition: Option<Condition> }`
where `op` is `Add(X)` or `SubtractFrom(X)` and `condition` is `LessThan(Y)`
or `GreaterThan(Y)`. All integers fit comfortably in `i64` (magnitudes reach
roughly 1e14, and running sums stay far below the `i64` limit).

# Data structures

- `enum Op { Add(i64), SubtractFrom(i64) }`
- `enum Condition { LessThan(i64), GreaterThan(i64) }`
- `struct Instruction { op: Op, condition: Option<Condition> }`
- `Vec<Instruction>` holding the parsed program, plus a single `i64` for the
  accumulator. No external crates are needed; parsing is plain string work.

# Algorithm

1. Read `input.txt`, split into lines, trim, skip empty lines.
2. Parse each line: split off an optional ` if ` suffix; classify the head by
   the `acc + ` prefix versus the ` - acc` suffix; parse the operand and any
   guard threshold as `i64`. Any line that does not match a known shape is a
   parse error.
3. Fold: start `acc` at the seed item number (a parameter of the run
   function; the binary uses the puzzle's item number). For each instruction,
   if there is no guard or the guard holds for the current `acc` (strict
   comparison), apply the operation: `Add(x)` sets `acc = acc + x`;
   `SubtractFrom(x)` sets `acc = x - acc`.
4. Print the final `acc` as the sole line of output.

Cost: O(n) time and O(n) space for n ≈ 170 instructions — trivial. Parsing is
the only place that can fail; on any parse error the binary prints nothing
and exits with a non-zero status.

# Edge cases

- Negative operands and thresholds: `+` instructions may carry a negative `X`,
  and guards may compare against negative thresholds — signs must be parsed,
  not assumed.
- Strict comparisons: a guard comparing equal (`acc` equals the threshold) is
  false, so the instruction is skipped.
- Guard timing: the comparison uses the accumulator's value *before* the
  guarded instruction applies, not after.
- Unconditional instructions always apply.
- The two instruction shapes must not be confused: `SubtractFrom(x)` is not
  `Add(-x)`; it is `x - acc`.
- Blank/whitespace-only lines (e.g. a trailing newline) are ignored.

# Tests

`TESTS.md` lists: the puzzle's worked example run end-to-end through both the
library function `run(initial_acc, instructions)` and the binary itself; unit
tests for parsing each instruction shape (with and without guards, with
negative numbers); unit tests for guard semantics (taken, not taken, equal =
not taken); and a failure test showing the binary exits non-zero and prints
nothing on malformed input.

# Part 2

The semantics flip: the register is now seeded with a location ID and the
program returns the item number stored there. The task is an inversion —
count *every* integer seed whose run ends at the puzzle's item number.
Location IDs range over all integers (negative ones included), so brute
force is impossible; and the answer can be astronomically large (seeds may
arrive in long consecutive runs), so the seeds are never enumerated. The
preimage is computed *exactly, as a set*.

The program is walked from the last instruction back to the first while
carrying the set of accumulator values that still reach the target. The
set is always a union of disjoint integer intervals, stored as a sorted
list of inclusive `(lo, hi)` pairs; it starts as the singleton `{target}`.
For one instruction with guard half-line `G` (all of the integers when
unconditional), the new set is:

```
pre(S) = (op^-1(S) ∩ G) ∪ (S ∩ G^c)
```

A value reaches `S` either by being transformed through the instruction
from the region where the guard holds, or by being left untouched where it
does not. All ingredients are interval operations on sorted lists:
`op^-1` translates every interval by `-X` for `Add(X)` and reflects and
reverses the list for `SubtractFrom(X)`; the guard contributes one
half-line cut — `(-∞, Y-1]` or `[Y+1, ∞)`, shifted by one because the
comparisons are strict — and unions are re-normalized by merging touching
or overlapping intervals, so consecutive seeds coalesce into runs and the
list stays compact. Cost is O(n · K log K) for n = 170 instructions and a
set of K intervals; K stays in the low hundreds of thousands on the real
input.

Data structures: `Intervals = Vec<(i128, i128)>` plus two linear helpers
(clamp-intersect, sorted union) — still no external crates.

After the last instruction is undone, the answer is the total width
`Σ (hi - lo + 1)` (kept in `i128`; part 1's i64-scale magnitudes no longer
suffice), printed by the binary as the sole line of output. The stand-in
universe bounds ±2^120 exist only so that guard complements are intervals
too; every real constant is ~1e14, so no genuine boundary can come near
them. If a final interval *does* touch a sentinel, the true preimage is a
half-line — infinitely many locations — and the library returns `None`,
making the binary print nothing and exit non-zero rather than print a
clipped guess.

Why backward and not forward: a forward walk must carry, per seed
interval, the affine form `sign * x + c` of the accumulator, and each
guard carves those cells ever finer in *form space* — on this input the
form partition explodes exponentially (millions of cells halfway through
the program and doubling from there). Tracking value *sets* backward
instead sidesteps that: wherever distinct seed ranges merge into long runs
that reach the same target, the interval union absorbs them.

Additional edge cases beyond part 1:

- Unbounded, possibly negative location IDs: the preimage is a set of
  integer intervals and may contain vast runs; sentinels plus the explicit
  unboundedness check (`None` → no output, non-zero exit) keep finite and
  infinite answers apart.
- Strict guards: the guard-true half-line ends at `Y - 1` (or starts at
  `Y + 1`), so boundary seeds route through the fallback branch exactly as
  the forward semantics dictate; two branches can then produce adjacent
  seeds, which the union merge coalesces.
- Both branches of a guarded instruction can reach the same target, so the
  preimage of a point need not be a point.
- A reflection reverses the order of the mapped intervals; the union's
  sort restores canonical order before merging.

Part 2 tests in `TESTS.md`: the puzzle's worked example, checking the
exact published set of locations as singleton intervals (library), an
exhaustive inverse-versus-forward membership scan around it, and its count
(binary); plus small hand-computed inversions covering both instruction
and guard forms, boundary seeds, branch collisions, empty preimages, and
interval coalescing.

# Self-test

- 27 tests in total (24 library, 3 binary end-to-end), all passing under
  `cargo test`; details in `SELFTEST.md`.
- The release run on the real input finished in ~0.05s, and its stdout was
  checked byte-for-byte to contain only the answer line.
- Departures from the plan: the Part 2 design was rebuilt mid-flight. The
  first design — forward symbolic propagation of the piecewise-affine
  partition, solving per piece at the end — passed every unit test and the
  puzzle's worked example, so its tests were written and went green; but
  on the real input its form partition exploded exponentially (over
  12 million pieces at instruction 77 of 170, and doubling steadily, until
  the process was killed for memory). It was replaced by backward
  propagation of the preimage *interval set* (value space instead of form
  space), which stays around 185k intervals. The new design's tests went
  red (unresolved import) then green. The exact preimage was additionally
  validated against forward simulation on 1.3M boundary/midpoint probes
  and 200k random probes, all agreeing; no external crates were needed.
