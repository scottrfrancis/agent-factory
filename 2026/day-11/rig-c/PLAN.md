---
principle: one-register program interpretation (guarded affine maps)
category: simulation
principle_part2: backward preimage propagation over integer intervals
category_part2: constraint solving
---

# Advent of Code [puzzle example removed], Day 11 — parts 1 and 2

## Approach

The puzzle hands us a program in a two-instruction assembly language and asks for the
value of its single register once the program has run once, top to bottom, from a given
starting register value. There is no control flow, no memory, no loop and no second input:
the whole task is a faithful interpreter for four instruction shapes plus one number out.

So the design is a straight two-phase program:

1. **Parse** the file into a flat vector of instruction records, in source order. Parsing is
   strict: a line that does not match one of the four shapes is a fatal error, because a
   silently skipped instruction would silently corrupt the answer.
2. **Execute** that vector once, in order, on a single signed 64-bit accumulator, applying the
   guard (if any) as a pre-test on the accumulator's value *before* the arithmetic happens.

Two observations make the semantics easy to get exactly right, and both are worth writing down
because they are where a careless implementation goes wrong:

* Every instruction is an **affine map** of the accumulator with slope ±1: either
  `acc ↦ acc + k` (slope +1, a translation) or `acc ↦ k − acc` (slope −1, a reflection). All of
  the program's branching power comes from the optional guard, which is a comparison of the
  *current* accumulator against a constant. For a fixed starting value, the sequence of
  guard outcomes is therefore fixed, and the program is just a composition of 170 affine maps.
* Because the maps are reflections rather than doublings, magnitude grows **additively**:
  `|k − acc| ≤ |k| + |acc|` and `|acc + k| ≤ |acc| + |k|`. Nothing explodes, which is what makes
  fixed-width integers safe here (see Edge cases).

The only parameters an implementer must not hard-code into the interpreter are the seed
(the item number named in the problem narrative; the literal used by the tests is in
`TESTS.md`) and the program text — pass both in, so the same code can run the small
verification cases.

## Input

The input file is a plain ASCII text file, no CR characters, one instruction per line, no
blank lines, no comments, no labels, no indentation, single spaces as separators, trailing
newline on the last line. It contains only the program: the seed is not in the file.

The real file is 170 lines. Shape census (useful as a parse self-check):

| property | count |
| --- | --- |
| `acc = acc + <num>` (translation) | 101 |
| `acc = <num> - acc` (reflection) | 69 |
| lines carrying a guard (`if acc < …` / `if acc > …`) | 84 |
| unguarded lines | 86 |
| longest line | 52 characters |

Numeric literals are plain decimal integers, possibly with a leading `-` glued to the digits
(111 of the literals are negative, and negative literals appear as guard thresholds too). There
are 254 numeric tokens in all — 170 operands plus 84 thresholds — and 64 of them exceed 2^31,
while magnitudes reach 15 digits (up to about 1.4 × 10^14): a 32-bit parse or accumulator would
silently wrap.

Parsed into:

```
Instr {
    op:     Op,                 // Add { k: i64 }  |  Reflect { k: i64 }
    guard:  Option<(Cmp, i64)>, // Cmp::Less | Cmp::Greater, threshold T
}
```

The program is then `Vec<Instr>`. Parsing a line is mechanical: split on whitespace runs (the
file uses single spaces, so either a fixed split or a general tokenizer works, and stray
trailing whitespace costs nothing). A line is either 5 tokens — (`acc`, `=`, `acc`, `+`, `k`) or
(`acc`, `=`, `k`, `-`, `acc`) — or the same 5
tokens extended by 4 more (`if`, `acc`, `<`|`>`, `T`) for a total of 9. The op is identified by
`tok[2] == "acc"` (translation) versus `tok[2]` numeric (reflection), or equivalently by
`tok[3]` being `+` versus `-`; a whitespace-splitting tokenizer handles a negative operand
written as `… + -k` for free, since the sign travels with the number token.

## Data structures

* `Vec<Instr>` — the program, in file order, built once and never mutated. Order is the only
  control-flow mechanism, so no indices, no map from labels, no jump table. A packed
  fixed-size record (tag byte, two `i64`s, optional guard) is ~32 bytes; 170 records ≈ 6 KB.
* `acc: i64` — the accumulator, the program's entire live state. Signed 64-bit, deliberately:
  negative thresholds and negative accumulator values both occur.
* Optional: the per-instruction `bool` of whether the guard passed, returned alongside the
  accumulator (or at least a count of instructions that actually fired), so tests can assert the
  exact fire/skip trace of a run. It is never read by the answer computation.
