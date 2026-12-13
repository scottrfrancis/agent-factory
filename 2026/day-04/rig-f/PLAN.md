---
principle: divisor avoidance (minimal repeat period)
category: number theory
principle_part2: minimal wildcard period (residue-class consistency)
category_part2: string processing
---

# Day 4: Perilous Pier

## Approach

A candidate instruction string `s` of length `L` prints the barcode by repeating `s`; position `i` of the
barcode receives color `s[i mod L]`. A choice of `L` is feasible iff there is an assignment of colors
to the `L` instruction slots such that every legible position `i` gets `barcode[i]`. Two legible
positions `i < j` conflict when `barcode[i] != barcode[j]`; they can only both be satisfied if they
do not share a slot, i.e. `L` does **not** divide `j - i`. Feasibility of `L` therefore depends only on
the set of "bad" differences `D = { j - i : i < j legible, barcode[i] != barcode[j] }`:
`L` is feasible iff no `d` in `D` is a multiple of `L`.

The answer for a barcode of length `N` is the smallest positive integer `L` with `L` not dividing any
bad difference. Since every bad difference satisfies `0 < d <= N - 1`, `L = N` is always feasible, so
the answer is at most `N` and always exists. Equivalently, sieve the multiples of every bad
difference up to `N` to mark infeasible lengths, then take the first unmarked length. The total
answer is the sum of this minimum over all barcodes.

## Input

The file `input.txt` in the working directory, one barcode per line. Each line is parsed into
`Vec<Option<u8>>`: a color byte (`r`, `o`, `y`, `g`, `b`, `v`) becomes a small color index
(`0..=5`, via a lookup table), and `?` becomes `None`. Lines are stripped of the trailing newline;
empty lines at the end of the file are skipped. The real input has 4006 barcodes of length at most
8.

## Data structures

- Per barcode: `Vec<Option<u8>>` of legible colors by position (from the parser).
- Per barcode: `blocked: Vec<bool>` of length `N + 1`, where `blocked[L]` means some bad
  difference is a multiple of `L` (a sieve).
- Global: a `u64` running total.

## Algorithm

For each barcode of length `N`:

1. Collect legible positions with their color indices.
2. For every pair `i < j` of legible positions with different colors, let `d = j - i`; mark
   `blocked[L] = true` for every divisor `L` of `d` (equivalently, `L` with `d % L == 0`).
3. The barcode's cost is the smallest `L` in `1..=N` with `blocked[L] == false`; add it to the total.

Cost: step 2 is `O(K^2)` pair checks plus `O(d)` divisor marking per bad difference `d < N`,
at most `O(N^3)` per barcode; with `N <= 8` and 4006 barcodes this is well under a million
operations, effectively instant. Memory is `O(N)` per barcode.

## Edge cases

- Fully illegible barcode (`???`): no bad differences, so `L = 1` (any color) — matches the example.
- No two legible positions of different colors (e.g. `??b?????`, or all-`?`-but-one): `L = 1`.
- Single-character barcode (`?` or a color): `L = 1`.
- All legible positions the same color, e.g. `bbb`: `L = 1`.
- Conflicts at every smaller length: the answer falls back to `L = N` (e.g. a barcode whose legible
  positions are pairwise conflicting at all proper lengths), which the sieve never marks since every
  bad difference is `< N`.
- Unknown positions impose no constraint: a color at a `?` slot is unconstrained and any assignment
  is allowed.

## Tests

Tests live in the `common` crate and exercise the library functions directly.

