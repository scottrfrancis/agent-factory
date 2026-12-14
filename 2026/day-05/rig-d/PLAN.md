---
principle: exhaustive branching over bounded press depth
category: simulation
principle_part2: reachability closure over a bounded screen (finite state space)
category_part2: graph search
---

# Day 5: Rhythmic Factory — part 1

## Approach

The microwave is a deterministic state machine whose state is a single non-negative integer
(the screen value). Part 1 asks for the set of values reachable from `0` by sequences of at
most three button presses, i.e. the image of the depth-<=3 prefix tree of all press sequences.
Because the depth is a small constant and the branching factor is the button count, the whole
reachable set is enumerated by breadth-first layer expansion: `S0 = {0}`, and
`S(i+1) = { apply(b, v) : v in Si, b in buttons }`; the answer is the sum of the distinct
values in `S0 U S1 U S2 U S3`. Deduplicating each layer with a hash set keeps the work at
(depth x distinct-values x buttons) instead of `buttons^depth` sequence visits, and it is what
makes "counting each distinct number only once" free — a value reachable in fewer presses is
counted once even though later layers re-derive it.

Each button is a pure function `u64 -> u64` implemented once (`Button::apply`), so the puzzle's
six semantics are unit-testable on their own. The depth is a run-time parameter of the search
function so the puzzle's 3-press/6-button example can be tested through the same code path; the
binary passes the real value, 3.

## Input

`input.txt` is a single line (possibly with a trailing newline) of whitespace-separated button
labels. One `regex` over the whole line extracts the labels:

```
\[(oct|bksp|\d+->\d+|[*]\d+|[/]\d+|\d)\]
```

alternatives ordered so `1->9` and `*12` win over a bare digit. Each captured label becomes a
`Button`:

| label     | `Button` variant         | fields                          |
|-----------|--------------------------|---------------------------------|
| [puzzle example removed]     | `Button::Append`         | `digit: u64` (exactly one digit)|
| `[*8]`    | `Button::Mul`            | `factor: u64` (1+ digits)       |
| `[/2]`    | `Button::Div`            | `divisor: u64` (1+ digits)      |
| `[1->9]`  | `Button::Remap`          | `from: u64`, `to: u64`          |
| `[oct]`   | `Button::Oct`            | —                               |
| `[bksp]`  | `Button::Backspace`      | —                               |

Parsing yields `Vec<Button>` (order irrelevant; duplicates harmless). The real input is
[input removed]
multipliers `*7` and `*8`, divisor `/2`, remaps `0->9` and `1->9`, `oct`, `bksp`.

## Data structures

- `enum Button { Append{digit}, Mul{factor}, Div{divisor}, Remap{from,to}, Oct, Backspace }`
  — the parsed button alphabet, held in a `Vec<Button>`.
- `rustc_hash::FxHashSet<u64>` — one set per BFS layer (moved into a `Vec` to iterate) plus one
  set accumulating every distinct value seen, which is what gets summed.
- `u64` for screen values; the sum is accumulated in `u128` and returned as `u64` (reachable
  values here are at most six digits, so no overflow is possible).

## Algorithm

1. `parse(text) -> Vec<Button>` with the regex above — O(input length).
2. `reachable(buttons, depth) -> FxHashSet<u64>`:
   - `frontier = {0}`, `seen = {0}`;
   - repeat `depth` times: `next = {}`; for each `v` in `frontier` and each button `b`,
     insert `b.apply(v)` into `next` and into `seen`; then `frontier = next`;
   - repeating `depth` times covers "at most depth presses", since layer `i` is exactly the
     values reached by sequences of length `i` and `seen` is the union over `i <= depth`.
3. `sum_reachable(buttons, depth) -> u64`: sum the set from step 2.
4. `solve(text) -> u64` = `solve_with_depth(text, 3)`.

Cost at this input: 9 buttons, depth 3 -> at most `9 + 81 + [puzzle example removed] = [puzzle example removed]` transitions, each an
O(digits <= 6) arithmetic or string operation; run time microseconds, memory a few hundred
`u64`s. Even 9 buttons at depth 5 would be 66 429 transitions.

## Edge cases

- The initial `0` counts as reachable with no presses (the example lists `0:`), so `seen`
  starts at `{0}` and the sum includes it (it contributes nothing).
- `Append` on `0` *replaces* the value (`0` then [puzzle example removed] -> `3`, not `03`); on non-zero it appends:
  `v * 10 + digit`.
- `Mul` and `Div` leave `0` at `0` (stated for [puzzle example removed]; floor division of 0 is 0).
- `Div` rounds down; input divisors are positive, so plain integer division is exact floor. A
  divisor of 0 cannot appear, so no guard is coded.
