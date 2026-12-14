---
principle: straight-line program interpretation
category: simulation
catalog_version: unrecorded
---

# Day 11, Part 1: rig-b decision record

Rig-b ran the program once, forward, from the register value [puzzle example removed]: a planner wrote the design, a builder implemented it test-first, and a reviewer re-checked it. Its run record shows the answer [answer], a verdict of consensus, 286 lines of code, 662,830 tokens and 195.7 s of wall time across three agents ([run record](../../../records/day-11-part-1-i372-rig-b-r1.jsonl)). The record lists three nodes: `plan` by claude-opus-5-5 (42.3 s), a build by claude-haiku-5-5 (68.4 s) and a review by kimi-k3 under codex (84.7 s). The transcript shows the same hand-offs: the plan is written at `T9` and `T11`, the builder starts by re-reading the plan at `T16` and `T22`, and the reviewer opens with a model warning at `T69`.

## Plan check

### Sections

- **Approach: followed.** Parse each line into an instruction record, set the register to the fixed start, apply each instruction in order skipping those whose guard fails, report the final value, "no cleverness is needed" (`PLAN.md:10-19`). `parse` and `run` do exactly this (`common/src/lib.rs:43-57`, `common/src/lib.rs:84-101`), and the binary calls `run(&program, PART1_START)` (`day11/src/main.rs:12-14`).
- **Input: followed.** The plan lists three shapes and a five-step parse: split on ` if acc `, read the operator and `Y`, strip `acc = `, take the `acc + ` prefix or the ` - acc` suffix, error on anything else (`PLAN.md:25-43`). `parse_line` and `parse_guard` follow it step for step (`common/src/lib.rs:59-80`). The plan's `ParseError` through `Result` is `common/src/lib.rs:28-41`.
- **Data structures: followed.** `Op { Add(i64), Sub(i64) }`, `Guard { Lt, Gt }`, `Instr { op, guard: Option<Guard> }`, `Vec<Instr>` and one `i64` accumulator (`PLAN.md:47-57`; `common/src/lib.rs:6-26`, `common/src/lib.rs:85`).
- **Algorithm: followed, cost included.** `run` tests the strict guard against the current register, then applies `acc + n` or `x - acc` with `checked_add` and `checked_sub`, panicking on overflow (`PLAN.md:61-69`, `PLAN.md:76-80`; `common/src/lib.rs:84-101`). The start is a named constant (`PLAN.md:70-71`; `common/src/lib.rs:4`). The plan's cost is one pass, O(L) time and memory for L = 170 (`PLAN.md:73-74`). The binary run took about 17 ms and `cargo test` about 40 ms (`PLAN.md:125`, `T59`).
- **Edge cases: followed.** Guard on the pre-instruction value, strict equality, negatives in all three positions, a negative reflect constant that must not be read as an operator, blank lines (`PLAN.md:84-97`). Tests cover each (`common/tests/part1.rs:51-97`, `common/tests/part1.rs:105-111`); `strip_prefix("acc + ")` runs before the suffix test, so `acc + -843` reads as -843 (`common/src/lib.rs:65-68`).

### Planned tests

The plan lists four groups and defers the list to `TESTS.md`, which is not in the crate (`PLAN.md:99-118`). The test file labels its tests `T1` to `T14` after it.

- `found`: the worked example from the start value, passes (`common/tests/part1.rs:23-25`, `T48`).
- `found`: single-instruction checks, an add with a negative addend, a reflect, and a guarded add that fires once and is then blocked at equality, all pass (`common/tests/part1.rs:29-58`).
- `found`: parser checks for negative constants in each position, passes (`common/tests/part1.rs:115-133`).
- `found`: a malformed-line error, passes (`common/tests/part1.rs:136-140`, `common/tests/part1.rs:101-103`).
- `found`: a real-input run recorded as a regression guard, passes. It was written after the code went green because its expected value was only known from the first run (`day11/tests/cli.rs:47-59`, `PLAN.md:131-133`, `T51`).

