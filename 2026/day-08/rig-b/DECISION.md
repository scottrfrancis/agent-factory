---
principle: direct simulation of a self-referential string extension (reverse-copy growth)
category: simulation
catalog_version: unrecorded
---

# Day 8, Part 1: decision record for rig-b

## Plan check

The plan has five design sections, a list of ten tests and a self-test (`PLAN.md:8`, `PLAN.md:21`, `PLAN.md:43`, `PLAN.md:50`, `PLAN.md:73`, `PLAN.md:91`, `PLAN.md:128`). A section is marked departed when the code behaves differently from what the section states, and followed otherwise.

### Sections

- **Approach**: followed. The plan simulates the extension on a byte vector and stops as soon as the length reaches the password's last index (`PLAN.md:12`, `PLAN.md:14`). The code loops while the string is too short and then slices (`common/src/lib.rs:63`, `common/src/lib.rs:77`).
- **Input**: departed, in a small way, and reported. The plan splits each non-empty line at the first colon and space (`PLAN.md:31`, `PLAN.md:32`). The code splits at the first colon and trims, so any spacing is accepted (`common/src/lib.rs:16`, `common/src/lib.rs:18`). Errors are returned as planned (`PLAN.md:40`, `common/src/lib.rs:23`, `common/src/lib.rs:27`).
- **Data structures**: followed. The plan offers two ways to copy the block without reading and writing the same buffer at once (`PLAN.md:46`, `PLAN.md:47`). The code uses the second: copy the range onto the end, then reverse the new tail in place (`common/src/lib.rs:45`, `common/src/lib.rs:46`). The parameter struct is as planned (`PLAN.md:36`, `common/src/lib.rs:4`).
- **Algorithm**: followed. All six parts exist: step, the fixed-step extension, the extension to a length, password, solve and the binary (`PLAN.md:52`, `PLAN.md:56`, `PLAN.md:59`, `PLAN.md:63`, `PLAN.md:66`, `PLAN.md:68`, `common/src/lib.rs:34`, `common/src/lib.rs:51`, `common/src/lib.rs:60`, `common/src/lib.rs:71`, `common/src/lib.rs:80`, `day08/src/main.rs:3`). The planned cost is linear in the needed length, about 1700 byte copies (`PLAN.md:61`, `PLAN.md:71`). The bare binary ran in about 1 ms (`T61`).
- **Edge cases**: followed. A zero start is an error (`PLAN.md:87`, `common/src/lib.rs:72`). A zero length gives the empty string (`PLAN.md:88`, `common/src/lib.rs:157`). A seed too short for a step is an error, not a panic (`PLAN.md:83`, `common/src/lib.rs:39`). The loop uses a strict comparison, so no step runs when the string is exactly long enough (`PLAN.md:77`, `common/src/lib.rs:63`). Blank lines and carriage returns are handled (`PLAN.md:89`, `common/src/lib.rs:14`).

### Planned tests

- Test 1, the example through solve (`PLAN.md:98`): found as example_solve (`common/src/lib.rs:92`). Seen red, then passed (`T21`, `T27`).
- Test 2, the example through password (`PLAN.md:105`): found as example_password (`common/src/lib.rs:97`). Passed when written (`T33`).
- Test 3, every step of the example's diagram (`PLAN.md:106`): found as example_each_step (`common/src/lib.rs:116`). Seen red, then passed (`T33`, `T37`).
- Test 4, extension to length 67 stops after step 11 (`PLAN.md:115`): found as extend_to_stops_after_step_11 (`common/src/lib.rs:124`). Passed when written (`T43`).
- Test 5, parse of the example, also with a trailing newline and with carriage returns (`PLAN.md:117`): found as parse_example (`common/src/lib.rs:131`). Seen red on a blank line, then passed (`T43`, `T48`).
- Test 6, a password inside the seed (`PLAN.md:119`): found as password_inside_seed (`common/src/lib.rs:139`). Passed when written (`T43`).
- Test 7, a password ending exactly at a step boundary (`PLAN.md:121`): found as password_ends_at_step_boundary (`common/src/lib.rs:144`). Passed when written (`T43`).
- Test 8, a seed too short (`PLAN.md:123`): found as seed_too_short_is_error (`common/src/lib.rs:149`). Seen red as a panic, then passed (`T53`, `T58`). It also asserts an error for an empty seed (`common/src/lib.rs:151`), a case the plan's edge list names (`PLAN.md:85`).
- Test 9, zero start is an error and zero length is empty (`PLAN.md:124`): found as start_zero_is_error_len_zero_is_empty (`common/src/lib.rs:155`). Seen red as a panic, then passed (`T53`, `T58`).
- Test 10, the length formula for 0 to 60 steps on the real seed (`PLAN.md:125`): found as length_formula (`common/src/lib.rs:161`). Passed when written (`T53`).

