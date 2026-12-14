---
principle: breadth-first reachability over a deterministic state machine
category: graph search
catalog_version: unrecorded
principle_part2: finite-state saturation under a display cap
category_part2: graph search
---

# Day 5 Parts 1 and 2, rig-f: decision record

## Plan check

### Sections

- Approach: followed. The state is the digit string on the screen and each button is a function on it (`PLAN.md:10-17`); Part 2 floods the finite graph of screens `"0"` to `"9999"` until no new screen appears (`PLAN.md:134-140`). The code is `common/src/reach.rs:37-60` and `common/src/reach.rs:62-81`.
- Input: followed. `parse_buttons` requires bracketed tokens and returns a `ParseError` for bad ones (`PLAN.md:43-63`, `common/src/buttons.rs:24-70`).
- Data structures: followed. The `Button` enum, `String` states, a `HashSet<String>` visited set, `Vec<String>` frontiers and a `BTreeSet<u64>` of values (`PLAN.md:70-79`, `common/src/buttons.rs:14-21`, `common/src/reach.rs:38-42`). Part 2 uses a `VecDeque` queue, which the plan names (`PLAN.md:154-155`, `common/src/reach.rs:64`).
- Algorithm: followed, cost included. `press_capped` runs `press`, strips leading zeros and returns `None` above `max_digits` (`PLAN.md:151-153`, `common/src/reach.rs:27-35`). The planned cost is at most 90,000 presses (`PLAN.md:163-167`), and the binary took 0.04 s (`PLAN.md:257-259`).
- Edge cases: followed. A replacement such as `10 [1->0]` is canonicalised to `"0"` before the check, and blocked presses leave the screen unchanged (`PLAN.md:142-147`, `PLAN.md:183-186`, `common/src/reach.rs:105-112`).

### Planned tests

- Part 1 tests 1 to 12 (`example_set`, `example_sum`, `append`, `multiply`, `divide`, `replace`, `octal`, `backspace`, `no_presses`, `one_press`, `parse_real_input`, `blank_input`): found, pass (`PLAN.md:199-218`, `common/tests/examples.rs:11`, `common/tests/examples.rs:21`, `common/tests/examples.rs:26`, `common/tests/examples.rs:33`, `common/tests/examples.rs:40`, `common/tests/examples.rs:47`, `common/tests/examples.rs:55`, `common/tests/examples.rs:61`, `common/tests/examples.rs:68`, `common/tests/examples.rs:74`, `common/tests/examples.rs:82`, `common/tests/examples.rs:103`).
- Test 13 `example_part2_sum`: found, passes (`PLAN.md:222-224`, `common/tests/part2.rs:13`).
- Test 14 `example_part2_count`, 8040 values: found, passes (`PLAN.md:225-226`, `common/tests/part2.rs:18`).
- Test 15 `cap_multiply`: found, passes (`PLAN.md:227-228`, `common/tests/part2.rs:26`).
- Test 16 `cap_octal`: found, passes (`PLAN.md:229-231`, `common/tests/part2.rs:35`).
- Test 17 `cap_append`: found, passes (`PLAN.md:232-233`, `common/tests/part2.rs:45`).
- Test 18 `cap_replace_grow`: found, passes (`PLAN.md:234`, `common/tests/part2.rs:57`).
- Test 19 `cap_replace_canonicalise`: found, passes (`PLAN.md:235-236`, `common/tests/part2.rs:69`).
- Test 20 `cap_divide_backspace`: found, passes (`PLAN.md:237-239`, `common/tests/part2.rs:81`).
- Test 21 `real_input_part2`, [answer] and 8814 values: found, passes (`PLAN.md:240-244`, `common/tests/part2.rs:93`).
- Test 22 `part1_unchanged`, [answer]: found, passes (`PLAN.md:245-246`, `common/tests/part2.rs:100`).
- Test 23 `blank_input_part2`: found, passes (`PLAN.md:247`, `common/tests/part2.rs:105`).

### Added tests

- None. The suite is 23 tests, 12 and 11, and all pass (`PLAN.md:251-256`, `T73`).

### Departures

