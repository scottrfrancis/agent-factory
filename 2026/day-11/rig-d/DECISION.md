---
principle: straight-line program interpretation
category: simulation
catalog_version: unrecorded
---

# Day 11, Part 1: rig-d decision record

Rig-d ran the program once from [puzzle example removed] and got [answer], the same value as the other four rigs (`T89`, `T91`). Its run record still says the run failed: the verdict is "failed the suite (01: Crashed, real: Crashed)", the answer field is null, and the plan is marked as missing its front matter, principle, category and self-test ([run record](../../../records/day-11-part-1-i372-rig-d-r1.jsonl)). The record shows 375 lines of code, 27 tool calls and 298.1 s of wall time. Its token total is not recorded (the counter is 0, while the per-field counts show 25,103 input, 409,133 cached and 23,034 output), and the model is named `coder`, which the harness did not recognise (`stderr.log` line 1 in [the run folder](../../../runs/day-11-part-1-i372-rig-d-r1/stderr.log)).

The principle and category above are not in the rig's plan, which has no front matter (`PLAN.md:1`). They are the explainer's, read from what the plan and code do (`PLAN.md:3-7`, `src/lib.rs:162-171`), and they match the label the other three plans give.

## Plan check

The plan was written in its own layout, with no `Approach`, `Input`, `Data structures`, `Algorithm`, `Edge cases` or `Tests` headings. The bullets below map each required section to the nearest text.

### Sections

- **Approach: followed.** The plan's `Objective` and rules say: start the accumulator at [puzzle example removed], run every instruction top to bottom, print the final value (`PLAN.md:3-7`, `PLAN.md:22-24`). `answer` parses, runs with `ITEM = [puzzle example removed]` and prints (`src/main.rs:10-17`, `src/main.rs:30-34`).
- **Input: followed.** The plan counts 170 non-empty lines in six shapes and literals up to about 1.4e14, and asks for a hand-rolled strict parser with no regex (`PLAN.md:31-37`, `PLAN.md:50-53`). `parse` and `parse_instr` do it, with a first-separator split on ` if acc `, exact prefixes, and a constant reader that rejects empties, spaces and junk (`src/lib.rs:90-158`).
- **Data structures: followed.** `Op { Add, SubtractFrom }`, `Cond { Lt, Gt }`, `Instr { op, cond: Option<Cond> }` and `ParseError::Line { n, line, reason }`, all `i128` (`PLAN.md:44-49`; `src/lib.rs:17-49`, `src/lib.rs:66-76`).
- **Algorithm: followed; the plan gives no cost.** `run` is one pass, with the guard tested against the pre-instruction value and a checked add or subtract that panics, naming the instruction, on overflow (`PLAN.md:54-57`; `src/lib.rs:51-64`, `src/lib.rs:162-171`). No complexity figure appears anywhere in the plan; that is a gap in the plan, not a departure of the build.
- **Edge cases: followed, as scattered notes.** Guards evaluated before the instruction, failing guard is a no-op, negative `X` and `Y` (`PLAN.md:17-24`), and an empty or blank-only source (`PLAN.md:120-122`). The code and tests honour them (`src/lib.rs:36-41`, `src/lib.rs:165-167`; `tests/day11.rs:66-71`, `tests/day11.rs:86-100`, `tests/day11.rs:144-149`).

### Planned tests

The plan lists four test groups (`PLAN.md:67-75`).

- `found`: instruction semantics, `acc + X`, `X - acc`, a negative literal, a guard that passes, and a guard that fails and repeats as a no-op, all pass (`tests/day11.rs:33-64`).
- `found`: the 12-line sample program from [puzzle example removed] equals [puzzle example removed], passes (`tests/day11.rs:192-196`).
- `found`: the parser accepts all six shapes and rejects malformed lines, passes (`tests/day11.rs:103-141`, `tests/day11.rs:151-177`).
- `found`: the real input parses to 170 instructions and runs to [answer], passes (`tests/day11.rs:199-208`).

The suite ran green: 19 tests (`T89`).

### Added tests