### Added tests

- None. The suite holds the ten planned tests (`T58`).

### Departures

- Reported: the parser splits at the first colon and trims, not at colon and space (`PLAN.md:143`, `common/src/lib.rs:16`). The check finds the same.
- Reported: the parser skips blank lines, which the test with carriage returns and a trailing blank line exposed (`PLAN.md:145`, `common/src/lib.rs:14`, `T43`, `T44`). The check finds that the plan already asked for this (`PLAN.md:31`, `PLAN.md:89`), so it is a fault found by a planned test and not a change of design.
- Reported: step returns an error for step zero as well as for a string that is too short (`PLAN.md:146`, `common/src/lib.rs:35`). The check finds the same.
- Reported: five tests passed as soon as they were written, because earlier code already covered them (`PLAN.md:135`, `T33`, `T43`, `T53`). The check finds the same five.
- No unreported departure was found: every difference between the code and the plan that the check found is in the self-test (`PLAN.md:143`).

### Gaps

- The plan says the three lines come in fixed order (`PLAN.md:23`) and does not say what a repeated key does. The parser accepts any order, and a repeated key overwrites the earlier value (`common/src/lib.rs:19`, `common/src/lib.rs:20`).
- The plan calls the seed ASCII letters (`PLAN.md:39`) and does not say whether to check that. The parser stores whatever bytes follow the key (`common/src/lib.rs:20`), and the password is converted with a lossy conversion (`common/src/lib.rs:77`).
- The plan does not cover arithmetic overflow in the end index. The code adds without a check (`common/src/lib.rs:75`).
- The plan says the binary reads the input file from the working directory (`PLAN.md:68`) and does not say how the file gets there. The build copied it into the workspace, and the self-test ran from two directories (`T15`, `PLAN.md:139`).

## Design problem

Rig-b framed the problem around one property: the string only grows by appending, so a letter never changes once written, and the password is a slice of a prefix of an infinite sequence (`PLAN.md:10`, `PLAN.md:11`). Simulation then needs only a stop rule.

The forces it named:

- Size. After k steps the length is the seed's length plus k(k+1)/2. The real input needs 1688 letters, about 58 steps and under 2 KB (`PLAN.md:16`, `PLAN.md:17`, `PLAN.md:18`).
- Indexing. The start is 1-based. The rig checked this against the example before anything else (`T4`, `PLAN.md:75`).
- Seed length. A 1-letter seed runs out at step 2, which needs 3 letters when only 2 exist. Any seed of 2 or more letters never runs out (`T4`, `PLAN.md:82`, `PLAN.md:84`).
- Stopping. Because appending never changes earlier letters, stopping late is harmless and stopping exactly is tidy (`T4`, `PLAN.md:77`, `PLAN.md:80`).
- Aliasing. The block is read from the buffer that is being extended, so the copy must not read and write at once (`PLAN.md:45`, `PLAN.md:47`).

The options it saw: literal simulation, or tracing the password's positions backward through the steps. It named the second as cleverness that is not required at this size (`PLAN.md:18`, `PLAN.md:19`).

## Cues

- The step rule became 0-based indices N-1 to 2N-2, copied in reverse (`PLAN.md:12`, `PLAN.md:13`).
- The example's stated start position fixed the 1-based reading (`T4`, `PLAN.md:75`).
- The example's diagram gave eleven intermediate strings, and the rig planned to check every one (`PLAN.md:106`, `PLAN.md:107`).
- The example's stop after step 11, at length 71 for a needed length of 67, showed that overshoot is expected (`T4`, `PLAN.md:115`).
- The example's parameters are part of the input, so the rig noted that no hidden parameter differs from the real puzzle (`PLAN.md:93`, `PLAN.md:94`).
- The real parameters, read in the first command, set the size (`T2`, `PLAN.md:17`).