The suite ran green: 16 library tests and 3 binary tests (`T54`, `T125`).

### Added tests

- `example_prints_answer_alone` runs the worked example through the binary. The plan's list has no binary-level test; the self-test names it (`day11/tests/cli.rs:32-37`, `PLAN.md:134-135`). Passes.
- `malformed_input_prints_nothing_and_fails` checks a non-zero exit and empty stdout. Not in the plan's list and not named in its self-test (`day11/tests/cli.rs:39-44`, `PLAN.md:127-128`). Passes.
- `t4_add_then_reflect`, `t7` to `t12` and `t14` split the plan's four groups into finer cases, for example `>` strict at equality and a large reflect constant that needs 64 bits (`common/tests/part1.rs:39-111`). All pass. The plan's prose does not number them, so which are extra cannot be told without `TESTS.md`.

### Departures

- Reported: on a parse or read error the binary prints nothing to stdout, exits 1 and writes the diagnostic to stderr (`PLAN.md:127-128`, `day11/src/main.rs:5-20`, `T123`).
- Reported: `/puzzle/input.txt` is copied to `/work/input.txt` because the binary reads `input.txt` from its working directory (`PLAN.md:129-130`, `T22`, `T41`).
- Reported: the real-input test was written after green, and its expected value lives in the test file, not in `TESTS.md` (`PLAN.md:131-133`, `day11/tests/cli.rs:58-59`, `T51`).
- Reported: a CLI test runs the worked example through the binary (`PLAN.md:134-135`, `day11/tests/cli.rs:32-37`).
- Unreported: the malformed-input CLI test is an addition the self-test does not list (`day11/tests/cli.rs:39-44`, `PLAN.md:122-124`).
- Unreported: `real_input_prints_answer_alone` reads `input.txt` from the workspace root, a file that is not in the crate (`day11/tests/cli.rs:47-55`).

### Gaps

- The plan says the register "must be a 64-bit signed integer" and also says to use checked arithmetic, but not what to do on a failing check beyond "panic" (`PLAN.md:18-19`, `PLAN.md:79-80`). The code uses `expect("accumulator overflow")` (`common/src/lib.rs:96-97`).
- The plan does not say how the binary finds the real input in a test. The builder weighed a hard-coded `/puzzle` path against a workspace copy and chose the copy (`T22`).
- The plan does not say what the binary does when `input.txt` is missing. The code prints to stderr and exits 1 (`day11/src/main.rs:5-11`, `T123`).
- The plan leaves open where the tests live. The builder put library tests in `common/tests` and binary tests in `day11/tests` (`T22`).

## Design problem

The plan sees a machine with one integer register and two operations, add a constant or reflect through a constant, each optionally guarded, and no jumps, so it runs once (`PLAN.md:10-17`). The forces it names:

- **Size.** 170 lines, one pass (`PLAN.md:23`, `PLAN.md:73-74`).
- **Integer width.** "The only real risk": literals reach about 1.4 x 10^14 and the register must be 64-bit (`PLAN.md:18-19`). The plan bounds the register at about 2.5 x 10^16 after 170 steps, far below the `i64` limit of about 9.2 x 10^18 (`PLAN.md:76-80`). The transcript shows the check: the largest literal is 137628047708038 (`T6`, `T7`).
- **Spelling of signs.** A negative addend is `+ -N`, never `- N`, and the reflect form has a leading constant (`PLAN.md:28-29`, `PLAN.md:92-94`).
- **Guards.** Strict, and read before the instruction (`PLAN.md:84-89`).

The plan names one option, the straight pass. Within it the builder weighed `i64` against `i128` (`T5`) and chose `i64` with checked arithmetic.

## Cues

- "No jumps or loops, so it runs once, top to bottom" (`PLAN.md:14`).
- The input shapes: a `grep -vcE` found zero lines outside the two shapes plus optional guard, and 170 lines (`T6`, `T7`, `PLAN.md:23`).
- The largest literal, 137628047708038, set the width question (`T7`, `T8`).
- The recipe asks for tests that run the binary on every example it can run (`T22`, `T126`).

