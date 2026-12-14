---
principle: smallest period of a string with wildcards
category: string processing
principle_part2: smallest period of a string with wildcards (one long string)
category_part2: string processing
---

# Day 4: Perilous Pier

## Approach
The printer repeats its instructions, so the printed barcode has period `p` equal to the number of
instructions. A barcode can be printed with `p` instructions if, for every residue `r mod p`, all
known (non-`?`) colors at positions `i ≡ r (mod p)` are equal. The answer for one barcode is the smallest such
`p` in `1..=n`. `p = n` always works, and so does `p = 1` when the barcode is all `?`.

## Input
Read the text. Part 1: each non-empty line, with trailing whitespace trimmed, is one barcode, a `&[u8]`.
Part 2: drop every whitespace byte and join what's left into one `Vec<u8>`.

## Data structures
A `[u8; n]` slice for the barcode, plus a scratch `Vec<u8>` of length `p` that holds the color seen
in each residue class so far (`b'?'` = none yet).

## Algorithm
`min_period(s)`: for `p` in `1..=n`, fill the scratch with `?`. For each `i` with a known `s[i]`, store
it if `slot[i % p]` is `?`. If the slot already holds a different color, reject this `p`. Return the
first `p` that is not rejected. The cost is O(n·p*), at most O(n²). Part 1 has short lines, so it is trivial. In part 2,
n ≈ 20 000, so the worst case is 4·10⁸ cheap steps, under a second in release, and early rejection usually makes it much faster.
`part1` = sum of `min_period` over the lines. `part2` = `min_period` of the concatenation.

## Edge cases
- An all-`?` barcode gives 1. An empty barcode (none expected) gives 0.
- The final line may lack a newline, and lines may end in `\r`. Trim them.
- The period may not divide n. The last copy of the instructions is simply cut off.

## Tests
- `min_period`: `rgbrgbrgbr`→3, [puzzle example removed]→2, [puzzle example removed]→5, [puzzle example removed]→4, `??b?????`→1, `???`→1.
- `part1` on the 6-line example → 16.
- `part2` on the 14-line part 2 example → 16.

## Part 2
Nothing changes in the core function. Only the parsing changes: concatenate all lines into one
barcode and call `min_period` once. The binary prints `part2`.

## Self-test
- `cargo test --offline`: 3 tests pass (`periods`, `part1_example`, `part2_example`). Each failed against stubs first.
- `cargo run --release` in `day04/` (with `input.txt` copied there) prints `[answer]` and nothing else. Wall time is about 0.02 s.
- Departures from the plan:
  - The workspace's existing code solved a different puzzle (an XMAS word search), and there was no PLAN.md. I wrote the whole plan, covering both parts, and replaced the library with `min_period`/`part1`/`part2`.
  - Trimming uses `str::trim`, which handles `\r`.
