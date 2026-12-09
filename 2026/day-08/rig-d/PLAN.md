---
principle: append-only string growth simulation
category: simulation
principle_part2: inverse index mapping (walk a position back through the append steps)
category_part2: string processing
---

# Day 8: Word Pass

## Approach

The generator is a purely local, append-only rewrite. On step `N` (1-based) the block
`s[N-1 .. N-1+N]` — `N` letters read from the string *as it stands at the start of the step*,
0-indexed here — is reversed and appended to the end. Nothing before the current end is ever
modified, so two things follow: earlier letters keep their indices forever, and the block to be
copied never overlaps the region being written. That means the password's coordinates (the
1-based "Password start") are stable while the string grows, so we can simulate steps until the
string is long enough to *contain* the password and then slice it out with a fixed index range.
No folding, cycle detection or closed form is needed: the real input only needs 58 steps and a
string of ~1.7k characters, so a flat growable buffer simulated step by step is the simplest
correct design.

Parsing and the generator are separated so the puzzle's worked example (a different seed,
start and length) is testable through the same parameter-taking functions the binary uses; the
binary just feeds it the values read from `input.txt`.

## Input

Three labelled lines, parsed with one regex carrying three capture groups:

```
[input removed]
[input removed]
[input removed]
```

```rust
pub struct Params {
    pub seed: String, // ASCII letters, e.g. "wfcvhqpj"
    pub start: usize, // 1-based index of the first password letter, e.g. 1673
    pub len: usize,   // password length in letters, e.g. 16
}

pub fn parse(input: &str) -> Params;
```

`Seed:` captures `[a-z]+`; the two numbers capture `\d+` and are parsed as `usize`. All three
labels are required — parsing panics on a malformed input rather than silently defaulting.

## Data structures

- `Params` — the parsed puzzle parameters (above).
- The working string: a single `Vec<char>` grown in place by `extend`; it always holds the full
  string produced so far, so index `i` is the `(i+1)`-th letter the puzzle talks about.
- The copied block: a short-lived `Vec<char>` built by iterating the source slice in reverse
  (materialised *before* appending, so the append can never disturb the source).
- The result: `String`, the requested window copied out of the buffer.

## Algorithm

`pub fn extend(seed: &str, needed: usize) -> String` and
`pub fn password(seed: &str, start: usize, len: usize) -> String`, where `start` is 1-based:

1. `needed = start + len - 1` — the last index (1-based) the password occupies.
2. `s = seed.chars().collect()`; `n = 1`.
3. While `s.len() < needed`:
   - the source window is `[n-1, n-1+n)`; it must lie inside `s`, i.e. `2n - 1 <= s.len()`,
     checked with a `debug_assert`,
   - `block = s[n-1 .. n-1+n]` read back-to-front, then `s.extend(block)`,
   - `n += 1`.
4. Return `s[start-1 .. start-1+len]` as a `String`.

Cost at this input's size: after `k` steps the length is `seed_len + k(k+1)/2`, so the loop runs
`k = ceil((sqrt(8(needed - seed_len) + 1) - 1)/2)` steps — 58 here. The letters touched equal the
final length, so time and space are `Θ(needed)` ~ 1.7k chars: microseconds, with no pressure on
memory. (`debug_assert`s cost nothing in the release run.)

## Edge cases

- **Off-by-one on the coordinates.** "Password start: 60" with "length: 8" reads 1-based letters
  60..=67, so generation stops at length `start + len - 1`. The puzzle's example stops at step 11
  with length 71 >= 67 — it overshoots, and the extra letters are simply ignored.
- **Overshoot is fine.** Any step that lands exactly on or jumps past `needed` is a valid stop;
  indices below the old end never shift, so the slice is correct either way.
- **Seed already long enough** (`needed <= seed.len()`): zero steps, the window comes straight
  out of the seed.
