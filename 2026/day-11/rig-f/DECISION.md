---
principle: accumulator-machine interpretation
category: simulation
catalog_version: unrecorded
---

# Day 11, Part 1: rig-f decision record

Rig-f read the puzzle as a small parser plus a linear interpreter for an accumulator machine: type each line, fold the instructions over the register with checked wide arithmetic, print the result. Its run record shows the answer [answer], a verdict of consensus, 294 lines of code, 403,988 tokens and 99.1 s of wall time, with model glm-5.4 under the codex harness ([run record](../../../records/day-11-part-1-i372-rig-f-r1.jsonl)).

## Plan check

### Sections

- **Approach: followed.** A single forward pass, one typed instruction per line, a fold that applies an instruction only when its guard is absent or true, wide signed arithmetic with checked operations (`PLAN.md:10-18`). `Program::parse` and `Program::run` are that pair (`common/src/lib.rs:54-90`), and `location_id` chains them (`common/src/lib.rs:93-95`).
- **Input: followed.** Lines of `acc =`, then register-plus-constant or constant-minus-register, then an optional `if acc <|> constant`; constants and register in `i128`; blank lines ignored (`PLAN.md:22-29`). `parse_instr` walks the whitespace-separated tokens and `Program::parse` skips blanks (`common/src/lib.rs:57-67`, `common/src/lib.rs:120-167`).
- **Data structures: followed.** `Op { Add, SubFrom }`, `Cond { Lt, Gt }`, `Instr`, `Program { instrs: Vec<Instr> }` and one `i128` accumulator (`PLAN.md:33-38`; `common/src/lib.rs:5-28`, `common/src/lib.rs:48-52`, `common/src/lib.rs:72`).
- **Algorithm: followed, cost included.** Read the file, parse, fold with strict guards and checked arithmetic, print (`PLAN.md:42-51`; `day11/src/main.rs:7-20`; `common/src/lib.rs:71-89`). The plan states O(input length) parsing and O(instructions) time with O(1) extra space (`PLAN.md:52-53`). The release binary ran in about 0.02 s and `cargo test` in about 0.045 s (`T54`).
- **Edge cases: followed.** Blank lines, negative constants in both forms and in guards, equality being a no-op for both comparisons, guards on either form, and errors that print nothing to stdout and exit non-zero (`PLAN.md:57-68`; `common/src/lib.rs:74-82`, `common/src/lib.rs:97-118`, `day11/src/main.rs:7-12`). The plan also lists "repeated or contradictory guards in sequence" (`PLAN.md:62-63`); the only test that runs one instruction twice is `conditional_add_threshold`, which runs the same program from two starts, not a sequence (`common/tests/interpreter.rs:35-40`).

### Planned tests

The plan describes library tests and binary tests and defers the list to `TESTS.md`, which is not in the crate (`PLAN.md:72-78`).

- `found`: accumulator operations with a caller-supplied start, `add_negative_constant` and `subtract_acc_from_constant`, pass (`common/tests/interpreter.rs:23-33`).
- `found`: strictness of both guards, passes (`common/tests/interpreter.rs:42-48`).
- `found`: parsing of negative constants, passes (`common/tests/interpreter.rs:50-56`).
- `found`: repeated execution of a guarded instruction, passes in the weaker form noted above (`common/tests/interpreter.rs:35-40`).
- `found`: the binary on the worked example in a temporary working directory, passes (`day11/tests/binary.rs:39-49`).
- `found`: the binary cross-checked against the library on the real input, passes (`day11/tests/binary.rs:51-60`).

The suite ran green: 8 library tests and 3 binary tests (`T47`, `T60`).

### Added tests

- `example_program_yields_expected_location` runs the worked example through the library; the plan puts the example at the binary level (`common/tests/interpreter.rs:18-21`, `PLAN.md:75-77`). Passes.
- `overflow_is_an_error` checks that `i128::MAX + 1` returns `Error::Overflow` (`common/tests/interpreter.rs:58-62`). The plan lists overflow as an edge case, not as a test (`PLAN.md:64-66`). Passes.
- `malformed_line_is_an_error` feeds three bad lines (`common/tests/interpreter.rs:64-73`). Passes.
- `binary_missing_input_fails` checks a non-zero exit and empty stdout when `input.txt` is absent (`day11/tests/binary.rs:62-68`). Passes.

### Departures

- Reported: none. The self-test says "Departures from the plan: none" and notes only that `rustfmt` is not installed offline and formatting was checked by hand (`PLAN.md:88-91`, `T44`).
- Unreported: the real-input test reads `/puzzle/input.txt` by absolute path, so it passes only where that file exists (`day11/tests/binary.rs:51-53`). The plan says only that the test cross-checks the binary against the library (`PLAN.md:76-77`).
- Unreported: the red step was a compile failure, not a failing run. The first test run stopped on a missing `common::Error` and the rig called that "red confirmed (missing API)" (`T36`, `T37`, `T38`). The plan has no statement about this.
- Unreported: the plan's edge case of "repeated or contradictory guards in sequence" has no sequence test (`PLAN.md:62-63`, `common/tests/interpreter.rs:35-40`).

### Gaps

