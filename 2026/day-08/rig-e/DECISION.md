---
principle: direct simulation of an iterative string extension
category: string processing
catalog_version: unrecorded
---

# Day 8, Part 1: decision record for rig-e

## Plan check

The plan has five design sections, a list of five tests and a self-test (`PLAN.md:6`, `PLAN.md:18`, `PLAN.md:34`, `PLAN.md:39`, `PLAN.md:61`, `PLAN.md:74`, `PLAN.md:94`). A section is marked departed when the code behaves differently from what the section states, and followed otherwise.

### Sections

- **Approach**: followed. The plan simulates the extension, stops when the string is long enough to contain the password, and slices the window (`PLAN.md:8`, `PLAN.md:11`, `PLAN.md:12`). The code does this in one loop and one slice (`common/src/lib.rs:57`, `common/src/lib.rs:61`). The plan appends the reversed window one letter at a time while reading from the same vector (`PLAN.md:13`, `PLAN.md:14`), and the code does so (`common/src/lib.rs:36`, `common/src/lib.rs:38`).
- **Input**: followed. Each line is split once on colon and space and the value part is kept (`PLAN.md:28`, `common/src/lib.rs:15`). The three fields have the planned types (`PLAN.md:30`, `PLAN.md:31`, `PLAN.md:32`, `common/src/lib.rs:6`, `common/src/lib.rs:7`, `common/src/lib.rs:8`).
- **Data structures**: followed. A byte vector holds the string and a small struct holds the parameters (`PLAN.md:36`, `PLAN.md:37`, `common/src/lib.rs:55`, `common/src/lib.rs:5`).
- **Algorithm**: followed. The four planned functions exist: parse, the single step, the fixed-step helper and solve (`PLAN.md:43`, `PLAN.md:44`, `PLAN.md:47`, `PLAN.md:49`, `common/src/lib.rs:13`, `common/src/lib.rs:34`, `common/src/lib.rs:43`, `common/src/lib.rs:53`). The binary reads, parses, solves and prints (`PLAN.md:54`, `day08/src/main.rs:4`). The planned cost is linear in the needed length, 1688 letters in 58 steps (`PLAN.md:58`, `PLAN.md:59`). A separate awk run reached the same password with a final length of 1719, the length after 58 steps (`T52`, `T53`).
- **Edge cases**: followed. The stop is inclusive (`PLAN.md:63`, `common/src/lib.rs:57`, `common/src/lib.rs:93`). A window inside the last appended block works (`PLAN.md:66`, `common/src/lib.rs:99`). Positions are 1-indexed (`PLAN.md:68`, `common/src/lib.rs:61`). A 1-letter seed may panic (`PLAN.md:71`), and the step has no check of its own, so an index past the end would panic (`common/src/lib.rs:37`).

### Planned tests

- Test 1, the example password (`PLAN.md:76`): found as puzzle_example_password (`common/src/lib.rs:70`). Passed (`T42`).
- Test 2, the step trace at steps 1, 2, 3, 5, 10 and 11 (`PLAN.md:77`): found as step_trace_matches_diagram (`common/src/lib.rs:75`). Passed (`T42`).
- Test 3, the exact-fit stop, start 60 and length 1 (`PLAN.md:83`): found as stop_when_exactly_long_enough (`common/src/lib.rs:91`). Passed (`T42`).
- Test 4, a password inside the final append, start 64 and length 8 (`PLAN.md:85`): found as password_inside_final_append (`common/src/lib.rs:97`). Passed (`T42`).
- Test 5, parsing of the example block and of the real block (`PLAN.md:88`): found as two functions, parse_example_block and parse_real_block (`common/src/lib.rs:103`, `common/src/lib.rs:116`). Both passed (`T42`).

### Added tests

- None. The suite has six functions because planned test 5 was written as two (`common/src/lib.rs:103`, `common/src/lib.rs:116`, `PLAN.md:96`).

### Departures

- Reported: an edge-case note first gave the final string length as 1780. The real figure is 1719, and the plan was corrected after the run (`PLAN.md:102`, `PLAN.md:67`, `T53`, `T55`). The check finds the same.
- Unreported: the plan was also edited before any code. Test 4's expected value was first written wrong, and the rig recomputed it by hand and replaced it (`T19`, `T20`, `PLAN.md:85`). The self-test mentions only the 1780 correction (`PLAN.md:102`).
- Unreported: all six tests were written at once, seen failing together, and passed after one edit (`T25`, `T34`, `T37`, `T42`). The rig's own notes say the recipe asks for a failing run and then code for each test (`T15`). The plan itself fixes no build order, so this is a departure from the recipe more than from the plan, and the self-test is silent on it (`PLAN.md:96`).

### Gaps

- The plan keeps the value part of each line (`PLAN.md:28`) and does not say whether the keys are checked. The parser ignores the keys and takes the values by line order (`common/src/lib.rs:20`, `common/src/lib.rs:21`, `common/src/lib.rs:22`).
- The plan does not cover blank lines or trailing spaces. A line with no colon and space panics, and the seed's value is not trimmed (`common/src/lib.rs:16`, `common/src/lib.rs:18`).
- The plan does not cover a start of zero. The code subtracts without a check (`common/src/lib.rs:54`).
- The plan says a 1-letter seed may panic (`PLAN.md:71`) and does not say where. The builder left it to the vector's bounds check (`common/src/lib.rs:37`), and no test covers it.
- The plan does not say what the binary does when the input file is missing. The builder chose to panic (`day08/src/main.rs:2`).

