---
principle: smallest period of a string with wildcards
category: string processing
principle_part2: smallest wildcard period via divisors of conflicting-pair distances
category_part2: string processing
---

# Day 4, part 1: Perilous Pier

## Approach

The printer repeats an instruction list of length `p` and cuts it off at the barcode's length `n`,
so it prints `s` exactly when every position `i` gets instruction `i mod p`. A list of length `p` exists
iff, for every residue class `r` in `0..p`, the known (non-`?`) colours at positions `r, r+p, r+2p, …`
are all the same colour. (`?` in a class can take that colour. A class with only `?` can take any colour.)
The answer for one barcode is the smallest such `p` in `1..=n`. `p = n` always works because
every class has one position, so the search always ends. The puzzle answer is the sum over all barcodes.
Compatibility is **not transitive** (`r ? g`: `r~?` and `?~g` but `r≁g`), so checking only
neighbours `s[i]` vs `s[i-p]` is wrong. Each class has to be checked as a whole against the first
known colour seen in it.

## Input

- Read the whole file as `&str`. Split with `str::lines()`, which also strips a trailing `\r`, then `trim()` each line.
- Skip empty lines. The real input has none, but a trailing newline or blank line must not count as a barcode.
- Each line becomes a `Vec<u8>` of its bytes. Allowed bytes are `r o y g b v ?`. Any other byte gives
  `Err(String)` naming the line and character, so bad input does not lead to a silently wrong sum.
- `parse(input: &str) -> Result<Vec<Vec<u8>>, String>`.
- The real input has 4006 lines of length 2–8, with no blank lines.

## Data structures

- `Vec<Vec<u8>>` for the barcodes, with `b'?'` as the wildcard.
- While checking one period: `Vec<Option<u8>>` of length `p` (`slot[r]` = the colour fixed so far for class `r`).
  At these sizes a fixed array would also do. The `Vec` keeps it general.

## Algorithm

1. `fits_period(code: &[u8], p: usize) -> bool`: `slot = vec![None; p]`. For each `(i, c)` with `c != b'?'`:
   if `slot[i % p]` is `None`, set it to `Some(c)`. If it holds another colour, return `false`. At the end return `true`.
2. `min_instructions(code: &[u8]) -> usize`: the first `p` in `1..=code.len()` with `fits_period(code, p)`.
   An empty code (never produced by `parse`) returns 0.
3. `solve(input: &str) -> Result<usize, String>`: parse, then sum `min_instructions` over all barcodes.
4. Binary: read `input.txt` from the working directory, call `solve`, print the number alone.

Cost: O(n²) per barcode, with n ≤ 8, so ≤ 64 steps × 4006 lines ≈ 2.6·10⁵ operations. This runs in microseconds.

## Edge cases

- Fully illegible barcode (`???`) → 1. Every class is all-wildcard, so `p = 1` fits.
- Barcode with all positions distinct and known (`rg`) → `n`. Only `p = n` fits.
- Wildcards are non-transitive: `r?g` → 3, not 1 (class `{r,?,g}` conflicts) and not 2 (class `{r,g}` conflicts).
- Partial final repetition: the period need not divide `n` (`rgbrgbrgbr` → 3).
- Trailing newline, blank lines and CRLF line endings: ignored or stripped.
- Characters outside `roygbv?`: parse error.
- Length-1 barcode (`r`) → 1.

## Tests

The puzzle's examples come first. All tests use the same function as the real puzzle. There are no differing parameters.

| # | Function | Input | Expected |
|---|----------|-------|----------|
[puzzle example removed]
[input removed]
[input removed]
| 9 | `min_instructions` | `rg` | 2 |
| 10 | `min_instructions` | `r` | 1 |
| 11 | `fits_period` | [puzzle example removed], p = 4 → false (class 3 has `v`,`y`); p = 5 → true | false / true |
| 12 | `solve` | `rgb\r\n\r\n???\r\n\n` (CRLF + blank lines) | `Ok(4)` |
| 13 | `parse` | `rgx` | `Err(_)` |

## Part 2

**What changes.** All newlines are removed and the whole document becomes *one* barcode. The question is still the
smallest valid period, but now n = 20000 (the real input is 4006 lines, 20000 symbols, 13401 of them `?`, 6599 known).

**Approach.** Two positions `i < j` land in the same residue class for period `p` exactly when `p | (j − i)`.
A class is bad iff it holds two *different* known colours, so period `p` is invalid iff some pair `i < j` with
known colours `s[i] ≠ s[j]` has `p | (j − i)`. (This is the whole-class check from part 1 restated pairwise. Taking
any two distinct colours in a bad class gives such a pair, so non-transitivity is handled.) So:

1. Mark every *conflict distance*: `bad[d] = true` when some known pair at distance `d` has different colours.
2. The answer is the smallest `p` in `1..=n` such that no multiple `p, 2p, 3p, … < n` is marked. `p = n` always
   works because no distance reaches `n`.

**Input.** `join_barcode(input: &str) -> Result<Vec<u8>, String>` reuses `parse` (same validation, `\r`/blank-line
handling, `trim`) and concatenates the lines in order. Nothing else in the input format changes.

