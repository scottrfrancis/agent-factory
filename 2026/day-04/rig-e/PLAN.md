---
principle: minimal period with wildcards
category: string processing
principle_part2: minimal period with wildcards on one joined barcode
category_part2: string processing
---

# Approach

Each barcode is a string of length `n` over `{r,o,y,g,b,v,?}`. Printing it with `k`
instructions means repeating an instruction word of length `k` and truncating it to
length `n`; character `i` of the output is `instr[i mod k]`. A `?` in the barcode can
be matched by any color, so an instruction length `k` is feasible exactly when every
two *known* positions `i`, `j` with `i ≡ j (mod k)` carry the same color. For each
barcode we scan `k = 1, 2, …, n` and return the first feasible `k` (`k = n` always
works, since then every residue class holds a single position). The answer is the sum
of these minima over all barcodes. This needs no search, no number theory, and no
crates — just a per-residue consistency check.

# Input

`input.txt`, one barcode per line, read to a `String` with `std::fs::read_to_string`,
split with `.lines()`, each line `trim`med and kept as a `&str` of ASCII chars.
Lengths are 2–8 on the real input (4006 lines, no empty ones); empty lines, if any,
are skipped as they cannot be real barcodes.

# Data structures

- The barcode under test: `&[u8]` (bytes of one line, `?` = wildcard).
- During a feasibility check for a given `k`: `Vec<Option<u8>>` of length `k`,
  mapping residue class `i mod k` to the color already pinned for that class
  (`None` = free).

# Algorithm

`min_instructions(barcode: &[u8]) -> usize`:

1. Let `n = barcode.len()`.
2. For `k` in `1..=n`:
   - Fresh `classes = vec![None; k]`.
   - For each index `i` with `barcode[i] != b'?'`:
     - If `classes[i % k]` is `None`, set it to `barcode[i]`.
     - Else if it differs from `barcode[i]`, `k` is infeasible; try next `k`.
   - If the scan finishes with no conflict, return `k`.
3. Unreachable (step 2 always returns at `k = n` at the latest).

Cost per barcode: `O(n²)` worst case (residue check `O(n)` per candidate `k`,
at most `n` candidates), with `n ≤ 8` here, so ≤ 64 comparisons per line. For
4006 lines that is well under a millisecond of work; total runtime is dominated
by I/O. No parameter differs between the example and the real puzzle — the same
function runs both.

# Edge cases

- Fully illegible barcode (`???`): `k = 1` is immediately feasible (no conflicts),
  and the puzzle says the minimum is `1` — matches.
- Truncation: `k` need not divide `n` ([puzzle example removed] → `vr` repeated → `vrv`); the residue
  check handles this naturally since output position `i` uses `instr[i mod k]`.
- A single known color anywhere (`??b?????`): `k = 1` feasible if all known chars
  are identical.
- All-different colors force `k = n` (e.g. `rb` → 2); termination is guaranteed.
- `?` characters never create conflicts no matter their residue class.
- Empty/whitespace-only lines in the file: skipped, not counted as barcodes.

# Tests

Puzzle examples (each line → minimum instructions, via `min_instructions`:

[puzzle example removed]

Plus the example aggregate: `total_instructions` on the six lines above → 16.

Extra sanity checks:

- `rb` → 2 (two conflicting colors, no wildcard)
- `rr` → 1 (repeated same color)
- `b` → 1 (single char)
- `?` → 1 (single wildcard)

# Self-test

- `cargo test`: 12/12 pass (6 per-line example tests, 1 example total test, 5 sanity
  tests), after first failing 12/12 against `todo!()` stubs (red → green).
- `cargo run --release` from `day04/` (with `input.txt` copied next to it) prints
  `[answer]` on a single line and nothing else (verified with `od -c` and `wc -l`).
- Wall time of the release run including compilation: ~0.19 s (computation itself
  sub-millisecond).
- Departures from plan: none. The build uses only `std` (no vendored crates were
  needed), exactly one binary (`day04`) plus the shared `common` library, as planned.

## Part 2 self-test

- `cargo test`: 18/18 pass — the 12 part 1 tests plus 6 part 2 tests (puzzle
  example document → 16, join-fidelity against the puzzle's stated 70-char
  barcode, conflict-full-length, blank-line skipping, all-wildcards → 1,
  empty document → 0). Red first: the 6 new tests failed to compile against
  missing `join_lines` / `joined_min_instructions`, then turned green after
  implementation. One red phase was a wrong expectation of my own
  (`rr\nbb` → 4, not 2: `k=2` and `k=3` both collide `r` with `b` in a
  residue class); the implementation was right, the test was fixed.
- `cargo run --release` from `day04/` prints `[answer]` on a single line and
  nothing else (verified with `od -c` and `wc -l`; `wc -l` = 1).
- Cross-checked with an independent Perl implementation using the different
  characterization "`k` is feasible iff it divides no distance between two
  differently-colored known positions" — also prints [answer].
- Wall time of the release run: 0.021 s including startup (joined barcode
  length 20,000; far below the `O(m²)` worst case thanks to early conflict
  exits, as planned).
- Departures from plan: none beyond the corrected test expectation above.

# Part 2

The whole document is *one* barcode with stray newlines, not a list. What
changes versus part 1:

- The *input handling* changes: concatenate the trimmed, non-empty lines in
  file order into a single `Vec<u8>` (20,000 bytes on the real input: 4006
  lines of 2–8 chars). New helpers: `join_lines(input: &str) -> Vec<u8>` and
  `joined_min_instructions(input: &str) -> usize`, which returns `0` for a
  document with no barcode characters at all, otherwise
  `min_instructions(&joined)`.
- The *core algorithm does not change at all*: `min_instructions` is reused
  verbatim, since part 2 is the same minimal-period-with-wildcards problem on
  one long string. Printing repeats the instruction word and truncates to
  20,000 chars, so `k` need not divide the length, exactly as before.
- The binary now prints `joined_min_instructions(&input)` (part 2's answer)
  instead of the part 1 sum.

Cost: worst case `O(m²)` with `m = 20000` (4×10^8 residue operations if every
candidate `k` scanned all `m` positions), but every infeasible `k` aborts at
its first conflicting residue class — with ~10^4 known characters a conflict
surfaces after a handful of positions — so the real cost is far below the
bound; even the true worst case is about a second in release mode. No
parameter differs between the part 2 example and the real puzzle.

## Part 2 edge cases

- Empty document / only blank lines → 0 (there is nothing to print).
- Document whose every character is `?` → 1 (any single instruction works),
  same rule as part 1, just at a larger length.
- Lines are trimmed before joining, so stray spaces cannot enter the barcode.
- The joined barcode can be much longer than any instruction period; output
  truncation at length `m` is identical to the per-line case.

## Part 2 tests

- Puzzle example: the 14-line document
[puzzle example removed]
  `joined_min_instructions` → **16**.
- Join fidelity: `join_lines` on that document yields exactly the puzzle's
  stated barcode
[input removed]
[input removed]
[input removed]
- `"rr\n\nbb\n"` (blank line) → joined `rrbb` → 2: blank lines are skipped.
- `"??\n??"` → 1 (all wildcards over two lines).
- `""` → 0 (empty document).
