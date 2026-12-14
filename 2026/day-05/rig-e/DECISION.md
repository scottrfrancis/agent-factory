---
principle: bounded-depth exhaustive state-space enumeration (BFS layering)
category: simulation
catalog_version: unrecorded
principle_part2: fixpoint reachability on a bounded finite state graph
category_part2: graph search
---

# Day 5 Parts 1 and 2, rig-e: decision record

## Plan check

### Sections

- Approach: followed. Part 1 applies every button to a frontier three times (`PLAN.md:12-18`); Part 2 changes the exploration, not the buttons, and asks for graph reachability (`PLAN.md:112-117`). The code is `common/src/lib.rs:63-79` and `common/src/lib.rs:108-121`.
- Input: followed. Tokens are split on whitespace and classified (`PLAN.md:22-34`, `common/src/lib.rs:15-38`).
- Data structures: followed. `Vec<Button>` and `FxHashSet<u64>` for the frontier and for all values (`PLAN.md:38-42`, `common/src/lib.rs:63-66`). Part 2 uses a visited set and a `Vec` stack (`PLAN.md:129-132`, `common/src/lib.rs:109-111`).
- Algorithm: followed, cost included. `apply_bounded` returns the old value when the raw result is above the cap, with `checked_mul` and `.parse().ok()` for safety (`PLAN.md:[puzzle example removed]-127`, `common/src/lib.rs:88-104`). The planned cost is at most 820 applications for Part 1 and 90 000 for Part 2 (`PLAN.md:68-71`, `PLAN.md:138-140`); the run was sub-millisecond (`PLAN.md:200-203`, `T51`).
- Edge cases: followed. `oct` of `9999` is blocked while `4095` is allowed, and `Replace` can grow digits (`PLAN.md:144-151`, `common/src/lib.rs:94-97`, `common/src/lib.rs:226-227`, `common/src/lib.rs:238-243`).

### Planned tests

- Test 1, example sum [puzzle example removed]: found, passes (`PLAN.md:92-94`, `common/src/lib.rs:150`).
- Test 2, the exact reachable set: found, passes, without the planned sum assertion (`PLAN.md:95-97`, `common/src/lib.rs:155-165`).
- Tests 3 to 8, per-button examples: found as `append_replaces_zero_then_concatenates`, `multiply`, `divide_rounds_down`, `replace_digits`, `octal_digits` and `backspace_drops_rightmost`, all pass (`PLAN.md:98-103`, `common/src/lib.rs:168`, `common/src/lib.rs:175`, `common/src/lib.rs:182`, `common/src/lib.rs:189`, `common/src/lib.rs:197`, `common/src/lib.rs:204`).
- Test 9, parsing: found as `parse_example_buttons`, passes (`PLAN.md:104-105`, `common/src/lib.rs:135`).
- Test 10, Part 2 example [puzzle example removed]: found as `part2_example_sum`, passes (`PLAN.md:161-162`, `common/src/lib.rs:212`).
- Test 11, cap on multiply: found as `cap_on_multiply`, passes (`PLAN.md:163-164`, `common/src/lib.rs:217`).
- Test 12, cap on oct: found as `cap_on_octal`, passes (`PLAN.md:165-166`, `common/src/lib.rs:224`).
- Test 13, cap on append: found as `cap_on_append`, passes (`PLAN.md:167-168`, `common/src/lib.rs:231`).
- Test 14, cap on replace: found as `cap_on_replace`, passes (`PLAN.md:169-170`, `common/src/lib.rs:238`).
- Test 15, bounded fixpoint termination: found as `bounded_fixpoint_terminates`, passes (`PLAN.md:171-173`, `common/src/lib.rs:246`).

### Added tests

- None. The suite is the 15 planned tests and all pass (`PLAN.md:193-195`, `T45`).

### Departures

