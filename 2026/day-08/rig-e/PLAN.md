---
principle: direct simulation of an iterative string extension
category: string processing
principle_part2: recursive position reduction by inverting triangular numbers
category_part2: number theory
---

# Approach

Simulate the extension algorithm exactly as described: starting from the seed,
repeatedly take the window of `N` letters beginning at the `N`th letter (1-indexed)
of the current string, reverse it, and append it to the end, with `N` counting up
from 1 by one each step. Stop as soon as the string is long enough to contain the
password (`len >= start + length - 1`), then slice out the password window.
Each step reads only positions that already exist before the append, so appending
the reversed window character-by-character while reading from the front of the
same vector is safe. At the input's size (~1688 letters needed, ~58 steps) the
whole thing is microseconds of work; no cleverness is required.

# Input

Three-line text file `input.txt` in the working directory:

```
[input removed]
[input removed]
[input removed]
```

Parsed by splitting each line once on `": "` and keeping the value part, into:

- `seed: String` — the letters after `Seed: `.
- `start: usize` — 1-indexed password start position.
- `length: usize` — password length in letters.

# Data structures

- `Vec<u8>` holding the extended string (input is ASCII letters, one byte each).
- The parsed parameters in a small `Params { seed, start, length }` struct.

# Algorithm

`common` crate functions:

- `parse(input: &str) -> Params`
- `extend_step(s: &mut Vec<u8>, n: usize)` — one step: for `i` in
  `(n-1..2*n-1).rev()`, push `s[i]` (copies window at 1-indexed positions
  `n..=2n-1`, reversed, to the end).
- `extend_n(seed: &str, steps: usize) -> String` — helper that runs a fixed
  number of steps (used by the trace tests; also demonstrates the step loop).
- `solve(seed: &str, start: usize, length: usize) -> String`:
  1. `s = seed` as `Vec<u8>`; `n = 1`.
  2. While `s.len() < start + length - 1`: `extend_step(&mut s, n)`; `n += 1`.
  3. Return `s[start-1 .. start-1+length]` converted to a `String`.

The binary `day08` reads `input.txt`, calls `parse` then `solve`, and prints the
password and nothing else.

Cost: the needed length `L = start + length - 1` is reached after
`N ≈ sqrt(2L)` steps (length grows as `seed_len + N(N+1)/2`); total work is
`O(L)` time and space. For the real input `L = 1688`, `N = 58` steps.

# Edge cases

- Stop condition is inclusive: when the string is *exactly* long enough after a
  step, that step's last letter(s) may be part of the password (e.g. length 1 at
  a position equal to a post-step length).
- Password window may lie entirely inside the region appended by the final step
  (true for the real input: positions 1673..1688, string ends at 1719).
- Positions are 1-indexed; converting to slices subtracts 1.
- Step `N` reads positions `N..=2N-1`; with seed length `s >= 2` these always
  exist (length before step `N` is `s + N(N-1)/2 >= 2N-1`). Both given inputs
  satisfy this; a 1-letter seed would be invalid and may panic.
- Non-letter / multibyte input is not expected; bytes suffice for ASCII letters.

# Tests

1. **Puzzle example (primary):** `solve("abcde", 60, 8)` → `"dceacbed"`.
2. **Step trace:** from seed `"abcde"`, the running string equals the puzzle's
   diagram after each step — `extend_n("abcde", 1)` → `"abcdea"`,
   step 2 → `"abcdeacb"`, step 3 → `"abcdeacbedc"`,
   step 5 → `"abcdeacbedccaedebcae"`, step 10 →
   `"abcdeacbedccaedebcaecdebcaaccdebcdeaccdebbedeaccdeacbedeaccd"`, step 11 →
   `"abcdeacbedccaedebcaecdebcaaccdebcdeaccdebbedeaccdeacbedeaccdceacbedeacc"`.
3. **Exact-fit stop edge case:** `solve("abcde", 60, 1)` → `"d"` (after step 10
   the string is exactly 60 letters long, its 60th letter is `d`).
4. **Password inside final append:** `solve("abcde", 64, 8)` → `"cbedeacc"`
   (needs step 11, window lies in the freshly appended tail; the last 11 letters
   of the step-11 string are `ceacbedeacc`, positions 64..71 are `cbedeacc`).
5. **Parsing:** `parse` on the example block yields `("abcde", 60, 8)`; on the
   real input block yields `("wfcvhqpj", 1673, 16)`.

Tests live in `common` (library) unit tests; the binary only wires input to
`solve`.

# Part 2

## What changes

