---
principle: bounded breadth-first state enumeration
category: simulation
principle_part2: reachability closure (BFS flood fill) over a bounded state space
category_part2: graph search
---

# Day 5: Rhythmic Factory — plan

## Approach

The microwave's whole state is the displayed number, and every button is a
deterministic function from one number to the next. "Every number reachable
in at most three presses" is therefore the union of the BFS levels 0..=3 of
the graph whose nodes are numbers and whose edges are button presses, starting
at `0`. Because the future depends only on the current value, each level can
be deduplicated into a set before expanding it, and every value seen on any
level goes into one `seen` set. The answer is the sum of `seen`. With 9
buttons and 3 presses there are at most 1 + 9 + 81 + [puzzle example removed] states, so brute
force is instant.

## Input

One line of whitespace-separated tokens `[...]` (`/puzzle/input.txt` is
[input removed]
text is parsed into an `enum Button`:

| text            | variant                          |
|-----------------|----------------------------------|
| `oct`           | `Button::Oct`                    |
| `bksp`          | `Button::Backspace`              |
| `*A`            | `Button::Mul(u128)`              |
| `/A`            | `Button::Div(u128)` (A ≠ 0)      |
| `A->B`          | `Button::Replace(String, String)`|
| `A` (all digits)| `Button::Append(String)`         |

`A` / `B` in `Append` and `Replace` stay as decimal digit strings, since they
act on the textual display. `parse_buttons(&str) -> Result<Vec<Button>, String>`
returns an error for a token without brackets, an unknown word, non-digit
operands, or `/0`. Blank lines and surrounding whitespace are ignored.

## Data structures

- `Vec<Button>` — the buttons.
- Values are `u128` (input values stay in the hundreds; `u128` leaves lots
  of headroom). Arithmetic is checked and panics on overflow rather than
  silently producing a wrong sum.
- `FxHashSet<u128>` (`rustc-hash`) for `seen` and for the current frontier.

## Algorithm

1. `press(value: u128, button: &Button) -> u128`:
   - `Append(a)`: if `value == 0` the display becomes `a`, else the decimal
     string `value` followed by `a`; parse as `u128`.
   - `Mul(a)`: `value * a` (checked).
   - `Div(a)`: `value / a` (integer, rounds down).
   - `Replace(a, b)`: `value.to_string().replace(a, b)`, parsed as `u128`
     (so `0` with `[0->8]` gives `8`; any leading zeros are dropped as the
     display shows a number).
   - `Oct`: the octal digits of `value` read as a decimal number
     (`format!("{value:o}")` parsed base 10); `0 -> 0`.
   - `Backspace`: `value / 10` (one digit → `0`, `0` stays `0`).
2. `reachable(buttons: &[Button], presses: usize) -> FxHashSet<u128>`:
   `seen = {0}`, `frontier = {0}`; repeat `presses` times: `next` = all
   `press(v, b)` for `v` in frontier, `b` in buttons; add `next` to `seen`;
   `frontier = next`. (A value already seen at a shallower level can be
   dropped from `next`, since its successors are already covered within the
   budget — optional optimisation, not needed.)
3. `solve(input: &str, presses: usize) -> u128` = sum of `reachable`.
   `solve_part1(input)` = `solve(input, 3)`.
4. Binary reads `input.txt`, prints `solve_part1`.

Cost: at most `9^3 = [puzzle example removed]` presses on numbers of a few digits — microseconds.

## Edge cases

- `0` (no presses) is always reachable and counted (it adds 0 to the sum
  but matters for set semantics).
- Distinct numbers only: many sequences hit the same value (e.g. `[*9]`,
  `[/2]`, `[bksp]` on `0` all give `0`).
- Append on `0` replaces instead of producing a leading zero.
- `[0->9]` acts on the display `0` (giving `9`); replacement digits not in
  the display leave the value unchanged.
- `[bksp]` on a single digit gives `0`, on `0` stays `0`.
- `[oct]` on `0` stays `0`; on values < 8 is the identity.
- Division rounds down; `/0` is rejected at parse time.
- Trailing newline / extra whitespace in the input.

## Tests

The puzzle's example uses the same press count (3) as the real puzzle, but
tests also exercise other counts through `solve(input, presses)` /
`reachable(buttons, presses)`.

1. Example (puzzle): `solve("[9] [*9] [/2] [1->9] [oct] [bksp]", 3) == [puzzle example removed]`,
   and `solve_part1` of the same input `== [puzzle example removed]`.
2. Example reachable set: `reachable(.., 3)` sorted equals
   `0 1 2 4 5 8 9 11 13 36 40 49 81 89 99 [puzzle example removed] [puzzle example removed] [puzzle example removed] [puzzle example removed] [puzzle example removed] [puzzle example removed] [puzzle example removed]`.
3. Button examples from the text, via `press`:
   - [puzzle example removed]: `0 → 3 → 33`;
   - [puzzle example removed]: `0 → 0`, `[puzzle example removed] → [puzzle example removed]`;
   - [puzzle example removed]: `[puzzle example removed] → 16 → 2`;
   - [puzzle example removed]: `[puzzle example removed] → [puzzle example removed]`; [puzzle example removed]: `0 → 8`;
   - `[oct]`: `[puzzle example removed] → [puzzle example removed] → [puzzle example removed]`;
   - `[bksp]`: `26 → 2 → 0 → 0`.
4. Parsing: the example line parses to
   `[Append("9"), Mul(9), Div(2), Replace("1","9"), Oct, Backspace]`;
   trailing newline accepted; `[/0]`, `[foo]`, `9` (no brackets) rejected.
5. Small budgets on the example: `solve(.., 0) == 0` (set `{0}`),
   `solve(.., 1) == 9` (set `{0, 9}`).

## Part 2

Now the number of presses is unlimited, but the screen shows at most four
digits: a press whose result would exceed four digits (i.e. be `> 9999`)
does nothing, so the value stays the same. That bound makes the state space finite:
the values `0..=9999`. The answer is the sum of every value in the
connected component of `0` in the press graph. This is a plain BFS/flood fill
that runs until the frontier is empty, with no press budget.

Design changes:

- `try_press(value, button) -> Option<u128>`: same rules as `press`, but
  returns `None` instead of panicking when the result does not fit in
  `u128` (checked multiply, a failed parse of a long `Replace`/`Append`
  string). Part 1's `press` becomes `try_press(..).expect(..)`.
- `press_bounded(value, button, max_digits: u32) -> u128`: `limit =
  10^max_digits - 1`; `try_press` the button; if the result is `None` or
  `> limit`, return `value` unchanged (the button "does nothing"), otherwise
  the result. `max_digits` is the parameter. The puzzle (and its example)
  use 4. Tests can use smaller values to get sets small enough to check by hand.
- `reachable_bounded(buttons, max_digits) -> FxHashSet<u128>`: `seen = {0}`,
  stack/queue `[0]`; pop `v`, for each button `w = press_bounded(v, b,
  max_digits)`, and if `seen.insert(w)` then push `w`. Stops when the queue
  empties.
- `solve_bounded(input, max_digits) -> u128` = sum of `reachable_bounded`;
  `solve_part2(input) = solve_bounded(input, 4)`.
- The binary prints `solve_part2`.

Cost: at most 10^4 states × 9 buttons = 9·10^4 presses, each with a short
string format/parse. That is a few milliseconds. The sum is at most
`Σ 0..=9999 ≈ 5·10^7`, well within `u128`.

Part 2 edge cases:

- A press that would overflow does nothing, so it gives a self-loop, not a
  clamped value: [puzzle example removed] on [puzzle example removed] stays [puzzle example removed], not `9999`.
- Only the result is checked. A button whose result fits is applied even if
  some intermediate step would not fit. This only matters for strings, and
  there are none here.
- Buttons that shrink the value (`/`, `bksp`) can never trip the limit.
  Buttons that can grow it (append, `*`, `Replace`, and `oct` of a 4-digit
  number such as `oct 9999 = 23417`, which becomes a no-op) are all
  handled by the same check on the result.
- Leading zeros from a `Replace` (`A->0`) collapse as numbers, same as part 1.
  They do not arise with this input.

Part 2 tests (examples first):

6. Example (puzzle): `solve_part2("[9] [*9] [/2] [1->9] [oct] [bksp]") ==
   [puzzle example removed]`, also `solve_bounded(.., 4)`.
7. Screen limit example from the text, via `press_bounded(.., 4)`:
   [puzzle example removed]: `[puzzle example removed] → [puzzle example removed]`, `[puzzle example removed] → [puzzle example removed]`. Also `[oct]` on `9999` stays `9999`,
   and `[9]` on `9999` stays `9999`.
8. Small screen through `reachable_bounded(buttons, 1)` on the example
   (worked by hand): `0→9`; `9: /2→4, 1->9→9, bksp→0, others overflow`;
   `4→2→1→0`; `1: 1->9→9, oct→1`. Set `{0, 1, 2, 4, 9}`, sum `16`.
9. Consistency: on the example, all 22 part 1 values (`reachable(.., 3)`)
   are in `reachable_bounded(.., 4)`. Every prefix of a part 1 path is
   itself a part 1 value, and all of them are `≤ [puzzle example removed]`, so the bound never
   changes any of those presses.

## Self-test

- Layout: workspace `/work` with `common` (library: `Button`, `parse_buttons`,
  `press`, `reachable`, `solve`, `solve_part1`) and one binary `day05`.
  Only `rustc-hash` is used. Builds offline with cargo 1.100.0.
- `cargo test`: 5 tests pass (example sum [puzzle example removed], the exact 22-value example
  set, every button example from the text, parsing, and budgets 0 and 1).
- `cargo run --release` with `input.txt` (a copy of `/puzzle/input.txt`) in
  the working directory, run from both `/work` and `/work/day05`, prints
  `[answer]` and nothing else. It takes about 0.02 s wall time once built
  (release build 0.4 s).
- Where the build departed from the plan:
  - Red then green was only strictly followed for test 1. That test failed
    against `todo!()` stubs, then the whole design was implemented at once,
    so tests 2–5 passed on their first run. To check the tests really catch
    errors, I made two deliberate mutations. The first (`[/0]` accepted)
    made `parsing` fail. The second (`bksp` as identity, `oct` as hex) made
    `button_examples`, `example_reachable_set` and `example_sum` fail. The
    code was then restored.
  - The optional pruning was built: a value already in `seen` is not
    expanded again. The frontier is a `Vec`, not a set, because `seen`
    already removes duplicates.
  - The "append on 0 replaces" rule turned out to be the same, as numbers,
    as appending and parsing (`"09"` → 9). The code keeps it explicit
    anyway, and no test can tell the two apart.

### Part 2 self-test

- Library additions in `common`: `try_press`, `press_bounded`,
  `reachable_bounded`, `solve_bounded`, `solve_part2`. `press` now wraps
  `try_press`. The binary `day05` now prints `solve_part2`.
- Red then green: tests 6–9 were written first, against `todo!()` stubs,
  and `cargo test` showed all 4 failing (5 part 1 tests passing). Then
  `try_press` + `press_bounded` were built, which turned test 7 green. Then
  `reachable_bounded` and the solvers were built, which turned tests 6, 8
  and 9 green.
- `cargo test`: 9 tests pass, in 0.03 s. The release build has no warnings.
- `cargo run --release` with `input.txt` (a copy of `/puzzle/input.txt`,
  which was missing from the workspace and was copied in again) prints
  `[answer]` and nothing else, from both `/work` and `/work/day05`. Wall
  time is about 0.03 s through `cargo run` and 0.006 s for the binary alone.
- Where the build departed from the plan:
  - The flood fill uses a `Vec` as a stack (DFS order), not a queue. Order
    does not matter for a closure.
  - Test 7 got one extra check: `[9]` on `[puzzle example removed] → 9999` (a press that lands
    exactly on the limit is allowed).
