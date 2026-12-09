---
principle: iterative append simulation (with reverse-offset backtracking)
category: simulation
principle_part2: inverse-triangular index arithmetic (random access into an implicit string)
category_part2: other
---

# Day 8: Word Pass — plan

## Approach

The pass generator is an append-only rewrite of a string. On step `n` the current
string `s` (for `n = 1` the seed) contributes the block `s[n-1 .. n-1+n]` — `n`
letters starting at the `n`-th letter, i.e. 0-based index `n-1` — whose reversal is
appended to the end of `s`. Each step is exactly the same operation on the previous
string, so the whole thing is a straight simulation: grow a byte buffer step by step
until it covers the last letter the password needs, then slice out
`start .. start+len` (1-based `start` from the input). The seed length must be at
least `2n-1` for step `n` to have `n` letters to copy; that holds for every step here
(checked by an assertion in the loop).

Because the appended block at step `n` is a *reversal* of a window of the *previous*
string, every letter of the final string can also be traced backwards to a seed
letter without building anything: position `p` lives in step `n`'s block where
`seed_len + T(n-1) <= p < seed_len + T(n)` (with `T` the triangular numbers), it is
block offset `k = p - (seed_len + T(n-1))`, and it copies previous position
`2n-2-k`. Repeating that falls back into the seed in `O(sqrt(p))` hops. This second
implementation (`char_at`) is kept as an independent oracle and cross-checked against
the simulated one, and it is the shape the design would take if the requested start
were astronomically large.

## Input

`input.txt` is three `Key: value` lines:

```
[input removed]
[input removed]
[input removed]
```

Parsed line by line in `common::parse`: strip the literal prefixes `Seed: `,
`Password start: `, `Password length: ` (in any line order), trim whitespace, parse
the two numbers as `usize`; anything missing or unparsable is a hard error
(`Result`/`panic` with a message). Into

```rust
pub struct Params { pub seed: String, pub start: usize, pub len: usize }
```

with `start` kept 1-based, exactly as written in the file, and converted to 0-based
only at the slice. Seed letters are ASCII `[a-z]`, so the string is handled as
`Vec<u8>`/`&[u8]` and converted back with `String::from_utf8`.

## Data structures

- `Params` — parsed input.
- `Vec<u8>` — the growing string during simulation; the last `start+len-1` letters
  are all that ever matter, but the whole buffer is kept (a few kilobytes here) since
  the source window for step `n` starts near the front.
- `u64`/`usize` triangular numbers `T(n) = n(n+1)/2` for the backtrack oracle and for
  the length formula; no other structures, no vendored crates needed.

## Algorithm

`extend(seed, steps) -> Vec<u8>`:

1. `s = seed.as_bytes()`, `n = 1..=steps`.
2. each step: assert `s.len() >= 2*n-1`; `let block: Vec<u8> = s[n-1 .. n-1+n].iter().rev().copied().collect();` then `s.extend(block)`. (The copy of the window is taken before extending, so the append cannot overlap the read.)
3. cost: length after `k` steps is `seed_len + T(k)`, so `k` steps do `T(k)` byte copies plus the initial seed copy — `O(seed_len + T(k))` time and memory.

`password(seed, start, len) -> String` (the parameterised entry point the tests use):

1. `need = start + len - 1` (1-based index of the last password letter).
2. grow with `extend`: run steps while `s.len() < need` — `k = ceil` of the smallest
   `k` with `seed_len + T(k) >= need`, i.e. `k ~ sqrt(2*need)` steps.
3. return `s[start-1 .. start-1+len]` as a `String`.

`char_at(seed, p) -> u8` (oracle): while `p >= seed_len`, pick `n` with
`seed_len + T(n-1) <= p < seed_len + T(n)` (computed from `p - seed_len` by an integer
sqrt guess, corrected by a small loop), set `p = 2n-2-(p - (seed_len + T(n-1)))`;
return `seed[p]`. `O(sqrt(p))` per letter, `O(1)` memory; `password_at` maps the
`len` requested positions through it.