Examples from the puzzle, each tested through `min_instructions(&str) -> usize` (a single-barcode
function, so the puzzle's smaller examples and the real input share the same code path):

| Input | Expected |
| --- | --- |
[puzzle example removed]

The example block as a whole is tested through `total_instructions(&str) -> u64`, which parses a
multi-line input and sums `min_instructions` per line; the puzzle's example block must yield `16`.

Edge cases tested through the same `min_instructions` function: `?` -> `1`, `b` -> `1`, `bbb` -> `1`,
`??` -> `1`.

## Part 2

### What changes in the design

Part 2 reveals that the document is not a list of barcodes but a single barcode: the newlines are
spurious and must be removed, leaving one barcode of length `N = 20000` (4006 input lines;
13401 `?` and 6599 legible colors). The printer semantics and the feasibility rule are unchanged
from Part 1: an instruction length `L` reproduces the barcode iff no two legible positions with
different colors are congruent modulo `L`, i.e. iff every residue class modulo `L` is
monochromatic. What changes is only how feasibility is tested: Part 1's per-barcode solver
enumerates legible pairs and marks divisors, which is quadratic in the legible pairs and cubic in
`N`, so it cannot run on a 20000-character barcode.

### Approach

For each candidate `L = 1..=N`, scan the positions once and record the first color seen in each
residue class modulo `L`; a second, different color in the same class contradicts `L`. The first
candidate that survives the scan is the answer. `L = N` is always feasible (every residue class is
a single position), so the search always terminates.

### Input

`joined_instructions(document: &str) -> usize` takes the raw document, removes every whitespace
character (the spurious newlines, and a trailing newline if present), and solves the resulting
single barcode with the shared core. The real document yields `N = 20000`.

### Data structures

- Parsed colors: `Vec<u8>` of length `N`, one entry per position; `0..=5` for `r`, `o`, `y`, `g`,
  `b`, `v` and `6` (a `WILD` sentinel) for `?`.
- Per candidate `L`: `first_color: Vec<u8>` of length `L`, where `6` means "no legible color seen
  in this residue class yet".

### Algorithm

`fewest_instructions(colors: &[u8]) -> usize`, shared with Part 1:

1. For `L` in `1..=N`: run the residue scan; return the first `L` that completes without a
   contradiction. (An empty barcode returns `0`.)
2. The scan for a given `L`: for each position `i` with a legible color `c`, let `r = i mod L`; if
   `first_color[r]` is unset, store `c`; if it holds a different color, `L` is infeasible.

Cost: the scan is `O(N)` per candidate `L` with early exit. A rejected `L` is rejected at its first
same-residue conflict, and no two positions share a residue class before position `L`, so every
rejected candidate visits at least `L` positions: the total work is `O(sum_{L<L*} L) = O(L*^2)`,
where `L*` is the answer. For the real input `L* = [answer]`, so about `3.7 x 10^6` scanned positions,
a few milliseconds. The absolute worst case is `O(N * L*) <= O(N^2) = 4 x 10^8` simple steps, still
well under a second.

### Edge cases

- Trailing newline or blank lines: removed by the whitespace filter; they add no positions.
- Empty document: the barcode is empty, and the cost is `0` (no instructions are needed).
- All-`?` barcode: no constraints, so `L = 1` (any instruction reproduces it).
- Single-character barcode: every candidate `L` gives one residue class per position, so `L = 1`.
- A document that is already a single line (no newlines): identical to a Part 1 barcode of that
  length.
- The puzzle's Part 2 example document: `16`.

### Tests

The Part 2 examples use a different barcode (the joined example document) than the real input, so
they are tested through `joined_instructions(&str)`, the function that takes the document
parameter; the binary passes the real document to the same function.

| Input | Expected |
| --- | --- |
[puzzle example removed]
[input removed]
| `"b\n"` | `1` |
| `"rg\nb\n"` (joined `rgb`) | `3` |
| `"\n"` (empty barcode) | `0` |

## Self-test

Build order was red then green: the nine tests above were written first against stubs and failed
(`cargo test -p common`: `0 passed; 9 failed`); after implementing the solver they pass
(`cargo test`: `9 passed; 0 failed` for `common`, binary target `0 passed`).

Runs performed:

- `cargo test --offline` (whole workspace): all 9 `common` tests pass; ~36 ms after compilation.
- `cargo run --release --offline` on `input.txt` (copied from `/puzzle/input.txt`): prints
  `[answer]` followed by a single newline and nothing else (`od -c` confirms the bytes `7 9 0 2 \n`);
  ~18 ms for the run itself, ~0.20 s release build on first compile.
- Independent cross-check: a separate brute-force checker that tries every instruction length
  `L = 1..N` and checks slot consistency directly (no divisor reasoning) also totals `[answer]`.

Where the build departed from the plan:

- The plan's original Algorithm step said to mark every *multiple* of a bad difference; the correct
  rule is to mark every *divisor* (`L` infeasible iff `L` divides `d`). The implementation first
  followed the plan's wording and failed 5 of the 9 tests; both the plan and the code were corrected
  to divisor marking before the green run.
- The workspace is virtual (`common` plus `day04` binary packages under `/work`), so that a plain
  `cargo test` runs the library tests as well as the binary target.
- `min_instructions` guards the empty-string case (returns `0`) although the puzzle input has no
  empty barcodes; `total_instructions` skips empty lines.

### Part 2 runs

Build order was red then green for Part 2 as well: the four Part 2 tests above were added first
and `cargo test` failed to compile (`error[E0425]: cannot find function joined_instructions`, six
errors, no tests run); then `joined_instructions` and the shared residue-class core were written
and every test passes.

Runs performed:

- `cargo test --offline` (whole workspace): all 13 `common` tests pass (9 Part 1 + 4 Part 2), with
  no compiler warnings; ~0.10 s wall clock including compilation.
- `cargo run --release --offline` on `input.txt` (copied from `/puzzle/input.txt`): prints `[answer]`
  followed by a single newline and nothing else (`od -c` shows the bytes `1 9 2 8 \n`); the release
  binary itself runs in ~4 ms, and `joined_instructions` on the 20000-character barcode takes ~3 ms.
- Part 1 regression: `total_instructions(input)` still returns `[answer]` after the shared core
  replaced Part 1's divisor marking.
- Independent cross-checks, all agreeing on `[answer]`: (a) direct enumeration of every conflicting
  legible pair (`O(N^2)`, ~0.26 s) to mark the bad differences, then the smallest `L` with no bad
  multiple; (b) the same bad-difference set computed with bitset shifts instead of pair
  enumeration; (c) the puzzle's joined Part 2 example (`rro???g?g...r??v?r`) solved through
  `min_instructions` gives `16`, as the puzzle states.

Where the build departed from the plan:

- Part 1's divisor-marking solver was replaced by the equivalent residue-class scan (the Part 2
  core) so that both parts share one implementation; the Part 1 answer is unchanged (`[answer]`), and
  the Part 1 Algorithm section above describes the divisor rule that the scan implements
  equivalently.
- The binary now prints the Part 2 answer only (Part 1 remains available as `total_instructions`).
- The parser now stores `?` as the `WILD` sentinel (`6`) in a `Vec<u8>` (Part 2's data
  structure) instead of the `Option<u8>` of the original Part 1 build.
