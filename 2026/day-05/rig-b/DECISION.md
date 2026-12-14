---
principle: bounded breadth-first state enumeration
category: simulation
catalog_version: unrecorded
principle_part2: reachability closure (BFS flood fill) over a bounded state space
category_part2: graph search
---

# Day 5 Parts 1 and 2, rig-b: decision record

## Plan check

### Sections

- Approach: followed. The plan takes the display as the whole state and BFS levels 0 to 3 from `0` (`PLAN.md:12-20`); Part 2 turns it into a flood fill until the frontier empties (`PLAN.md:114-119`). The code is `common/src/lib.rs:91-110` and `common/src/lib.rs:135-148`.
- Input: followed. Tokens split on whitespace, parsed into an enum, errors for bad tokens and `/0` (`PLAN.md:24-40`); see `common/src/lib.rs:28-60`.
- Data structures: departed. The plan has an `FxHashSet` for `seen` and for the frontier (`PLAN.md:48`). The code keeps the frontier in a `Vec` (`common/src/lib.rs:94`), and the self-test reports it (`PLAN.md:192-194`). Part 2 uses a `Vec` stack and a `seen` set (`common/src/lib.rs:136-138`), as `PLAN.md:132-135` allows.
- Algorithm: followed, cost included. The optional pruning of seen values (`PLAN.md:66-68`) was built (`common/src/lib.rs:102-104`). Part 2 adds `try_press`, `press_bounded`, `reachable_bounded` and `solve_part2` as planned (`PLAN.md:[puzzle example removed]-138`, `common/src/lib.rs:67-82`, `common/src/lib.rs:125-159`). The planned cost is [puzzle example removed] presses for Part 1 and 9·10^4 for Part 2 (`PLAN.md:73`, `PLAN.md:140-142`). The measured time is 0.006 s for the binary (`PLAN.md:212-213`, `T40`).
- Edge cases: followed. Append on 0, `bksp`, `oct`, floor division and `/0` are in `common/src/lib.rs:33-54` and `common/src/lib.rs:69-81`. A blocked press is a self-loop, not a clamp (`PLAN.md:146-147`, `common/src/lib.rs:127-130`).

### Planned tests

- Test 1, example sum [puzzle example removed]: found, passes (`PLAN.md:95-96`, `common/src/lib.rs:168`, `T37`).
- Test 2, the 22-value example set: found, passes (`PLAN.md:97-98`, `common/src/lib.rs:174`).
- Test 3, button examples: found, passes (`PLAN.md:99-105`, `common/src/lib.rs:199`).
- Test 4, parsing and rejection: found, passes (`PLAN.md:106-108`, `common/src/lib.rs:211`).
- Test 5, budgets 0 and 1: found, passes (`PLAN.md:109-110`, `common/src/lib.rs:264`).
- Test 6, Part 2 example [puzzle example removed]: found, passes (`PLAN.md:160-161`, `common/src/lib.rs:230`).
- Test 7, screen limit: found, passes (`PLAN.md:162-164`, `common/src/lib.rs:236`).
- Test 8, one-digit screen `{0, 1, 2, 4, 9}`: found, passes (`PLAN.md:165-167`, `common/src/lib.rs:246`).
- Test 9, Part 1 values inside the Part 2 set: found, passes (`PLAN.md:168-171`, `common/src/lib.rs:[puzzle example removed]`).

### Added tests

- None. The suite holds the nine planned tests and all pass (`T44`, `PLAN.md:209`). One extra assertion, `[9]` on [puzzle example removed], sits inside test 7 (`common/src/lib.rs:242`).

### Departures