Real input: `seed_len = 8`, `need = 1673 + 16 - 1 = 1688`; `T(57) = 1653` gives
length `1661 < 1688` and `T(58) = 1711` gives `1719 >= 1688`, so 58 steps and a
1719-byte buffer. Both implementations run in microseconds.

## Edge cases

- `n = 1` copies `s[0..1]`, so the seed must be non-empty; the first appended letter
  equals the first seed letter.
- The block to copy is read from the *pre-append* string; appending must not shift
  or re-read the just-written letters (a reversed in-place append would corrupt it).
- The generated string is not required to stop exactly at the password end: run to
  `>= start + len - 1` and slice. The example needs 67 letters and the string stops
  at 71.
- `start` is 1-based ("60th letter"); forgetting the `-1` shifts the answer by one.
- `start + len - 1` can land exactly on the final generated letter — the loop bound
  is `while s.len() < need`, not `<=`.
- `len` may be 1; step `n` requires `2n-1 <= s.len()`, asserted. The same assertion
  covers degenerate seeds: a one-letter seed cannot be extended past step 1, and
  `char_at` asserts the position strictly decreases, which fails exactly when the
  process would have needed letters a shorter seed never had.

## Tests

All through the parameterised functions in `common`; `password(seed, start, len)`
takes exactly the puzzle's three parameters, so the example needs no special case.

1. `puzzle_example_password` — input `seed = "abcde"`, `start = 60`, `len = 8`;
   expected `"dceacbed"` (the puzzle's worked example, whose string stops at 71
   letters after 11 steps).
2. `puzzle_example_steps` — `extend("abcde", k)` for the steps drawn in the puzzle:
   `k=0` (the seed itself), `k=1 -> "abcdea"`, `k=2 -> "abcdeacb"`, `k=3 -> "abcdeacbedc"`,
   `k=4 -> "abcdeacbedccaed"`, `k=5 -> "abcdeacbedccaedebcae"`,
   `k=6 -> "abcdeacbedccaedebcaecdebca"`,
   `k=11 -> "abcdeacbedccaedebcaecdebcaaccdebcdeaccdebbedeaccdeacbedeaccdceacbedeacc"`.
3. `length_after_steps` — `extend(s, k).len() == s.len() + k*(k+1)/2` for
   `k = 0..=20` with seed `"wfcvhqpj"`, and `extend(s, 0) == s`.
4. `backtrack_matches_simulation` — for seeds `"abcde"` (12 steps) and
   `"wfcvhqpj"`, build `extend(seed, k)` and check `char_at(seed, p)` equals that
   byte for every `p` in `0..len`; likewise the minimal seed `"x"` at 1 step, and
   `"wfcvhqpj"` at 60 steps.
5. `parse_input` — the three-line text of the example parses to
   `Params { seed: "abcde", start: 60, len: 8 }`.
6. `real_input_agreement` — with the real parameters (`"wfcvhqpj"`, 1673, 16) the
   simulated `password` and the oracle `password_at` return the same 16-letter
   string, and the string is 16 ASCII lowercase letters.

## Part 2

Part 2 keeps the seed and the length and adds `100_000_000_000_000` (1e14) to the
password start, so the password is read at 1-based position
`start + 1e14 = 100_000_000_001_673` for the real input.

**What changes in the design.** The forward simulation (`password`, and the
`extend` helper behind it) is now unusable for the answer: covering the last
needed letter needs `8 + T(k) >= 1e14 + start + len - 1`, i.e. `k = 14_142_136`
steps and a buffer of `100_000_012_392_324` bytes — about 100 TB and 1.4e7 steps.
Nothing about the generator changes, so the answer moves wholesale onto the second
implementation already built in part 1, the `char_at` backtracker, which never
materialises the string:

- the string is append-only, so a letter's identity is fixed once written; the
  letter at position `p` inside step `n`'s appended block came from the reversal of
  step `n`'s source window, i.e. from position `2n - 2 - k` of the string *before*
  step `n`, where `n = 1 + floor_tri(p - seed_len)` and
  `k = p - (seed_len + T(n-1))`;