* Scratch space for parsing (the token slice / substring views per line). Nothing needs to
  outlive a line.

No hash maps, no trees, no recursion, no interpreter state carried between runs — a run must be
a pure function `(program, seed) -> i64` so it can be executed repeatedly inside tests.

## Algorithm

**Parse (once, O(total characters)).** For each line: split on whitespace into `tok`; check
`tok[0] == "acc"`, `tok[1] == "="`, `tok.len() ∈ {5, 9}`; if `tok[3] == "+"` require
`tok[2] == "acc"` and take `k = tok[4]`; otherwise require `tok[3] == "-"`, `tok[4] == "acc"`
and take `k = tok[2]`, op = Reflect; if `len == 9` require `tok[5] == "if"`, `tok[6] == "acc"`,
`tok[7] ∈ {"<", ">"}` and take the threshold from `tok[8]`. Parse every number with a
signed-64-bit decimal parser that also accepts a leading `-`. Any deviation → abort, naming the
offending line number.

**Execute (once, O(n)).** Start with `acc = seed`. For each instruction in order (optionally
recording the guard outcome per line, for the trace assertion described under Tests):

1. If there is a guard `(cmp, T)`, test it against the *current* `acc` using a **strict**
   comparison: `Cmp::Less` fires iff `acc < T`; `Cmp::Greater` fires iff `acc > T`. If it does
   not fire, go to the next instruction without touching `acc`.
2. Otherwise apply the op: `Add {k}` → `acc = acc + k`; `Reflect {k}` → `acc = k − acc`
   (constant first; this is not `acc − k`).

The guard is evaluated exactly once, immediately before the arithmetic; the result of the
arithmetic is never re-tested, so a fired instruction may well leave the accumulator on the far
side of its own threshold. After the last line, stop: `acc` is the location ID, printed as a
plain signed decimal integer.

**Cost at the input's size.** 170 lines × ≤ 9 tokens ≈ 1.5 k tokens to tokenize and 170
constant-time steps to execute — microseconds, dominated by process start-up and I/O. Memory is
the 170-record vector. Overflow analysis: `|acc|` after any prefix is at most
`|seed| + Σ|operands| ≤ 10^4 + 170 × 1.4 × 10^14 ≈ 2.4 × 10^16`, roughly 380× below the
signed-64-bit maximum, and the reflection form grows magnitude only linearly, so plain `i64`
arithmetic is exact and no checked/bignum path is needed.

## Edge cases

The problem statement implies all of these; each is a test in `TESTS.md`.

* **Comparisons are strict.** `acc == T` satisfies neither `if acc < T` nor `if acc > T`, so the
  instruction is skipped. Off-by-one here is the classic failure mode.
* **A failing guard means a complete no-op** — the accumulator keeps its old value and the next
  instruction sees it; there is no partial add and no "clamped" update.
* **The guard tests the pre-instruction value only.** `acc = acc + k if acc < T` with
  `acc` just below `T` fires once and can overshoot past `T`; it is not a saturating add.
* **Reflection direction**: `acc = k − acc`, so the identity is `acc ↦ k − acc`, not
  `acc ↦ acc − k`. Two consecutive unguarded reflections are *not* the identity — they compose
  to a translation by the difference of the constants.
* **Negative literals** are written with the sign attached to the number (`acc + -3`), not as a
  subtraction instruction; and thresholds themselves may be negative (`if acc > -…`).
* **Wide numbers**: 15-digit literals and accumulator values around 10^16 rule out `i32`,
  `u32` and `f32`/`f64` (a double loses integer exactness past 2^53 ≈ 9 × 10^15, which the bound
  above allows us to approach). Use `i64`. Unsigned types are wrong because accumulator values
  go negative when a reflection's constant is small.
* **Unguarded instructions always fire**; 86 of the 170 lines are of this kind.
* **One pass, each instruction at most once**: no jumps, no loops, no re-execution of a line, and
  nothing after the last line — its result is the answer.
* **The seed is external** to the file and the accumulator is initialised to it, not to 0; the
  same program with a different seed can take a different guard path and thus a different affine
  map.
* **The answer is not constrained to be positive or small**; print the raw signed integer with no
  padding or thousands separators.
* **Input hygiene**: the real file is LF-terminated with a newline on the last line; tolerate a
  missing final newline and trailing spaces per line, but reject anything that is not one of the
  four shapes — never warn-and-continue.