- Reported: the hand-computed sum for the `[1]` test was 1222, and the correct value is 1234; the set assertion was right (`PLAN.md:196-199`, `T35`, `T38`, `common/src/lib.rs:250`).
- Reported: Part 1 is said to match the plan exactly (`PLAN.md:185-187`). The Part 1 transcript is not in the evidence, so this cannot be checked.
- Unreported: test 2 plans a sum assertion that the code does not make (`PLAN.md:97`, `common/src/lib.rs:155-165`), and the plan says "23 listed values" for a set of 22 (`PLAN.md:96`, `common/src/lib.rs:163`).
- Unreported: `apply_bounded` repeats the arms of `apply` rather than calling it (`common/src/lib.rs:40-60`, `common/src/lib.rs:90-99`). The plan says Part 1's functions stay untouched, which holds (`PLAN.md:136`).
- Unreported: the plan says `u64` cannot overflow in Part 1 (`PLAN.md:71`), yet `Mul` is unchecked (`common/src/lib.rs:49`). Only the Part 2 path is checked (`common/src/lib.rs:94`).

### Gaps

- Whether the cap is read on the number or on the string length: the plan chooses the number (`PLAN.md:150-151`), and `T14` weighed the string length first.
- A `max_digits` of 20 or more would overflow `10u64.pow` (`common/src/lib.rs:89`); the plan does not say.
- Malformed tokens: the code panics with `expect` (`common/src/lib.rs:22`, `common/src/lib.rs:28-34`).
- Where `input.txt` is read from: the working directory (`day05/src/main.rs:2`).
- Whether a cross-check is needed: none was built (`common/src/lib.rs:128-252`).

## Cues

- The buttons are unchanged and the new rule is the four-digit screen, so the state space is `0..=9999` (`PLAN.md:112-117`, `T14`).
- A blocked press leaves the value as it is, so it is a self-loop (`PLAN.md:131-132`).
- `oct` can grow the digit count, since `9999` is `23417` in octal (`PLAN.md:144-146`, `T14`).

## Design decisions

- A separate `apply_bounded` and `reachable_bounded`, so Part 1's tests and functions stay as they were (`PLAN.md:[puzzle example removed]-136`, `T14`).
- The cap is checked on the numeric result, with `checked_mul` and a fallible parse for safety (`PLAN.md:124-127`, `common/src/lib.rs:94`, `common/src/lib.rs:[puzzle example removed]-102`).
- A DFS with a stack and a visited set; the visited set ends it, not a counter (`PLAN.md:129-132`, `PLAN.md:153`).
- The `max_digits` parameter is passed through, so a `[1]`-only row gives a hand-checkable closure (`PLAN.md:171-173`).

## Alternatives

- String-length checks for `Append`, `Replace` and `Oct`: weighed in the thinking and set aside for the numeric check (`T14`, `PLAN.md:150-151`).
- A queue BFS or a stack DFS: the thinking leaves both open and the plan picks the stack (`T14`, `PLAN.md:129-130`).
- A single `apply_capped` that wraps `apply`: described first in the thinking, then replaced by a separate function (`T14`, `common/src/lib.rs:88`).

## Departures

The reported departure is the corrected fixture constant. The unreported ones are the missing sum assertion in test 2 and the duplicated arms (`PLAN.md:196-199`).

## Tests and self-test

- `cargo test` passes 15 tests in 0.01 s (`T45`, `PLAN.md:193-195`).
- Red was `9 passed; 6 failed` against `todo!()` stubs (`T27`, `PLAN.md:191-192`).
- After the first green pass one test failed on the sum constant, and the fix is in `T38` and `T39`.
- `cargo run --release` prints `[answer]` (`T51`, `PLAN.md:200-203`).
- The run record says the suite passed, with 231 lines of code, 242,701 tokens and 73.2 s wall time ([run record](../../../records/day-05-part-2-i86-rig-e-r1.jsonl)).

## Limits

- The Part 1 transcript is not in the evidence, so the Part 1 red phase and the "no departures" claim rest on the self-test (`PLAN.md:177-187`).
- `input.txt` is not in the evidence, so `[answer]` cannot be rerun here.
- The catalog version is not in the evidence, so it is marked unrecorded.
- The record names the model `kimi-k3`, and the evidence shows nothing behind it.