- iterating that map lands below `seed_len` — inside the seed — after only a
  handful of hops, because each hop replaces a position `p ~ T(n)` by something at
  most `2n - 2`, i.e. it takes `p` to `O(sqrt p)`. For the real input the first
  password letter traces
  `100000000001672 -> 26532786 -> 13760 -> 273 -> 32 -> 9 -> 2` (6 hops, seed
  letter `c`), and the example's first letter
  `100000000000059 -> 26534396 -> 12147 -> 258 -> 44 -> 13 -> 4` (7 hops, `e`, the
  first letter of `edebcaac`). Cost per letter is the cost of `floor_tri`, a
  doubling-plus-bisect search of ~25 `u128` comparisons, so the whole part-2
  password costs a few hundred integer operations — `O(len * log log start)` time
  and `O(1)` extra memory, independent of how far the start was pushed;
- `solve` (part 1) is kept unchanged for the existing tests; `solve_part2(p)` is
  `password_at(&p.seed, p.start + PART2_OFFSET, p.len)` with
  `pub const PART2_OFFSET: usize = 100_000_000_000_000`, and the binary prints
  `solve_part2`. Parsing is untouched — the offset is added at solve time, so
  `Params` still holds the numbers exactly as written in the file;
- indices fit: `1e14 + 1673 + 16 << u64::MAX` (and `< 2^53`), `tri` is already
  `u128` (`T(1.5e7) ~ 1.1e14`) and `floor_tri`'s doubling loop stops at
  `hi = 2^25`, so no widening is needed; `char_at` keeps `usize`, 64-bit on the
  target;
- `char_at` gains one `debug_assert` that the traced-back source position existed
  before step `n` (`next < seed_len + T(n-1)`), the condition that can stall the
  generator for a short seed; with `seed_len = 8` we have
  `seed_len + T(n-1) >= 2n - 1` for every `n`, so the trace never dead-ends here.

Part 1's cross-checks stay the evidence that the backtracker is correct: test 4
compares it with the literal simulation at every reachable position, and test 8
pushes that comparison far deeper into the string, so the part-2 answer comes from
code verified against the simulation where the simulation is still possible.

Part 2 tests (all through the parameterised functions; `password_at` and
`solve_part2` take the offset start directly, so the example needs no special
case):

7. `puzzle_example_password_part2` —
   `password_at("abcde", 100_000_000_000_060, 8) == "edebcaac"` and, equivalently,
   `solve_part2(parse("Seed: abcde\nPassword start: 60\nPassword length: 8")) ==
   "edebcaac"` (the puzzle's part-2 example, whose *actual* start is
   `100000000000060`); the same parameters still give part 1's `"dceacbed"`.
8. `backtrack_matches_simulation_deep` — `extend("abcde", 400)` (80_205 letters)
   and `extend("wfcvhqpj", 400)` (80_208 letters): `char_at` equals the simulated
   byte at every position; and `password_at(seed, start, 16) ==
   password(seed, start, 16)` for starts spread over the string including ones
   exactly on a step boundary (`seed_len + T(n) + 1`, 1-based).
9. `part2_offset_value` — `PART2_OFFSET == 100_000_000_000_000`, so
   `60 + PART2_OFFSET == 100_000_000_000_060`.
10. `real_input_part2` — with the real parameters (`"wfcvhqpj"`, 1673, 16) the
    part-2 answer is 16 ASCII lowercase letters, it equals the letter-by-letter
    `password_at(seed, start + PART2_OFFSET, len)`, and it differs from the part-1
    answer.

## Self-test

### Self-test, part 1

What ran:

1. **Red.** `cargo test` against the stub library (`unimplemented!()` in every
   function): 6 tests, 6 failures —
   `puzzle_example_steps`, `puzzle_example_password`, `length_after_steps`,
   `backtrack_matches_simulation`, `parse_input`, `real_input_agreement`.
