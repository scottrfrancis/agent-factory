---
principle: exhaustive branching over bounded press depth
category: simulation
catalog_version: unrecorded
principle_part2: reachability closure over a bounded screen (finite state space)
category_part2: graph search
---

# Day 5 Parts 1 and 2, rig-d: decision record

## Plan check

### Sections

- Approach: followed. Part 1 expands whole layers `S0` to `S3` (`PLAN.md:12-21`); Part 2 turns the question into a closure on a graph of at most 10 000 nodes (`PLAN.md:120-141`). The code is `common/src/lib.rs:116-135` and `common/src/lib.rs:181-199`.
- Input: followed. One regex pulls the labels out of the line (`PLAN.md:30-51`, `common/src/lib.rs:76-99`). See Unreported for the operand width.
- Data structures: followed. The `Button` enum in a `Vec`, one `FxHashSet<u64>` per layer and one for all values seen (`PLAN.md:55-60`, `common/src/lib.rs:13-26`, `common/src/lib.rs:120-124`). Part 2 adds a `Vec` worklist (`PLAN.md:138-141`, `common/src/lib.rs:188-190`).
- Algorithm: followed, cost included. `apply_capped` computes the ordinary effect and keeps the old value if it is above the limit (`PLAN.md:130-136`, `common/src/lib.rs:175-178`). The planned cost is [puzzle example removed] transitions for Part 1 and under 80 k capped applications for Part 2 (`PLAN.md:74-76`, `PLAN.md:222-223`); the binary took 0.004 s (`PLAN.md:221-222`).
- Edge cases: followed. `Append` onto `0` replaces, `Oct` of `[puzzle example removed]` is blocked, `Mul` and `Append` saturate (`PLAN.md:80-95`, `PLAN.md:[puzzle example removed]-146`, `common/src/lib.rs:33-35`, `common/src/lib.rs:38`).

### Planned tests

- `parse_example_buttons`: found, passes (`PLAN.md:105`, `common/src/lib.rs:228`).
- `parse_real_line`: found, passes (`PLAN.md:106`, `common/src/lib.rs:243`).
- `puzzle_example_reachable_set`: found, passes (`PLAN.md:107`, `common/src/lib.rs:257`).
- `puzzle_example_sum`: found, passes (`PLAN.md:108`, `common/src/lib.rs:298`).
- `cross_check_by_sequence_enumeration`: found, passes (`PLAN.md:109`, `common/src/lib.rs:273`).
- `apply_append`, `apply_mul`, `apply_div`, `apply_remap`, `apply_oct`, `apply_backspace`: found, pass (`PLAN.md:110-115`, `common/src/lib.rs:303`, `common/src/lib.rs:312`, `common/src/lib.rs:318`, `common/src/lib.rs:326`, `common/src/lib.rs:333`, `common/src/lib.rs:340`).
- `zero_presses`: found, passes (`PLAN.md:116`, `common/src/lib.rs:347`).
- `example_unbounded_sum`: found, passes (`PLAN.md:162`, `common/src/lib.rs:356`).
- `two_digit_screen`: found, passes with 13 values and sum 488 (`PLAN.md:163`, `common/src/lib.rs:361`).
- `display_limits`: found, passes (`PLAN.md:164`, `common/src/lib.rs:373`).
- `apply_capped_mul`: found, passes (`PLAN.md:165`, `common/src/lib.rs:381`).
- `apply_capped_append`: found, passes (`PLAN.md:166`, `common/src/lib.rs:389`).
- `apply_capped_oct`: found, passes (`PLAN.md:167`, `common/src/lib.rs:397`).
- `apply_capped_never_blocks_shrinking`: found, passes (`PLAN.md:168`, `common/src/lib.rs:404`).
- `apply_capped_huge_factor`: found, passes (`PLAN.md:169`, `common/src/lib.rs:411`).
- `closure_is_closed_under_buttons`: found, passes (`PLAN.md:170`, `common/src/lib.rs:417`).
- `unbounded_values_are_capped`: found, passes (`PLAN.md:171`, `common/src/lib.rs:432`).
- `cross_check_unbounded_by_iteration`: found, passes (`PLAN.md:172`, `common/src/lib.rs:443`).
- `part_one_values_still_reachable`: found, passes (`PLAN.md:[puzzle example removed]`, `common/src/lib.rs:467`).

### Added tests

- None. The suite is 24 tests, 12 from each part, and all pass (`PLAN.md:215-217`, `T65`). A temporary stats test was added and deleted (`PLAN.md:224-225`, `T77`).

### Departures

