---
principle: direct string-growth simulation
category: string processing
catalog_version: unrecorded
---

# Day 8, Part 1: decision record for rig-a

## Plan check

The plan has five design sections, a test list and a self-test (`PLAN.md:8`, `PLAN.md:16`, `PLAN.md:22`, `PLAN.md:26`, `PLAN.md:36`, `PLAN.md:45`, `PLAN.md:53`). A section is marked departed when the code behaves differently from what the section states, and followed otherwise.

### Sections

- **Approach**: followed. The plan simulates the extension on a byte vector until the string reaches the password's last position, then slices (`PLAN.md:9`, `PLAN.md:11`). The code does the same in one loop and one slice (`common/src/lib.rs:44`, `common/src/lib.rs:54`).
- **Input**: departed, in a small way. The plan splits each line on a colon followed by a space (`PLAN.md:19`). The code splits on the colon alone and trims both halves, so it also accepts a line with no space or with several (`common/src/lib.rs:11`, `common/src/lib.rs:12`). Blank lines are skipped as planned (`PLAN.md:20`, `common/src/lib.rs:10`).
- **Data structures**: followed. The parameter struct and the single growing byte vector are as planned (`PLAN.md:23`, `PLAN.md:24`, `common/src/lib.rs:2`, `common/src/lib.rs:42`).
- **Algorithm**: followed. The four planned functions exist: parse, extend, password and the fixed-step helper (`PLAN.md:27`, `PLAN.md:28`, `PLAN.md:30`, `PLAN.md:32`, `common/src/lib.rs:8`, `common/src/lib.rs:41`, `common/src/lib.rs:51`, `common/src/lib.rs:33`). The plan's cost is linear in the final length (`PLAN.md:34`). The only timing is the whole cargo command at 0.284 s (`T17`).
- **Edge cases**: followed. Positions are 1-based (`PLAN.md:37`, `common/src/lib.rs:54`). A seed that is already long enough runs zero steps (`PLAN.md:38`, `common/src/lib.rs:44`). A source range past the end panics with a message (`PLAN.md:42`, `common/src/lib.rs:28`). Surrounding whitespace is trimmed (`PLAN.md:43`, `common/src/lib.rs:10`).

### Planned tests

- Test 1, parse of the example text (`PLAN.md:47`): found as parses_example (`common/src/lib.rs:63`). Passed (`T17`).
- Test 2, the string after 1, 2 and 11 steps (`PLAN.md:48`): found as example_steps (`common/src/lib.rs:68`). Passed (`T17`).
- Test 3, the example password (`PLAN.md:50`): found as example_password (`common/src/lib.rs:78`). Passed (`T17`).
- Test 4, a seed already long enough (`PLAN.md:51`): found as seed_long_enough (`common/src/lib.rs:83`). Passed (`T17`).

### Added tests

- None. The suite holds the four planned tests and nothing else (`common/src/lib.rs:62`, `common/src/lib.rs:67`, `common/src/lib.rs:77`, `common/src/lib.rs:82`).

### Departures

- Reported: the four tests were written together against stubs, seen failing together, and made to pass by one implementation, not one red-green cycle per test (`PLAN.md:59`, `T11`, `T17`). The check finds the same: one red run with four failures and one green run with four passes.
- Unreported: the parser splits on the colon alone and trims, where the plan says to split on colon and space (`PLAN.md:19`, `common/src/lib.rs:11`). The self-test lists no code departure (`PLAN.md:59`).

### Gaps

- The plan does not say what the parser does with an unknown key, a missing key or a bad number. The builder chose to panic (`common/src/lib.rs:17`, `common/src/lib.rs:21`, `common/src/lib.rs:15`).
- The plan does not cover a start of zero. The builder added an assertion (`common/src/lib.rs:52`).
- The plan does not say how the reversed block is copied out of the vector that is being appended to. The builder collected it into a temporary vector first (`common/src/lib.rs:29`, `common/src/lib.rs:30`).
- The plan's algorithm names no single-step function. The builder added a private one, shared by the two extension loops (`common/src/lib.rs:27`, `common/src/lib.rs:36`, `common/src/lib.rs:45`).
- The plan lists a panic for a seed too short to supply a step (`PLAN.md:41`) and plans no test for it (`PLAN.md:45`). The suite has none.
- The plan does not say what the binary does when the input file is missing. The builder chose to panic (`day08/src/main.rs:2`).

## Design problem

Rig-a framed the problem as a literal simulation. A string grows by one rule: step N takes the N letters that begin at letter N, reverses them, and appends them (`PLAN.md:9`, `PLAN.md:10`). The answer is a window of that string given by a 1-based start and a length (`PLAN.md:12`).

The forces it named:

