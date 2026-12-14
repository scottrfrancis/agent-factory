---
principle: shortest wildcard-compatible period
category: string processing
principle_part2: smallest feasible period by early-abort residue scan
category_part2: string processing
---

# Plan: Day 4 — Perilous Pier (part 1; part 2 in the `Part 2` section below)

## Approach

A printer instruction list of length `p` produces the barcode `pattern[i mod p]` for
`i = 0..n-1`; the tail of the last repetition is cut off, so `p` need not divide `n`.
Two positions of the barcode are therefore *forced to be the same colour* exactly when
their indices are congruent modulo `p`, i.e. when `p` divides their distance.

So a length `p` is feasible iff every residue class mod `p` contains at most one distinct
*known* colour (`?` matches anything and constrains nothing). The answer for one barcode is
the smallest feasible `p` in `1..=n`; `p = n` is always feasible because each class then holds
a single position. The puzzle answer is the sum of these minima over all lines.

Equivalently — and this is the form used for the check — let `D` be the set of distances
`j - i` for every pair of positions holding two *different* known colours. Then `p` is
feasible iff `p` divides no element of `D`. We scan `p` upward from 1 and stop at the first
`p` whose multiples avoid `D`.

## Input

`input.txt` in the working directory: one barcode per line, no header, trailing newline.
Bytes are only `r o y g b v ?`; lengths in the real input are 2..8, 4006 lines.

- `common::parse_barcode(line: &str) -> Vec<u8>` — the line's bytes, unknown = `b'?'`
  (constant `common::UNKNOWN`); non-alphabet bytes (e.g. `\r`) are rejected with an error.
- `common::parse_barcodes(text: &str) -> Vec<Vec<u8>>` — one entry per non-empty line,
  blank lines skipped.

## Data structures