**Data structures.**
- `Vec<(usize, u8)>`: the known positions and their colours, in index order (about 6.6k entries).
- `Vec<bool>` `bad` of length `n`, indexed by distance.

**Algorithm.**
- `conflict_distances(code: &[u8]) -> Vec<bool>`: collect the known positions. For each pair `a < b` in that list, if the colours
  differ, set `bad[pos_b − pos_a] = true`. That is ≈ 6.6k²/2 ≈ 2.2·10⁷ cheap steps.
- `min_instructions_fast(code: &[u8]) -> usize`: build `bad`, then for `p` in `1..=n` return the first `p` with
  `(p..n).step_by(p)` all unmarked. The sieve costs at most Σ n/p ≈ n ln n ≈ 2·10⁵ steps. Empty code → 0, like part 1.
- `solve_part2(input: &str) -> Result<usize, String>` = `min_instructions_fast(&join_barcode(input)?)`.
- The binary now calls `solve_part2`. Part 1's `solve` and its tests stay in the library.

The part 1 `min_instructions` (O(n) per candidate `p`) would also be correct, but its worst case is O(n²) = 4·10⁸ steps
at this size. It is kept as a brute-force oracle for cross-checking the fast version in tests.

**Edge cases (part 2).**
- Line breaks may split a period anywhere, so lines are concatenated with no separator. `\r` and blank lines
  contribute nothing.
- An all-`?` document → 1. A document with no known pair conflict → 1.
- Empty document → 0, with no panic on an empty `bad`.
- Non-transitivity across the join (`r` / `?` / `g` on three lines → `r?g` → 3).
- The answer may equal `n` when every known pair conflicts at all distances that matter. This is covered by the `p = n` fallback.

**Tests (part 2).** The puzzle's example comes first. It uses the same functions as the real input, with no differing parameter.

| # | Function | Input | Expected |
|---|----------|-------|----------|
[puzzle example removed]
| 17 | `solve_part2` | `r\n?\ng\n` (non-transitive across lines) | `Ok(3)` |
| 18 | `solve_part2` | `rg\r\n\r\nr?\r\n` (CRLF + blank line → `rgr?`) | `Ok(2)` |
| 19 | `solve_part2` / `min_instructions_fast` | `""` / `b""` | `Ok(0)` / 0 |
| 20 | `conflict_distances` | `r?gr` | marked distances {2, 1}: `[false, true, true, false]` (r–g at 2, g–r at 1, r–r at 3 not a conflict) |
| 21 | `min_instructions_fast` vs `min_instructions` | 500 deterministic pseudo-random strings (LCG), lengths 1–60, alphabets of 1–3 colours plus a high share of `?` | equal on every string |

## Self-test

- Layout: cargo workspace `/work` with members `common` (library: `parse`, `fits_period`,
  `min_instructions`, `solve`, plus the 13 tests) and `day04`, the only binary. The binary reads `input.txt`, calls `common::solve`
  and prints the sum. No vendored crates were needed.
- Red/green: the 13 tests were first written against stubs and all 13 failed. Implementing `fits_period` and
  `min_instructions` made 10 pass. Implementing `parse` and `solve` made the last 3 (`example_total`,
  `crlf_and_blank_lines`, `rejects_unknown_colour`) pass.
- `cargo test`: 13 passed, 0 failed.
- `cargo run --release` in `/work`, with `/puzzle/input.txt` copied to `/work/input.txt`, printed `[answer]\n` and nothing else (checked
  with `od -c`). Timing: 0.021 s wall through `cargo run` (already built) and 0.002 s for the bare binary.
- Departures from the plan: `fits_period` also guards `p == 0`, returning true only for an empty code, so a
  direct call cannot panic on `% 0`. Clippy and Python are not installed, so there was no lint pass and no independent
  brute-force cross-check. Otherwise the build follows the plan.

### Part 2 self-test

- Layout unchanged: `common` gained `join_barcode`, `conflict_distances`, `min_instructions_fast` and `solve_part2`, plus
  tests 14–21. `day04` is still the only binary and now calls `common::solve_part2`. Part 1's `solve` stays in the library.
- Red/green: tests 14–21 were written against stubs (empty join, all-false distances, `min_instructions_fast` → 0).
  7 of them failed. `part2_empty` passed on the stub, as expected, since the stub already returned 0. Implementing the
  three functions made all 8 pass.
- `cargo test`: 21 passed, 0 failed (13 for part 1, 8 for part 2), with no warnings.
- `cargo run --release` in `/work`, with `/puzzle/input.txt` copied to `/work/input.txt`, printed `[answer]\n` and nothing else (checked with
  `od -c`). Timing: 0.066 s wall through `cargo run` (already built) and 0.046 s for the bare binary, mostly the ≈2.2·10⁷-pair
  conflict scan.
- Cross-check: a temporary test ran the part 1 brute force `min_instructions` on the real joined barcode. It gave [answer], the same as
  `min_instructions_fast`. The test was then removed.
- Departures from the plan: none in the design. The one addition is the real-input brute-force cross-check above, which was not
  a planned test.
