---
principle: modular arithmetic on a cyclic sequence
category: number theory
catalog_version: unrecorded
---

# Day 2, Part 1: rig-a decision record

The run record is [day-02-part-1-i37-rig-a-r1.jsonl](../../../records/day-02-part-1-i37-rig-a-r1.jsonl). The catalog version is not in the evidence, so the front matter marks it unrecorded.

## Plan check

### Sections

- Approach: followed. The plan reduces the repeating [puzzle example removed] strip to a position modulo 6 and charges `(t - c) mod 6`, with 0 read as 6 (`PLAN.md:9`). The code does this in `step` (`common/src/lib.rs:7`).
- Input: followed. The plan reads the whole file as a `&str`, ignores whitespace and panics on any other character (`PLAN.md:16`). The code filters whitespace and panics with the character in the message (`common/src/lib.rs:18`, `common/src/lib.rs:19`); the binary reads `input.txt` (`day02/src/main.rs:2`).
- Data structures: departed. The plan names a parsed `Vec<u8>` of color indices plus a `u64` total (`PLAN.md:21`). The code never builds the vector. It folds over the filtered characters with a `u8` current index and a `u64` total (`common/src/lib.rs:16`, `common/src/lib.rs:17`).
- Algorithm: followed. The plan is one linear pass, O(n) with n about 950 (`PLAN.md:28`). The code is one loop over the characters (`common/src/lib.rs:18`). It uses O(1) extra space, which is better than the plan's implied vector.
- Edge cases: followed. A same-color step costs 6 (`PLAN.md:31`, `common/src/lib.rs:9`). Whitespace is skipped and an empty program gives 0 (`PLAN.md:32`, `common/src/lib.rs:58`). The total is held in `u64` (`PLAN.md:34`, `common/src/lib.rs:17`).

### Planned tests

- [puzzle example removed] gives 16: found, passed (`PLAN.md:38`, `common/src/lib.rs:31`, `T26`).
- [puzzle example removed] gives 11: found, passed (`PLAN.md:39`, `common/src/lib.rs:36`, `T26`).
- [puzzle example removed] gives 30: found, passed (`PLAN.md:40`, `common/src/lib.rs:41`, `T26`).
- [puzzle example removed] gives 35: found, passed (`PLAN.md:41`, `common/src/lib.rs:46`, `T26`).
- `step(0,0)` is 6, `step(0,1)` is 1, `step(5,4)` is 5: found as `step_distances`, passed (`PLAN.md:43`, `common/src/lib.rs:51`, `T26`).
- `total_distance("")` is 0 and `"obbvb\n"` is 16: found as `empty_and_whitespace`, passed (`PLAN.md:44`, `common/src/lib.rs:58`, `T26`).

### Added tests

- None. The suite has the six planned tests and `cargo test` reports `6 passed` (`T26`).

### Departures

- Reported: all six tests were written together and seen failing in one red run, not one test per cycle (`PLAN.md:52`, `T14`).
- Reported: the input is copied into `day02/input.txt`, so the binary must be run from that directory (`PLAN.md:54`, `day02/src/main.rs:2`).
- Unreported: the plan's `Vec<u8>` of color indices is not built; the code streams characters (`PLAN.md:21`, `common/src/lib.rs:18`). The self-test says there are no design departures (`PLAN.md:52`).

### Gaps

- The plan does not say where the tests live. The build put them in a `#[cfg(test)]` module in the library (`common/src/lib.rs:26`).
- The plan does not say how the red state is made. The build used `todo!()` stubs, which `T14` shows failing.
- The plan does not say what `step` takes as arguments, or whether a distance of 6 is a special case or comes from the formula. The code uses `u8` arguments and a `match` arm for 0 (`PLAN.md:24`, `common/src/lib.rs:8`).

## Cues

- The strip repeats `r o y g b v` forever, so only the position modulo 6 matters (`PLAN.md:9`).
- A move to the color the robot stands on goes a full cycle, so a distance is 1 to 6 and never 0 (`PLAN.md:12`, `PLAN.md:31`).
- The input is one line of about 950 characters, so a linear pass is cheap (`PLAN.md:28`).

## Design decisions

- Keep one small state, the current color index. It starts at red, 0 (`PLAN.md:13`, `common/src/lib.rs:16`).
- Compute the step as `(to + 6 - from) % 6` and turn a 0 into 6, so it stays unsigned (`common/src/lib.rs:8`, `common/src/lib.rs:9`).
- Panic on a character outside [puzzle example removed] rather than skip it (`PLAN.md:18`, `common/src/lib.rs:19`).
- Print only the number (`day02/src/main.rs:3`).
- The category is `number theory` (`PLAN.md:3`). The reason for that choice over `simulation` is not in the evidence (see Limits).

## Alternatives

- The plan names none (`PLAN.md:8`). The transcript's thinking is withheld, so no weighed alternative can be shown (`T1`, `T4`).

## Departures

- The plan's vector of indices became a stream over the characters (`PLAN.md:21`, `common/src/lib.rs:18`). The all-at-once red run and the copied input are in the self-test (`PLAN.md:52`).
- Python was missing, so a scripted edit failed and the build used the edit tool instead (`T17`, `T18`). This did not change the design.

## Tests and self-test

- The red run gave `0 passed; 6 failed` (`T14`). The green run gave `6 passed; 0 failed` (`T26`).
- `cargo run --release` printed `[answer]` and a newline in about 0.02 s (`T26`, `PLAN.md:49`).
- No independent cross-check appears in the transcript. The result rests on the four examples and the run (`T26`).
- The run record shows verdict `suite-passed`, 57 lines of code, 65,797 tokens and 43.7 s of wall time.

## Limits

- The reason for `number theory` rather than `simulation`, and any alternative design, is not shown. The thinking entries are withheld (`T1`, `T4`, `T27`).
- The record does not show why the vector was dropped. The plan and the code differ and nothing in the transcript explains it (`PLAN.md:21`, `common/src/lib.rs:18`).