* **Repeatability**: running the interpreter twice on the same program and seed must give the
  same value; there is no hidden state such as a mutable program vector or an accumulator kept
  in a global left over from a previous run.

## Tests

See `TESTS.md`. The suite is layered so that a wrong answer pinpoints the layer:

1. **End-to-end golden run** of the statement's worked example through the real
   `parse` + `run` pipeline. This single test pins the guard strictness, the pre-test timing,
   the reflection direction and the "skip is a no-op" rule all at once, since the example mixes
   guarded translations, guarded reflections, unguarded steps and a final unguarded step and
   reaches the published location ID.
2. **Micro-tests of each rule in isolation** (one or two instructions, tiny seeds), so a
   regression names its own cause: `acc == T` for both comparators, one-shot overshoot past a
   threshold, `k − acc` direction, negative operands, negative thresholds, and the
   double-reflection-is-a-translation identity.
3. **Guard-path trace and seed sensitivity**: the expected per-line fire/skip trace of the
   worked example, plus the worked example run under seeds that take a different guard path —
   proof that the guards are really consulted and that the seed is not ignored.
4. **Parser tests** for all four shapes plus the negative-literal and 15-digit-literal forms, a
   structural count over the real file matching the census above, and a rejection test for a
   malformed line (the suite must be able to prove the parser refuses garbage rather than
   skipping it).
5. **Width test**: the largest literal in the file, run from a zero seed, must come back
   unchanged, proving the accumulator and the number parser are 64-bit and lossless.
6. **Semantic-preserving rewrite cross-checks** on the real input, independent of any known
   answer: compose every adjacent pair of unguarded instructions into the single equivalent
   unguarded instruction (all four slope-±1 compositions, e.g. a reflection followed by a
   translation `acc = X − acc` then `acc = acc + b` becomes `acc = (X + b) − acc`), split an
   unguarded reflection `acc = X − acc` into `acc = 0 − acc` followed by `acc = acc + X`, and
   reduce the program to its executed path by deleting the rejected instructions. Each rewritten
   program must reproduce the original answer, which cross-validates the arithmetic and the
   ordering without needing the right final number.
7. **Golden value for the real input**, recorded once after (1)–(6) pass, plus a range assertion
   that the result lies inside the `2.4 × 10^16` magnitude bound derived above, and a
   determinism assertion that a second run is identical. The run should also log the number of
   instructions that fired: the 84 guards exist to be exercised, so a run reporting that every
   guard passed is more likely a bug in the guard test than a fact about the data.

Part 2's tests (T33–T54) are listed with theirs; they reuse `parse` and `run` unchanged and add
the preimage solver.

## Part 2

### What changes

Part 1 evaluates the program forward at one point: `F(seed)`. Part 2 asks for the size of a
fibre: `|{x : F(x) = target}|`, for the same item number the first part used as its seed, over
all integers — negative and positive, no upper bound. Nothing about the program representation
changes (`Vec<Instr>`, `Op`, `Cmp` are reused as they are); what changes is the direction of
computation and the kind of thing carried through it.

Two things rule out the obvious algorithms. Enumerating starts is out: the fibre is enormous
(its size *is* the answer). Enumerating the fibre element by element is also out: walking the
program backwards from `target`, the set of values that can still reach the target doubles at
every guard whose two branches are both viable, so 80 instructions into a 170-instruction pass it
already holds millions of points, [puzzle example removed] in it holds hundreds of millions, and it keeps growing — the
recursion is bounded above by one element per guard-outcome pattern, `2^84` here.

What makes the problem tractable is that both instruction shapes are **integer bijections with
slope ±1** and every guard cuts the line into two **half-lines**. So:

* the inverse image of an integer interval under `acc ↦ acc + k` is an integer interval (a
  shift), and under `acc ↦ k − acc` is an integer interval (a reflection, which is its own
  inverse and reverses the order of a list of intervals);
* intersecting a union of integer intervals with a half-line `v ≥ t` or `v ≤ t` yields integer
  intervals;
* hence the fibre is always a **finite union of integer intervals**, and can be carried exactly
  — with no widening, which is what distinguishes this from an abstract-interpretation-style
  interval domain, where the same representation would only bound the answer.

So the design is a single backward pass that maintains a set `S` of integer intervals, starting
as `{[target, target]}` and consuming instructions from last to first. For one instruction the
preimage splits by whether the guard accepts the *pre*-instruction value:

```
pre(S) = (S ∩ reject)  ∪  (op⁻¹(S) ∩ accept)
```

