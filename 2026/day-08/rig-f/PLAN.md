---
principle: append-only string simulation
category: simulation
principle_part2: backward provenance mapping
category_part2: other
---

# Day 8: Word Pass

## Approach

The password is a fixed window of a string that an append-only process grows from a seed, so the whole puzzle is solved by direct simulation. Starting from the seed, apply step N for N = 1, 2, ...: copy the N letters that begin at the Nth letter of the current string, reverse them, and append them to the end. Stop as soon as the string is at least `password_start + password_length - 1` letters long and read the password out of it. Because every step only appends, letters already written never change, so the prefix holding the password is final the moment it exists; there is no ambiguity about how many steps to run. No closed form is needed: the real input's target length is 1688 letters, which is reached after 58 steps and leaves a 1719-letter string.

## Input

Three lines of the form

```
[input removed]
[input removed]
[input removed]
```

`common::input::parse` trims each line (removing CR and trailing spaces), splits it at the first `:`, and matches the key exactly (`Seed`, `Password start`, `Password length`). The result is `Params { seed: String, password_start: usize, password_length: usize }`: the seed as an owned string of letters, the 1-based index of the first password letter, and the number of letters to read. Missing keys, duplicate keys, unknown lines, an empty seed, a zero start, or non-numeric values return `ParseError` rather than a silently wrong answer.

## Data structures

- `Params` — the parsed input (owned `String` seed plus two `usize` parameters).
- The working string is a `Vec<char>`, so a "letter" is one element and every index in the algorithm is a letter index, never a byte offset.
- The answer is collected into a `String` by iterating the chosen letter range.
- `extend_step(s: &mut Vec<char>, step: usize)` mutates the working string in place; no auxiliary structures are needed.

## Algorithm

`password(seed, password_start, password_length)`:

1. Let `needed = password_start + password_length - 1` be the 1-based index of the password's last letter. If `password_length == 0`, return the empty string.
2. Start with `s = seed` as a `Vec<char>` and `step = 1`.
3. While `s.len() < needed`, apply step `step` to `s`: the window is `s[step-1 .. step-1+step]` (the `step` letters beginning at the `step`-th letter), and its letters are appended in reverse order. Then `step += 1`.
4. Return the letters `s[password_start-1 .. password_start-1+password_length]` joined into a `String`.

Cost: step N does O(N) work (one bounds check plus N appends) and the loop stops at the first N with `seed_len + N(N+1)/2 >= needed`, so total time and memory are O(final length) = O(seed_len + N^2). For the real input (seed of 8 letters, `needed = 1688`): 58 steps, 1711 appended letters, final length 1719 — about 1.7 KB and effectively instant. This is essentially optimal, since the answer depends on all of those letters.