- `Remap` rewrites the decimal *digits* ([puzzle example removed] with [puzzle example removed] -> [puzzle example removed]; `0` with [puzzle example removed] -> `8`),
  simultaneously at all positions, and is a no-op when `from == to`. Since the value is in
  canonical decimal form, no leading zero can be minted.
- `Oct` re-reads the octal digits *as decimal* ([puzzle example removed] -> [puzzle example removed] -> [puzzle example removed]), i.e.
  `parse_decimal(format_octal(v))`; on `0` it yields `0`.
- `Backspace` on a single-digit value yields `0`, not the empty screen (`26` -> `2` -> `0` -> `0`).
- Distinctness: many sequences share a value (`[bksp]` alone, `[9][/2]`-style paths), and every
  shorter sequence is re-derived at greater depth; counting is by value, never by sequence.
- Repeated button labels, if present, are kept; their successors dedup in the set.

## Tests

In `common/src/lib.rs`'s test module. The puzzle example uses six buttons at depth 3, exercised
through the parameterised functions `reachable(buttons, depth)` / `solve_with_depth(text, depth)`;
the binary calls `solve(text)` = `solve_with_depth(text, 3)`.

| test | input | expected |
|------|-------|----------|
| `parse_example_buttons` | [puzzle example removed] | `Append{9}, Mul{9}, Div{2}, Remap{1,9}, Oct, Backspace` |
| `parse_real_line` | the real `input.txt` line | 9 buttons, kinds `Mul, Oct, Remap, Mul, Div, Remap, Backspace, Append, Append` |
| `puzzle_example_reachable_set` | example buttons, depth 3 | exactly `{0,1,2,4,5,8,9,11,13,36,40,49,81,89,99,[puzzle example removed],[puzzle example removed],[puzzle example removed],[puzzle example removed],[puzzle example removed],[puzzle example removed],[puzzle example removed]}` (22 values) |
| `puzzle_example_sum` | example line, depth 3 | [puzzle example removed] |
| `cross_check_by_sequence_enumeration` | example and real button sets, depths 0..=4 | the layer search's set equals the set built by explicitly enumerating every press sequence (recursion over sequences, dedup only at the end) |
| `apply_append` | `Append{3}` on `0`, `9`, `33` | `3`, `93`, `333` |
| `apply_mul` | `Mul{11}` on `0`, [puzzle example removed] | `0`, [puzzle example removed] |
| `apply_div` | `Div{7}` on [puzzle example removed], then on `16` | `16`, `2` |
| `apply_remap` | `Remap{1,8}` on [puzzle example removed]; `Remap{0,8}` on `0`; `Remap{1,1}` on `111` | [puzzle example removed], `8`, `111` |
| `apply_oct` | `Oct` on [puzzle example removed], then on [puzzle example removed], then on `0` | `[puzzle example removed]`, [puzzle example removed], `0` |
| `apply_backspace` | `Backspace` on `26`, `2`, `0` | `2`, `0`, `0` |
| `zero_presses` | example buttons, depth 0 | set `{0}`, sum `0` |

## Part 2

**What changes.** The press budget disappears and the *screen* gains a capacity: it displays at
most four digits, and any press whose result would need five digits "instead does nothing" — the
displayed value is unchanged. Two things follow, and they are the whole design change:

1. **The state space is finite.** Every displayed value lies in `0..=9_[puzzle example removed]` (`limit = 10^4 - 1`),
   because the only digit-growing buttons (`Append`, `Mul`, `Oct`) are exactly the ones the cap
   blocks. "Any number of presses" is therefore no longer a depth parameter to bound but a
   *reachability* question on a directed graph of at most 10 000 nodes: node = screen value,
   edge `v -> apply(b, v)` for each button `b`, and the answer is the sum of the values in the
   component reachable from `0` — the least fixpoint of `R = {0} U post(R)`.
2. **Each button gains a cap.** The transition function becomes
   `apply_capped(b, v) = if apply(b, v) > limit { v } else { apply(b, v) }`: compute the button's
   ordinary effect, and if it does not fit on the screen, keep the old value. One comparison
   covers all six button kinds, so no per-kind "would this overflow the display?" logic is needed
   and part 1's `apply` stays untouched. `Mul` inside `apply` switches to `saturating_mul` so that
   a huge factor on a huge value still yields a value that fails the `> limit` test instead of
   wrapping (indistinguishable for every value the puzzle actually reaches).

The search itself is a plain worklist (DFS/BFS) closure: pop a value, push every unseen successor,
stop when the list empties. Termination is guaranteed by the visited set, so no depth bound or
cycle detection is required — self-loops from blocked presses are simply edges to an already
visited node.

