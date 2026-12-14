---
principle: exhaustive BFS over an explicit state graph (values are states, button presses are edges)
category: simulation
principle_part2: worklist transitive closure — reachability fixpoint on the bounded state space 0..=9999
category_part2: graph search
---

# Plan — Day 5: Rhythmic Factory (parts 1 & 2)

## Approach

The microwave screen is a single non-negative integer; every button is a pure function of that
value alone (the string operations act on its canonical decimal digits). So "every number
reachable with at most three button presses" is exactly the set of nodes at distance ≤ 3 from the
start node `0` in a small directed graph whose nodes are screen values and whose edges are the
`B` buttons. I do a level-by-level breadth-first expansion: start with `{0}`, apply every button
to every value of the current frontier, accumulate new values into a visited set, and repeat for
`presses` rounds. Because transitions depend only on the value, a value first reached at depth `d`
never needs to be re-expanded from a deeper path, so pruning against the global visited set is
sound and the visited set *is* the answer. Finally sum the distinct values.

The buttons are parsed from the input line into a small enum of operations, and each press is
applied with checked arithmetic so an absurd value (only possible if a part-2 variant allows many
appends/multiplies) is dropped instead of wrapping or panicking.

## Input

One line of space-separated bracketed buttons, e.g.

```
[input removed]
```

Parsing: scan the whole input text for every balanced `[` … `]` group (so line breaks and extra
whitespace between buttons are irrelevant), strip the brackets, and classify the inside:

| inside            | variant                       |
|-------------------|-------------------------------|
| `oct`             | `Button::Oct`                 |
| `bksp`            | `Button::Backspace`           |
| `*A`              | `Button::Mul(A as u64)`       |
| `/A`              | `Button::Div(A as u64)`, `A` must be > 0 |
| `A->B`            | `Button::Replace { from: "A", to: "B" }` |
| `A` (digits only) | `Button::Append("A")`         |

Anything else is a parse error (`Result`/`panic` with a message). `A`/`B` are kept as digit
*strings* for the string-valued buttons (`Append`, `Replace`) so the semantics stay faithful even
if a token has more than one digit; the numeric ones become `u64`. The example's button row
[puzzle example removed] parses through the same function, so the tests exercise the
real parser.

Types: `Microwave { buttons: Vec<Button> }`, `Button` as above, screen values are `u64`.

## Data structures

- `Vec<Button>` — the button row, in input order (order is irrelevant to the reachable set).
- `Vec<u64>` frontier — the values first reached at the current depth.
- `std::collections::HashSet<u64>` seen — all values reached at depth ≤ current; also the result
  set. (The set is at most `1 + B + B² + B³ = 730` entries for part 1, so a plain `HashSet` is
  fine; no vendored crate is needed.)
- `Vec<u64>` result — the sorted visited set, returned for deterministic output/tests.

## Algorithm

`reachable(presses)` with `B` buttons:

1. `seen = {0}`, `frontier = [0]`.
2. repeat `presses` times: for each `v` in `frontier`, for each button `b`, compute
   `w = press(v, b)`; if it is `Some(w)` and `seen.insert(w)` newly inserted, push `w` onto the
   next frontier. Replace `frontier` by the next frontier.
3. return `seen` sorted.

`press(v, b)` (all on `u64`, `None` on overflow/invalid):

- `Append(s)`: `if v == 0 { s.parse() } else { format!("{v}{s}").parse() }`, `None` if it does not
  fit.
- `Mul(a)`: `v.checked_mul(a)`.
- `Div(d)`: `v / d` (floor, integer division; `d > 0` guaranteed at parse time).
- `Replace { from, to }`: `format!("{v}").replace(from, to).parse()`. Empty result → `0`. Note
  `v == 0` with `from == "0"` naturally becomes `to`, matching the [puzzle example removed] example.