[puzzle example removed] is added to "Password start". The needed string length
becomes ~10^14 letters (needing ~1.4·10^7 steps), so the part-1 simulation is
infeasible in time and space. Parsing, the step rule and the password reading
rule are unchanged; only the way we reach far-out letters changes.

## Approach (part 2)

Invert the extension instead of simulating it. Let `s = seed_len` and
`L(N) = s + N(N+1)/2` be the string length after step N (triangular growth).
Step N appends positions `L(N-1)+1 ..= L(N)`, and the `k`-th appended letter
(1-indexed `k = p - L(N-1)`) is the reversed copy of position `2N - k`. So for
any position `p > s`, with N the unique step such that `L(N-1) < p <= L(N)`:

    S[p] = S[p'],  where p' = 2N + L(N-1) - p,  N <= p' <= 2N-1 < p  (for s >= 2)

Since `p' < p` and roughly `p' <= 2*sqrt(2p)`, the recursion shrinks positions
doubly exponentially: ~5 levels suffice for p ~ 10^14. The base case
`p <= s` reads the letter straight from the seed. Each of the 16 password
positions is resolved independently; total cost is microseconds.

## Data structures (part 2)

None beyond `u64` scalars (positions reach ~10^14 + 1688, well within u64;
N stays under ~1.5·10^7). No big string is ever built.

## Algorithm (part 2)

New `common` functions:

- `len_after(seed_len: u64, n: u64) -> u64` — `seed_len + n*(n+1)/2`.
- `step_of(seed_len: u64, p: u64) -> u64` — the smallest `n >= 1` with
  `len_after(seed_len, n) >= p`, found by pure-integer binary search
  (exponential range expansion, then bisection; no floats).
- `letter_at(seed: &str, p: u64) -> u8` — while `p > seed_len`, replace
  `p` by `2*step_of(seed_len,p) + len_after(seed_len, step_of(seed_len,p) - 1) - p`;
  then return `seed[p-1]`.
- `solve_part2(seed: &str, start: u64, length: u64) -> String` — map
  `letter_at` over `start .. start+length` and collect.

The binary adds `const PART2_OFFSET: u64 = 100_000_000_000_000` to the parsed
start and prints `solve_part2`'s result (and nothing else).

Cost per position: `O(depth * log N_max)` with `depth ~ 5` and
`log2 N_max ~ 25` — trivial.

## Edge cases (part 2)

- Position exactly at a step boundary `p = L(N)` must map to `p' = N` (not
  step N+1): `step_of` returns the *smallest* N with `L(N) >= p`.
- Positions inside the seed (`p <= s`) are read directly.
- All arithmetic in u64; `mid*(mid+1)/2` stays far below u64 overflow.
- Termination: `p' < p` whenever `s >= 2` (holds for both inputs).

## Tests (part 2, test-first)

6. **Part 2 puzzle example:** `solve_part2("abcde", [puzzle example removed], 8)`
   → `"edebcaac"`.
7. **Cross-check against direct simulation:** with `s63 = extend_n("abcde", 632)`
   (length 200033), `letter_at("abcde", p) == s63[p-1]` for every
   `1 <= p <= 200000` — covers step boundaries, seed reads and many levels of
   recursion.
8. **Part 1 consistency:** `solve_part2("wfcvhqpj", 1673, 16)` →
   `"[answer]"` (the known part-1 answer from the same input).
9. **Seed passthrough:** `letter_at("abcde", 1..=5)` → `a, b, c, d, e`.

# Self-test

- `cargo test` — 10/10 library tests pass (6 part-1 + 4 part-2), 0.06 s debug;
  `cargo test --release` 10/10 in 0.01 s (plus empty binary/doc suites).
- `cargo build --release` — 0.29 s, no warnings.
- `cargo run --release` (cwd `/work`, reads `input.txt` copied from
  `/puzzle/input.txt`) — prints `[answer]` and nothing else
  (verified byte-exact with `od -c`), 0.019 s.
- Part 1 self-test record (superseded): part-1 binary printed
  `[answer]`; cross-checked with an awk simulation (58 steps, final
  length 1719).
- Part 2 cross-check: an independent Perl reimplementation of the position
  reduction agrees on the part-1 example (`dceacbed`), the part-2 example
  (`edebcaac`), the part-1 real answer (`[answer]`) and the part-2
  real answer (`[answer]`). Inside Rust, `letter_at` was checked
  exhaustively against the direct simulation for the first 200,033 letters.
- Departures from the plan: none functional. No external crates were needed
  (std-only); part 2 adds pure-integer u64 math to `common` and a
  `PART2_OFFSET` constant in the binary, exactly as the Part 2 section
  describes. Tests 6–9 were written before the implementation (red: 4
  failures on `unimplemented!()`), then the code was written (green: 10/10).