## Design problem

Rig-e framed the problem as running the extension exactly as described and stopping as soon as the string is long enough (`PLAN.md:8`, `PLAN.md:11`). Its first reading already fixed the three questions that could go wrong: which string a step reads from, when to stop, and how positions are numbered (`T6`).

The forces it named:

- Size. The needed length is 1688. After N steps the length is the seed's length plus N(N+1)/2, so 58 steps suffice, and the rig called this trivial (`T6`, `PLAN.md:15`, `PLAN.md:58`).
- The stop rule. In the example the needed length is 67. After step 10 the string has 60 letters and after step 11 it has 71, so the check comes after each step and the stop is at step 11 (`T6`).
- Reading while appending. Each step reads only positions that exist before the append, so pushing letters onto the same vector while reading from its front is safe (`PLAN.md:13`, `PLAN.md:14`, `T15`).
- Seed length. The rig first judged the window always available for any seed (`T6`). On a second pass it found that a 1-letter seed fails at step 2, and that 2 letters are the minimum (`T15`, `PLAN.md:69`, `PLAN.md:70`).
- Cases the example leaves out: a string exactly as long as needed, and a window that lies wholly in the block appended by the last step, which is the real input's case (`PLAN.md:63`, `PLAN.md:66`, `PLAN.md:67`).

It saw one design, direct simulation, and wrote that no cleverness is required (`PLAN.md:16`).

## Cues

- The step rule, checked by hand on steps 1 to 3 of the example (`T15`).
- The instruction to extend until the string can contain the password became the inclusive stop (`T6`, `PLAN.md:12`).
- The example's stated start position fixed 1-indexed positions (`T6`, `PLAN.md:68`).
- The example's diagram gave the strings for the step trace (`PLAN.md:77`).
- The example's parameters differ from the real ones, so solve takes seed, start and length as arguments (`T15`, `PLAN.md:49`).
- The real input's three lines were read before the puzzle text came back (`T3`, `T4`, `T5`).

## Design decisions

- Bytes. The rig weighed a vector of characters, a string and a vector of bytes, and took bytes because the letters are ASCII (`T15`, `PLAN.md:36`, `PLAN.md:72`).
- Push one letter at a time, reading by index, with no temporary block (`T15`, `common/src/lib.rs:37`, `common/src/lib.rs:38`).
- A step function shared by the fixed-step helper and solve (`PLAN.md:44`, `common/src/lib.rs:46`, `common/src/lib.rs:58`).
- Two tests built by hand from the example's final string: the exact fit at position 60 and the window at 64 to 71 (`T15`, `T19`, `PLAN.md:83`, `PLAN.md:85`).
- Parsing with the standard library only, and no external crates (`T15`, `PLAN.md:104`).
- No handling for an invalid seed; the plan accepts a panic (`T15`, `PLAN.md:71`).
- The label string processing, chosen over simulation in the first reading (`T6`).

## Alternatives

- The category simulation: named beside string processing and not taken (`T6`, `T15`).
- A vector of characters or a string as the buffer: named and set aside for bytes (`T15`).
- Collecting the reversed slice before appending: named as one of two safe forms, and the push loop was taken (`T15`).
- The itertools and regex crates: allowed, judged unnecessary for three lines (`T15`).
- A cross-check in Python: tried, Python was absent, and awk was used (`T49`, `T50`, `T51`).

## Departures

- The 1780 figure, corrected to 1719 after the awk run (`T53`, `T55`, `PLAN.md:102`). Reported.
- Test 4's expected value, corrected before any code (`T19`, `T20`). Not reported.
- Six tests in one batch (`T34`, `T42`). Not reported.
- The code matches the plan's design in every section (`PLAN.md:102`).

## Tests and self-test

- Red: six tests, six failures on not-implemented stubs (`T34`).
- Green: 6 passed, 0 failed (`T42`, `T58`, `PLAN.md:96`).
- Release build in 0.26 s with no warnings, and the run printed [answer] alone in about 0.02 s (`T46`, `PLAN.md:97`, `PLAN.md:99`).
- Cross-check: an awk simulation gave the same password and a final length of 1719 (`T52`, `PLAN.md:100`).
- The [run record](../../../records/day-08-part-1-i170-rig-e-r1.jsonl) gives 120 lines of code, 167,600 tokens in total of which 9,193 were output, 75.8 s of wall time, 21 tool calls, 4 test runs, no failed build, the answer [answer] and the verdict consensus. The model was kimi-k3 on the pi harness.

## Limits

- The awk script is not in the crate, and the transcript shows only its opening (`T51`), so the cross-check cannot be rerun.
- The transcript does not show the content of the file writes (`T17`, `T25`), so the first plan and the stubs cannot be inspected. The plan was 4117 bytes when written (`T18`).
- The parser's behaviour on reordered lines, blank lines and trailing spaces is untested (`common/src/lib.rs:20`).
- The input file is not in the crate, so the answer cannot be rerun from the evidence.
- The rig ran once. The catalog version is not in the evidence and is marked unrecorded.