- `Oct`: `format!("{v:o}").parse::<u64>()` — the octal digit string re-read as a decimal display
  (`[puzzle example removed] → [puzzle example removed] → [puzzle example removed]`).
- `Backspace`: `v / 10` (covers "single digit becomes 0" and "0 stays 0").

Cost at the input's size: `B = 9` buttons, `presses = 3`, so at most `9 + 81 + [puzzle example removed] = [puzzle example removed]` presses
are evaluated and ≤ 730 values are stored — microseconds. Memory `O(|seen| · (1))` plus a handful
of small string formattings per press. The same function handles larger `presses` (part 2) at
`O(B^presses)` states; the values stay inside `u64` for up to ~19 appends.

## Edge cases

- The start value `0` counts as reachable ("no buttons pushed") and must be in the sum (it adds
  nothing, but it must be in the set).
- Pressing a button that leaves the value unchanged must not loop forever — handled by the
  visited set (e.g. `[*7]` on `0`, `[bksp]` on `0`, `[/2]` on `1`).
- `[bksp]` on a one-digit value gives `0`, and on `0` stays `0`.
- `[/A]` floors: `[puzzle example removed] → 16 → 2` (not round-to-nearest).
- `[oct]` reinterprets the octal digits as a decimal display, and the result is then used as a
  decimal number by later buttons (`[puzzle example removed] → [puzzle example removed]`, `[puzzle example removed] → [puzzle example removed]`).
- [puzzle example removed] replaces *all* occurrences (`[puzzle example removed] → [puzzle example removed]`), works on the digit string not the number, and
  on `0` with `from = "0"` yields `B`; a replacement that produces leading zeros (or all zeros)
  reads back as the corresponding value, e.g. `12 [1->0] → "02" → 2`, which is the value the
  screen would show.
- `[A]` on `0` replaces rather than appends (`0 → 3 → 33`, never `03`).
- Reaching the same value by several button sequences counts it once in the sum.
- Trailing newline / multiple lines of buttons are all read as one button row.

## Tests

All in `common/tests/microwave.rs` plus parser/press unit tests in `common/src/lib.rs`.

1. `puzzle_example_sum` — input [puzzle example removed], `reachable(3)`,
   sum == [puzzle example removed].
2. `puzzle_example_set` — same input, `reachable(3)` == exactly
   `{0,1,2,4,5,8,9,11,13,36,40,49,81,89,99,[puzzle example removed],[puzzle example removed],[puzzle example removed],[puzzle example removed],[puzzle example removed],[puzzle example removed],[puzzle example removed]}` (22 values incl. `0`).
3. `append_only` — input `[9]`, `reachable(3)` == `[0, 9, 99, [puzzle example removed]]`.
4. `at_most_n_not_exactly_n` — input `[9] [2]`, `reachable(1)` == `[0, 2, 9]` and `reachable(2)`
   == `[0, 2, 9, 22, 29, 92, 99]` (values from fewer presses stay in the set).
5. Per-button `press` unit tests from the puzzle text: `Append("3")`: `0→3`, `3→33`;
   `Mul(11)`: `0→0`, `[puzzle example removed]→[puzzle example removed]`; `Div(7)`: `[puzzle example removed]→16`, `16→2`; `Replace("1","8")`: `[puzzle example removed]→[puzzle example removed]`;
   `Replace("0","8")`: `0→8`; `Oct`: `[puzzle example removed]→[puzzle example removed]`, `[puzzle example removed]→[puzzle example removed]`; `Backspace`: `26→2`, `2→0`, `0→0`.
6. `parses_real_input` — the real row parses to 9 buttons:
   `Mul(8), Oct, Replace("0","9"), Mul(7), Div(2), Replace("1","9"), Backspace, Append("3"), Append("2")`.
7. `real_input_smoke` — on the real row, `reachable(0) == [0]`, `reachable(3)` has 94 values,
   includes `0`, tops out at `933`, and `sum_reachable(3) == [answer]` (the part-1 answer).