Which buttons the cap actually bites: `Append` on any value >= 1000; `Mul` whenever the product
exceeds 9 [puzzle example removed] (the puzzle's `[puzzle example removed] [puzzle example removed]` -> stays [puzzle example removed]); `Oct` when the octal digit string has
five or more digits, i.e. for `v >= [puzzle example removed]` (`[puzzle example removed] -> "10000"`, blocked); `Div`, `Backspace` and
`Remap` never grow the digit count and are never blocked.

**Functions added** (part 1's `reachable`/`solve_with_depth` stay, so part 1 keeps its own answer):

- `limit_for_digits(digits: u32) -> u64` = `10^digits - 1`; `MAX_DIGITS = 4`, `MAX_DISPLAY = 9_[puzzle example removed]`.
- `Button::apply_capped(self, value: u64, limit: u64) -> u64`.
- `reachable_within(buttons, limit) -> FxHashSet<u64>` — the closure, worklist-driven.
- `sum_reachable_within(buttons, limit) -> u64`, `solve_unbounded_with_limit(text, limit) -> u64`
  (the parameterised entry, used by the puzzle example and the two-digit-screen test) and
  `solve_unbounded(text) = solve_unbounded_with_limit(text, MAX_DISPLAY)`.
- The binary prints `solve_unbounded(input)`; part 1's `solve` remains a library function.

**Part 2 tests.**

| test | input | expected |
|------|-------|----------|
| `example_unbounded_sum` | example line, `solve_unbounded_with_limit(_, 9_[puzzle example removed])` | [puzzle example removed] |
| `two_digit_screen` | `[2] [puzzle example removed]`, limit `99` (two-digit screen) | 13 values `{0,2,4,8,16,22,32,42,44,64,82,84,88}`, sum `488` (hand-derived: multiplication stops at `64`, appends stop once the result would need three digits) |
| `display_limits` | digits 1, 2, 4 | `9`, `99`, `9_[puzzle example removed]`; `MAX_DISPLAY == limit_for_digits(MAX_DIGITS)` |
| `apply_capped_mul` | `Mul{2}` with limit `9_[puzzle example removed]` on [puzzle example removed], then on [puzzle example removed] | [puzzle example removed], [puzzle example removed] (blocked press leaves the display as it was — the puzzle's own example) |
| `apply_capped_append` | `Append{3}` with limit `9_[puzzle example removed]` on `0`, [puzzle example removed], `1234` | `3`, `9993`, `1234` |
| `apply_capped_oct` | `Oct` with limit `9_[puzzle example removed]` on `1234`, on [puzzle example removed] | `2322`, [puzzle example removed] (octal `10000` is five digits) |
| `apply_capped_never_blocks_shrinking` | limit `9_[puzzle example removed]`: `Div{2}` on `9999`, `Backspace` on `9999`, `Remap{1,9}` on `1111` | `4999`, [puzzle example removed], `9999` |
| `apply_capped_huge_factor` | `Mul{1_000_000_000_000_000_000}` on `9_[puzzle example removed]`, limit `9_[puzzle example removed]` | `9_[puzzle example removed]` (saturates, then blocked — no wraparound) |
| `closure_is_closed_under_buttons` | example and real buttons, limit `9_[puzzle example removed]` | for every reachable `v` and every button, `apply_capped(b, v)` is itself in the reachable set |
| `unbounded_values_are_capped` | example and real buttons, limit `9_[puzzle example removed]` | no reachable value exceeds the limit |
| `cross_check_unbounded_by_iteration` | example and real buttons, limits `9, 99, [puzzle example removed], 9_[puzzle example removed]` | the worklist closure equals a Kleene iteration that repeatedly applies all buttons to the whole seen set until it stops growing |
| `part_one_values_still_reachable` | real buttons | the part-1 depth-3 set is a subset of the capped closure (its largest value, `933`, is far under the cap) |

## Self-test, part 1

Built as a cargo workspace in `/work`: virtual `Cargo.toml` with members `common` (library, all
logic + tests) and `solve` (the workspace's only binary; it reads `input.txt` from its working
directory and prints the answer alone). Toolchain `cargo 1.100.0` / `rustc 1.100.0`, offline,
against the vendored set — only `regex` and `rustc-hash` are actually used.

- Test-first: the skeleton (`todo!()` bodies, full test module) was run first and gave
  `11 failed; 0 passed`, each failing with `not yet implemented`. One genuine red came from a
  mistake in my own expected set: I had transcribed the puzzle's example list without [puzzle example removed]
  (`[9][9][9]`), so `puzzle_example_reachable_set` reported `left: 22, right: 21`. The set in
  `PLAN.md` and in the test was corrected to the puzzle's 22 values, whose sum is indeed [puzzle example removed].
- `cargo test` (whole workspace): `12 passed; 0 failed` for `common`, plus empty `solve` and
  doc-test runs, finished in 0.01 s. No warnings; the two example button lines are `#[cfg(test)]`
  constants so the library builds warning-free.
- `cargo run --release` from `/work` on the real `input.txt`: prints `[answer]\n` and nothing else
  (verified with `od -c`: six bytes `1 8 9 5 7 \n`; stderr empty; exit 0). Measured with `time`:
  `real 0m0.002s`. A cold `cargo run --release` including the build is ~5.5 s.
- Intermediate facts, which all reproduce: the real input parses to the 9 expected buttons; the
  depth-3 reachable set holds 94 distinct values, largest `933`, sum `[answer]`. `933` is
  `[0->9][puzzle example removed][puzzle example removed]` — `0 -> 9 -> 93 -> 933`, so it exercises the "[puzzle example removed] applied to `0`" rule the
  example button set cannot test. `1` is `[puzzle example removed][/2]`, `7` is `[2][*7][/2]`.
- `cross_check_by_sequence_enumeration` compares the layer search against an explicit enumeration
  of every press sequence (recursion over sequences, deduplicated only at the end) for both the
  example and the real button sets at depths 0..=4, so the answer does not rest on the BFS alone.
- Departures from the plan: none functional. The plan's `FxHashSet`-per-layer is used as written;
  `Remap` and `Oct` are implemented through the value's decimal/octal digit text as described.
  `input.txt` is present both at the workspace root and in `solve/`, so the binary finds it
  whether it is started from `/work` or from `/work/solve`.

## Self-test, part 2

- Test-first, red then green: the part-2 tests were added against `todo!()` stubs for
  `limit_for_digits`, `Button::apply_capped` and `reachable_within`; `cargo test` then gave
  `12 passed; 12 failed`, every failure `not yet implemented` (the 12 part-1 tests stayed green
  throughout, and part 1's `[answer]` is untouched). Two compile errors appeared in the red phase,
  both in my test code rather than the library: the test named `limit_for_digits` shadowed the
  imported function of that name (`unexpected argument of type u32`), so it is now
  `display_limits`, and `for button in &buttons` iterated a `&&Vec<Button>` in
  `closure_is_closed_under_buttons`; the stray `&` is gone.
- After implementing the three functions (and making `Mul`/`Append` saturating inside `apply`),
  `cargo test` over the whole workspace: `24 passed; 0 failed` for `common` in 0.24 s, plus the
  empty `solve` and doc-test runs. `cargo build` emits no warnings. (No `clippy` or `rustfmt`
  component is installed for the pinned 1.100.0 toolchain, so neither was run.)
- `cargo run --release` from `/work` on the real `input.txt` prints `[answer]\n` and nothing else
  (`od -c`: nine bytes `4 0 7 6 7 6 8 3 \n`; stderr empty; exit 0), and so does the binary run
  from `/work/solve`. Timing the already-built binary with `time`: `real 0m0.004s`; a cold
  `cargo run --release` including the build is ~5.5 s. Total work: 8814 expanded values x 9
  buttons, i.e. under 80 k capped applications out of a 10 000-node state space.
- Intermediate facts, all reproduced from a throwaway stats test (deleted afterwards; the final
  suite is the 24 tests above). The example button set on a four-digit screen closes to 8040
  values summing to [puzzle example removed] — the puzzle's stated part-2 answer, which is the load-bearing
  check that the "press that would need five digits does nothing" rule is modelled correctly.
  Screen-size ladder (`reachable_within`) for the example / real sets:
  limit 9 -> 5 values, sum 16 / 8 values, sum 34; limit 99 -> 88, 3980 / 93, 4407;
  limit [puzzle example removed] -> 843, 377867 / 897, 417407; limit 9999 -> 8040, [puzzle example removed] / 8814, [answer].
  The real closure contains 8814 of the 10 000 displayable values, includes `0` and `9999`, and
  all 94 of part 1's depth-3 values are inside it.
- `cross_check_unbounded_by_iteration` confirms the worklist closure equals a Kleene iteration of
  the whole-image operator for both button sets at limits 9, 99, [puzzle example removed] and 9999;
  `closure_is_closed_under_buttons` confirms no reachable value has a successor outside the set;
  `apply_capped_*` pin the puzzle's own `[puzzle example removed] [puzzle example removed] -> [puzzle example removed]`, `[puzzle example removed] [puzzle example removed] -> [puzzle example removed]` example and the
  `Oct` five-digit block at [puzzle example removed]; `two_digit_screen` is checked by hand.
- Departures from the plan, both cosmetic: `MAX_DISPLAY` is written as the literal `9_[puzzle example removed]`
  because `limit_for_digits` uses `u64::pow`, which is not callable in a `const` item — the
  `display_limits` test asserts `MAX_DISPLAY == limit_for_digits(MAX_DIGITS)`, so a wrong literal
  is caught. And saturation was added to `Append` as well as `Mul`; it changes no value either
  part actually reaches, it only stops an absurd multiplier from wrapping into the display range.