- `guard_is_evaluated_against_the_pre_instruction_acc`, `greater_guard_runs_only_when_acc_exceeds_y`, `guard_applies_to_the_reflect_instruction_too` and `negative_guard_threshold_is_honoured` (`tests/day11.rs:66-94`). Pass.
- `empty_program_returns_start_value` and `blank_lines_are_skipped`; the second is recorded in the plan's outcome (`tests/day11.rs:96-101`, `tests/day11.rs:144-149`, `PLAN.md:120-122`). Pass.
- `reports_the_offending_line_number` (`tests/day11.rs:179-190`). Passes.
- `real_input_run_is_deterministic` runs the real program twice and compares (`tests/day11.rs:211-214`). Passes.

### Departures

- Reported: an empty or blank-only source is a valid empty program, and bad lines carry 1-based line numbers (`PLAN.md:120-122`, `src/lib.rs:95-105`).
- Reported: `cargo clippy` could not run because the component is missing offline, so the rig substituted `RUSTFLAGS="-D warnings" cargo build --all-targets`, a release build and a grep scan, and says "clippy clean" is not verified (`PLAN.md:123-129`, `T79`, `T82`).
- Reported: the red step was confirmed with a stub, 16 of 19 tests failing for the right reason (`PLAN.md:130-131`, `T56`, `T91`).
- Unreported: the plan has no front matter and no `Self-test` section, which the recipe asks for. The record marks `front_matter`, `principle`, `category` and `self_test` as missing (`PLAN.md:1-7`, `PLAN.md:118-133`). The transcript shows why: the rig listed `CLAUDE.md` and `AGENTS.md` and never opened them (`T3`, `T6`, `T7`), then reported the repo as "essentially empty" and said it would "set up a Rust project myself".
- Unreported: the layout departs from the recipe the other four rigs read. There is one package with `src/lib.rs`, `src/main.rs` and `tests/day11.rs`, not a workspace with a `common` crate and a `day11` binary (`Cargo.toml:1-12`).
- Unreported: the binary defaults to `/puzzle/input.txt` and takes an optional path argument, where the other four read `input.txt` from the working directory (`src/main.rs:6-8`, `src/main.rs:21-24`). The plan states this default (`PLAN.md:58-60`), so it follows the plan but not the recipe, and the harness's two example runs ended `Crashed` (run record). The evidence does not show the crash message.
- Unreported: the integration test reads the puzzle through `include_str!("../../puzzle/input.txt")`, a path outside the crate (`tests/day11.rs:21`).

### Gaps

- The plan gives no cost figure (`PLAN.md:39-80`).
- The plan says nothing about front matter, a principle or a category.
- The plan does not say what the binary reads when no argument is given other than a fixed absolute path (`PLAN.md:58-60`); whether the harness would supply that path is left open.
- The plan leaves open how to cross-check the real answer. It chose a throwaway Node/BigInt script after finding no Python (`PLAN.md:99-104`, `T26`, `T29`, `T32`).
- The plan says "`i64` holds the literals" and then picks `i128` in its types (`PLAN.md:36-37`, `PLAN.md:44-46`, `PLAN.md:56`).

## Design problem

The plan states the machine as one register, two instructions, an optional guard evaluated before the instruction, and "strictly one pass, top to bottom" (`PLAN.md:11-24`). The forces it names:

- **Size and shape.** 170 lines in six shapes (`PLAN.md:33-35`).
- **Magnitude.** Literals near 1.4e14, accumulated values "checked in code rather than assumed" (`PLAN.md:36-37`). The first note in the transcript works out that `X - acc` can at worst double a magnitude, so 170 steps could in principle reach 2^170, which is why it picks `i128` with checks (`T14`).
- **Guard timing and strictness.** Guard before the instruction; a failing guard is a no-op (`PLAN.md:17-22`).
- **Sample trace.** A first hand trace of the sample gave 3544, because it read guard 10 as true; the rig caught it against the stated [puzzle example removed] (`PLAN.md:94-97`, `T21`).