Precondition checked with `assert!`: at step N the window must fit, i.e. `2N - 2 < s.len()`. For a seed of S letters, `s.len() = S + N(N-1)/2 >= 2N - 1` holds for every N >= 1 when S >= 2 (and for this puzzle's 8-letter seed in particular); a 1-letter seed would be exhausted at step 2 and is outside the puzzle's inputs.

## Edge cases

- Password already inside the seed (`needed <= seed_len`): zero steps run; the answer is a slice of the seed itself.
- `password_start == 1`: the answer starts at the first letter.
- `password_length == 0`: empty answer.
- Stop condition is `s.len() >= needed`, not `>`: with the example (`needed = 67`) the loop stops after step 11, whose string has 71 letters, exactly as the puzzle's diagram ends.
- The copy window must stay inside the current string at every step; the puzzle guarantees this, and the code asserts it instead of inventing letters.
- Input quirks: blank lines, trailing whitespace and CRLF line endings are tolerated; missing, duplicate, unknown or malformed fields are rejected.
- All letters are ASCII in the puzzle's inputs; using `Vec<char>` keeps indexing correct even if a non-ASCII letter appeared.

## Tests

All tests are unit tests in the `common` crate (`cargo test` runs them). The puzzle's example uses different parameters from the real puzzle (seed `abcde`, start 60, length 8 instead of seed `wfcvhqpj`, start 1673, length 16), so it is exercised through the parameterised functions `word_pass::extend_step`, `word_pass::extend_to_length` and `word_pass::password`; the binary uses the real values parsed from `input.txt`.

1. `example_steps` — input: `extend_step` applied for steps 1..=11 to seed `abcde`. Expected: after each step the string equals the corresponding result line of the puzzle diagram, verbatim (`abcdea`, `abcdeacb`, `abcdeacbedc`, ..., step 11: `abcdeacbedccaedebcaecdebcaaccdebcdeaccdebbedeaccdeacbedeaccdceacbedeacc`).
2. `example_stops_when_long_enough` — input: `extend_to_length("abcde", 67)`. Expected: the 71-letter step-11 string above (length 71, not 60 and not 81), proving the loop stops on the first sufficient step.
3. `example_password` — input: `password("abcde", 60, 8)`. Expected: `dceacbed`, the puzzle's stated example password.
4. `password_inside_seed` — input: `password("abcde", 2, 3)`. Expected: `bcd`, with no extension steps (also `extend_to_length("abcde", 4)` stays the 5-letter seed).
5. `first_letter` — input: `password("wfcvhqpj", 1, 1)`. Expected: `w`.
6. `empty_password` — input: `password("abcde", 3, 0)`. Expected: the empty string.
7. `parse_example` — input: the example's three parameter lines. Expected: seed `abcde`, start 60, length 8.
8. `parse_real_input` — input: the real input's three lines. Expected: seed `wfcvhqpj`, start 1673, length 16.
9. `parse_rejects_bad_input` — input: a missing key, a duplicate key, and a non-numeric start. Expected: `Err` for each.
10. `solve_example` — input: the example's parameter text through `common::solve`. Expected: `dceacbed`, exercising the same code path the binary uses.

Build order is test-first: each test above is added (with function signatures stubbed so it compiles), `cargo test` is run to watch it fail, and only then is the implementation written.

## Part 2

### What changes

Part 2 keeps the same seed, password length and input format, but the password
start becomes `password_start + [puzzle example removed]`. For the real input that is
`100000000001673`, so the string would have to hold `100000000001688` letters.
Direct simulation is now impossible: the least step count that reaches that
length is N = 14142136, the final string would be 100000012392324 letters (about
100 TB even at one byte per letter), and building it would take
100000012392316 appends. Part 2 therefore replaces forward simulation with
random access: it computes each of the 16 password letters by walking that
letter's *provenance* backwards through the append history, without ever
materialising the extended string.

### Input

Unchanged. `common::input::parse` still returns
`Params { seed, password_start, password_length }`. The new entry point
`common::solve_part2` adds the constant `PART2_START_OFFSET = 100_000_000_000_000`
to `password_start` with a checked add and calls `word_pass::password_at`; a
carry out of `usize` is reported as `ParseError::InvalidValue("Password start")`
rather than wrapping. The part 1 entry point `common::solve` is kept unchanged
for its regression tests; the binary calls `solve_part2`.

### Data structures

- `word_pass::letter_at(seed, index) -> char` — the 0-based `index`-th letter of
  the unbounded extended string, found by back-mapping.
- `word_pass::password_at(seed, password_start, password_length) -> String` —
  the 1-based password window read through `letter_at`; the binary's answer comes
  from here.
- Only the seed (`Vec<char>`) and the answer `String` exist; no extended string.

### Algorithm

Let `S = seed.len()` and `L(N) = S + N(N+1)/2` be the length after step N
(`L(0) = S`). Step N writes the block of positions `L(N-1) .. L(N)-1`, and the
letter it writes at block offset `j` is the reversed copy of position
`2N - 2 - j` of the string *before* step N:

```
value(q) = value(2N - 2 - (q - L(N-1)))     for L(N-1) <= q < L(N)
```

Because every step only appends, the string before step N is a prefix of every
later string, so the right-hand side is an ordinary index into the same
extended string. `letter_at(seed, q)` loops:

1. If `q < S`, return `seed[q]`.
2. Otherwise let `t = q - S` and find the least `N >= 1` with `N(N+1)/2 > t`
   (binary search over `1 ..= t+2`, products computed in `u128`); that N is the
   step that wrote q.
3. Set `q = 2N - 2 - (q - L(N-1))` and repeat from step 1.

Termination: the copy index is at most `2N - 2 < L(N-1) <= q`, so the index
strictly decreases on every hop and the walk ends in the seed. For the real
input the 16 password letters need at most 6 hops each (measured: 5 or 6), and
each hop is one ~47-iteration binary search, so the total work is
O(password_length * hops * log q) — a few thousand `u128` operations,
microseconds, with O(S + password_length) memory.

Correctness is anchored to the forward process: tests compare `letter_at`
against the simulated string at every position of both the example's 71-letter
string and the real seed's 1719-letter string, and against a fresh
1,000,015-letter simulation, before trusting it at index 10^14.

### Edge cases

- A password window far beyond anything simulable — the reason for the back-map.
- `password_start + [puzzle example removed]` overflowing `usize` → `checked_add`
  yields `ParseError::InvalidValue("Password start")`.
- `password_length == 0` → empty answer; `password_start == 1` → `seed[0]`.
- A seed shorter than two letters cannot supply step 2's copy window; the
  back-map asserts that the copy index lies inside the previous string, which is
  exactly the forward algorithm's own precondition.
- Positions use `usize` (10^14 fits on 64-bit) and the binary search multiplies
  in `u128`, so no intermediate product overflows.
- The identity only holds because appends never rewrite letters; the small and
  medium simulation comparisons re-verify it on every test run.

### Part 2 tests

Numbering continues from the part 1 tests; all are unit tests in the `common`
crate. The puzzle's part 2 example (seed `abcde`, start 60, length 8, offset
[puzzle example removed]) uses different parameters from the real puzzle, so it is
exercised through `word_pass::password_at` / `common::solve_part2`, and the
binary uses the real values parsed from `input.txt`.

