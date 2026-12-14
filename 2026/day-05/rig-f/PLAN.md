---
principle: breadth-first reachability over a deterministic state machine
category: graph search
principle_part2: finite-state saturation under a display cap
category_part2: graph search
---

# Approach

Treat the fancy microwave as a deterministic finite-state machine. The state is
the *digit string shown on the screen* (a string rather than an integer, because
`[A]`, [puzzle example removed] and `[bksp]` are digit/string operations), and every button is a
pure function `String -> String` on that state. "Every number reachable in at
most three button presses" is then a bounded reachability query: start a
breadth-first search at the initial screen `"0"`, expand it level by level for
at most `max_presses = 3` levels, deduplicate states, and sum the numeric value
of every distinct reachable number once.

The puzzle's example pins down the semantics: `[oct]` rewrites the screen to
the octal digits of the value (`[puzzle example removed] -> [puzzle example removed] -> [puzzle example removed]`), `[1->9]` rewrites `81` to
`89`, and `[bksp]` on a one-digit screen yields `0`. With the Elves' button set
no button maps a digit to `0`, so a screen can never acquire a leading zero and
the state string is always the canonical decimal representation of its value;
the search deduplicates on the string while the sum deduplicates on the parsed
integer.

Workspace layout: a cargo workspace with the shared library in `common` (button
parsing, the press function and the reachability search) and exactly one binary
crate, `day05`, which reads `input.txt` from its working directory, calls the
library and prints only the answer for the part being solved. Part 1 uses
`max_presses = 3`; part 2 (below) uses the four-digit cap, and the binary
currently prints the part-2 answer.

# Input

The binary reads `input.txt` from its working directory. The file is one line
of space-separated button tokens, for example the real input:

```
[input removed]
```

`parse_buttons(&str) -> Result<Vec<Button>, ParseError>` trims the line, splits
on ASCII whitespace, and requires every token to have the form `[...]`. The text
between the brackets selects a variant of:

```rust
pub enum Button {
    Append(String),          // [A]      append digits A (a lone "0" screen is replaced)
    Multiply(u64),          // [*A]     value * A
    Divide(u64),            // [/A]     value / A rounded down, A > 0
    Replace(String, String), // [A->B]  replace every occurrence of A with B
    Octal,                  // [oct]    show the octal digits of the value
    Backspace,              // [bksp]   drop the last digit; "0" if none left
}
```

`A` and `B` are kept as digit strings so that `[A->B]` is a literal substring
replacement and `[A]` appends the literal digits. A body must be non-empty and
consist of ASCII digits only; `A` in `[*A]` and `[/A]` is parsed as `u64` (any
size, e.g. [puzzle example removed]), and `[/0]` is rejected. Malformed input (missing brackets,
unknown body, empty or non-numeric operand) is reported as a `ParseError`
rather than silently ignored.

The numeric value of a screen is `display.parse::<u64>()`; on a digit string
this never fails.

# Data structures

- `Button` enum (above): the parsed button list, shared by every level of the
  search; derived `Clone, Debug, PartialEq, Eq` so tests can compare it.
- `String`: the microwave state, exactly the digits on the screen.
- `HashSet<String>` `visited`: screens already expanded, so each distinct screen
  is expanded once (correct because identical screens have identical futures).
- `Vec<String>` for the current BFS frontier and the next one, so the press
  limit is exact and states are not expanded at the wrong depth.
- `BTreeSet<u64>` `values`: the numeric value of every visited screen, collected
  once, so duplicates reachable by several press sequences are counted once;
  sorted order makes test assertions deterministic.