8. `brute_force_sequences_agree` — cross-check on both the example row and the real row: enumerate
   every sequence of length 1..=3 outright (`itertools::multi_cartesian_product` over the button
   list), apply it from `0`, and compare the resulting set with `reachable(3)`.

Unit test `scans_tokens_across_lines_and_spaces` checks the token scanner over a multi-line,
irregularly spaced button row.

## Part 2

### What changes

Two things, and the search strategy itself does not change.

1. **The state space is now bounded**: the screen holds at most four digits, so the only values
   that can ever be displayed are `0..=9999`. `presses` is no longer a bound at all — the question
   is the *reachability closure* of `0`, i.e. the least set `R` with `0 ∈ R` and
   `v ∈ R ⇒ press(v, b) ∈ R` for every button `b`.
2. **A press that would overflow the display does nothing**: it leaves the value unchanged instead
   of producing a longer one. [puzzle example removed] on [puzzle example removed] gives [puzzle example removed], and [puzzle example removed] on [puzzle example removed] (→ `16384`, five
   digits) leaves [puzzle example removed].

### Approach

Replace "BFS to depth `presses`" by a worklist fixpoint over the finite graph whose nodes are the
values `0..=9999` and whose edges are the capped presses. Keep a `seen` set and a stack of values
not yet expanded; pop a value, apply every button, and push each newly seen result. Every button
now returns a value (never "nothing"), so there is no frontier depth to track: the loop terminates
because `seen` is monotone and bounded by `10^max_digits`, and it stops exactly when `R` is closed
under all buttons — which by minimality is precisely the reachable set.

Since the state space only has `10^4` nodes, the whole closure is computed in one pass and never
needs the depth bound; the same function also answers the example's smaller capacities.

### Representation of the cap

The digits a button would show are computed as a *string* first, so the digit-count rule can be
applied before the value is accepted:

- `display_after(value, button) -> Option<String>` — the digit string the button would put on the
  screen (`None` only when the arithmetic itself is not representable, e.g. `[*A]` overflowing
  `u64`). It is the body of the part-1 `press`.
- `press(value, button) -> Option<u64>` (part 1) — `display_after` read back as a number.
- `press_capped(value, button, max_digits) -> u64` (part 2) — if
  `display_after(...).len() > max_digits`, return `value` unchanged ("the button does nothing");
  otherwise read it back. An unrepresentable result is likewise treated as "too long", so the
  press does nothing.

`Microwave::reachable_within(max_digits) -> Vec<u64>` (sorted) and
`Microwave::sum_reachable_within(max_digits) -> u64` run the worklist on `press_capped`; the
binary calls `sum_reachable_within(4)`. Part 1's `reachable(presses)` / `sum_reachable(presses)`
stay as they are, so part 1's tests keep passing.

An important equivalence, used for the cross-check test: "the button does nothing" and "the result
is discarded" reach the **same set of values**, because the no-op result equals the value already
being expanded, which is already in `R`. So growing the set with only the transitions that stay
within the cap — the part-1 machinery plus a `value < 10^max_digits` filter — must give exactly the
same closure. That gives a second, structurally different implementation to check against.

### Cost

`B = 9` buttons, `10^4` nodes ⇒ at most `9 · 10^4 = 9·10^4` presses, each a `format!` and a small
string walk: microseconds to low milliseconds, memory `O(10^max_digits)` for the set plus stack.
The example row needs 16 rounds of expansion (depth of the deepest value), the real row 13, so the
fixpoint is shallow and no pruning trick is needed.

### Edge cases (part 2)

- A no-op press must not stall or loop the worklist: it yields the value already being expanded,
  which `seen` already holds.
- The cap applies to *every* button, including ones that only look safe: `[oct]` on `9999` would
  show `23357` (five digits) and so does nothing, while `[oct]` on `1024` → `2000` is allowed;
  `[/2]` and `[bksp]` can never lengthen the display.