- Reported: red then green was strict only for test 1 in Part 1; two mutations were run to show the tests can fail (`PLAN.md:185-191`).
- Reported: the pruning was built and the frontier is a `Vec` (`PLAN.md:192-194`, `common/src/lib.rs:94`).
- Reported: "append on 0 replaces" equals plain appending as numbers, so no test tells them apart (`PLAN.md:195-197`, `common/src/lib.rs:70-74`).
- Reported: the Part 2 flood fill uses a `Vec` as a stack, so DFS order (`PLAN.md:215-216`, `common/src/lib.rs:138-145`).
- Reported: test 7 got one extra check, `[puzzle example removed] -> 9999` (`PLAN.md:217-218`, `common/src/lib.rs:242`).
- Reported: `input.txt` was missing from the workspace and was copied again (`PLAN.md:210-212`, `T40`).
- Unreported: none found. The plan's `press` becomes `try_press(..).expect(..)` (`PLAN.md:126`) and the code uses a panic with a message, which is the same behaviour (`common/src/lib.rs:85-88`).

### Gaps

- The plan does not say how a value too wide for `u128` behaves in Part 1. The code panics with a message (`common/src/lib.rs:85-88`); in Part 2 it is a no-op (`common/src/lib.rs:127-130`).
- It does not say how operands wider than one digit are handled. They stay strings or `u128` (`common/src/lib.rs:20-26`).
- It does not say what an empty input does. The result is an empty button list and a sum of 0 (`common/src/lib.rs:58-60`).
- It does not say where `input.txt` is read from. The binary reads the working directory (`day05/src/main.rs:2`).
- It does not say whether an independent cross-check is needed. None is in the suite (`common/src/lib.rs:161-271`).

## Cues

- The display is the whole state and each button is a function of it, so the question is a walk on a graph from `0` (`PLAN.md:12-16`).
- Part 2 bounds the screen to four digits, so the values are `0..=9999` and the closure is finite (`PLAN.md:114-119`, `T6`).
- The input holds single-digit operands only (`PLAN.md:25`).

## Design decisions

- `u128` with checked multiplication, so overflow cannot give a wrong sum (`PLAN.md:45-47`, `common/src/lib.rs:76`).
- `try_press` returns `Option`, and `press_bounded` turns `None` or a result above `10^d - 1` into the unchanged value. One check covers all six buttons (`PLAN.md:[puzzle example removed]-131`, `common/src/lib.rs:125-131`, `T6`).
- `max_digits` is a parameter, so tests can use a one-digit screen small enough to check by hand (`PLAN.md:130-131`, `T6`).
- A seen set prunes revisits in both parts (`common/src/lib.rs:102`, `common/src/lib.rs:142`).
- Part 2 replaces the level loop by a worklist, because no depth is left to track (`PLAN.md:[puzzle example removed]-[puzzle example removed]`).

## Alternatives

- Wider type or digit strings for the state: weighed in the Part 2 thinking and settled on `u128` with an `Option` result (`T6`).
- A frontier set instead of a `Vec`: the plan had it and the build dropped it, because `seen` already removes duplicates (`PLAN.md:192-194`).
- A queue instead of a stack: the plan left both open (`PLAN.md:133`), and the build used a stack because order does not matter for a closure (`PLAN.md:215-216`).
- A brute-force cross-check: not built. The evidence shows no reason beyond the example sums matching (`T37`).

## Departures

The build left the plan in the frontier type, the use of pruning, the order of red and green in Part 1, and the stack order in Part 2. All are reported above (`PLAN.md:185-218`).

## Tests and self-test

- `cargo test` passes 9 tests in 0.03 s, with no warnings in the release build (`PLAN.md:209`, `T44`).
- Part 2 was red first: tests 6 to 9 failed against `todo!()` stubs (`T24`), then `try_press` and `press_bounded` turned test 7 green (`T32`), then the flood fill turned the rest green (`T37`).
- `cargo run --release` prints `[answer]` (`PLAN.md:210-213`, `T40`).
- The run record says the suite passed, with 247 lines of code, 252,096 tokens and 95.8 s wall time ([run record](../../../records/day-05-part-2-i86-rig-b-r1.jsonl)).

## Limits

- The Part 1 transcript is not in the evidence, so the Part 1 mutation runs rest on the self-test alone (`PLAN.md:185-191`).
- `input.txt` is not in the evidence, so `[answer]` cannot be rerun here.
- The catalog version is not in the evidence, so it is marked unrecorded.
- The record names the model `claude-opus-5-5`, and the evidence shows nothing about it.