## Design decisions

- **A fold-style loop with `continue` on a false guard.** `run` is a `for` over the slice with a `match` on the guard (`common/src/lib.rs:84-101`). Cost is one pass (`PLAN.md:73`).
- **`Option<Guard>` for the guard.** Absence is `None`, so an unguarded instruction always fires (`common/src/lib.rs:25`, `common/src/lib.rs:87-91`).
- **`i64` with checked arithmetic that panics.** The plan reasons that the register stays under 2.5 x 10^16 and that a failing check signals a parse bug, which should panic rather than wrap (`PLAN.md:76-80`, `common/src/lib.rs:96-97`). The planner reached the bound from the largest literal and the line count (`T8`).
- **A named constant `PART1_START`.** Tests all call `run` with an explicit start (`PLAN.md:70-71`, `PLAN.md:117-118`, `common/src/lib.rs:4`).
- **Parse errors carry a line number.** `ParseError { line, text }` (`common/src/lib.rs:28-33`, `common/tests/part1.rs:136-140`).
- **Three agents, three jobs.** The planner wrote `PLAN.md` and `TESTS.md`, the builder wrote code, the reviewer re-ran everything and cross-checked the answer with an independent Perl simulation that printed [puzzle example removed] and [answer] (`T9`, `T11`, `T116`, `T117`).

## Alternatives

- **`i128` for the register.** The first note considers it "just to be safe" and then keeps `i64` after bounding the sum (`T5`, `T8`). The plan's bound is the stated reason (`PLAN.md:76-80`).
- **Computing the answer with `awk` for the test expectation.** Weighed against Python in the first note, with the worry that awk uses doubles (`T5`). The reviewer later tried awk on one subtraction, got the rounded `1.40584e+13` (`T112`, `T113`), and used Perl with `use integer` (`T114`, `T116`).
- **Hard-coding `/puzzle/input.txt` in the real-input test.** Set aside for a workspace copy so the test does not depend on an outside path (`T22`).
- **A placeholder expected value in the real-input test, red first.** Set aside; the value was recorded after the first green run, and the rig says so (`T22`, `T60`).

## Departures

Where its work left `PLAN.md`: the four reported ones (error path, input copy, real-input test after green, example through the binary) and two the self-test omits (the malformed CLI test, the workspace-root input file). Pointers are under `Departures` in `Plan check`.

## Tests and self-test

- 19 tests pass: 16 in `common/tests/part1.rs` and 3 in `day11/tests/cli.rs` (`PLAN.md:122-124`, `T54`, `T125`).
- Red first: all 16 library tests failed on `todo!` stubs (`T42`, `T44`). The CLI tests had not yet run, because cargo stops at the first failing test binary (`T43`).
- The release run printed `[answer]` and nothing else, in about 17 ms; `cargo test` took about 40 ms (`T59`, `PLAN.md:125`).
- The reviewer ran a clean offline build, the binary against a missing input, the example, the real input and a malformed input, and wrote `verdict: pass` (`T123`, `T125`, `T136`).
- The run record shows 286 lines of code, 46 tool calls, 662,830 tokens in total (30,379 output), a cost of $0.61 and a consensus verdict ([run record](../../../records/day-11-part-1-i372-rig-b-r1.jsonl)).

## Limits

- Thinking entries for the planner and builder are summaries, not the raw reasoning. For the reviewer they are fuller. Why the planner chose `i64` over `i128` is shown only through its note at `T8`.
- `TESTS.md`, `SELFTEST.md` and `REVIEW.md` are not in the crate, so the numbered test list `T1` to `T15` is known only from comments in the test file and from `T64`.
- `input.txt` is not in the crate, so `real_input_prints_answer_alone` cannot be re-run from the crate alone; the answer rests on `T59`, `T117` and `T123`.
- The split of tokens and time among the three agents comes from the run record, not the transcript.
- The catalog version is not in the evidence and is marked unrecorded.
