---
principle: exhaustive BFS over an explicit state graph (values are states, button presses are edges)
category: simulation
catalog_version: unrecorded
principle_part2: worklist transitive closure, a reachability fixpoint on the bounded state space 0..=9999
category_part2: graph search
---

# Day 5 Parts 1 and 2, rig-c: decision record

## Plan check

### Sections

- Approach: followed. Values are nodes and presses are edges, expanded level by level against a global visited set (`PLAN.md:12-24`); Part 2 replaces the depth bound with a worklist fixpoint (`PLAN.md:147-157`). The code is `common/src/lib.rs:90-111` and `common/src/lib.rs:[puzzle example removed]-137`.
- Input: followed. The plan scans every `[...]` group and classifies the inside (`PLAN.md:34-52`); the code is `common/src/lib.rs:145-198`. The plan says "balanced" groups, but the scanner does not nest: a new `[` resets the token (`common/src/lib.rs:149-150`). See Unreported.
- Data structures: followed. `Vec<Button>`, a `Vec<u64>` frontier, a `HashSet<u64>` seen and a sorted result (`PLAN.md:56-61`, `common/src/lib.rs:31`, `common/src/lib.rs:91-93`, `common/src/lib.rs:108-110`). Part 2 uses a `pending` stack beside `seen` (`PLAN.md:150-151`, `common/src/lib.rs:122-124`).
- Algorithm: followed, cost included. `display_after` builds the digit string, `press` reads it back and `press_capped` compares its length with the cap (`PLAN.md:164-171`, `common/src/lib.rs:46-87`). The planned cost is [puzzle example removed] presses for Part 1 and 9·10^4 for Part 2 (`PLAN.md:85-86`, `PLAN.md:186-189`); the binary took about 7 ms (`PLAN.md:285`, `T60`).
- Edge cases: followed. A no-op press is absorbed by `seen`, and `oct` on `9999` is blocked while `1024` is not (`PLAN.md:193-197`, `common/src/lib.rs:127-131`, `common/tests/microwave.rs:153-156`).

### Planned tests

- P1 test 1 `puzzle_example_sum`: found, passes (`PLAN.md:112-113`, `common/tests/microwave.rs:8`).
- P1 test 2 `puzzle_example_set`: found, passes (`PLAN.md:114-115`, `common/tests/microwave.rs:13`).
- P1 test 3 `append_only`: found, passes (`PLAN.md:116`, `common/tests/microwave.rs:24`).
- P1 test 4 `at_most_n_not_exactly_n`: found, passes, with the row `[9] [2]` (`PLAN.md:117-118`, `common/tests/microwave.rs:29`).
- P1 test 5 per-button semantics: found as `per_button_semantics`, passes (`PLAN.md:[puzzle example removed]-[puzzle example removed]`, `common/tests/microwave.rs:36`).
- P1 test 6 `parses_real_input`: found, passes (`PLAN.md:122-123`, `common/tests/microwave.rs:67`).
- P1 test 7 `real_input_smoke`: found, passes (`PLAN.md:124-125`, `common/tests/microwave.rs:92`).
- P1 test 8 `brute_force_sequences_agree`: found, passes (`PLAN.md:126-128`, `common/tests/microwave.rs:106`).
- Unit test `scans_tokens_across_lines_and_spaces`: found, passes (`PLAN.md:130-131`, `common/src/lib.rs:205`).
- P2 test 1 `puzzle_example_closure`: found, passes (`PLAN.md:215-216`, `common/tests/microwave.rs:129`).
- P2 test 2 `cap_makes_an_overflowing_press_a_no_op`: found, passes (`PLAN.md:217-220`, `common/tests/microwave.rs:139`).
- P2 test 3 `closure_smaller_capacity`: found, passes (`PLAN.md:221-222`, `common/tests/microwave.rs:172`).
- P2 test 4 `closure_smaller_capacity_growth`: found, passes (`PLAN.md:223-225`, `common/tests/microwave.rs:180`).
- P2 test 5 `closure_is_closed_under_every_button`: found, passes (`PLAN.md:226-227`, `common/tests/microwave.rs:190`).
- P2 test 6 `closure_matches_filtered_expansion`: found, passes (`PLAN.md:228-230`, `common/tests/microwave.rs:212`).
- P2 test 7 `closure_matches_depth_bfs`: found, passes (`PLAN.md:231-233`, `common/tests/microwave.rs:240`).
- P2 test 8 `real_input_closure`: found, passes (`PLAN.md:234-235`, `common/tests/microwave.rs:266`).
- P2 test 9, leading-zero replace: not found as its own test. Its assertions sit inside test 2 and pass (`PLAN.md:236-237`, `common/tests/microwave.rs:162-169`).

### Added tests

- None. The suite is 17 tests, one unit and 16 integration, and all pass (`PLAN.md:275-276`, `T75`).

### Departures

