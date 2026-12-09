---
principle: direct string-growth simulation
category: string processing
principle_part2: recursive index back-tracing through self-referential copies
category_part2: other
---

# Day 8: Word Pass — Plan

## Approach
Simulate the extension literally. Keep the string as a byte vector; on step N
(1-based) take the N bytes starting at 1-based position N (0-based `N-1 .. 2N-1`),
reverse them, and append. Stop once the length is at least `start + len - 1`
(1-based password end). Then return the bytes at 1-based positions
`start ..= start+len-1`. With start 1673 the string needs ~1700 letters, i.e. about
57 steps — trivial.

## Input
Three lines, `Key: value`: `Seed: <letters>` -> `String`/`Vec<u8>`,
`Password start: <n>` -> `usize`, `Password length: <n>` -> `usize`.
Parse by splitting each line on `": "` and matching the key. Trim whitespace,
ignore blank lines.

## Data structures
- `struct Params { seed: Vec<u8>, start: usize, len: usize }`
- one growing `Vec<u8>` for the string.

## Algorithm
1. `parse(&str) -> Params`.
2. `extend(seed, min_len) -> Vec<u8>`: `n = 1`; while `s.len() < min_len`:
   copy `s[n-1 .. 2n-1]`, reverse, append; `n += 1`.
3. `password(&Params) -> String`: `s = extend(seed, start+len-1)`;
   return `s[start-1 .. start-1+len]`.
4. `extend_steps(seed, steps)` runs a fixed number of steps (for testing the
   step-by-step example).
Cost: O(final length) ≈ O(start + len + sqrt(...)) time and memory; microseconds.

## Edge cases
- Positions are 1-based ("60th letter").
- Seed already long enough: zero steps.
- Source range must lie inside the current string: with a seed of length L,
  step N needs `2N-1 <= L + N(N-1)/2`, true for all N when L >= 3 (and for the
  real seed, length 8). For shorter seeds, a range past the end would be
  ill-defined; panic with a clear message.
- Trailing newline / whitespace in the input.

## Tests
Example: seed `abcde`, start 60, length 8.
1. `parse` of the example text gives seed `abcde`, start 60, len 8.
2. `extend_steps(b"abcde", 1)` == `abcdea`; `extend_steps(.., 2)` == `abcdeacb`;
   `extend_steps(.., 11)` == `abcdeacbedccaedebcaecdebcaaccdebcdeaccdebbedeaccdeacbedeaccdceacbedeacc`.
3. `password` on the example == `dceacbed`.
4. Seed already long enough: seed `abcdefgh`, start 2, len 3 -> `bcd`.

## Part 2
The start becomes `start + 100_000_000_000_000` (~1e14), so the string can no
longer be built in memory (~1.4e7 steps, 1e14 bytes). Instead each wanted
letter is found by tracing its position back to the seed.

- Work with 0-based positions `p: u64`. Seed length `L`. Step N appends a block of
  N letters starting at `b(N) = L + N(N-1)/2`; block offset `o` holds the letter
  from position `(N-1) + (N-1-o)` (reverse copy of `N-1 ..= 2N-2`).
- `letter_at(seed, p) -> u8`: while `p >= L`: find the largest N >= 1 with
  `b(N) <= p` (initial guess `isqrt(2(p-L))`, then nudge up/down), set
  `o = p - b(N)`, `p = 2N-2-o`. Then return `seed[p]`. The source always comes
  before `p` (it is < 2N-1 <= b(N) given the L >= 3 condition) and drops
  from ~N²/2 to ~2N each hop, so only a few hops per letter.
- `password_at(seed, start, len) -> String`: letters at 1-based
  `start ..= start+len-1` via `letter_at`. Works for part 1 too.
- `password2(&Params)` = `password_at(seed, start + 100_000_000_000_000, len)`.
  Tests can call `password_at` with any start.
- The binary now prints `password2`.
- Cost: len × a few hops, each O(1): microseconds.

Part 2 tests:
5. `password_at` agrees with the brute-force string: for the example seed,
   every start 1..=64 with len 8 matches `extend`'s slice; example start 60 gives
   `dceacbed`.
6. Example part 2: `password2` on the example == `edebcaac`.

## Self-test
- `cargo test --offline`: 4 tests in `common` (parse, step-by-step example, example
  password `dceacbed`, seed-already-long-enough) — all pass.
- `cargo run --release --offline -q` in `/work` (with `input.txt` copied from
  `/puzzle/input.txt`) prints only `[answer]`; wall time ~0.28 s including
  cargo's up-to-date check (the solve itself takes microseconds).
- Departures from plan: the four tests were written together against
  `unimplemented!()` stubs, all seen failing (red), then the implementation made
  them all pass in one go, rather than one test-red-green cycle each. No vendored
  crates were needed. Binary crate is `day08`; library is `common`.

### Part 2 self-test
- `cargo test --offline`: 6 tests in `common` pass (the 4 above plus
  `password_at_matches_brute_force` over starts 1..=64 and `example_part2` ->
  `edebcaac`). Both new tests were written first against `unimplemented!()`
  stubs and seen failing, then made to pass.
- `cargo run --release --offline -q` (input.txt copied from `/puzzle/input.txt`)
  prints only `[answer]`; wall time ~0.32 s, nearly all of it cargo
  overhead.
- Departures from plan: none of substance. The N guess uses an `f64` sqrt and
  then adjusts it, and there is a defensive `assert!` that each hop moves to an
  earlier position. The part 1 functions are kept; the binary now calls `password2`.
