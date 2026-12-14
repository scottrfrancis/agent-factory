---
principle: breadth-first state enumeration with deduplication
category: graph search
principle_part2: graph reachability over a bounded state space
category_part2: graph search
---

# Day 5 part 1: Rhythmic Factory

## Approach
Each screen value is a state, and each button is an edge from one state to another. Starting from `{0}`, expand the frontier level by level, three times. Each level applies every button to every value in the current frontier. Keep a set of every value seen at depth 0 to 3, and the answer is the sum of that set. There are only 9 buttons and 3 presses, so at most 1 + 9 + 81 + [puzzle example removed] states exist and brute force is trivial.

## Input
One line of whitespace-separated tokens like [puzzle example removed], `[*8]`, `[/2]`, `[1->9]`, `[oct]` and `[bksp]`. Strip the brackets, then parse each token into `enum Button { Append(String), Mul(u128), Div(u128), Replace(String, String), Oct, Bksp }`. The digits of `Append` and `Replace` stay as strings, because they act on the decimal text.

## Data structures
- `Vec<Button>` holds the buttons.
- A `HashSet<u128>` holds every value seen, and another holds the current frontier.
- Values are `u128`, which is ample: three presses grow at most a few digits.

## Algorithm
1. `seen = {0}` and `frontier = {0}`.
2. Repeat `presses` times: `next = { apply(b, v) : v in frontier, b in buttons }`. Add `next` to `seen`, then set `frontier = next`.
3. Return the sum of `seen`.

`apply(button, value)`:
- `Append(a)`: if the value is 0, the result is `a`; otherwise parse `value_string + a`.
- `Mul(a)`: `value * a`.
- `Div(a)`: `value / a`, which rounds down for unsigned integers.
- `Replace(a, b)`: replace every `a` in the decimal string with `b` and parse the result. Leading zeros collapse, so `"00"` becomes 0.
- `Oct`: format the value in octal (`{:o}`) and parse that string as a decimal number.
- `Bksp`: `value / 10`, which gives 0 for a single digit.

Cost: about 820 applications, so it runs instantly.

## Edge cases
- `Append` on 0 replaces the value instead of appending.
- `Replace` on 0 works on the text `"0"`, so [puzzle example removed] turns 0 into 8.
- `Replace` can create leading zeros (for example, `10` with `[1->0]` gives `00`); parsing the result as a number handles this.
- `Bksp` on 0 or on one digit gives 0.
- `Mul` on 0 stays 0.
- Count each distinct value once, and include 0 (pressing nothing).

## Tests
`reachable_sum(buttons, presses)` takes the number of presses as a parameter. The real puzzle and the example both use 3.

1. Example: [puzzle example removed] with 3 presses gives **[puzzle example removed]**.
2. Unit examples for `apply`:
   - [puzzle example removed] on 0 gives 3, and on 3 gives 33.
   - [puzzle example removed] on 0 gives 0, and on [puzzle example removed] gives [puzzle example removed].
   - [puzzle example removed] on [puzzle example removed] gives 16, and on 16 gives 2.
   - [puzzle example removed] on [puzzle example removed] gives [puzzle example removed], and [puzzle example removed] on 0 gives 8.
   - `[oct]` on [puzzle example removed] gives [puzzle example removed], and on [puzzle example removed] gives [puzzle example removed].
   - `[bksp]` on 26 gives 2, on 2 gives 0, and on 0 gives 0.
3. With 0 presses, `reachable_sum` gives 0.

## Part 2
The press limit goes away, and the screen is capped at four digits: a press whose result exceeds 9999 does nothing. The state space is now the 10,000 values `0..=9999`, so the design becomes plain reachability (BFS/flood fill) over that bounded graph.

- New function `apply_capped(button, value, max) -> u128`: compute `apply(button, value)`; if the result is greater than `max`, return `value` unchanged. Operands in the input are tiny, so `u128` cannot overflow on values up to 9999.
- New function `reachable_sum_capped(buttons, max) -> u128`: a `Vec<bool>` of size `max + 1` marks the seen values, with a stack seeded with 0. Pop a value, apply every button with the cap, and push any unseen result. Return the sum of the seen indices. Cost: at most 10,000 states x 9 buttons, which is instant.
- The binary calls `reachable_sum_capped(&buttons, 9999)`.
- Edge cases: a no-op press maps a value to itself, which is harmless. Results with leading zeros from `Replace` parse as smaller numbers, and the cap applies to the numeric value.
- Tests: the example [puzzle example removed] with max 9999 gives **[puzzle example removed]**. `apply_capped` on [puzzle example removed] with max 9999: [puzzle example removed] gives [puzzle example removed], and [puzzle example removed] gives [puzzle example removed].

## Self-test (part 1)
- `cargo test --offline`: 3 tests in `common` passed (the example gives [puzzle example removed], the `apply` button examples, and 0 presses). The tests failed first against `todo!()` stubs, then passed.
- `cargo run --release --offline -q` run in `/work`, where `input.txt` is a copy of `/puzzle/input.txt`: it printed `[answer]` and nothing else, in about 0.36 s wall time including cargo's startup.
- Departures from the plan: none. Only `std` was needed, and no vendored crates are used.

## Self-test (part 2)
- `cargo test --offline`: 5 tests in `common` passed, including the new `part2_example` ([puzzle example removed]) and `capped_mul`. Both new tests failed first against `todo!()` stubs, then passed.
- `cargo run --release --offline -q` in `/work` with `input.txt` copied from `/puzzle/input.txt` printed `[answer]` and nothing else, in about 0.37 s wall time including the build check.
- Departures from the plan: none. The flood fill uses a DFS stack instead of a BFS queue, which gives the same reachable set.