- Size. The real start is 1673, so the string needs about 1700 letters. The plan estimates about 57 steps and calls the work trivial (`PLAN.md:13`, `PLAN.md:14`). Its cost line is linear in the final length, microseconds (`PLAN.md:34`).
- Indexing. Positions in the input are 1-based and the vector is 0-based, so the plan writes both forms of the source range (`PLAN.md:10`, `PLAN.md:37`).
- A case the example leaves out. The source range must lie inside the current string. The plan shows this holds for every step when the seed has at least 3 letters, and the real seed has 8 (`PLAN.md:39`, `PLAN.md:40`). For shorter seeds it plans a panic (`PLAN.md:42`).

The plan names no other option than direct simulation. The rig read the recipe, the puzzle and the three input lines in its first command (`T1`, `T2`) and wrote the plan in its third (`T7`). Its thinking between those steps was withheld (`T3`, `T6`).

## Cues

- The step rule, with its 1-based position, became the source range in both index forms (`PLAN.md:10`).
- The instruction to extend until the string contains the password became the stop length, start plus length minus one (`PLAN.md:11`).
- The three labelled input lines became the key and value parser (`PLAN.md:17`, `PLAN.md:19`).
- The worked example, with its strings after each step, became tests 2 and 3. The rig took the strings after steps 1, 2 and 11 (`PLAN.md:48`, `PLAN.md:49`).
- The example's parameters differ from the real ones, so the plan adds a function that runs a fixed number of steps, for testing only (`PLAN.md:32`, `PLAN.md:33`).
- The size of the real parameters told it that no faster method was needed (`PLAN.md:13`).

## Design decisions

- Bytes, not characters. The seed and the string are byte vectors (`PLAN.md:23`, `PLAN.md:24`, `common/src/lib.rs:3`). The evidence does not show a reason; the input's letters are single bytes (`PLAN.md:17`).
- Stop on length, not on a step count. The main loop runs while the string is shorter than the needed length (`PLAN.md:28`, `common/src/lib.rs:44`).
- The parameter struct is passed whole to the password function (`PLAN.md:30`, `common/src/lib.rs:51`).
- Failures panic. The parser, the step and the binary all stop with a message and return no error value (`common/src/lib.rs:11`, `common/src/lib.rs:28`, `day08/src/main.rs:2`).
- No external crates (`PLAN.md:62`).
- The binary is two lines: read the file, print the password (`day08/src/main.rs:2`, `day08/src/main.rs:3`).

## Alternatives

- The plan weighs no alternative algorithm. It states the simulation and its cost and stops there (`PLAN.md:9`, `PLAN.md:34`).
- For a seed too short to feed a step, the plan considers the range ill-defined and picks a panic over inventing a rule (`PLAN.md:41`, `PLAN.md:42`).
- During the build the rig first tried to edit the file with a Python script. Python was not installed, so it rewrote the file with a shell heredoc (`T13`, `T14`, `T15`, `T16`). This changed the tooling, not the design.

## Departures

- Test order. One batch of four tests, one red run, one green run (`T11`, `T17`). The rig reported this in the self-test and in its closing message (`PLAN.md:59`, `T22`).
- Separator. The parser accepts a colon with any spacing (`common/src/lib.rs:11`, `common/src/lib.rs:12`), against the plan's colon and space (`PLAN.md:19`). Not reported.
- Additions the plan does not list: the assertion on a zero start (`common/src/lib.rs:52`), the panic on an unknown key (`common/src/lib.rs:17`) and the private step function (`common/src/lib.rs:27`). They fill gaps and contradict nothing in the plan.

## Tests and self-test

- Red run: four tests, four failures, each a not-implemented panic (`T11`).
- Green run: four passed, none failed, and the release binary printed [answer] in 0.284 s for the whole cargo command (`T17`).
- The self-test records the same: four tests pass, the run prints only the answer, about 0.28 s including cargo's check (`PLAN.md:54`, `PLAN.md:56`, `PLAN.md:57`).
- No independent cross-check was run. The example tests are the only check on the algorithm (`T17`, `T22`).
- The [run record](../../../records/day-08-part-1-i170-rig-a-r1.jsonl) gives 81 lines of code, 58,032 tokens in total of which 5,326 were output, 50.7 s of wall time, 7 tool calls, 4 test runs, no failed build, the answer [answer] and the verdict consensus. The model was claude-opus-5-5 on the claude-code harness.

## Limits

- The harness withheld all of the rig's thinking (`T3`, `T6`, `T18`, `T21`). Why it chose bytes, panics, the label string processing, or these three steps of the example is not shown.
- The plan says about 57 steps (`PLAN.md:14`). Nothing in the transcript counts the steps the binary took, so the record cannot confirm or correct the figure.
- The transcript shows only the opening of each long command, including the one that wrote the plan (`T7`) and the one that wrote the stubs and tests (`T10`). The plan's first text cannot be compared with the final file.
- The input file is not in the crate, so the answer cannot be rerun from the evidence.
- The panic for a short seed and the panics in the parser are untested (`common/src/lib.rs:28`, `common/src/lib.rs:17`).
- The rig ran once. The catalog version is not in the evidence and is marked unrecorded.
