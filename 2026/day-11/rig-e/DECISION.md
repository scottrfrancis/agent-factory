---
principle: straight-line program interpretation
category: simulation
catalog_version: unrecorded
---

# Day 11, Part 1: rig-e decision record

Rig-e read the puzzle as a pure left-to-right walk over a one-register program: parse every line into an instruction, seed the register, apply each instruction whose guard holds, print the result. Its run record shows the answer [answer], a verdict of consensus, 264 lines of code, 176,834 tokens and 69.3 s of wall time, with model kimi-k3 under the pi harness ([run record](../../../records/day-11-part-1-i372-rig-e-r1.jsonl)).

## Plan check

### Sections

- **Approach: followed.** Parse each line to one instruction, start at the seed, fold in order honouring the optional guard, and take care over the two asymmetric forms and the guard timing (`PLAN.md:8-16`). `run` is that fold (`common/src/lib.rs:79-95`), the binary seeds it with [puzzle example removed] (`day11/src/main.rs:4`, `day11/src/main.rs:16`).
- **Input: followed.** The shape `acc = acc + X` or [puzzle example removed] with an optional guard, parsed into `Instruction { op, condition }`, integers as `i64` (`PLAN.md:20-33`). The types match (`common/src/lib.rs:11-29`).
- **Data structures: followed.** `Op { Add, SubtractFrom }`, `Condition { LessThan, GreaterThan }`, `Instruction`, a `Vec<Instruction>` and one `i64` (`PLAN.md:37-41`; `common/src/lib.rs:11-29`, `common/src/lib.rs:68`, `common/src/lib.rs:80`).
- **Algorithm: departed in the parse step; cost followed.** The plan's step 2 splits off an optional ` if ` suffix and classifies the head by an `acc + ` prefix or a ` - acc` suffix (`PLAN.md:46-49`). The code does neither: it splits the line on whitespace, demands exactly 5 or 9 tokens and reads each by position (`common/src/lib.rs:32-65`). Steps 1, 3 and 4 are followed (`PLAN.md:45`, `PLAN.md:50-55`; `common/src/lib.rs:68-75`, `common/src/lib.rs:79-95`, `day11/src/main.rs:7-16`). The cost, O(n) time and space for about 170 instructions, with a parse error meaning no output and a non-zero exit (`PLAN.md:57-59`), holds: the release binary ran in about 1 ms (`T54`) and errors exit non-zero (`day11/src/main.rs:19-22`).
- **Edge cases: followed.** Negative operands, strict comparisons, guard on the pre-instruction value, unconditional lines, `SubtractFrom(x)` distinct from `Add(-x)`, blank lines (`PLAN.md:63-73`). Each has a test (`common/tests/common_tests.rs:42-56`, `common/tests/common_tests.rs:85-95`, `common/tests/common_tests.rs:97-114`).

### Planned tests

The plan describes five kinds of test and defers the list to `TESTS.md`, which is not in the crate (`PLAN.md:77-82`).

- `found`: the worked example through the library, passes (`common/tests/common_tests.rs:19-24`, `T50`).
- `found`: the worked example through the binary, passes (`day11/tests/binary_tests.rs:40-50`, `T50`).
- `found`: parsing each shape with and without a guard and with negative numbers, four tests, pass (`common/tests/common_tests.rs:26-56`).
- `found`: guard semantics, taken, not taken and equal means not taken, four tests, pass (`common/tests/common_tests.rs:73-95`).
- `found`: the binary exits non-zero and prints nothing on malformed input, passes (`day11/tests/binary_tests.rs:52-57`).

The suite ran green: 13 library tests and 2 binary tests (`T50`, `T66`).

### Added tests

- `parse_rejects_garbage` feeds six bad lines, including an empty line and a `=` where a comparison belongs, to `parse_line` (`common/tests/common_tests.rs:58-70`). The plan names garbage only for the binary. Passes.
- `unconditional_always_applies` (`common/tests/common_tests.rs:97-101`), `guard_compares_pre_instruction_value` (`common/tests/common_tests.rs:103-108`) and `blank_lines_are_ignored` (`common/tests/common_tests.rs:110-114`) turn three edge cases from the plan into tests the plan's `Tests` section does not list (`PLAN.md:63-73`, `PLAN.md:75-82`). Pass.

### Departures

- Reported: none. The self-test says "Departures from the plan: none" (`PLAN.md:91-92`).
- Unreported: the parse step departs from the plan's step 2. The plan says to split off ` if ` and test an `acc + ` prefix and ` - acc` suffix; the code tokenises on whitespace and checks token counts and positions. The self-test nonetheless says "Parsing was done with plain whitespace tokenization as designed" (`PLAN.md:46-49`, `PLAN.md:91-92`, `common/src/lib.rs:32-65`). The transcript shows the change was made while implementing: the plan thought is a `split_once(" if ")`, and the implementation thought rejects it for a token form it calls "cleaner and robust" (`T15`, `T42`).
- Unreported: the binary needs `input.txt` in its working directory and the build copied the puzzle file there (`T53`). The plan says only "Read `input.txt`" (`PLAN.md:45`).

### Gaps