- **Reversal, not in-place flipping.** Only the appended copy is reversed; the source block keeps
  its order ("step 2" turns `bc` into an appended `cb`, leaving `abcde...` intact).
- **Reading the pre-step string.** The block must be copied from the buffer before the append of
  that same step; on later steps the window can sit near the end, so this ordering matters.
- **Window availability.** Step `N` needs `2N - 1 <= s.len()`. With an 8-letter seed the length
  before step `N` is `8 + N(N-1)/2`, which dominates `2N - 1` for every `N >= 1`, so the window
  always exists here (the `debug_assert` documents the assumption).
- **Charset.** Letters are ASCII lowercase in the example and the real input; the buffer is
  `Vec<char>` so a non-ASCII seed would still index by character, not by byte.

## Tests

All in `common` (`common/src/lib.rs`, `#[cfg(test)] mod tests`), driven through the
parameter-taking functions `extend` and `password`. The puzzle's example uses a different seed /
start / length from the real input, so it is exercised via those parameters, not via `input.txt`.

| # | Test | Input | Expected |
|---|------|-------|----------|
| 1 | `example_password` | `password("abcde", 60, 8)` — the puzzle's worked example | `"dceacbed"` |
| 2 | `example_final_string` | `extend("abcde", 67)` (the example string grown until it holds letters 60..=67) | `"abcdeacbedccaedebcaecdebcaaccdebcdeaccdebbedeaccdeacbedeaccdceacbedeacc"` (length 71, the step-11 string in the diagram) |
| 3 | `per_step_diagram` | `extend("abcde", 6)` / `extend("abcde", 7)` / `extend("abcde", 9)` — the first three rows of the diagram, which stop after 1, 2 and 3 steps | `"abcdea"`, `"abcdeacb"`, `"abcdeacbedc"` |
| 4 | `seed_long_enough_is_untouched` | `extend("abcde", 5)` | `"abcde"` (no steps run) |
| 5 | `parses_puzzle_input` | the three real lines `Seed: wfcvhqpj` / `Password start: 1673` / `Password length: 16` | `seed == "wfcvhqpj"`, `start == 1673`, `len == 16` |
| 6 | `parses_example_input` | `Seed: abcde` / `Password start: 60` / `Password length: 8` | `seed == "abcde"`, `start == 60`, `len == 8` |
| 7 | `password_via_parsed_params` | example input parsed, then `password(&p.seed, p.start, p.len)` | `"dceacbed"` (parse and solve compose) |

Test 3 is the "example uses a different parameter" case: the diagram's intermediate strings use
shorter targets than the real puzzle, and are reached through `extend`'s `needed` parameter.
`cargo run --release` then uses the real values from `input.txt`.

## Part 2

Add `100_000_000_000_000` to the password start — so `1673` becomes `100_000_000_001_673` — and
read the same number of letters from the same generative process, run "a bit longer".

### What changes in the design

Only the *reading* side. Part 1 materialises the string, which is now hopeless: the last password
letter sits at position `100_000_000_001_688`, so the buffer would need ~10¹⁴ characters (tens of
terabytes) and ~10⁷ steps. Generation is replaced by a **backward index map**: instead of asking
"which letters does step *N* append?", we ask "which earlier letter did position *p* come from?"
and follow that answer until it lands inside the seed. Part 1's `extend` / `password` stay
untouched and remain the reference implementation the new code is tested against.

### Approach

Every letter ever written is written exactly once, by exactly one step, and never moves. Step `N`
(1-based) appends `N` letters, so the string length after `k` steps is

```
L(k) = seed_len + k(k+1)/2 ,   L(0) = seed_len
```