- Reported: `press` is an associated function, not a method (`PLAN.md:260-261`, `common/src/lib.rs:46`).
- Reported: the Part 1 test 4 row was changed to `[9] [2]` (`PLAN.md:262-264`, `common/tests/microwave.rs:29`).
- Reported: `input.txt` was missing at the start and was copied in again (`PLAN.md:306-308`, `T58`).
- Reported: `press` was refactored through `display_after`, and the helper `read_digits` went away (`PLAN.md:301-305`, `common/src/lib.rs:53-77`).
- Reported: the self-test calls `brute_force_sequences_agree` an addition beyond the plan (`PLAN.md:265-267`). The plan lists it as test 8 (`PLAN.md:126`), so the self-test is wrong here; it is also listed under Unreported because the self-test names it wrongly.
- Unreported: the scanner does not nest, against "balanced" in the plan (`PLAN.md:34`, `common/src/lib.rs:149-150`).
- Unreported: P2 test 9 was folded into test 2 (`PLAN.md:236-237`, `common/tests/microwave.rs:162-169`), and the self-test counts 8 new tests (`PLAN.md:275-276`).
- Unreported: a scratch Rust program in `target/scratch` computed the example and real closures before the plan was edited. The plan's 8040 and 8814 values and its 16 and 13 rounds come from it (`T14`, `T24`, `T27`, `PLAN.md:188`, `PLAN.md:216`, `PLAN.md:234`). The run record marks `plan_first` false ([run record](../../../records/day-05-part-2-i86-rig-c-r1.jsonl)). The scratch files were deleted (`T74`).
- Unreported: the plan says the rounds are 16 and 13 (`PLAN.md:188`), but the test asserts only `rounds <= 20` (`common/tests/microwave.rs:259`).
- Unreported: the plan and a test comment give `oct 9999` as `23357` (`PLAN.md:195`, `common/tests/microwave.rs:153`). The octal digits of 9999 are `23417`. The five-digit conclusion stands.

### Gaps

- A malformed token: the code panics with a message (`common/src/lib.rs:164-198`).
- A result that overflows `u64` is treated as too long, so the press does nothing; the plan says so (`PLAN.md:170-171`, `common/src/lib.rs:84-85`).
- Leading zeros after a replace: the plan counts the digits of the produced string, not of the value (`PLAN.md:201-205`). `T9` weighs the two readings.
- Where `input.txt` is read from: the working directory (`day05/src/main.rs:7`).
- Stack or queue for the worklist: the plan says a stack (`PLAN.md:150`).

## Cues

- The screen is one integer and each button is a pure function of it, so the reachable set is a graph ball (`PLAN.md:12-16`).
- Part 2 caps the screen at four digits, so the graph has at most `10^4` nodes and the depth bound is replaced by a closure (`PLAN.md:139-143`, `T6`).
- The example's [puzzle example removed] is the check on how the cap is read (`T9`, `T24`).

## Design decisions

- `display_after` returns the digit string first, so the digit-count rule sits in one place and Part 1's `press` is unchanged (`PLAN.md:161-167`, `T22`).
- The cap compares the length of the produced string, the literal reading of "exceed four digits" (`PLAN.md:201-205`, `common/src/lib.rs:84`).
- A worklist stack with a seen set; every button returns a value, so there is no depth to track (`PLAN.md:149-154`, `common/src/lib.rs:122-133`).
- Three independent routes to the same set: the worklist, a sweep fixpoint with the uncapped press and a filter, and a level BFS run until the frontier empties (`PLAN.md:178-182`, `PLAN.md:288-292`).

## Alternatives

- Pass a cap into `Microwave` or use an `Option<u32>`: weighed and set aside for a separate `press_capped` (`T9`).
- Compute the digit count from the numeric value: weighed, and the string length was kept (`T9`).
- A depth BFS as the main method: kept as a cross-check only (`PLAN.md:231-233`).
- A Python prototype: tried first and failed because `python3` is missing, so a Rust scratch program was used (`T11`-`T14`).

## Departures

Part 1 departed in the method form, the test 4 row and the brute-force label. Part 2 departed in the `display_after` refactor and the folded test 9, and the scratch prototype came before the plan (`PLAN.md:260-267`, `PLAN.md:299-308`, `T14`, `T27`).

## Tests and self-test

- `cargo test --offline` passes 17 tests, and 17 pass in release in 0.06 s (`PLAN.md:275-282`, `T75`, `T87`).
- Red was a build failure, `no method named reachable_within` (`T32`, `PLAN.md:277-279`).
- `cargo run --offline --release` prints `[answer]` and nothing else (`T60`, `PLAN.md:283-285`).
- The closure holds 8814 values, the deepest 13 presses away (`PLAN.md:293-295`).
- The run record says the suite passed, with 460 lines of code, 668,017 tokens and 465.8 s wall time ([run record](../../../records/day-05-part-2-i86-rig-c-r1.jsonl)).

## Limits

- The Part 1 transcript is not in the evidence, so Part 1's red-then-green claim rests on the self-test (`PLAN.md:243-247`).
- `input.txt` is not in the evidence, so `[answer]` cannot be rerun here.
- The catalog version is not in the evidence, so it is marked unrecorded.
- The record names the model `coder`, and the evidence shows nothing behind it.