- Reported: in Part 1 the expected set was first missing [puzzle example removed], and was corrected to 22 values (`PLAN.md:183-186`).
- Reported: two compile errors in the red phase were in test code, and the test `limit_for_digits` was renamed `display_limits` (`PLAN.md:210-214`, `T40`, `T41`).
- Reported: `MAX_DISPLAY` is the literal `9_[puzzle example removed]`, pinned by a test (`PLAN.md:238-241`, `common/src/lib.rs:166`).
- Reported: `Append` saturates as well as `Mul` (`PLAN.md:241-242`, `common/src/lib.rs:34`, `T46`).
- Reported: the stats test was removed (`PLAN.md:224-225`, `T77`).
- Unreported: the regex takes multi-digit `A->B` operands (`common/src/lib.rs:80`), and `digit` then panics on them (`common/src/lib.rs:88`, `common/src/lib.rs:102-108`). The plan types them as `u64` (`PLAN.md:45`).
- Unreported: `Remap` and `Oct` fall back to `0` when a parse fails (`common/src/lib.rs:54`, `common/src/lib.rs:57`). The capped values cannot trip this.
- Unreported: three thinking entries in the transcript are empty acknowledgements that carry no reasoning (`T43`, `T49`, `T73`).

### Gaps

- How leading zeros from a replace are read: the code reads the digits back as a number (`common/src/lib.rs:54`), and `T22` sets the case aside because the input has none.
- How a multiplier too large for `u64` behaves: saturate, then block (`PLAN.md:134-136`, `common/src/lib.rs:38`).
- Operand width: one digit for append and remap (`common/src/lib.rs:88`, `common/src/lib.rs:93`).
- Where `input.txt` is read from: the working directory (`solve/src/main.rs:2`).
- Whether a cross-check is needed: the plan adds two (`PLAN.md:109`, `PLAN.md:172`).

## Cues

- The state is the screen value and each button is a pure function (`PLAN.md:12-14`).
- The four-digit cap makes the state space `0..=9999`, so "any number of presses" is reachability (`PLAN.md:124-129`, `T11`).
- The only buttons that grow the digit count are `Append`, `Mul` and `Oct` (`PLAN.md:124-126`).

## Design decisions

- One comparison, `pressed > limit`, covers all six buttons, so Part 1's `apply` is untouched (`PLAN.md:130-134`, `common/src/lib.rs:175-178`, `T16`).
- Saturating arithmetic so that a huge factor fails the limit test instead of wrapping (`PLAN.md:134-136`, `T37`, `T46`).
- The limit is a parameter, so one function serves the example, the two-digit screen and the real run (`PLAN.md:150-155`).
- Part 1 stays in the library, so its answer [answer] still has a test (`PLAN.md:148`, `PLAN.md:[puzzle example removed]`).
- A worklist closure with no depth and no cycle detection beyond the visited set (`PLAN.md:138-141`, `common/src/lib.rs:187-199`).

## Alternatives

- A bitset or bool array for 10 000 states: noted, and the hash set was kept (`T16`).
- Checking the digit count by string length: not weighed; the numeric limit was chosen at once (`T11`, `T16`).
- A Python check of the example: tried and failed because `python3` is missing, so the example sum was checked in the tests (`T20`, `T21`).
- A second search shape as a check: a Kleene iteration over the whole set (`PLAN.md:172`, `common/src/lib.rs:443-465`).

## Departures

The reported departures are the `MAX_DISPLAY` literal, the saturating `Append` and the renamed test. The unreported ones are the operand width and the parse fallbacks (`PLAN.md:238-242`).

## Tests and self-test

- `cargo test` passes 24 tests in 0.24 s with no warnings (`PLAN.md:215-218`, `T65`, `T80`).
- Red was `12 passed; 12 failed` against `todo!()` stubs (`PLAN.md:207-210`, `T38`).
- `cargo run --release` prints `[answer]`, in 0.004 s for the binary (`PLAN.md:219-222`, `T68`).
- The screen-size ladder gives 8, 93, 897 and 8814 values for 1, 2, 3 and 4 digits on the real row (`PLAN.md:228-230`).
- The run record says the suite passed, with 428 lines of code, tokens not recorded (0) and 484.5 s wall time ([run record](../../../records/day-05-part-2-i86-rig-d-r1.jsonl)).

## Limits

- The Part 1 transcript is not in the evidence, so the Part 1 red phase rests on the self-test (`PLAN.md:182-186`).
- Token use is not recorded, so no token comparison is possible.
- `input.txt` is not in the evidence, so `[answer]` cannot be rerun here.
- The catalog version is not in the evidence, so it is marked unrecorded.
- The record names the model `coder`, and the evidence shows nothing behind it.