- A barcode is a `Vec<u8>` of colour bytes; no other decoding is needed.
- `conflict_dist: Vec<bool>` of length `n` (index `d` = "some conflicting known pair is
  `d` apart"), rebuilt per barcode; plus a `Vec<usize>` of the known positions used to
  build it.
- Nothing is cached across barcodes; the running total is a `u64`.

## Algorithm

1. Read the file, split into lines, parse each non-empty line to `Vec<u8>`.
2. For each barcode of length `n`:
   a. For every pair `i < j` of known positions with different colours, set
      `conflict_dist[j - i] = true`. (`O(n²)` pairs, `n ≤ 8` here.)
   b. For `p` in `1..=n`, `p` is feasible iff no multiple of `p` below `n` is flagged in
      `conflict_dist`. Return the first feasible `p`. (`O(n log n)` over all `p`.)
3. Sum the minima and print the total.

Cost: `O(n²)` time and `O(n)` extra space per barcode with `n ≤ 8`, i.e. about
`4006 · 64` pair tests — microseconds in total. (An equally simple alternative is a direct
per-residue-class scan keeping the first known colour seen in each class; the divisor form is
used because it makes the "cut-off tail" and `?` handling obviously correct.)

## Edge cases

- Fully illegible barcode (`???`) — no conflicting pair, so `p = 1`, matching the text.
- `p` that does not divide `n` ([puzzle example removed] → 2, [puzzle example removed] → 5): allowed, the final repetition is
  truncated; the scan over `1..=n` naturally covers it.
- Known colours that repeat with a partial period ([puzzle example removed] → 4) — a divisor of `n` is not
  required and neither is a period of the whole string.
- Two different known colours sitting in the same residue class even though `?`s separate
  them (`r?r?v`): caught by pair distances, which is why the rule is stated over pairs and
  not over neighbours-in-class (comparing only `i` with `i - p` would miss them).
- Single-character barcode → 1. `p = n` fallback → never exceeds the barcode length.
- Empty/whitespace lines are skipped, not counted as cost 0 barcodes.

## Tests

Unit tests in `common` against `min_instructions(&str)` (the function that takes the barcode,
so puzzle examples of any length go through it) and `total_instructions(&str)` for sums.

| test input | expected |
| --- | --- |
[puzzle example removed]
| the 6-line example block | total `16` |

Extra checks:

| test input | expected |
| --- | --- |
| `r` | `1` (shortest possible barcode) |
| `??` | `1` |
| `ro` | `2` |
| `rrrr` | `1` |
| `roror` | `2` (partial period, `p` does not divide `n`) |
| `rorov` | `5` (conflict at every `p < n`, falls back to `n`) |
| `r?r` | `1` (different values separated by a `?` gap must still be caught) |
| `r?r?v` | `3` (`p=1` and `p=2` blocked by the `r`/`v` distance 4, `p=3` clean) |
| `b??b??b` | `1` (repeated identical known colours) |

## Part 2

The document is not a list of barcodes: it is **one** barcode whose 20 000 colour bytes were
split over 4 006 lines. Nothing about the feasibility rule changes — `p` works iff every
residue class mod `p` holds at most one distinct known colour — but the object the rule is
applied to is now a single string of length `n = 20 000` (6 599 of them known), and the
answer is that one minimum instead of a sum over 4 006 short lines.

**What changes in the design.**

1. *Input*: instead of `parse_barcodes` (one `Vec<u8>` per non-empty line), part 2 uses
   `parse_giant_barcode(text) -> Vec<u8>`: every whitespace character (`\n`, `\r`, space,
   tab) is dropped and the remaining bytes are validated against `roygbv?`, giving one flat
   `Vec<u8>` of length 20 000. Old line boundaries carry no meaning; positions that were on
   different lines now constrain each other, so the answer is **not** recoverable from part
   1's per-line values (`rr\noo` is `1 + 1 = 2` for part 1 but needs `p = 4`).
2. *Feasibility test*: part 1's `min_for` enumerates all pairs of known positions to build
   `conflict_dist`, which is `O(K²)` — 2.2 · 10⁷ pairs at `K = 6 599` (still only ~46 ms, so
   it is kept as the cross-check oracle). The primary for the giant barcode is the
   per-candidate residue scan `min_for_scan`, promoted from part 1's oracle to the main path:
   it touches each position at most once per candidate `p` and aborts a candidate at the
   first residue class holding two colours, so the real input costs ~2 · 10⁵ byte probes
   (~0.1 ms). `O(p* · n)` worst case = 3.9 · 10⁷ probes, `O(p)` extra space.
3. *Output*: `giant_min_instructions(text) = min_for_scan(&parse_giant_barcode(text))`, and
   the binary prints that single number instead of `total_instructions`.

Feasibility is monotone upwards along divisibility (`p` feasible ⇒ every multiple of `p`
feasible, since a conflict at a multiple of `kp` is also one at `p`), but *not* along the
natural order, so `p` is still found by scanning `1, 2, 3, …` and stopping at the first hit;
no binary search applies. Part 1's functions (`parse_barcodes`, `min_for`,
`total_instructions`) are untouched and still tested.

**Part 2 edge cases**

- Whitespace removal drops the newline that ends the file, and would drop `\r` too; it never
  removes a colour or a `?`.
- Blank lines contribute nothing to the joined string (they hold no bytes to keep).
- The winning `p` need not divide `n`: here `p = 1 928` and `20 000 = 10 · [answer] + 720`, so the
  last repetition is truncated after 720 instructions.
- A conflict can straddle a former line break, which is exactly what makes the single answer
  larger than any individual line's (document `r?` + `?o` joins to `r??o`, which needs 2, while each line alone
  is 1); and a document can be forced all the way up to `p = n`.
- All-wildcard document → 1; empty document → 0 (no position to print).

**Part 2 tests** (via `parse_giant_barcode` / `giant_min_instructions`)

| test input | expected |
| --- | --- |
[puzzle example removed]
[input removed]
| `rr\noo` (each line alone is 1; joined `rroo` conflicts at distances 1, 2 and 3) | `4` |
| `?\n?\n?` (all-wildcard document) | `1` |
| `rr??\n?y?b` (conflict at every `p < n`) | `8` = length |
| `parse_giant_barcode("rro??\\n?g\\n")` | `b"rro???g"` |
| the real `input.txt` | one barcode of length 20 000, minimum `1 928`, with `min_for` (pair/divisor) agreeing with `min_for_scan` |