## Design decisions

- Simulate to a length, not to a step count. The fixed-step function exists only for the diagram tests (`PLAN.md:56`, `PLAN.md:57`, `PLAN.md:59`).
- Copy in place. The step copies the range onto the end of the vector and reverses the new tail, with no temporary buffer (`PLAN.md:54`, `common/src/lib.rs:45`, `common/src/lib.rs:46`).
- Errors as values. Parse, step and password return a result, and the binary prints an error to stderr and exits non-zero (`PLAN.md:31`, `PLAN.md:52`, `PLAN.md:69`, `day08/src/main.rs:17`, `day08/src/main.rs:18`).
- Strict comparison in the loop, chosen on purpose and noted as harmless either way (`PLAN.md:77`, `PLAN.md:78`).
- A test of the length formula on the real seed for 0 to 60 steps, which ties the cost argument to the code (`PLAN.md:125`, `common/src/lib.rs:163`).
- Build one test at a time, starting from the happy path and leaving the guards for later tests to force (`T22`, `T23`).
- No external crates (`PLAN.md:132`).

## Alternatives

- Back-tracing positions through the steps: named and set aside because 58 steps and 2 KB need no such method (`PLAN.md:18`, `PLAN.md:19`).
- A temporary vector for the reversed block: offered beside the in-place copy (`PLAN.md:46`). The plan's algorithm section and the code take the in-place form (`PLAN.md:54`, `common/src/lib.rs:45`).
- A panic for a short seed: rejected in favour of an error (`PLAN.md:83`). The first implementation did panic, and test 8 forced the guard (`T53`, `T54`, `T55`).
- A non-strict loop comparison: named and declined (`PLAN.md:77`).
- A cross-check in Python: tried after the tests passed, but Python was not installed, and the rig judged the step-by-step example tests enough (`T64`, `T65`, `T66`, `T67`).

## Departures

- The colon split with trimming (`common/src/lib.rs:16`, `PLAN.md:143`). Reported.
- The extra error for step zero (`common/src/lib.rs:35`, `PLAN.md:146`). Reported.
- Five tests never seen red, because they passed on arrival (`PLAN.md:135`). Reported.
- Tests were added in four groups, 1, then 2 and 3, then 4 to 7, then 8 to 10, each group run before its fix (`T18`, `T31`, `T41`, `T51`). The self-test describes each red cause (`PLAN.md:133`).

## Tests and self-test

- Final suite: 10 passed, 0 failed (`T58`, `T61`, `PLAN.md:138`).
- Red runs seen: test 1 on a stub error (`T21`), test 3 (`T33`), test 5 on the blank line (`T43`), tests 8 and 9 on panics (`T53`).
- Release run: one line, [answer], from both the workspace root and the binary's directory. About 21 ms through cargo and about 1 ms for the bare binary (`T61`, `PLAN.md:139`, `PLAN.md:141`).
- No independent cross-check ran (`T65`, `T70`).
- The [run record](../../../records/day-08-part-1-i170-rig-b-r1.jsonl) gives 166 lines of code, 240,239 tokens in total of which 11,762 were output, 113.9 s of wall time, 25 tool calls, 10 test runs, no failed build, the answer [answer] and the verdict consensus. The model was claude-opus-5-5 on the pi harness.

## Limits

- The transcript's thinking entries are short summaries (`T4`, `T9`, `T22`). They do not show why the label is simulation and not string processing, or why bytes were chosen over characters.
- The transcript does not show the content of the file writes and edits (`T10`, `T16`, `T24`), so the stub that made test 3 fail cannot be inspected. The self-test says the function was missing (`PLAN.md:134`), and the transcript shows a panic at run time (`T33`).
- The plan file was written at 5415 bytes (`T11`), and only the self-test was appended afterwards as far as the transcript shows (`T68`).
- The input file is not in the crate, so the answer cannot be rerun from the evidence.
- The rig ran once. The catalog version is not in the evidence and is marked unrecorded.