The plan names one design, the pass. In `T14` the rig weighs Python-style big integers and a "tiny big-integer", and decides checked `i128` is enough.

## Cues

- "No branching, no looping, no other state: strictly one pass" (`PLAN.md:22-23`).
- The six shapes counted in the input, 43, 43, 35, 23, 15 and 11 (`PLAN.md:33-35`, `T13`).
- The puzzle's three fixtures, the two-step 11 to 8 to 85 example, the guard that runs once, and the sample giving [puzzle example removed] (`PLAN.md:26-29`).
- The tool list: the rig had `Bash`, `Edit` and `Read` and no `Write`, so it created files through heredocs (`T20`, `T21`).

## Design decisions

- **Logic in `src/lib.rs`, thin `main.rs`, tests only against the library.** The plan makes this a "hard requirement" and rules out a binary-path harness (`PLAN.md:39-63`, `src/main.rs:1-3`).
- **`i128` with `checked_add` and `checked_sub`, panicking loudly.** "Fail loudly instead of wrapping silently" (`PLAN.md:56-57`, `src/lib.rs:52-63`).
- **A strict parser.** The six accepted shapes and no others; it rejects `acc = acc * 2`, trailing junk, an empty number, a bare `if` and a second `if acc` (`PLAN.md:50-53`, `src/lib.rs:115-158`).
- **`Cond::holds` as a method.** The guard test lives on the guard (`src/lib.rs:34-41`, `src/lib.rs:165`).
- **Hand trace before code.** The sample is traced by hand and the discrepancy fixed before the plan is finalised (`PLAN.md:82-97`, `T21`).
- **An independent implementation for the real answer.** A Node/BigInt script written from the plan, not from the Rust, printed 170 instructions, 40 skipped, [answer]; its first run failed loudly on a missing prefix and was fixed (`PLAN.md:99-104`, `T32`, `T36`, `T37`).
- **Red first.** Tests were written against a stub and saw 16 of 19 fail (`PLAN.md:65-68`, `T56`, `T91`).

## Alternatives

- **Big integers or a tiny bignum.** Weighed and set aside: checked `i128` is enough, and overflow would panic (`T14`).
- **Regex parsing.** The plan says "no regex dep" (`PLAN.md:51`).
- **Python for the cross-check.** The rig tried it first and found no `python3` (`PLAN.md:101-102`, `T26`, `T29`); it used Node.
- **Tests that run the binary.** Ruled out: "No binary-path or pipe-exec harness" (`PLAN.md:62-63`). This is the choice that left the binary's behaviour on the harness's input untested.

## Departures

Where its work left `PLAN.md`: the empty-source rule, the clippy substitute and the red step, all reported; and four unreported differences from the recipe the plan never saw (no front matter or self-test, no workspace, default input path, test path outside the crate). Pointers are under `Departures` in `Plan check`.

## Tests and self-test

- 19 tests pass in one file (`PLAN.md:132-133`, `T89`).
- `RUSTFLAGS="-D warnings" cargo build --all-targets` and a release build were clean; the grep scan for `dbg!`, `unwrap_or` and `todo!` found nothing (`PLAN.md:123-129`, `T79`, `T82`).
- `cargo run` printed `[answer]` (`T89`).
- The harness did not accept the run: both the example and the real-input runs ended `Crashed` (run record).
- The plan has no `Self-test` section. Its `Outcome / deviations` section was added after the build and serves as the report (`PLAN.md:118-133`, `T85`).

## Limits

- The cause of the two `Crashed` results is not in the evidence. The binary reads `/puzzle/input.txt` by default, and the other four rigs read `input.txt` from the working directory under a recipe this rig never opened, but the harness's exact command and error are not shown.
- The model is `coder`, which the harness did not recognise, and the token total is zero in the record. Cost and token comparisons with the other rigs are not possible for this run.
- Which differences come from the model and which from the harness cannot be separated from one run. The transcript shows only that the recipe file was never read (`T3`, `T7`).
- The Node cross-check script is not in the crate; its output is in `T37`.
- The catalog version is not in the evidence and is marked unrecorded.
