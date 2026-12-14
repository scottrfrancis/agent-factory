---
principle: bounded-depth exhaustive state-space enumeration (BFS layering)
category: simulation
principle_part2: fixpoint reachability on a bounded finite state graph
category_part2: graph search
---

# Plan — AoC 2026 Day 5, part 1

## Approach

Model each microwave button as a pure function `u64 -> u64`. Starting from the
singleton frontier `{0}`, apply every button to every value in the frontier to
produce the next frontier, repeating `max_presses` (3) times. The answer is the
sum of the union of all frontiers (distinct values, each counted once). The
state space is tiny (at most `1 + b + b² + b³` states for `b` buttons, `b = 9`
in the real input ⇒ ≤ 820 button applications), so plain exhaustive enumeration
with a hash set is the whole algorithm; no pruning or cleverness is needed.

## Input

[input removed]
[1->9] [bksp] [puzzle example removed] [2]`. The binary reads `input.txt` from its working
directory.

Parsing: split on ASCII whitespace; for each token strip the surrounding `[` /
`]`, then classify the inner text:

- `oct`        → `Button::Oct`
- `bksp`       → `Button::Bksp`
- `*A`         → `Button::Mul(A)`    (`A: u64`)
- `/A`         → `Button::Div(A)`    (`A: u64`)
- `A->B`       → `Button::Replace(A, B)` (both kept as `String`, may be multi-digit)
- otherwise    → `Button::Append(A)` (`A: u64`, per the puzzle a plain number)

## Data structures

- `enum Button { Append(u64), Mul(u64), Div(u64), Replace(String, String), Oct, Bksp }`
  in the `common` crate.
- `Vec<Button>` for the parsed input.
- `FxHashSet<u64>` (from vendored `rustc-hash`) for the current frontier and
  for the accumulating set of all reached values.

## Algorithm

`common` exposes:

- `apply(b: &Button, v: u64) -> u64` — semantics per the puzzle:
  - `Append(a)`: if `v == 0` the display is replaced by `a`, else the decimal
    digits of `a` are concatenated: `format!("{v}{a}").parse()`.
  - `Mul(a)`: `v * a` (so `0` stays `0`).
  - `Div(a)`: `v / a` (integer division rounds down; guard `a == 0` by leaving
    `v` unchanged — cannot occur in this puzzle's inputs).
  - `Replace(a, b)`: `v.to_string().replace(a, b)` re-parsed as `u64`
    (handles leading-zero collapse and `0 → b` naturally).
  - `Oct`: format `v` in octal, reinterpret those digits as decimal:
    `format!("{v:o}").parse()`.
  - `Bksp`: `v / 10` (drops the rightmost digit; single digit ⇒ `0`; `0` ⇒ `0`).
- `reachable(buttons: &[Button], max_presses: u32) -> FxHashSet<u64>`:
  `all = frontier = {0}`; repeat `max_presses` times:
  `frontier = { apply(b, v) | v ∈ frontier, b ∈ buttons }`, then
  `all ∪= frontier`. Returns `all`.
- `solve(input: &str, max_presses: u32) -> u64`: parse, enumerate, return
  `reachable(...).iter().sum()`.

The binary calls `solve(&input, 3)` and prints only the answer.

Cost: `O(max_presses · b · |frontier|)` button applications; with
`max_presses = 3`, `b ≤ 9` this is ≤ 820 applications, each on values well
under 2^20 (three appends ⇒ ≤ 3 digits; two multiplies by ≤ 9 from a 2-digit
start ⇒ ≤ ~10⁴). Runs in microseconds; `u64` cannot overflow.

## Edge cases

- Zero presses counts: `0` is always reachable (start state is in the union).
- `Append` onto `0` replaces, not concatenates (`0` + [puzzle example removed] ⇒ `3`, not `03`).
- `Append` of multi-digit `A` (concatenation via strings handles it).
- `Mul`/`Div`/`Bksp`/`Oct`/`Append` on `0` behave as the text states
  (`0*A = 0`, `0/A = 0`, `bksp` on `0` ⇒ `0`, `oct` on `0` ⇒ `0`).
- `Replace(a, _)` where `a` does not occur leaves the value unchanged
  (`str::replace` semantics); multi-digit `a`/`b` work.
- `Oct` of `0` is `"0"` ⇒ `0` — no new value, fine with a set.
- Distinctness: the same value reached by different sequences counts once
  (hash set union).
- Division by zero in a hypothetical `[/0]` button: guarded (no-op) and not
  present in the input.

## Tests

All in the `common` crate.

1. **Puzzle example (end-to-end, sums)**: buttons `[9] [*9] [/2] [1->9] [oct]
   [bksp]`, `solve(text, 3) == [puzzle example removed]`. (Parameter `max_presses` passed to
   `solve`; the binary uses the real value `3`.)
2. **Puzzle example (exact reachable set)**: `reachable(&buttons, 3)` equals
   the 23 listed values `{0, 1, 2, 4, 5, 8, 9, 11, 13, 36, 40, 49, 81, 89,
   99, [puzzle example removed], [puzzle example removed], [puzzle example removed], [puzzle example removed], [puzzle example removed], [puzzle example removed], [puzzle example removed]}` — plus assert `sum == [puzzle example removed]`.
3. **Append**: `0 -[puzzle example removed]-> 3 -[puzzle example removed]-> 33` (apply twice).
4. **Mul**: `0 -[puzzle example removed]-> 0`; `[puzzle example removed] -[puzzle example removed]-> [puzzle example removed]`.
5. **Div**: `[puzzle example removed] -[puzzle example removed]-> 16 -[puzzle example removed]-> 2`.
6. **Replace**: `[puzzle example removed] -[puzzle example removed]-> [puzzle example removed]`; `0 -[puzzle example removed]-> 8`.
7. **Oct**: `[puzzle example removed] -[oct]-> [puzzle example removed] -[oct]-> [puzzle example removed]`.
8. **Bksp**: `26 -[bksp]-> 2 -[bksp]-> 0 -[bksp]-> 0`.
9. **Parse**: the example token line [puzzle example removed] parses
   to `Append(9), Mul(9), Div(2), Replace("1","9"), Oct, Bksp`.

Test-first: write all tests, `cargo test` must fail (no implementation), then
implement until green.

## Part 2

Part 2 changes the exploration, not the buttons: presses are now *unlimited*,
but the screen displays **at most four digits** — if a button would produce a
value with more than four digits, the button is a no-op (the value stays). The
state space is therefore the finite set `0..=9999` (10 000 nodes), and the
question becomes plain graph reachability: the answer is the sum of every node
reachable from `0` in the state graph whose edges are the buttons.

### What changes vs part 1

- New semantics live in `common::apply_bounded(b, v, max_digits) -> u64`: it
  computes the raw successor exactly as `apply` does, but returns `v`
  unchanged whenever the raw result has more than `max_digits` decimal digits,
  i.e. is greater than `cap = 10^max_digits - 1`. Overflow-safe: `Append`,
  `Replace` and `Oct` parse their formatted string with `.parse().ok()` (a
  parse failure from an over-long string means > 4 digits anyway ⇒ no-op);
  `Mul` uses `checked_mul`; `Div` and `Bksp` can never grow the value.
- New enumeration `common::reachable_bounded(buttons, max_digits) ->
  FxHashSet<u64>`: fixpoint closure instead of layered BFS — DFS with a work
  stack from `{0}`, pushing `apply_bounded`'s results that were not yet
  visited. Self-loops (no-ops) and cycles are handled by the visited set; the
  loop terminates after at most `10^max_digits` insertions.
- New `common::solve_part2(input, max_digits) -> u64` = parse +
  `reachable_bounded` + sum.
- The binary switches from `solve(&input, 3)` to `solve_part2(&input, 4)` and
  still prints the answer alone. Part 1's functions stay untouched.

Cost: ≤ `10^max_digits · b` edge applications (10 000 · 9 = 90 000 for the
real input), each on values ≤ 9999 — sub-millisecond. The sum fits `u64`
trivially (≤ 49 995 000).

### Edge cases (part 2)

- `*8` of `9999` = 79 992 > 9999 ⇒ no-op; `oct` of `9999` is `23417` (5
  digits) ⇒ no-op, even though oct of smaller values (e.g. `4095` → `7777`)
  is allowed — digit growth is possible for `oct`.
- `Append` onto `0` still replaces, and a button argument `A` that itself has
  > 4 digits would be a permanent no-op (handled by the general cap check).
- `Replace` can also grow digits (`[9->99]` on `9999` → 8 digits ⇒ no-op);
  the numeric (not string-length) check is used, so any leading-zero collapse
  stays faithful to “value exceeds four digits”.
- `Div`/`Bksp` only shrink or keep values, so they never trigger the cap.
- Termination is guaranteed by the visited set, not by a press counter.

### Tests (part 2)

All in the `common` crate, written test-first (stubs `todo!()` first, red,
then implement to green). Parameter: `max_digits` (example and real puzzle
both use 4).

10. **Puzzle example (part 2, end-to-end)**: buttons `[9] [*9] [/2] [1->9]
    [oct] [bksp]`, `solve_part2(text, 4) == [puzzle example removed]`.
11. **Cap on multiply**: `apply_bounded(Mul(2), [puzzle example removed], 4) == [puzzle example removed]`;
    `apply_bounded(Mul(2), [puzzle example removed], 4) == [puzzle example removed]` (16 384 > 4 digits ⇒ no-op).
12. **Cap on oct**: `apply_bounded(Oct, 9999, 4) == 9999` (octal `23417` is 5
    digits); `apply_bounded(Oct, 4095, 4) == 7777` (still 4 digits).
13. **Cap on append**: `apply_bounded(Append(9), [puzzle example removed], 4) == 9999`;
    `apply_bounded(Append(9), 9999, 4) == 9999` (no-op).
14. **Cap on replace**: `apply_bounded(Replace("9"->"99"), 9999, 4) == 9999`
    (8-digit result ⇒ no-op), while `Replace("1"->"9")` on `1111` is `9999`.
15. **Bounded fixpoint termination**: with only button `[1]` and
    `max_digits = 4`, `reachable_bounded` is exactly `{0, 1, 11, 111, 1111}`
    and `solve_part2("[1]", 4) == 1234` (the next append is a no-op).

## Self-test

- Red phase: all 9 tests failed against `todo!()` stubs (`0 passed; 9 failed`).
- Green phase: after implementing `parse`/`apply`/`reachable`/`solve`,
  `cargo test` passes — 9/9 unit tests, including the example sum [puzzle example removed] and
  the exact 22-value reachable set.
- `cargo run --release` on the real `input.txt` (copied to `/work/input.txt`,
  run with `/work` as the working directory) prints the answer and nothing
  else: `[answer]\n` (verified byte-for-byte with `od -c`), in ~0.39 s total
  (release build + run; run itself is sub-millisecond).
- Departures from the plan: none — the code matches the plan exactly
  (`u64` values, `FxHashSet` layering, max 3 presses in the binary via the
  `max_presses` parameter of `solve`).

### Part 2 self-test

- Red phase: 6 new tests failed against `todo!()` stubs of `apply_bounded` /
  `reachable_bounded` / `solve_part2` (`9 passed; 6 failed`).
- Green phase: after implementing them, `cargo test` passes 15/15, including
  the part 2 example `solve_part2(example, 4) == [puzzle example removed]` and the cap rules
  for `*`/`oct`/append/replace.
- One plan fix during green: the hand-computed fixture sum for the small
  `[1]`-only fixpoint test was 1222 but is arithmetically 1234
  (0+1+11+111+1111); the reachable *set* assertion passed unchanged, only the
  expected sum constant was corrected.
- The binary now calls `solve_part2(&input, 4)`. `cargo run --release` from
  `/work` (build ~0.39 s, run sub-millisecond; 0.395 s total wall) on the real
  input prints the answer alone: `[answer]\n` (verified byte-for-byte with
  `od -c`).
- Departures from the plan: none beyond the corrected fixture constant above.