- Reported: the library API is re-exported from the crate root so the binary can call `common::solve_capped` (`PLAN.md:267-268`, `common/src/lib.rs:4-8`).
- Reported: the binary now prints only the Part 2 answer (`PLAN.md:268-269`, `day05/src/main.rs:3`).
- Reported: `rustfmt` is not installed for the pinned toolchain, so formatting was checked by hand (`PLAN.md:270-271`, `T77`).
- Unreported: `press` multiplies without a check (`common/src/reach.rs:16`), and `value` falls back to `0` on a failed parse (`common/src/reach.rs:115`).
- Unreported: the "independent Node reference" in the plan and the self-test lives in `/tmp` and is not in the crate, so no test or file in the evidence reruns it (`PLAN.md:243-244`, `PLAN.md:260-265`, `T27`, `T42`).

### Gaps

- A multiplier large enough to wrap `u64`: no rule (`common/src/reach.rs:16`).
- A `max_digits` of 0: not addressed. Every screen would be blocked, including `"0"` (`common/src/reach.rs:29-33`).
- Whether the search is a stack or a queue: the plan names a queue (`PLAN.md:154-155`), and `T15` shows a stack first.
- Where `input.txt` is read from: the working directory (`day05/src/main.rs:2`).
- Whether a cross-check is needed: the plan asks for one outside the crate (`PLAN.md:243-244`).

## Cues

- Some buttons are digit operations (`[A]`, [puzzle example removed], `[bksp]`), so the state is a string (`PLAN.md:10-13`).
- The four-digit cap makes the state space at most 10 000 screens (`PLAN.md:134-137`, `T15`).
- The example's [puzzle example removed] pins down the cap rule (`PLAN.md:223-224`, `T80`).

## Design decisions

- The string is the state, and the sum is taken over a `BTreeSet<u64>` so that equal numbers count once and the tests have sorted output (`PLAN.md:72-79`).
- `press_capped` canonicalises before it counts digits. A raw string of `"00000"` must not be blocked, and the thinking works this out before the plan was written (`PLAN.md:142-147`, `T15`).
- The visited set is on the canonical string, so identical screens are expanded once (`PLAN.md:73-74`, `common/src/reach.rs:62-81`).
- Part 1's functions and tests stay, so `part1_unchanged` guards the Part 1 answer (`PLAN.md:159-161`, `PLAN.md:245-246`).
- The expected sums come from a reference written in Node, since `python3` is missing (`T16`, `T17`, `T27`, `T42`).

## Alternatives

- Make the state a `u64`: the thinking finds it equivalent given canonical strings, and keeps the string to match Part 1 (`T15`).
- A stack for the flood fill: considered, and a `VecDeque` was written (`T15`, `common/src/reach.rs:64`).
- A cap check on the raw string length: rejected because it would wrongly block leading-zero results (`T15`, `PLAN.md:142-147`).
- Python for the reference: tried first and failed (`T16`, `T17`).

## Departures

The reported departures are the re-export, the binary output and the missing `rustfmt`. The unreported ones are the unchecked multiply and the reference that lives outside the crate (`PLAN.md:266-271`).

## Tests and self-test

- `cargo test` passes 23 tests, in 0.37 s with compilation (`PLAN.md:251-256`, `T73`).
- Red was a compile error, `unresolved imports common::reach::press_capped` (`T65`).
- `cargo run --release` prints `[answer]` and nothing else, 0.04 s for the run (`PLAN.md:257-259`, `T79`).
- The Node flood fill gives 8040 values and sum [puzzle example removed] for the example, and 8814 and [answer] for the real row (`PLAN.md:260-265`, `T42`).
- The run record says the suite passed, with 385 lines of code, 1,063,181 tokens and 171.6 s wall time ([run record](../../../records/day-05-part-2-i86-rig-f-r1.jsonl)).

## Limits

- The Part 1 transcript is not in the evidence, so Part 1 claims rest on the self-test (`PLAN.md:251-253`).
- The Node scripts were in `/tmp` and are not in the evidence beyond the transcript (`T27`, `T42`).
- `input.txt` is not in the evidence, so `[answer]` cannot be rerun here.
- The catalog version is not in the evidence, so it is marked unrecorded.
- The record names the model `glm-5.4`, and the evidence shows nothing behind it.