- The plan does not say what the library's error type is or that overflow is one of its variants; it says only "reported as errors" (`PLAN.md:64-66`). The code has `Error::Parse(String)` and `Error::Overflow` (`common/src/lib.rs:30-35`).
- It does not say where the real input is found in a test (`PLAN.md:76-78`).
- It does not say how to cross-check the answer; the build chose an independent Node script (`T45`-`T47`).
- It does not give the item number a name; the binary has `const ITEM` (`day11/src/main.rs:3-4`, `PLAN.md:67-68`).

## Design problem

The plan describes a straight-line program for a one-register machine whose register starts at a fixed item number, "no instruction transfers control, so a single forward pass computes the result" (`PLAN.md:10-13`). The forces it names:

- **Two expression forms and a strict guard.** Register plus a constant, or a constant minus the register, each optionally guarded by `<` or `>` against a constant (`PLAN.md:12-15`, `PLAN.md:59-61`).
- **Sign and width.** Constants may be negative and "fit comfortably in 64 bits", but a wider type with checked operations "costs nothing and removes overflow as a concern" (`PLAN.md:27-29`).
- **Malformed input.** Print nothing, exit non-zero, never emit a guessed answer (`PLAN.md:64-66`).
- **Size.** A couple of hundred instructions at most (`PLAN.md:28`).

The transcript adds a worry the plan does not state: this seemed "too simple for AoC day 11", so the rig looked for a hidden catch, a loop, a repeat, an overflow, and found none (`T10`).

## Cues

- "No jumps" gives the single pass (`PLAN.md:10-13`).
- The magnitudes in the input, about 1.4e14, made the type question the one real choice (`T10`, `T14`).
- The recipe's instruction to test each example the binary can run, which put the worked example in a binary test (`T26`, `PLAN.md:74-78`).
- The recipe's rule that a failed run prints nothing (`T26`, `PLAN.md:64-66`).

## Design decisions

- **A `Program` type with `parse` and `run` methods.** The only rig whose program is a named type rather than a bare `Vec` (`common/src/lib.rs:48-90`, `PLAN.md:37`).
- **`i128` with checked arithmetic returning an error.** `run` returns `Result<i128, Error>` and the binary turns `Overflow` into a non-zero exit (`common/src/lib.rs:71-89`, `day11/src/main.rs:14-19`). The reasoning: with operands up to about 1e14 and 170 steps, overflow is impossible, but checking costs nothing (`T14`, `T26`).
- **Token-walking parser with helpers.** `expect_token` and `parse_number` name the position of each failure, so errors read "expected `+` at token 3, found `-`" (`common/src/lib.rs:97-118`, `common/src/lib.rs:120-167`).
- **A typed error enum with `Display`.** Parse and overflow failures are separate variants (`common/src/lib.rs:30-46`).
- **`location_id(text, item)` as the entry point.** The binary supplies the constant and the library takes any start (`common/src/lib.rs:93-95`, `PLAN.md:67-68`).
- **An independent Node check.** Python was absent, so a Node script with a different, regex-based parse reproduced [answer] (`T12`-`T14`, `T45`-`T47`).

## Alternatives

- **`i64` with checked arithmetic.** The transcript weighs it and chooses `i128` so that overflow stops being a concern at no cost (`T14`, `PLAN.md:27-29`).
- **`awk` for the cross-check.** Considered; doubles are exact up to 2^53, so it would have worked for these magnitudes, but Node was preferred as a second parser (`T45`).
- **A Python simulation first.** Tried and found missing (`T12`, `T13`).
- **Exit on overflow in the library.** Replaced by returning an `Error::Overflow` that the binary reports (`PLAN.md:64-66`).

## Departures

Where its work left `PLAN.md`: none reported; three unreported (the absolute path in a test, the compile-failure red step, the missing sequence test). Pointers are under `Departures` in `Plan check`.

## Tests and self-test

- 11 tests pass: 8 library and 3 binary (`PLAN.md:82-85`, `T47`, `T60`).
- `cargo test` took about 0.045 s, `cargo build --release` about 0.059 s and `cargo run --release` about 0.020 s (`PLAN.md:86-87`, `T54`).
- The binary printed `[answer]` with empty stderr; the working directory had no leftover files (`T60`).
- The independent Node script printed [answer] (`T47`).
- `rustfmt` was not installed, so formatting was done by hand (`PLAN.md:90-91`, `T44`).
- The run record shows 294 lines of code, 18 tool calls, 403,988 tokens (14,806 output), a cost of $0.22 and a consensus verdict ([run record](../../../records/day-11-part-1-i372-rig-f-r1.jsonl)).

## Limits

- The transcript's thinking is partial; `T10` and `T26` read as working notes, not a full account of the choice of `i128`.
- `TESTS.md` and `SELFTEST.md` are not in the crate, so the plan's test list rests on its prose (`PLAN.md:72-78`).
- `input.txt` is not in the crate and the test needs `/puzzle/input.txt`, so the real-input run cannot be repeated from the crate alone.
- The Node script is not in the crate; its output is at `T47`.
- The model's time is not recorded (`model_seconds` is null); the wall time is from the run record.
- The catalog version is not in the evidence and is marked unrecorded.