11. `letter_at_matches_simulation_example` — input: `letter_at("abcde", q)` for
    every q in `0..=70`, compared with `extend_to_length("abcde", 71)`.
    Expected: every letter equal.
12. `letter_at_matches_simulation_real` — input: `letter_at("wfcvhqpj", q)` for
    every q in `0..=1718`, compared with `extend_to_length("wfcvhqpj", 1719)`.
    Expected: every letter equal.
13. `password_at_part2_example` — input:
    `password_at("abcde", [puzzle example removed], 8)`. Expected: `edebcaac`, the
    puzzle's stated part 2 password.
14. `password_at_matches_simulation_medium` — input:
    `password_at("abcde", 1_000_000, 16)` versus `password("abcde", 1_000_000, 16)`.
    Expected: equal, checking the fast path against a fresh million-letter
    simulation well beyond the small-range comparisons.
15. `password_at_part1_values` — input: `password_at("wfcvhqpj", 1673, 16)` and
    `password_at("abcde", 60, 8)`. Expected: `[answer]` and `dceacbed`,
    the part 1 answers reached through the new code path.
16. `password_at_edges` — input: `password_at("abcde", 1, 1)` and
    `password_at("abcde", 3, 0)`. Expected: `a` and the empty string.
17. `solve_part2_example` — input: the example's three parameter lines through
    `common::solve_part2`. Expected: `edebcaac`, exercising the same code path
    the binary uses.

Build order is again test-first: tests 11–17 are added with
`letter_at`/`password_at`/`solve_part2` stubbed, `cargo test` is run to watch
them fail, and only then is the back-mapping implemented.

## Self-test

Run in `/work` with the pinned offline toolchain (rustc 1.100.0 via `/usr/local/cargo/bin`), vendored/offline cargo config, and no dependencies beyond the workspace's own crates:

- `cargo test` — 10 passed, 0 failed, 0 ignored (0.04 s warm; first compile ~0.13 s). Red/green ran in three batches, each batch executed and observed failing before its implementation: word-extension tests (6 failures: `not implemented` panics), parsing tests (3 failures), end-to-end `solve` test (1 failure).
- `cargo run --release` on the real `input.txt` — warm run 0.02 s (release build ~0.27 s cold); stdout is exactly `[answer]\n`, checked with `od -c`, i.e. the answer and nothing else.
- `./target/release/day08` invoked directly — same single-line answer, exit status 0.
- Independent cross-check: a separate Perl implementation of the same specification reports 58 steps, final string length 1719 and answer `[answer]`, matching the Rust output and confirming the plan's predicted 58 steps / 1719-letter final string (needed length 1688).

Departures from the plan: none in design, API or results. Process note: the ten tests were added and turned green in three red/green batches (extension, parsing, end-to-end) rather than strictly one test at a time. `cargo fmt --check` could not run because `rustfmt` is not installed in the pinned minimal toolchain (offline, so it cannot be added); the code is formatted by hand in rustfmt style. The workspace is `/work` with `common` (library: `input` parsing + `word_pass` extension) and exactly one binary, `day08`, which reads `input.txt` (copied from `/puzzle/input.txt`) from the working directory.

### Part 2 self-test

Run in `/work` with the same pinned offline toolchain (rustc 1.100.0 via
`/usr/local/cargo/bin`) and no dependencies beyond the workspace's own crates:

- `cargo test` — 17 passed, 0 failed, 0 ignored (0.02 s warm). Red/green ran
  as planned: tests 11–17 were added with `letter_at`, `password_at` and
  `solve_part2` stubbed, and all 7 failed with `not implemented` panics before
  the back-mapping was written; after the implementation all 17 pass.
- `cargo run --release` on the real `input.txt` — warm run 0.017 s (first
  release build 0.30 s); stdout is exactly `[answer]\n`, checked with
  `od -c`, i.e. the answer and nothing else.
- `./target/release/day08` invoked directly — same single-line answer, 0.001 s,
  exit status 0.
- Independent cross-check: a separate Perl implementation that finds the
  writing step by integer square root instead of binary search reports
  `edebcaac` for the puzzle's part 2 example and `[answer]` for the
  real input, matching the Rust output. The part 1 answer `[answer]`
  is reproduced through both the original simulation path and the new
  `password_at` path.

Departures from the plan: none in design, API or results. The binary now calls
`solve_part2`; the part 1 `solve` entry point and its tests remain as a
regression anchor. `rustfmt` is still unavailable in the pinned minimal
toolchain, so formatting is checked by hand.