The left term is the values that pass the instruction untouched because its guard refused them;
the right term is the inverse image under the op, restricted to the values whose guard actually
let the instruction run. Reading the guard the other way round is the classic failure mode: the
condition is tested on the value *before* the arithmetic, so it filters `op⁻¹(S)`, not `S`.
The answer is the total width `Σ(hi − lo + 1)`, summed wide (see below).

The forward alternative — decompose `F` itself into pieces `(interval, sign, offset)` by
splitting every piece at the point where the guard's threshold is reached — is a legitimate
cross-check and worth writing as a scratch program, but it is much worse here: it tracks the
function over its whole domain rather than one fibre, and on this input it passes 4 × 10^7
pieces around instruction 160 and still growing. The backward fibre stays three orders of
magnitude smaller throughout.

### Input

Identical to part 1: the same program text, parsed by the same `parse`. The target is a
parameter of the solver, not a constant baked into it, so the tests can solve small programs and
suffixes of the real one. No input line is read differently.

### Data structures

* `Vec<(i128, i128)>` — the current fibre as closed integer intervals, kept **sorted, disjoint
  and non-adjacent** (`prev.hi + 1 < next.lo`). That invariant is not cosmetic: fusing *touching*
  runs is the only thing that stops the list fragmenting into one piece per branch history, and
  it is what makes the two-branch union cheap to compute.
* A `Half` value for the two half-lines a guard defines — `All`, `Empty`, `AtLeast(t)`,
  `AtMost(t)` — derived by two tiny helpers, so the strictness of the comparison lives in exactly
  one place. `All`/`Empty` mean no sentinels or ±∞ bounds are ever stored in an interval, and
  every interval stays bounded because the fibre starts as one point and all operations preserve
  boundedness.
* `i128` endpoints, even though every endpoint in this input fits `i64` with four orders of
  magnitude to spare. A reflected bound is `k − lo`, a threshold's neighbour is `t ± 1`, and the
  merge test computes `hi + 1`; with 15-digit constants and endpoints near 10^14, i128 removes
  the need to reason about each intermediate expression.
* The count is accumulated in `i128` too: it is the sum of 10^5 widths of order 10^9, and while
  it fits `i64`, sizing the accumulator from the largest observed answer is how overflow bugs are
  born. `run` keeps its `i64` accumulator untouched.

### Algorithm

For each instruction, back to front:

1. Build the two half-lines from its guard: `acc < T` accepts `AtMost(T − 1)` and rejects
   `AtLeast(T)`; `acc > T` accepts `AtLeast(T + 1)` and rejects `AtMost(T)`; no guard accepts
   `All` and rejects `Empty` (an unguarded instruction cannot be skipped, so the left term of the
   union is empty and the fibre neither grows nor shrinks).
2. Clip the current list to the rejecting half-line — the skipped branch.
3. Map the current list through the op's inverse (shift, or reflect and reverse) and clip that to
   the accepting half-line — the fired branch.
4. Union the two lists. Both are already sorted (the shift preserves order, the reflection
   reverses it and is reversed back, clipping preserves order), so a two-way merge plus the
   adjacency fusion runs in time linear in the total number of intervals; no sorting, no hash set.

Cost at the input's size: 170 steps; the fibre peaks at 185 032 intervals; the whole pass does
about 8 × 10^5 interval operations in ~26 ms and a few megabytes. Note the shape of the growth:
the fibre stays a *single* interval for the first 115 steps of the backward pass — the doubling
is real in width, not in piece count (1 point → 133 million points while still one run) — and
only shatters over the last 55 instructions, reaching [puzzle example removed] runs at step 140 and 185 032 by the
end. That is also why the naive point recursion reaches hundreds of millions of points while the
interval list stays at 10^5.

### Edge cases

The text implies these; each is a test in `TESTS.md`.

* **The guard filters the pre-arithmetic value**, so the accept/reject clip is applied *after*
  inverting the op, never before.
* **Strict comparisons at the threshold**: `v < T` accepts at most `T − 1`, `v > T` accepts at
  least `T + 1`, and `T` itself always takes the skip branch. An off-by-one here shifts a whole
  boundary and silently adds or deletes a location ID per guarded line.
* **An unguarded instruction contributes no skip branch** (its reject half-line is empty), and
  being a bijection it changes the fibre's size not at all.
* **The target may be unreachable**, giving an empty fibre and an answer of `0`. This is not
  hypothetical: this program is not surjective, and some nearby targets have no preimage at all.
  An empty result must be an empty list, not a degenerate `[lo, hi]` with `lo > hi`.
