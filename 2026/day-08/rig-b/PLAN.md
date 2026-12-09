---
principle: direct simulation of a self-referential string extension (reverse-copy growth)
category: simulation
principle_part2: back-tracing positions through append-only reverse copies (triangular-number inversion)
category_part2: other
---

# Day 8: Word Pass — plan

## Approach

The string only ever grows by appending, so every letter, once written, never
changes: the password is just a slice of a prefix of the infinite sequence.
We therefore simulate the extension literally on a `Vec<u8>` — step N copies
the N bytes at 0-based indices `N-1 ..= 2N-2` in reverse order onto the end —
and stop as soon as the length reaches `start + length - 1` (the 1-based index
of the password's last letter). Then we slice out the password. After `k`
steps the length is `|seed| + k(k+1)/2`, so for the real input
(`start = 1673`, `length = 16`, needs 1688 letters) only about 58 steps and
under 2 KB of memory are needed; no cleverness (e.g. back-tracing positions
through the steps) is required.

## Input

Three lines, `Key: value`, in fixed order:

```
[input removed]
[input removed]
[input removed]
```

`parse(input: &str) -> Result<Params, String>` splits each non-empty line at
the first `": "`, matches the key (`Seed`, `Password start`,
`Password length`), and fills

```rust
pub struct Params { pub seed: Vec<u8>, pub start: usize, pub len: usize }
```

`seed` is the trimmed ASCII letters as bytes; `start` (1-based) and `len` are
parsed as `usize`. Missing/unknown keys or bad numbers give `Err`. Trailing
whitespace / CRLF is trimmed.

## Data structures

- `Vec<u8>` holding the growing string (ASCII letters; reversed copies are
  made into a temporary `Vec<u8>` or via `extend_from_within` + `reverse` of
  the new tail, to avoid aliasing the buffer while reading from it).
- `Params` as above.

## Algorithm

1. `step(s: &mut Vec<u8>, n: usize) -> Result<(), String>`: requires
   `s.len() >= 2n - 1`; appends `s[n-1 .. 2n-1]` reversed. Implementation:
   `let old = s.len(); s.extend_from_within(n-1..2n-1); s[old..].reverse();`
   Cost O(n).
2. `extend_steps(seed: &[u8], steps: usize) -> Result<Vec<u8>, String>`:
   start from the seed, apply steps `1..=steps`. Used to check the example
   diagram step by step.
3. `extend_to(seed: &[u8], min_len: usize) -> Result<Vec<u8>, String>`:
   start from the seed, apply steps `n = 1, 2, …` while `s.len() < min_len`.
   Cost O(min_len) total (each step appends n letters and the loop stops once
   the length passes `min_len`, overshooting by < one step ≈ √(2·min_len)).
4. `password(seed, start, len) -> Result<String, String>`: reject
   `start == 0`; `end = start - 1 + len`; `s = extend_to(seed, end)`;
   return `s[start-1 .. end]` as a `String`.
5. `solve(input: &str) -> Result<String, String>`: `parse`, then
   `password`.
6. Binary: read `input.txt` from the working directory, `solve`, print the
   password alone on one line (errors go to stderr with non-zero exit).

Total cost for the real input: ~1700 byte copies — microseconds.

## Edge cases

- **Start is 1-based** ("60th letter" = index 59).
- **Password fits inside the seed**: zero steps run; slice the seed directly.
- **Password ends exactly at the current length**: `<` (not `<=`) in the
  extension loop so no unnecessary step runs (harmless either way, since
  appending never changes earlier letters).
- **Overshoot**: the last step may make the string longer than needed; only
  the slice matters.
- **Seed too short to proceed**: step N needs `2N-1` letters; with
  `|seed| = 1` step 2 needs 3 letters but only 2 exist. Return an `Err`
  rather than panic. (Any seed of length ≥ 2 never runs out, since
  `L + (N-1)N/2 ≥ 2N-1` for all N when L ≥ 2.) Empty seed is likewise an
  error if any step is needed.
- **`start == 0`** or `len == 0`: `start == 0` is an error; `len == 0`
  returns the empty string.
- Input with trailing newline / CRLF / blank lines: trimmed and skipped.

## Tests

The example's seed/start/length are all part of the input, so no hidden
parameter differs from the real puzzle; the step-by-step checks go through
`extend_steps(seed, steps)` and the password through `password(seed, start,
len)` / `solve(input)`.

1. **Example password via `solve`** — input
   ```
[puzzle example removed]
   ```
   expected `dceacbed`.
2. **Example password via `password(b"abcde", 60, 8)`** → `dceacbed`.
3. **Example diagram, every step via `extend_steps(b"abcde", n)`** for
   n = 1..=11, expected respectively:
   `abcdea`, `abcdeacb`, `abcdeacbedc`, `abcdeacbedccaed`,
   `abcdeacbedccaedebcae`, `abcdeacbedccaedebcaecdebca`,
   `abcdeacbedccaedebcaecdebcaaccdebc`,
   `abcdeacbedccaedebcaecdebcaaccdebcdeaccdeb`,
   `abcdeacbedccaedebcaecdebcaaccdebcdeaccdebbedeaccde`,
   `abcdeacbedccaedebcaecdebcaaccdebcdeaccdebbedeaccdeacbedeaccd`,
   `abcdeacbedccaedebcaecdebcaaccdebcdeaccdebbedeaccdeacbedeaccdceacbedeacc`.
4. **`extend_to(b"abcde", 67)`** stops after step 11: returns the 71-letter
   step-11 string above.
5. **`parse`** of the example gives `seed = b"abcde"`, `start = 60`,
   `len = 8`; parse also accepts a trailing newline and CRLF.
6. **Password inside the seed**: `password(b"abcde", 2, 3)` → `bcd`
   (no steps).
7. **Password ending exactly at a step boundary**: `password(b"abcde", 1, 6)`
   → `abcdea` (one step).
8. **Seed too short**: `password(b"a", 1, 10)` → `Err`.
9. **`start == 0`** → `Err`; `len == 0` → `Ok("")`.
10. **Length formula**: `extend_steps(b"wfcvhqpj", k).len() == 8 + k(k+1)/2`
    for k = 0..=60.

## Part 2

### What changes

The start moves up by `OFFSET = 100_000_000_000_000` (10^14). The string
would need ~10^14 letters (~1.4·10^7 steps), i.e. 100 TB — direct simulation
is out. But every appended letter is a copy of one *earlier* letter, so a
position can be traced back through the steps until it lands in the seed.
No string is built at all; each password letter costs a handful of O(1)
mappings.

### Position arithmetic (0-based positions, `L = |seed|`, `T(k) = k(k+1)/2`)

- After `k` steps the length is `L + T(k)`, so step `k`'s block occupies
  `[L + T(k-1), L + T(k))`.
- For a position `p >= L`, let `q = p - L`. The block holding it is the
  smallest `k` with `T(k) > q` (`tri_root(q)`), and its offset in the block is
  `j = q - T(k-1)` (`0 <= j < k`).
- Step `k` copied 0-based indices `k-1 ..= 2k-2` in reverse, so offset `j` is
  the letter at index `2k-2-j`.
- Validity: step `k` can only run if the string already had `2k-1` letters,
  i.e. `L + T(k-1) >= 2k-1`; otherwise return `Err` (same rule as `step` in
  part 1 — only bites for `L <= 1`). Given that, the source `2k-2-j` is
  strictly before the block, so the walk terminates.
- Repeat `p := 2k-2-j` while `p >= L`; answer `seed[p]`. Since
  `k ≈ √(2p)`, each hop takes `p` to about `2√(2p)`:
  10^14 → ~3·10^7 → ~1.5·10^4 → ~350 → ~50 → … → seed, i.e. O(log log p)
  hops (≤ ~8 here).

### New functions (in `common`)

- `tri_root(q: u64) -> u64`: smallest `k` with `k(k+1)/2 > q`. Estimate
  `k = (isqrt(8q+1) - 1) / 2` computed in `u128` (no overflow for any `u64`
  q), then nudge up/down with exact `u128` `T(k)` comparisons. O(1).
- `letter_at(seed: &[u8], pos: u64) -> Result<u8, String>`: the back-trace
  above; `Err` on empty seed or an un-runnable step.
- `password_far(seed: &[u8], start: u64, len: u64) -> Result<String, String>`:
  1-based `start` (`0` → `Err`), `len == 0` → `""`, letters
  `letter_at(seed, start-1+i)` for `i in 0..len`; `start-1+len` overflow →
  `Err`.
- `solve_with_offset(input: &str, offset: u64) -> Result<String, String>`:
  `parse`, then `password_far(seed, start + offset, len)` (checked add). This
  is the function that takes the offset parameter; offset 0 reproduces
  part 1.
- `pub const OFFSET: u64 = 100_000_000_000_000;` and
  `solve_part2(input) = solve_with_offset(input, OFFSET)`.
- The binary now prints `solve_part2` of `input.txt`. Part 1's `solve` and its
  tests stay.

`Params` keeps `usize` fields (the input's numbers are small); they are
widened to `u64` before adding the offset, so 10^14 is safe on any target.

### Cost

Real input: 16 letters × ≤ ~8 hops × O(1) — microseconds, O(1) memory.

### Part 2 edge cases

- 1-based start, now beyond 10^14: all position math in `u64`/`u128`.
- Positions exactly at a block's first (`j = 0`, source `2k-2`) or last
  (`j = k-1`, source `k-1`) letter, and `q` exactly equal to `T(k)` or
  `T(k)-1`: `tri_root` must be exact there (`T(k) > q`, strict).
- Position inside the seed: zero hops.
- Seed of length 1: positions 0 and 1 are `seed[0]`; position ≥ 2 needs step
  2, which cannot run → `Err`. Empty seed → `Err`.
- `start + offset` or `start - 1 + len` overflowing `u64` → `Err`.

### Part 2 tests (example first)

The example uses the same offset 10^14 as the real puzzle; the offset is a
parameter of `solve_with_offset(input, offset)`.

11. **Example via `solve_part2(EXAMPLE)`** → `edebcaac`.
12. **Example via `password_far(b"abcde", 100_000_000_000_060, 8)`** →
    `edebcaac`; and `solve_with_offset(EXAMPLE, 100_000_000_000_000)` →
    `edebcaac`.
13. **Offset 0 reproduces part 1**: `solve_with_offset(EXAMPLE, 0)` →
    `dceacbed`; `password_far(b"abcde", 60, 8)` → `dceacbed`.
14. **`tri_root`**: equals a linear scan for `q in 0..100_000`; and at
    boundaries for large `k` (`k` in {1, 2, 3, 14_142_135, 10^9,
    6_074_000_999 (largest with T(k) ≤ u64::MAX)}): `tri_root(T(k)-1) == k`,
    `tri_root(T(k)) == k+1`; `tri_root(u64::MAX)` doesn't panic.
15. **Back-trace equals simulation**: for seeds `abcde` and `wfcvhqpj`,
    `letter_at(seed, p) == extend_to(seed, 200_000)[p]` for every
    `p < 200_000` (covers every block boundary up to step ~630).
16. **Short seeds**: `letter_at(b"a", 0)` and `letter_at(b"a", 1)` → `b'a'`;
    `letter_at(b"a", 2)` and `letter_at(b"a", 10^14)` → `Err`;
    `letter_at(b"", 0)` → `Err`; `letter_at(b"ab", 10^14)` → `Ok`.
17. **`password_far` edges**: `start == 0` → `Err`; `len == 0` → `""`;
    `password_far(b"abcde", u64::MAX, 2)` → `Err` (overflow);
    `solve_with_offset(EXAMPLE, u64::MAX)` → `Err`.

## Self-test

- Layout: cargo workspace `/work` with members `common` (library: `parse`,
  `step`, `extend_steps`, `extend_to`, `password`, `solve`, plus the tests)
  and `day08` (the single binary). No external crates were needed.
- Built test-first: each test was written and seen red (failing `unwrap` on a
  stub `Err`, a missing `extend_steps`, a parse error on the blank CRLF line,
  or panics on the short-seed / `start == 0` cases), then made green. Tests 2,
  4, 6, 7 and 10 passed as soon as they were written because the code that
  test 1 or 3 drove already covered them.
- `cargo test`: 10 passed, 0 failed.
- `cargo run --release` with `input.txt` in the working directory (from both
  `/work/day08` and `/work`) prints exactly one line, `[answer]`,
  and nothing else. Wall time: about 21 ms including cargo's up-to-date check;
  the bare binary runs in about 1 ms.
- Departures from the plan: none in the algorithm. Small details: `parse`
  splits at the first `':'` and trims, rather than at `": "`, so it accepts
  any amount of whitespace; it also skips blank lines (the CRLF test with a
  trailing blank line exposed that). `step` returns `Err` for `n == 0` as well
  as when the string is too short.

### Part 2 self-test

- Added to `common`: `OFFSET`, `tri` (private, `u128` triangular number),
  `tri_root`, `letter_at`, `password_far`, `solve_with_offset`,
  `solve_part2`, and a `part2_tests` module (tests 11–17). The binary
  `day08` now calls `solve_part2`; part 1's `solve` and tests are unchanged.
- Red/green: test 11 (`solve_part2(EXAMPLE)`) was written first against a
  stub returning `Err` and failed; implementing the back-trace made it pass.
  Tests 12–17 then passed as soon as they were written, since test 11 had
  already driven the whole implementation. To check they bite, I mutated the
  code and put it back: making `tri_root`'s fix-up loop use `<` instead of
  `<=` failed 7 of the 7 part-2 tests. Removing the step-validity check made
  `short_seeds` loop forever (`letter_at(b"a", 2)` maps 2 → 2), which is
  why that check exists.
- `cargo test`: 18 passed, 0 failed (0.16 s; most of it is the 2×200 000
  position cross-check against direct simulation).
- `cargo run --release` with `input.txt` in the working directory (from both
  `/work` and `/work/day08`) prints exactly one line, `[answer]`,
  and nothing else. Wall time: about 50 ms including cargo's up-to-date check;
  the bare binary runs in about 1 ms.
- Departures from the plan: none in the algorithm. `password_far` only
  checks that `start-1+len` doesn't overflow and then maps each position
  through `letter_at`. The largest `k` with `T(k) ≤ u64::MAX`
  (6 074 000 999) is checked inside test 14 itself, since I had no way to
  work it out outside Rust.