- The plan does not say how to split a line: the prefix and suffix form is written down, but the builder chose tokens (`PLAN.md:46-49`, `T42`).
- It does not say whether arithmetic is checked. The code is a plain `i64` with unchecked `+` and `-`, so a debug build would panic and a release build would wrap on overflow (`PLAN.md:32-33`, `common/src/lib.rs:89-90`).
- It does not say whether the item number is a constant or a parameter beyond "a parameter of the run function; the binary uses the puzzle's item number" (`PLAN.md:50-51`); the code puts it in `INITIAL_ACC` (`day11/src/main.rs:4`).
- It does not name an error type. The code returns `String` (`common/src/lib.rs:32`, `common/src/lib.rs:68`).
- It does not say how the binary test finds a working directory; the build uses a unique temporary directory per call (`day11/tests/binary_tests.rs:19-37`).

## Design problem

The plan sees a two-instruction language over one integer register. There is no branching, looping or memory beyond the register, so "the whole task reduces to careful parsing plus a fold" (`PLAN.md:8-14`). The forces it names:

- **Two asymmetric shapes.** One adds an operand to the register, the other subtracts the register from the operand, so `SubtractFrom(x)` is not `Add(-x)` (`PLAN.md:13-15`, `PLAN.md:71-72`).
- **Guard timing.** The guard compares the register before the instruction (`PLAN.md:15-16`, `PLAN.md:68-69`).
- **Sign and width.** Operands and thresholds can be negative; magnitudes reach about 1e14 and running sums stay far below the `i64` limit (`PLAN.md:28-33`, `PLAN.md:63-65`).
- **Size.** About 170 lines (`PLAN.md:20`, `PLAN.md:57`).

The plan names one design. In the transcript the rig also considers a regex and vendored crates, and settles on manual parsing (`T11`, `T15`).

## Cues

- "No branching, looping or memory beyond the register" (`PLAN.md:11-13`).
- The recipe's rule for examples that share the real parameter: since the example's start equals [puzzle example removed], the function takes the start as a parameter and the binary hard-codes [puzzle example removed] (`T6`, `PLAN.md:50-51`).
- The vendored crates in `/opt/vendor` and the offline cargo config, which made a regex possible but unneeded (`T9`, `T11`, `T15`).
- The recipe's rule that on failure the binary prints nothing and exits non-zero (`T6`, `PLAN.md:57-59`).

## Design decisions

- **A fold over the instruction list with `run(initial_acc, &program)`.** The start is a parameter so tests need not use [puzzle example removed] (`common/src/lib.rs:79-95`, `PLAN.md:50-51`, `T6`).
- **Tokenised parsing with exact token counts.** Five tokens for an unguarded line, nine for a guarded one, each position checked (`common/src/lib.rs:32-65`). The reason given at the time is that it is "clean and robust" (`T42`).
- **`i64`, unchecked.** The input's constants fit, and sums stay far from the limit (`PLAN.md:32-33`, `common/src/lib.rs:14-16`, `T6`).
- **Errors as `String`.** `parse_line` and `parse_program` return `Result<_, String>` and the binary prints them to stderr (`common/src/lib.rs:32`, `common/src/lib.rs:68`, `day11/src/main.rs:19-22`).
- **Workspace of `common` and `day11`.** Chosen from the recipe: a shared library plus exactly one binary (`T15`, `T23`-`T25`).
- **Red first.** Tests were written against a stub: 12 failed and one passed trivially (`T40`-`T43`).

## Alternatives

- **Regex parsing.** Vendored crates were available; manual string work was chosen as simple enough (`T15`).
- **Prefix and suffix parsing, as the plan wrote it.** Replaced during the build by the token form (`T15`, `T42`).
- **A binary that takes the start value as an argument.** Not taken; the example uses the same [puzzle example removed], so only `run` is parametric (`T6`).

## Departures

Where its work left `PLAN.md`: the parse step and, in effect, the self-test's "none". Pointers are under `Departures` in `Plan check`.

## Tests and self-test

- 15 tests pass: 13 library tests and 2 binary tests (`PLAN.md:86-87`, `T50`, `T66`).
- The red run failed 12 tests and left `parse_rejects_garbage` passing, because the stub returned an error for everything (`T42`, `T43`).
- The release run on the real input printed `[answer]` and nothing else, in 1 ms, with the build at 0.31 s (`T54`, `T57`, `PLAN.md:88-90`).
- There was no independent second implementation of the answer; the evidence is the worked example and the 13 library tests.
- The run record shows 264 lines of code, 24 tool calls, 176,834 tokens (9,066 output), a cost of $0.23 and a consensus verdict ([run record](../../../records/day-11-part-1-i372-rig-e-r1.jsonl)).

## Limits

- The reason for dropping the plan's parse step comes from a thinking entry that reads like a design note; the transcript does not say why the plan's own step was set aside (`T15`, `T42`).
- `TESTS.md` and `SELFTEST.md` are not in the crate, so the plan's test list rests on its prose (`PLAN.md:77-82`).
- `input.txt` is not in the crate, so the answer rests on `T54`, `T57` and the run record.
- The model's time is not recorded (`model_seconds` is null); the wall time is from the run record.
- The catalog version is not in the evidence and is marked unrecorded.
