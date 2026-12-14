---
principle: straight-line register machine interpretation
category: simulation
catalog_version: unrecorded
---

# Day 11, Part 1: rig-a decision record

Rig-a read the puzzle as a one-register machine with no jumps and ran it once from top to bottom: parse each line into a small instruction value, then fold the instructions over the register. Its run record shows the answer [answer], a verdict of consensus, 130 lines of code, 54,841 tokens and 57.0 s of wall time ([run record](../../../records/day-11-part-1-i372-rig-a-r1.jsonl)).

One thing about the evidence changes how every pointer below reads. The crate under `[puzzle example removed]/rigs/rig-a/day-11/` is in its Part 2 state: `PLAN.md` carries a Part 2 section and a Part 2 self-test (`PLAN.md:63-107`), `common/src/lib.rs` has the backward interval code after the Part 1 interpreter (`common/src/lib.rs:59-103`), and `TRANSCRIPT.md` records only the Part 2 session, which opens by reading the finished Part 1 code (`T2`, `T6`). The Part 1 session survives only in the run stream ([stream](../../../runs/day-11-part-1-i372-rig-a-r1/stream.jsonl)), cited below by line. This record checks the Part 1 sections of the plan (`PLAN.md:8-61`) and the Part 1 code (`common/src/lib.rs:1-56`).

## Plan check

### Sections

- **Approach: followed.** The plan says to parse each line, start the register at the fixed item number, apply every instruction in order, skip those whose guard is false and print the final value (`PLAN.md:11-17`). The code is `parse` then `run` then `solve` (`common/src/lib.rs:37-56`). The Part 1 binary called `solve`; today `day11/src/main.rs:7` calls the Part 2 entry point instead.
- **Input: followed.** The plan splits on ` if acc `, classifies the right side by an `acc + ` prefix or a `- acc` suffix, reads numbers as `i128`, ignores blank lines and returns an error for a bad line (`PLAN.md:20-27`). `parse_line` does that, with the prefix and suffix written without the inner space (`common/src/lib.rs:12-35`), and `parse` filters blank lines (`common/src/lib.rs:37-39`).
- **Data structures: followed.** `Op { Add, SubFrom }`, `Cond { None, Lt, Gt }`, `Instr` and a `Vec<Instr>` (`PLAN.md:30-32`; `common/src/lib.rs:1-6`, `common/src/lib.rs:37`).
- **Algorithm: followed, cost included.** `run` folds over the instructions, tests the guard against the register before the instruction, then applies `acc + x` or `x - acc` (`PLAN.md:38-41`; `common/src/lib.rs:41-54`). `solve` starts at [puzzle example removed] (`PLAN.md:41`; `common/src/lib.rs:56`). The binary reads `input.txt` and writes errors to stderr with a non-zero exit (`PLAN.md:42-44`; `day11/src/main.rs:3-10`). The plan puts the cost at O(n) for about 170 lines, instantaneous (`PLAN.md:45`). The release run printed the answer in about 0.4 s wall time, which the rig puts down to cargo start-up (`PLAN.md:99-[puzzle example removed]`; stream line 23 shows the output `[answer]` and run record `run_seconds` is 0.376).
- **Edge cases: departed.** Negative constants, strict guards, guard on the pre-instruction value, unguarded lines and blank lines are all handled (`PLAN.md:48-52`; `common/src/lib.rs:43-47`, `common/src/lib.rs:38`; tests at `common/src/lib.rs:130-138`). The last plan item, doubled spaces around tokens (`PLAN.md:53`), is only partly met: the code matches the literal `acc +` and `- acc` (`common/src/lib.rs:27`, `common/src/lib.rs:29`), so extra space inside those two tokens is an error.

### Planned tests

The plan defers its list to `TESTS.md`, which is not in the crate, so the bullets follow the plan's prose (`PLAN.md:55-61`).

- `found`: the worked example through `solve`, passes (`common/src/lib.rs:122`; stream line 18 shows 5 library tests passing).
- `not found`: the worked example through the binary's printed output. It existed in the Part 1 run (stream line 18 shows 2 binary tests passing) and was removed when the binary began printing Part 2 (`PLAN.md:104-106`, `T22`, `T25`). `day11/tests/binary.rs:10-15` and `day11/tests/binary.rs:17-35` hold the two tests that remain.
- `found`: the two single-instruction illustrations and the guarded add that runs once and is then blocked, passes (`common/src/lib.rs:123-129`).
- `found`: strict-inequality boundaries for both guards, passes (`common/src/lib.rs:130-133`).
- `found`: parsing of negative constants, passes (`common/src/lib.rs:134-138`).
- `found`: a malformed-line error, passes (`common/src/lib.rs:139`).

### Added tests

- `binary_fails_on_malformed` runs the binary on `acc = acc * 2` and checks a non-zero exit and empty stdout. The plan names one malformed-line test; the build wrote this second one at the binary level. It passed in the Part 1 run (stream line 18) and passes now (`day11/tests/binary.rs:10-15`, `T26`).

### Departures

- Reported: the Part 1 self-test says 7 tests, about 0.4 s, no design departures, and notes that the binary tests were written alongside the unit tests (`PLAN.md:99-100`). The final message adds that the two binary tests never had a seen red run, because cargo stopped at the failing library tests first (stream line 25; red run at stream line 15).
- Unreported: doubled spaces inside `acc +` and `- acc` are rejected although the plan lists them as a case to handle and the self-test claims no departures (`PLAN.md:53`, `PLAN.md:[puzzle example removed]`, `common/src/lib.rs:27`, `common/src/lib.rs:29`).
- Unreported: the plan promises a `TESTS.md` of the tests (`PLAN.md:56`), and the stream final message lists it as written (stream line 25), but it is not in the crate, so the plan's test list cannot be checked line by line.