2. **Green.** `cargo test` after implementing `common`: `6 passed; 0 failed` for
   `common/tests/day08.rs`, plus the three empty harnesses (lib, bin, doc tests).
   The example test `password("abcde", 60, 8) == "dceacbed"` and the intermediate
   strings drawn in the puzzle diagram (steps 0–6 and 11) pass. No warnings from
   `cargo build --release`.
3. **Answer.** `cp /puzzle/input.txt day08/input.txt`, then
   `cargo run --release` in `day08/`: stdout is exactly one line,

   ```
   [answer]
   ```

   (`od -c` shows 16 letters and a single `\n`, nothing else.) `cargo run
   --release` from the workspace root prints the same line, so an `input.txt`
   copy also sits at `/work`. (That was the binary's output while it printed the
   part 1 answer; see below for part 2.)

Timing: the whole `cargo test` suite reports `finished in 0.00s` and
`cargo run --release` takes 0.02 s wall time including process start-up (0.32 s
cold, build excluded); the program does 58 steps into a 1719-byte buffer, as
predicted. An independent awk re-implementation of the same rules printed the
same 16 letters and confirmed `steps=58, len=1719`, and `password_at`
(backtracking, no buffer) equals the simulated `password` on the real parameters
(test 6).

Departures from the plan: none in the design. Two details settled during
implementation — `parse` returns `Result<Params, String>` (the plan allowed
either `Result` or panic), and `floor_tri` uses doubling plus a binary search
with `u128` triangular numbers instead of an integer square root, to stay exact
without a float. No external crates are needed; `Cargo.lock` lists only the two
workspace members.

### Self-test, part 2

What ran:

1. **Red.** Part 2 tests added first (tests 7–10 in `common/tests/day08.rs`),
   `cargo test --offline`: compile failure `E0432: unresolved imports
   common::solve_part2, common::PART2_OFFSET` — the four new tests could not run.
2. **Green.** After adding `PART2_OFFSET`, `solve_part2` and the extra
   `debug_assert` in `char_at`, and switching `day08/src/main.rs` to print
   `solve_part2`: `cargo test --offline` reports `10 passed; 0 failed` for
   `common/tests/day08.rs` (plus the three empty harnesses), including
   `puzzle_example_password_part2` — the oracle at start `100_000_000_000_060`
   gives the puzzle's `edebcaac`, while the same parameters still give part 1's
   `dceacbed` — and `backtrack_matches_simulation_deep`, which compares the
   backtracker with the literal 400-step simulation at all 80_205 / 80_208
   positions of both seeds (debug assertions on) and at every step-boundary start.
   `cargo build --release --offline` is warning-free.
3. **Answer.** `cp /puzzle/input.txt input.txt` (and into `day08/`), then
   `cargo run --release` — stdout is exactly one line,

   ```
   [answer]
   ```

   (`od -c`: 16 letters and one `\n`, nothing else; `cat -A` shows `…hf$`), the
   same from `day08/` and from the workspace root.

Timing: `cargo test --offline` reports `finished in 0.98s` for the 10 tests — that
whole time is part 1's and test 8's byte-by-byte simulation comparisons, not the
answer; `cargo run --release` takes 0.019 s wall time including process start-up
(0.001 s for the release binary run directly, build excluded). The program builds
no buffer at all: 16 letters x 6 backtrack hops, i.e. ~100 `floor_tri` bisections.
Sanity numbers: the buffer the simulation *would* have needed is
`100_000_012_392_324` bytes after `14_142_136` steps, which is why the answer goes
through `password_at`.

Independent cross-check: a separate awk implementation of the same backward rule
(including the "source window must exist" check at every hop) printed `edebcaac`
for the example and `[answer]` for the real input, and agreed with the
Rust simulation position by position up to 825 letters.

Departures from the plan: none. The `char_at`/`password_at` oracle written in part
1 needed no change for part 2 beyond the added `debug_assert` — `usize` indices and
`u128` triangular numbers already cover 1e14 comfortably.