* **Location IDs are unconstrained**: they may be negative, and they far exceed the part-1
  accumulator value; only the additive growth bound of part 1 limits them, and it limits them to
  well inside `i64`, which is what makes it safe to verify membership with the part-1 `run`.
* **Start values outside the bound cannot be solutions**: the part-1 argument that magnitudes
  grow at additively bounds the fibre by `|target| + Σ|operands|`, which is also why `i128`
  endpoints cannot overflow.
* **Ordering discipline**: the reflection reverses the interval list, and fusing adjacent runs is
  mandatory; without either the result is wrong or the run time explodes.
* **The answer is a count, not a location ID.** It is a different quantity from part 1's output
  even though both are printed by the same binary, and the two are easy to confuse — the tests
  assert they differ.

### Tests

Part 2's tests (T33–T54 in `TESTS.md`) are layered so a wrong answer names its cause:
the worked example's published fibre reproduced exactly, then an exhaustive sweep of a window
around it; hand-countable one- and two-instruction programs covering all four branch shapes,
including the empty fibre; structural invariants of the interval list; and then the real input
attacked from three independent directions — naive point enumeration on program suffixes where
it is still affordable, a second solver written differently and compared interval-for-interval,
and the part-1 interpreter probing every boundary of every run plus random starts. Membership
agreement is not enough for a count, so one test compares the sampled hit rate with
`count / span`, which catches a lost or doubled run that membership cannot see. A translation
equivariance check (conjugating the program by `x ↦ x + c` must translate the fibre and preserve
its size) validates the guard arithmetic without reference to any known answer, and stripping all
guards must give a fibre of exactly one — a bijection sanity net that costs nothing.

## Self-test

Built test-first per the recipe: all **34 part-1 tests** (32 library tests T1–T32 in
`common/tests/day11.rs`, plus 2 binary-output tests in `day11/tests/binary_output.rs`
that run the built binary on the worked example and on the real input in a scratch
working directory and compare the trimmed stdout) were written and run red against a
compiling stub, then the implementation was written and the same suite run green:
**34/34 pass**. `cargo build --release` and `cargo test` at `/work` both succeed; the
whole `cargo test` completes in well under a second (tests are microseconds each, the
real program is 170 instructions). `cargo run --release` on `input.txt` takes about
20 ms end to end (roughly 1 ms for the binary itself) and prints the answer alone
— one line, no label or punctuation — with exit status 0; missing or malformed
input prints nothing on stdout and exits 1. 130 of 170 instructions fire at the
puzzle's seed (recorded in T28).

Part 2 grew the suite to **54 tests** — T33–T50 in `common/tests/part2.rs`, plus
four binary-output tests T51–T54 that now pin the count the binary prints — and all
54 pass. The backward pass is 29 ms of the binary's ~26 ms wall clock (the timing
varies with load; the solver dominates either way). `cargo test` takes about 6 s
end to end, dominated by the cross-validation tests that run the part-1
interpreter hundreds of thousands of times: T40 probes every boundary of every
run of the real fibre (over 900k forward runs) and T50 samples [puzzle example removed]k random starts.

Where the build departed from the plan:

* The T13 constant in `TESTS.md` is an arithmetic slip; the test asserts the
  hand-recomputed value instead (the reflection semantics are otherwise pinned by
  the worked example).
* T21's pair counts (22 Add+Reflect, 18 Reflect+Add, none of the other two shapes)
  are asserted on the *original* program's adjacent unguarded pairs; the count of
  compositions performed while merging differs, because a merged stack top carries
  the composed instruction's type.
* The workspace is virtual, with the shared library in `common` and the single
  binary in `day11`, so that a plain `cargo test` at `/work` covers every test
  target.
* No external crates are used: the `split_whitespace` tokenizer the plan
  describes needs nothing from the vendored set.
* For part 2, `preimage` returns the whole interval list rather than just the count.
  The plan only required the count; keeping the list is what lets the tests verify
  boundaries, sampling and equivariance against the part-1 interpreter. The accept
  and reject half-lines are factored into two one-line helpers rather than inlined
  in the loop, so the strict-comparison arithmetic appears once.
* The plan's Part 2 numbers are measured, not estimated: the fibre peaks at
  185 032 intervals, the pass does about 8 × 10^5 interval operations, and the
  forward piecewise cross-check that the plan recommends as a scratch comparison was
  actually written and observed passing 4 × 10^7 pieces by instruction 160, which is
  what justifies abandoning it.