### Gaps

- The plan does not say whether arithmetic is checked. The code is unchecked `i128` (`PLAN.md:33-34`, `common/src/lib.rs:50-51`).
- The plan says nothing about where the item number [puzzle example removed] lives. It is a literal inside `solve` (`PLAN.md:41`, `common/src/lib.rs:56`).
- The plan does not say whether the binary takes a path or reads a fixed file. The code reads `input.txt` from the working directory, which the plan states only as "its working directory" (`PLAN.md:42`, `day11/src/main.rs:3`).
- The plan does not say what a failed-run report should contain beyond "reports on stderr" (`PLAN.md:43-44`).

## Design problem

The plan frames Part 1 as a single forward run: a straight-line program for a one-register machine, no jumps, so it runs once (`PLAN.md:11-14`). The forces it names:

- **Size.** About 170 lines (`PLAN.md:20`) and an O(n) pass (`PLAN.md:45`). Nothing about the size is hard.
- **Magnitude.** Constants reach about 10^14 (`PLAN.md:21`), so the plan reaches for `i128` so that sums of many steps cannot overflow (`PLAN.md:33-34`).
- **Sign.** Negative constants appear in the operation and in the guard (`PLAN.md:48`).
- **Strictness and timing of guards.** Equality triggers neither comparison, and the guard reads the register before the instruction runs (`PLAN.md:49-50`).

The one option the plan names is the fold. It records no rejected alternative.

## Cues

- "There are no jumps, so the program runs exactly once from top to bottom" is the sentence that licenses a plain pass (`PLAN.md:14-15`).
- Two instruction forms, each possibly guarded, gave the three-type model: operation, guard, instruction (`PLAN.md:30-32`).
- Magnitudes near 10^14 gave the choice of `i128` (`PLAN.md:21`, `PLAN.md:33-34`).
- The recipe asked for a plan with no answer, example or input line, and for the examples to go to `TESTS.md` (`T3`; the same recipe text is read in the Part 1 stream, line 4).

## Design decisions

- **Fold the program over the register.** `run` is one `fold` with an early return when the guard is false (`common/src/lib.rs:41-54`). The cost is one pass, as planned (`PLAN.md:45`).
- **`None` as a guard variant.** `Cond` has a `None` case instead of wrapping in `Option`, which makes the guard test a three-way `match` (`common/src/lib.rs:4`, `common/src/lib.rs:43-47`).
- **Hand parsing with prefix and suffix splits.** No regex; `split_once(" if acc ")` then `strip_prefix` and `strip_suffix` (`PLAN.md:24-27`, `common/src/lib.rs:12-35`). The plan says "no regex needed" and gives no further reason.
- **`i128`, unchecked.** The plan argues the values stay far from overflow and adds that sums of many such steps are safe in `i128` regardless (`PLAN.md:33-34`). The code adds and subtracts with the plain operators (`common/src/lib.rs:50-51`).
- **Red first.** The rig wrote the plan, then the tests with stubs, saw them fail, then implemented (stream lines 11, 15, 17).
- **Library and binary split.** `common` holds the logic and `day11` only reads the file and prints (`PLAN.md:42-44`, `day11/src/main.rs:3-10`).

## Alternatives

The plan and the visible stream name none. Every thinking entry in the stream is empty (stream lines 5, 10, 21), so no weighing of alternatives is on record. See `Limits`.

## Departures

Where its work left `PLAN.md`:

- Doubled spaces inside `acc +` and `- acc` are rejected (`PLAN.md:53`, `common/src/lib.rs:27`, `common/src/lib.rs:29`). Not reported.
- The binary tests had no seen red run (stream line 25). Reported in the final message, not in the self-test section.
- In the Part 2 session the binary's Part 1 test was removed (`PLAN.md:104-106`). That is a Part 2 departure and does not touch the Part 1 verdict.

## Tests and self-test

- The Part 1 run passed 7 tests: 5 library tests and 2 binary tests (stream line 18, `PLAN.md:99`).
- The red step failed 4 of 5 library tests on stubs; the malformed-line test passed trivially because the stub parser always returned an error (stream line 15).
- The release run printed `[answer]` followed by a newline and nothing else (stream line 23).
- The run record shows 130 lines of code, 6 tool calls, 54,841 tokens of which 6,330 were output, 54.8 s of model time and a consensus verdict, model claude-opus-5-5 under claude-code ([run record](../../../records/day-11-part-1-i372-rig-a-r1.jsonl)).
- No second implementation checked the answer. The only oracle was the puzzle's worked example and the two single-instruction illustrations (`common/src/lib.rs:122-129`).

## Limits

- Every thinking entry in the stream is empty and every one in the transcript is withheld (`T1`, `T4`, `T7`). Why the rig chose `i128`, a fold or hand parsing is not shown beyond what the plan says.
- `TESTS.md` and `SELFTEST.md` are not in the crate, so the plan's test list rests on its prose (`PLAN.md:55-61`).
- `input.txt` is not in the crate, so the answer rests on the stream (line 23) and the run record.
- The crate holds Part 2 code. The Part 1 test count of 7 and the removed binary test come from the stream, not from files that can be run today.
- The catalog version is not in the evidence and is marked unrecorded.