## Self-test

All commands with the pinned toolchain, offline (`cargo 1.100.0` / `rustc 1.100.0`); the
workspace has no dependencies at all — std only — so none of the vendored crates were needed.

Red phases (each new test seen failing before the code existed):

1. Part 1: `cargo test --offline` against a stubbed library — `0 passed; 15 failed`, every
   puzzle example failing on its own assertion (`left: 0, right: 3`, etc.).
2. Part 2: `cargo test --offline` after appending the part 2 tests and before touching the
   library — `error[E0432]: unresolved imports common::giant_min_instructions,
   common::parse_giant_barcode`, i.e. the whole `common --test day04` suite failed to build.
   A second red came from inside `part2_real_input_is_one_barcode_of_[answer]`, which first
   asserted `joined > total_instructions(..)` and failed (the part 1 *sum* over 4006 lines is
   [answer], far above the joined minimum); the assertion was corrected to compare against the
   largest single-line minimum below and the sum above.

Green phase:

3. `cargo test --offline` — `26 passed; 0 failed` across 5 suites (`common` lib unit tests 0,
   `common` integration `day04` 25, `day04` bin unit tests 0, `day04` integration `run` 1,
   doc-tests 0), in 0.53 s wall (`0.37 s` for the big suite; the `O(K²)` cross-check of the
   giant barcode in debug accounts for most of it).
   Tests beyond the plan's lists: `oracle_agrees_on_every_short_barcode` (exhaustive over all
   9 840 barcodes of length 1..=8 on `r o ?`, divisor rule vs. residue scan),
   `oracle_agrees_on_the_real_input` (same agreement on all 4006 real lines, all six colours,
   and part 1's total pinned to `[answer]`), and `binary_prints_the_answer_alone`, which spawns
   the built binary with `current_dir("..")` and asserts stdout is exactly `[answer]\n` with an
   empty stderr. One planned part 1 test as literally written used `s`, which is not one of
   the six colours; it became `r?r?v` (same shape, same expected `3`).
4. `cargo build --release --offline` — no warnings.
5. `cargo run --release --offline` from `/work` (so `input.txt` is in the working directory) —
   prints exactly `[answer]` on one line and nothing else (verified byte-wise with `od -c`:
   `1 9 2 8 \n`). Part 1's answer, `[answer]`, is now only asserted in the test suite.

Timing: the release binary takes ~1 ms end to end on the 20 000-byte joined barcode
(`real 0.001s`); `cargo run --release` totals 0.023 s wall, almost all process start-up. The
residue scan itself is ~0.1 ms (measured standalone); the `O(K²)` pair/divisor oracle used
only in tests is ~46 ms in release, ~0.3 s in debug.

Where the build departs from the plan:

- `min_for(&[u8])` was split out from `min_instructions(&str)` so the parsed form and the
  parse step stay separately testable; `min_instructions` is just parse + `min_for`.
- `min_for_scan` — introduced in part 1 purely as the independent oracle — is the primary
  path for part 2 rather than a new function; `giant_min_instructions` is
  `parse_giant_barcode` + `min_for_scan`. Its doc comment now says so.
- `parse_giant_barcode` filters `u8::is_ascii_whitespace` (so `\r`, `\t`, spaces as well as
  `\n`) and asserts the remaining bytes are in `roygbv?`, matching `parse_barcode`'s
  assertion-not-`Result` style; the real input holds only `roygbv?\n`, 20 000 bytes of them.
- A copy of the puzzle input lives at `/work/input.txt` (the workspace root, which is the
  working directory used for `cargo run` and for the spawned-binary test); the `day04` binary
  itself only ever reads `input.txt` from its working directory. The integration test pulls
  that copy in with `include_str!("../../input.txt")` so the cross-checks need no file I/O.