and the letters written by step `N` occupy the half-open 0-based range `[L(N-1), L(N))`. Step `N`
takes `s[N-1 .. N-1+N]` and appends it reversed, so offset `i = p - L(N-1)` (counting into that
step's output, `0 <= i < N`) receives source index

```
q = (N - 1) + (N - 1 - i) = 2N - 2 - i
```

This is a total function `p -> q` defined for every `p >= seed_len`: find the unique `N` with
`L(N-1) <= p < L(N)` (i.e. the smallest `N` with `L(N) > p`, by binary search since `L` is
strictly increasing), then apply the formula. It is a *progress measure*, not just a map: the
worst case is `i = 0`, giving `q = 2N - 2`, and

```
L(N-1) - q = seed_len + N(N-1)/2 - (2N - 2) = seed_len + (N-1)(N-4)/2
```

which is `>= seed_len` for `N = 1` and `N >= 4`, and `seed_len - 1` for `N = 2, 3` — positive for
every `N >= 1` as soon as `seed_len >= 2`. Hence `q < L(N-1) <= p`: the chain
therefore terminates at a seed index, which is the answer. Each hop collapses `p ~ L(N) ~ N²/2`
to `q <= 2N ~ O(sqrt(p))`, so position `10¹⁴` descends in about six hops (measured: 6) and the
whole password costs a few dozen arithmetic operations — no string, no table, constant memory.

### Input

Unchanged: `parse` still yields `Params { seed, start: usize, len: usize }`. Part 2 does not
re-parse anything; it adds a constant to the parsed start, so the offset is named in one place:

```rust
pub const PART2_OFFSET: u64 = 100_000_000_000_000;
```

Positions are `u64` (`10¹⁴ + 1688` is far below `1.8 × 10¹⁹`); the intermediate products in `L`
are computed in `u128` so the search's doubling cannot overflow.

### Data structures

- `Vec<char>` of the seed only — a handful of letters, the chain's base case.
- No working buffer, no history of the chain: `char_at` keeps a single `u64` position and
  overwrites it each hop.
- The answer is built as a `String` by pushing the `len` resolved letters.

### Algorithm

```rust
pub fn length_after(seed_len: u64, steps: u64) -> u128; // seed_len + steps(steps+1)/2
pub fn step_of(seed_len: u64, pos: u64) -> u64;         // smallest N with length_after(N) > pos
pub fn char_at(seed: &str, pos: u64) -> char;           // 0-based letter of the limit string
pub fn password_at(seed: &str, start: u64, len: usize) -> String; // 1-based start
```

1. `char_at`: while `p >= seed_len`, `n = step_of(seed_len, p)`,
   `p = 2n - 2 - (p - L(n-1))`; return `seed[p]`. A `debug_assert!(q < p)` records the
   termination argument.
2. `step_of`: double a probe until `L(probe) > p`, then binary search the range just below it —
   `O(log N)` `u128` multiplies, ~24 iterations at `N ≈ 1.4 × 10⁷`.
3. `password_at`: for `k` in `0..len`, `char_at(seed, start - 1 + k)` (1-based `start`), collected.
   The letters are resolved independently — `len` is 16 and the cost is trivial, so no attempt is
   made to share hops between neighbours.
4. The binary prints `password_at(&seed, start as u64 + PART2_OFFSET, len)`.

Cost at the real input: 16 letters × ~6 hops × ~24 search steps ≈ 2.3 k arithmetic operations,
microseconds and `O(seed_len)` memory.

### Edge cases

- **Positions inside the seed** (`p < seed_len`) skip the loop entirely — the loop condition is
  the base case, so a zero-step answer needs no special treatment.
- **Exact step boundaries.** `p == L(N-1)` (the first letter a step writes) has `i = 0` and maps
  to `q = 2N - 2`, the *last* source letter, matching "copied in the reverse order"; `p = L(N) - 1`
  has `i = N - 1` and maps to `q = N - 1`, the first source letter. Both must stay below `L(N-1)`.
- **Monotone progress.** `q < p` is guaranteed for `seed_len >= 2`; the `debug_assert` turns any
  violation (e.g. a one-letter seed, where `N = 2` and `N = 3` give `q == p`) into a clear panic
  instead of an infinite loop. The real seed is 8 letters, the example 5.
- **1-based vs 0-based.** `password_at`'s `start` is 1-based like the puzzle text; `char_at` and
  `step_of` are 0-based throughout. `start - 1` is the only conversion.
- **Fit.** `start = 1673 + 100_000_000_000_000` and `start + len` both fit `u64`; `L(N)` is
  computed in `u128` because the doubling probe can overshoot into `steps²` overflow territory.
- **Part 1 stays valid.** `password(seed, start, len)` still simulates and must still return
  `dceacbed` for the example; `password_at` with the *unshifted* start must agree with it.

### Tests

All added to `common`'s test module and driven through the parameter-taking functions.

| # | Test | Input | Expected |
|---|------|-------|----------|
| 8 | `part2_example_password` | `password_at("abcde", 60 + PART2_OFFSET, 8)` — the puzzle's part 2 example | `"edebcaac"` |
| 9 | `char_at_matches_brute_force_example_seed` | every 0-based index of `extend("abcde", 5000)` (5055 letters, i.e. all 100 steps' worth) | `char_at` equals the simulated letter at all 5055 positions |
| 10 | `char_at_matches_brute_force_real_seed` | every index of `extend("wfcvhqpj", 300_000)` (300 708 letters) | all positions agree with the simulation |
| 11 | `password_at_small_start_matches_part1` | `password_at("abcde", 60, 8)` — new entry point, part 1 coordinates | `"dceacbed"`, same as `password` |
| 12 | `step_of_picks_the_producing_step` | `step_of(5, p)` for `p = 5, 6, 7, 8, 10, 11` around `L = 5, 6, 8, 11, 15` | `1, 2, 2, 3, 3, 4` |
| 13 | `length_after_is_the_triangular_growth` | `length_after(5, k)` for `k = 0..=6` | `5, 6, 8, 11, 15, 20, 26` |
| 14 | `part2_offset_applied_to_parsed_start` | parse the real input, then `start as u64 + PART2_OFFSET` | `100_000_000_001_673` |

Tests 9 and 10 are the red→green anchors for the "different parameter" rule: the simulated strings
use a far smaller target than the real position, and the backward map is checked against them for
*every* index, so the step boundaries and the reversal direction are pinned down without ever
allocating `10¹⁴` letters. `cargo run --release` then uses the real values from `input.txt`.


## Self-test

### Part 1

- **Red.** Scaffolded the workspace (`common` library + the single `day08` binary) with stub
  functions that `todo!()` and the seven tests from the table above. `cargo test` compiled and
  reported `0 passed; 7 failed`, each failure a `not yet implemented` panic — the tests existed
  and were meaningful before any solution code did.
- **Green.** Implemented `parse` / `extend` / `password` as planned. `cargo test` (whole
  workspace) now reports `test result: ok. 7 passed; 0 failed` for `common`, plus the `day08`
  binary target and the doc-test targets, both empty and ok. Whole test run: **0.114 s** wall.
- **Real input.** `cargo run --release` prints exactly one line, `[answer]`, with empty
  stderr — 17 bytes total (`od -c` shows the 16 letters and the trailing newline). Verified from
  both `/work` and `/work/day08`, since `input.txt` (a copy of `/puzzle/input.txt`) sits in both
  and `cargo run` launches the binary from the invocation directory. Run time **0.001 s** wall
  over three repeats; the release build takes ~58 steps to grow the string to 1719 letters.
- **Independent cross-check.** Re-derived the answer with a throwaway Perl one-liner sharing no
  code with the Rust build: 58 steps, final length 1719, password `[answer]` — matching
  the binary — and it reproduces the puzzle's example password `dceacbed` from the step-11 string
  of length 71.

**Part 1 departures from the plan.**

- The parse regex was first written as a multi-line raw string with a backslash-newline
  continuation. In a Rust raw string a backslash is literal, so the pattern carried a stray
  escaped whitespace and matched nothing; three tests stayed red until the pattern became a
  single-line raw string. Behaviour, types and API are as planned.
- `edition = "2024"` and a `resolver = "3"` workspace manifest were needed for the pinned 1.100.0
  toolchain; the only dependency is `regex 1.13.2` from the vendored sources.
- `password` materialises `extend`'s `String` back into a `Vec<char>` to slice by character. That
  extra copy is negligible at this size, so it was kept rather than complicating `extend`'s
  signature; the plan's complexity claim is unchanged.

### Part 2

- **Setup.** The workspace inherited from part 1 had **no `input.txt`** in either `/work` or
  `/work/day08` (contrary to part 1's note — it had been cleaned), so `/puzzle/input.txt` was
  re-copied into both before anything ran.
- **Red.** Added tests 8–14 and stub signatures `length_after` / `step_of` / `char_at` /
  `password_at` that `todo!()`, leaving part 1's code untouched. `cargo test` compiled and reported
  `8 passed; 6 failed`, every failure a `not yet implemented` panic. (Test 14 passed immediately —
  it only exercises `parse` and the `PART2_OFFSET` constant, neither of which needed new code.)
- **Green.** Implemented the backward index map as planned. `cargo test` (whole workspace) reports
  `test result: ok. 14 passed; 0 failed` for `common`, plus the empty `day08` binary and doc-test
  targets. Whole test run: **0.22 s** wall — dominated by the two brute-force cross-checks (tests
  9 and 10, ~306 k `char_at` calls); no warnings from `cargo build --release`.
- **Real input.** `cargo run --release` prints exactly one line, `[answer]`, stderr empty —
  17 bytes total, `od -c` shows the 16 letters and the trailing newline and nothing else. Verified
  from both `/work` and `/work/day08`. Five consecutive runs of the release binary took **0.007 s**
  wall (~1.4 ms each, essentially all process start-up); the resolution itself is the measured
  **6 hops** per letter, with the largest intermediate step index `N ≈ 1.4 × 10⁷`.
- **Independent cross-check.** A throwaway `rustc` program outside the workspace, sharing no code
  with the library, derived the step index in closed form instead — `N = floor((isqrt(1+8m)-1)/2)+1`
  with Newton's integer square root (`m = pos - seed_len`) rather than doubling plus binary search —
  and reproduced all four answers: example part 1 `dceacbed`, example part 2 `edebcaac`, real part 1
  `[answer]`, real part 2 `[answer]`. Same program agreed with a brute-force
  simulation of **10,001,636 letters** (exactly 4472 steps) at **every** index, zero mismatches, in
  5.9 s — the map is verified against actual generation thirty-fold past the largest workspace test
  before being trusted at 10¹⁴.

**Part 2 departures from the plan.**

- `char_at` collects the seed into a `Vec<char>` on entry, so `password_at` re-does that per letter
  (16 × ≤8 chars). It keeps the plan's simple `char_at(seed: &str, pos: u64) -> char` signature and
  the run is still ~1 ms, so it was not worth threading a `&[char]` through the API.
- Added `assert!(seed_len >= 2)` in `char_at`, one step beyond the plan's `debug_assert!(q < p)`: a
  one-letter seed cannot be extended at all (step 2's window needs length 3 past `L(1) = 2`), and a
  loud panic beats an infinite release-mode loop. Both the example seed and the real seed satisfy
  it; the `debug_assert` is also present and is what actually documents the termination argument.
- The part 2 offset lives in the library as `PART2_OFFSET` and is applied in `main`, not folded
  into `parse`, so part 1's `Params` type and its tests are untouched and the same `parse` feeds
  both parts.
- Part 1's `extend` / `password` remain in the library even though the binary no longer calls
  `password`: they are the reference the part 2 cross-checks compare against, so deleting them
  would have meant weakening tests 9–11.