- `u64` arithmetic. After three presses a value is bounded: `[A]` multiplies by
  at most 10, `[*8]` by 8, `[*7]` by 7, and `[oct]` maps `v` to at most `10 * v`
  (its octal digits are at most one digit longer than `v`'s decimal length), so
  values stay in the low thousands and `u64` cannot overflow.

# Algorithm

1. Parse the button list (`parse_buttons`).
2. `reachable_values(buttons, max_presses)`:
   - `visited = {"0"}`, `frontier = ["0"]`, `values = {0}`.
   - For each depth `1..=max_presses`: apply every button to every screen in the
     frontier (`press`), keep only screens not already in `visited`, insert them
     into `visited`, add their parsed values to `values`, and make them the next
     frontier; stop early if the frontier is empty.
   - Return `values`.
3. `sum_reachable(buttons, max_presses)` sums the returned set; `solve(input,
   max_presses)` parses and sums, and is the part-1 entry point used with
   `max_presses = 3`; part 2 adds the capped counterpart described below and
   the binary calls that one.

Cost: with `B` buttons and at most `k` presses there are at most `B^k = 9^3 =
[puzzle example removed]` press sequences, hence at most a few hundred distinct screens; each press
copies a string of at most a few characters. The whole search is O(B^k * L)
time and memory, i.e. microseconds, and no clever pruning is needed.

# Edge cases

- `max_presses = 0`: only the initial screen `0` is reachable, sum `0`.
- Screen `"0"`: `[*A]`, `[/A]`, `[oct]` and `[bksp]` all leave `0`; `[A]`
  replaces the lone `0` instead of appending ([puzzle example removed] on `0` gives `3`), and
  `[0->B]` rewrites it ([puzzle example removed] on `0` gives `8`).
- `[bksp]` on a one-digit screen gives `0`; repeated presses stay `0`.
- Division rounds down (`9 / 2 = 4`, `[puzzle example removed] / 7 = 16` then `2`); `[/0]` is
  rejected at parse time.
- [puzzle example removed] replaces *all* occurrences, not just the first ([puzzle example removed] with `[1->9]`
  becomes [puzzle example removed]), and operates on the screen string.
- `[oct]` uses the decimal value of the screen and the resulting octal digits
  are read as a decimal number again (`[puzzle example removed] -> [puzzle example removed] -> [puzzle example removed]`).
- The same number is reachable by many press sequences; the `BTreeSet` counts
  each distinct number once, and `0` (no presses) is included.
- Leading zeros cannot arise with the Elves' buttons (no `A->0` button); the
  implementation still models the screen as a string, so such a button set
  would follow the same string semantics instead of an integer shortcut.
- Empty or blank input yields no buttons; the reachable set is `{0}` and the
  sum is `0`.

# Part 2

Rule change: the screen can display at most four digits. A button whose
result would display more than four digits does nothing (the screen is left
unchanged, so the same button may succeed later from a different screen); a
button whose result fits is applied normally. Starting from `0`, the answer
is the sum of every distinct value reachable with *any* number of presses.

The digit cap makes the state space finite. The state is still the canonical
digit string of the displayed value, and the cap limits it to the `10^4`
screens `"0"` through `"9999"` (one to four digits). "Any number of presses"
is therefore plain reachability in a finite graph: flood fill from `"0"`
applying every button, deduplicating on the canonical screen, until no new
screen is produced. A blocked press returns the current screen, so it adds no
state and needs no special handling beyond skipping it.

The digit count is a property of the displayed *value*: a replacement such as
`[1->0]` on `10` produces the digits `00`, whose value is `0` and which is
displayed as `0`. Every result is therefore canonicalised (leading zeros
stripped, empty result mapped to `"0"`) before the four-digit check, and the
state remains the canonical decimal string of its value — the invariant part 1
already relies on.

New library API:

- `press_capped(display, button, max_digits) -> Option<String>`: apply the
  part-1 `press`, canonicalise the result, and return `None` if the canonical
  result has more than `max_digits` digits, otherwise `Some(result)`.
- `reachable_values_capped(buttons, max_digits) -> BTreeSet<u64>`: flood fill
  (queue-based) from `"0"` over `press_capped` until the queue empties.
- `sum_reachable_capped(buttons, max_digits) -> u64` and
  `solve_capped(input, max_digits) -> Result<u64, ParseError>`, the part-2
  counterparts of `sum_reachable` / `solve`.
- `pub const MAX_DIGITS: usize = 4` holds the real puzzle's cap. The binary
  now calls `solve_capped(&input, MAX_DIGITS)` and prints only the part-2
  answer; the part-1 functions stay as they are and their tests keep passing.

Cost: at most `10^4` states, each expanded once with at most `B = 9` buttons,
so at most 90,000 presses; each press copies a string of at most a few
characters. The flood fill is O(10^4 * B * L) time and memory, i.e. well under
a millisecond, and the sum is at most `10^4 * 9999 < 10^8`, comfortably inside
`u64`.

Part-2 edge cases:

- Multiply at the cap: `[puzzle example removed] [puzzle example removed] -> [puzzle example removed]`, but `[puzzle example removed] [puzzle example removed]` would be `16384`
  (five digits) and does nothing.
- Octal at the cap: `4095 [oct] -> 7777` (four digits), but `[puzzle example removed] [oct]` would
  be `10000` (five digits) and does nothing, as does `[oct]` on any value
  `>= [puzzle example removed]`; `9999 [oct]` is blocked.
- Append at the cap: `[puzzle example removed] [9] -> 9999`, but `9999 [9]` would be `99999` and
  does nothing.
- Replace at the cap: a replacement that grows the display past four digits
  (`[puzzle example removed] [9->99]` would be `999999`) does nothing; replacements may also shrink
  the display (`9999 [9->1] -> 1111`).
- Divide and backspace never exceed the current digit count, so they are
  never blocked.
- A replacement can yield leading zeros (`10 [1->0] -> 00`); the value is `0`,
  shown as `0`, one digit, so the press is allowed and the state is `"0"`.
- A blocked press leaves the value unchanged, so the value remains reachable
  and the flood fill simply continues.
- The reachable set includes `0` (no presses) and every distinct value once.
- Empty or blank input yields the reachable set `{0}` and sum `0`.

# Tests

Tests live in `common/tests` and call the library directly. `max_presses` is a
parameter of `reachable_values` / `sum_reachable` / `solve`, so the example and
the real input use the same function; part 1 uses the real puzzle's 3 presses.
Part-1 tests are in `common/tests/examples.rs`; part-2 tests are in
`common/tests/part2.rs` and call the `*_capped` functions with `max_digits = 4`
(the real puzzle's cap).

1. `example_set` (puzzle example): input [puzzle example removed],
   `reachable_values(.., 3)` returns exactly
   `[0, 1, 2, 4, 5, 8, 9, 11, 13, 36, 40, 49, 81, 89, 99, [puzzle example removed], [puzzle example removed], [puzzle example removed], [puzzle example removed],
   [puzzle example removed], [puzzle example removed], [puzzle example removed]]`.
2. `example_sum` (puzzle example): same input, `sum_reachable(.., 3)` is [puzzle example removed].
3. `append` (puzzle text): `press("0", Append("3")) == "3"`, then pressing
   `Append("3")` again gives `"33"`.
4. `multiply` (puzzle text): `press("0", Multiply(11)) == "0"` and
   `press("[puzzle example removed]", Multiply(11)) == "[puzzle example removed]"`.
5. `divide` (puzzle text): `press("[puzzle example removed]", Divide(7)) == "16"`, then `"2"`.
6. `replace` (puzzle text): `press("[puzzle example removed]", Replace("1", "8")) == "[puzzle example removed]"` and
   `press("0", Replace("0", "8")) == "8"`.
7. `octal` (puzzle text): `press("[puzzle example removed]", Octal) == "[puzzle example removed]"`, then `"[puzzle example removed]"`.
8. `backspace` (puzzle text): `press("26", Backspace) == "2"`, then `"0"`, then
   `"0"`.
9. `no_presses`: `reachable_values(&[], 0)` is `{0}` and the sum is `0`.
10. `one_press`: `reachable_values(&[Append("9")], 1)` is `{0, 9}`.
[input removed]
    [2]` yields the nine variants in order; `[2/]` and `[/0]` are errors.
12. `blank_input`: `solve("   \n", 3)` is `Ok(0)`.

Part-2 tests (in `common/tests/part2.rs`):

13. `example_part2_sum` (puzzle example): input `[9] [*9] [/2] [1->9] [oct]
    [bksp]`, `sum_reachable_capped(.., 4)` is [puzzle example removed] (the puzzle's stated
    part-2 answer).
14. `example_part2_count`: the same input has `8040` distinct reachable values
    in `reachable_values_capped(.., 4)`, including `0` and `9999`.
15. `cap_multiply`: `press_capped("[puzzle example removed]", Multiply(2), 4)` is
    `Some("[puzzle example removed]")`; `press_capped("[puzzle example removed]", Multiply(2), 4)` is `None`.
16. `cap_octal`: `press_capped("4095", Octal, 4)` is `Some("7777")`;
    `press_capped("[puzzle example removed]", Octal, 4)` and `press_capped("9999", Octal, 4)` are
    `None`.
17. `cap_append`: `press_capped("[puzzle example removed]", Append("9"), 4)` is `Some("9999")`;
    `press_capped("9999", Append("9"), 4)` is `None`.
18. `cap_replace_grow`: `press_capped("[puzzle example removed]", Replace("9", "99"), 4)` is `None`.
19. `cap_replace_canonicalise`: `press_capped("10", Replace("1", "0"), 4)` is
    `Some("0")` — leading zeros are not displayed digits.
20. `cap_divide_backspace`: `press_capped("9999", Divide(2), 4)` is
    `Some("4999")` and `press_capped("9999", Backspace, 4)` is `Some("[puzzle example removed]")`;
    neither can ever be blocked.
[input removed]
    [bksp] [puzzle example removed] [2]", 4)` is `Ok([answer])` and
    `reachable_values_capped(.., 4)` has `8814` values; the expected number is
    the independent Node reference's result, cross-checked against the
    published example answer in test 13.
22. `part1_unchanged`: `solve(real input, 3)` is `Ok([answer])` (the part-1 answer
    still holds) and the part-1 tests above still pass unchanged.
23. `blank_input_part2`: `solve_capped("   \n", 4)` is `Ok(0)`.

# Self-test

- `cargo test` (whole workspace): 23 tests — 12 part-1 tests in
  `common/tests/examples.rs` and 11 part-2 tests in `common/tests/part2.rs` —
  all pass (23 passed, 0 failed). Part 1 keeps its exact 22-number example set
  and sum [puzzle example removed]; part 2 reproduces the puzzle's example sum [puzzle example removed]
  (8040 distinct values) and asserts the real input's sum `[answer]` (8814
  distinct values). Wall time 0.37 s including compilation.
- `cargo run --release` in `/work` on `input.txt` (copied from
  `/puzzle/input.txt` into the workspace root): prints `[answer]` and nothing
  else (`od -c` shows `4 0 7 6 7 6 8 3 \n`). Build 0.40 s; run 0.04 s.
- Independent cross-check: a separate Node flood fill with no shared code
  (applying the same rules independently: canonical digit strings, blocked
  presses above four digits, deduplication to a fixpoint) also finds 8040
  values summing to [puzzle example removed] for the example and 8814 values summing to
  `[answer]` for the real input; it also reproduces the part-1 answers [puzzle example removed]
  and `[answer]`, matching the Rust search.
- Departures from the plan: none in design, parsing, state model, search or
  cost. Implementation notes: the library API is re-exported from the crate
  root so the binary can call `common::solve_capped`; the binary now prints
  the part-2 answer only, while the part-1 API and its tests are unchanged;
  `rustfmt` is not installed for the pinned offline toolchain (`cargo fmt`
  reports the missing component), so formatting was verified by hand.