- `[A]` on `9999` (five digits) does nothing; on `0` it replaces, so it is one digit and allowed.
- [puzzle example removed] lengthens only when `B` is longer than `A`; with the real row's one-digit → one-digit
  replaces the length never changes.
- A replacement can produce leading zeros, which are not separate display digits: the string is
  read back as a number (`111 [1->0]` shows `0`), and the digit-count test is applied to the string
  the button produced — the literal "would cause the value displayed to exceed four digits". With
  this input's buttons (`from` and `to` both one digit) the two readings of "digits" coincide, so
  the ambiguity is unreachable; the chosen rule is exercised by a unit test.
- `0` is in the closure (zero presses) and adds nothing to the sum.
- Values are reachable by arbitrarily long sequences, so the answer is a property of the closure,
  not of any depth: sorting and summing distinct values only, once.

### Tests (part 2)

All in `common/tests/microwave.rs`, against `reachable_within` / `sum_reachable_within` / the new
`press_capped`.

1. `puzzle_example_closure` — input `[puzzle example removed]],
   `sum_reachable_within(4) == [puzzle example removed]`; the set has 8040 values, contains `0` and `9999`.
2. `cap_makes_an_overflowing_press_a_no_op` — `press_capped(·, ·, 4)` on the puzzle's own numbers:
   [puzzle example removed]: `[puzzle example removed] → [puzzle example removed]` and `[puzzle example removed] → [puzzle example removed]`; `[9]`: `[puzzle example removed] → 1239`, `9999 → 9999`;
   `[oct]`: `1024 → 2000`, `9999 → 9999`; `[/2]`: `9999 → 4999`; `[bksp]`: `9999 → [puzzle example removed]`;
   `[1->9]`: `1111 → 9999`; `[*9]` on `0 → 0`.
3. `closure_smaller_capacity` — row `[9]`: `reachable_within(1) == [0, 9]`,
   `reachable_within(2) == [0, 9, 99]`, `reachable_within(4) == [0, 9, 99, [puzzle example removed], 9999]`.
4. `closure_smaller_capacity_growth` — row `[puzzle example removed] [puzzle example removed]`, capacity 2:
   `reachable_within(2) == [0, 3, 6, 12, 24, 33, 48, 63, 66, 96]` (doubling `96` would need three
   digits, so `96` is a fixed point).
5. `closure_is_closed_under_every_button` — for both rows, applying every capped button to every
   value of `reachable_within(4)` yields a subset of it (the fixpoint really is closed).
6. `closure_matches_filtered_expansion` — cross-check: grow the set from `{0}` by repeated sweeps
   that use the *uncapped* `press` and keep only results `< 10^max_digits`, until a sweep adds
   nothing, and compare with `reachable_within(4)` for both rows (the equivalence argued above).
7. `closure_matches_depth_bfs` — cross-check: part-1-style level BFS on `press_capped` run until
   the frontier empties (16 rounds for the example, 13 for the real row) equals
   `reachable_within(4)`.
8. `real_input_closure` — on the real row, `sum_reachable_within(4) == [answer]`, the set has 8814
   values, contains `0` and `9999`, and is a subset of `0..=9999`.
9. Leading-zero replace: `press_capped(111, [1->0], 3) == 0`; `press_capped(111, [1->00], 4) == 111`
   (six digits would be displayed, so the press does nothing).

## Self-test (part 1)

What ran:

- `cargo test --offline` — 9 tests, all green (1 unit test in `common`, 8 integration tests in
  `common/tests/microwave.rs`), 0 warnings. It was driven test-first: with only the `todo!()`
  skeleton in place the first `cargo test` failed all 7 integration tests (`not yet implemented`),
  then the implementation turned them green.
- `cargo test --offline --release` — same 9 tests green in the release profile.
- `cargo run --offline --release` from `/work` (which is also `cargo`'s working directory, where
  `input.txt` sits) prints exactly `[answer]` and nothing else; the same binary run from `day05/`,
  which holds a copy of the input, prints the same. Binary wall time ≈ 1 ms (36 ms including
  cargo's own startup), `cargo test` ≈ 0.2 s.
- Cross-check: `brute_force_sequences_agree` reproduces the same 94-value set by enumerating all
  `9 + 81 + [puzzle example removed] = [puzzle example removed]` button sequences directly, and `puzzle_example_sum` reproduces the puzzle's
  [puzzle example removed] through the same `reachable(3)` entry point.

Answer to part 1: **[answer]** (94 distinct values, largest `933`).

Departures from the plan:

- `press` is an associated function `Microwave::press(value, &button)` rather than a method, since
  a button press does not depend on the rest of the button row; the tests call it that way.
- The plan's test 4 originally used [puzzle example removed] and expected `2` after one press; that was wrong (on a
  display of `0` multiplication leaves `0`), so the row is `[9] [2]`. This was a bad expectation in
  the plan, caught by the red run, not a bug in the implementation.
- Added the `brute_force_sequences_agree` cross-check test (test 8) beyond the plan's list; it
  pulls `itertools` in as a dev-dependency of `common` only, so the shipped `day05` binary still
  depends on nothing but `common`.
- `input.txt` is present both at the workspace root (where `cargo run` executes) and in `day05/`
  (so the binary also works when run from its package directory).

## Self-test (part 2)

What ran:

- `cargo test --offline` — 17 tests, all green (1 unit test in `common`, 16 integration tests in
  `common/tests/microwave.rs`: 8 inherited from part 1 plus the 8 new part-2 ones), 0 warnings.
  Test-first: the part-2 tests were written first and the first `cargo test` failed to build
  (`no method named reachable_within`, `no function press_capped`) — the red state — then
  `display_after` / `press_capped` / `reachable_within` turned every one of them green without
  touching a part-1 expectation; `puzzle_example_sum` ([puzzle example removed]) and `real_input_smoke` ([answer]) still
  pass unchanged.
- `cargo test --offline --release` — the same 17 tests green in 0.06 s.
- `cargo run --offline --release` from `/work` prints exactly `[answer]` and nothing else
  (`od -c` shows `[answer]\n`); the same binary run from `day05/`, which holds a copy of the input,
  prints the same. Wall time ≈ 7 ms for the binary (28 ms including cargo's own startup).
- The example row reproduces the puzzle's part-2 figure [puzzle example removed] through the same
  `sum_reachable_within(4)` entry point the binary uses (test `puzzle_example_closure`).
- Three independent agreements on the answer: the worklist (`reachable_within`), a repeated-sweep
  fixpoint that uses the *uncapped* `press` and discards results above `9999`
  (`closure_matches_filtered_expansion`), and level-by-level BFS on the capped press run until the
  frontier empties (`closure_matches_depth_bfs`) all produce the same 8814-value set on the real
  row; `closure_is_closed_under_every_button` confirms no button leaks out of it.
- The real closure: 8814 distinct values of the 10000 possible displays, `0` included, largest
  `9999`, sum `[answer]`. The deepest value is 13 presses away (16 for the example row), so the
  fixpoint is shallow.

Answer to part 2: **[answer]**.

Departures from the part-2 plan:

- None of substance. `press` was refactored so that both part 1 and part 2 read the same
  `display_after` digit string, which is what lets the digit-count rule sit in one place; part 1's
  public `press`/`reachable`/`sum_reachable` signatures and semantics are untouched.
- The helper `read_digits` disappeared in that refactor (its parse became the one line in `press`),
  since only `press` needed it.
- The workspace root had no `input.txt` at the start of this run, so it was re-copied from
  `/puzzle/input.txt` (to `/work/input.txt` and `/work/day05/input.txt`) before running the binary;
  the part-1 self-test note above describes that arrangement, which was not actually in place.
