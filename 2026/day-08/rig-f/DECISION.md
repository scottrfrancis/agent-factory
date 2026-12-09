---
principle: append-only string simulation
category: simulation
catalog_version: unrecorded
---

# Day 8, Part 1: decision record for rig-f

## Plan check

The plan has five design sections, a list of ten tests and a self-test (`PLAN.md:8`, `PLAN.md:12`, `PLAN.md:24`, `PLAN.md:31`, `PLAN.md:44`, `PLAN.md:54`, `PLAN.md:71`). A section is marked departed when the code behaves differently from what the section states, and followed otherwise.

### Sections

- **Approach**: followed. The plan simulates steps from the seed, stops when the string reaches start plus length minus one, and reads the password out (`PLAN.md:10`). The code loops on length and slices (`common/src/word_pass.rs:24`, `common/src/word_pass.rs:37`).
- **Input**: followed. Each line is trimmed, split at the first colon and matched on its exact key (`PLAN.md:22`, `common/src/input.rs:37`, `common/src/input.rs:42`, `common/src/input.rs:47`). Missing, duplicate, unknown and non-numeric fields, an empty seed and a zero start all return an error (`PLAN.md:22`, `common/src/input.rs:63`, `common/src/input.rs:81`, `common/src/input.rs:59`, `common/src/input.rs:88`, `common/src/input.rs:64`, `common/src/input.rs:68`).
- **Data structures**: followed. The parameters are an owned string and two integers (`PLAN.md:26`, `common/src/input.rs:4`). The working string is a vector of characters (`PLAN.md:27`, `common/src/word_pass.rs:22`). The answer is collected into a string (`PLAN.md:28`, `common/src/word_pass.rs:39`). The step mutates the vector in place (`PLAN.md:29`, `common/src/word_pass.rs:3`).
- **Algorithm**: followed. The loop, the window and the slice are as planned (`PLAN.md:36`, `PLAN.md:37`, `PLAN.md:38`, `common/src/word_pass.rs:24`, `common/src/word_pass.rs:12`, `common/src/word_pass.rs:37`). The window precondition is an assertion (`PLAN.md:42`, `common/src/word_pass.rs:7`). The plan's step 1 says to return the empty string when the length is zero (`PLAN.md:35`). The code has no such branch and reaches the same result through an empty slice (`common/src/word_pass.rs:35`, `common/src/word_pass.rs:100`). The planned cost is 58 steps, 1711 appended letters and a final length of 1719 (`PLAN.md:40`). A separate Perl run counted 58 steps and 1719 letters (`T97`), and the bare binary ran in 0.001 s (`T101`).
- **Edge cases**: followed. A password inside the seed runs no step (`PLAN.md:46`, `common/src/word_pass.rs:90`). A start of 1 and a length of 0 work (`PLAN.md:47`, `PLAN.md:48`, `common/src/word_pass.rs:95`, `common/src/word_pass.rs:100`). The loop stops on the first sufficient step (`PLAN.md:49`, `common/src/word_pass.rs:74`). The window is asserted, not padded (`PLAN.md:50`, `common/src/word_pass.rs:7`). Blank lines and trailing whitespace are tolerated (`PLAN.md:51`, `common/src/input.rs:38`). Indexing is by character (`PLAN.md:52`, `common/src/word_pass.rs:22`).

### Planned tests

- Test 1, example_steps (`PLAN.md:58`): found (`common/src/word_pass.rs:49`). Seen red, then passed (`T42`, `T56`).
- Test 2, example_stops_when_long_enough (`PLAN.md:59`): found (`common/src/word_pass.rs:72`). Seen red, then passed (`T42`, `T56`).
- Test 3, example_password (`PLAN.md:60`): found (`common/src/word_pass.rs:83`). Seen red, then passed (`T42`, `T56`).
- Test 4, password_inside_seed (`PLAN.md:61`): found (`common/src/word_pass.rs:88`). Seen red, then passed (`T46`, `T56`).
- Test 5, first_letter (`PLAN.md:62`): found (`common/src/word_pass.rs:94`). Seen red, then passed (`T46`, `T56`).
- Test 6, empty_password (`PLAN.md:63`): found (`common/src/word_pass.rs:99`). Seen red, then passed (`T46`, `T56`).
- Test 7, parse_example (`PLAN.md:64`): found (`common/src/input.rs:96`). Seen red, then passed (`T61`, `T69`).
- Test 8, parse_real_input (`PLAN.md:65`): found (`common/src/input.rs:110`). Seen red, then passed (`T61`, `T69`).
- Test 9, parse_rejects_bad_input, with a missing key, a duplicate key and a non-numeric start (`PLAN.md:66`): found (`common/src/input.rs:124`). Seen red, then passed (`T61`, `T69`). The test also holds a fourth case, an unknown line (`common/src/input.rs:140`).
- Test 10, solve_example (`PLAN.md:67`): found (`common/src/lib.rs:16`). Seen red, then passed (`T74`, `T79`).

### Added tests

- None. The suite holds the ten planned tests (`T119`). One planned test gained a case, noted above.

### Departures

- Reported: the ten tests were added and turned green in three batches, extension, parsing and end to end, where the plan says one test at a time (`PLAN.md:69`, `PLAN.md:80`, `T42`, `T61`, `T74`). The check finds the same three batches.
- Reported: the formatting check could not run, because the formatter is not in the pinned toolchain (`PLAN.md:80`, `T110`). The check finds the same.
- Unreported: the password function has no early return for a zero length, against step 1 of the plan's algorithm (`PLAN.md:35`, `common/src/word_pass.rs:33`). The result is the same.
- Unreported: the fourth rejection case in test 9, an unknown line (`common/src/input.rs:140`). The rig had considered it while writing the test (`T57`), and the self-test says there is no departure in design, API or results (`PLAN.md:80`).

### Gaps

- The plan rejects a zero start and an empty seed in the parser (`PLAN.md:22`) and plans no test for either (`PLAN.md:66`). The rig noticed the missing zero-start test at the end and left it (`T115`). The password function also asserts a start of at least 1 (`common/src/word_pass.rs:34`).
- The plan does not say whether the parser accepts a zero length. The first implementation rejected it. The rig then allowed it so that the empty-password case stays reachable from the input (`T65`, `T66`, `T67`, `common/src/input.rs:75`).
- The plan calls the seed letters (`PLAN.md:22`) and does not say whether to check that. The parser stores any non-empty text (`common/src/input.rs:48`, `common/src/input.rs:64`).
- The plan does not say what the binary does on a bad or missing input. The builder printed the error to stderr and returned a failure status (`day08/src/main.rs:8`, `day08/src/main.rs:18`).

## Design problem

Rig-f framed the password as a fixed window of a string that an append-only process grows from a seed (`PLAN.md:10`). Because every step only appends, written letters never change, the prefix that holds the password is final the moment it exists, and there is no doubt about how many steps to run (`PLAN.md:10`, `T27`).

The forces it named:

- Size. The needed length is 1688, reached after 58 steps, which leave a string of 1719 letters, about 1.7 KB (`PLAN.md:10`, `PLAN.md:40`). The rig's first reading put the needed length at 1689, one too many, and its planning pass corrected it by working the example through: start 60 and length 8 need 67 (`T7`, `T27`).
- Whether simulation is the intended method. The rig asked whether the string has a closed form, noted that step N copies positions that were all written before step N, and thought a later part with a huge start might need such a structure. It kept simulation for this part as simplest and clearly correct (`T27`, `PLAN.md:10`). It then searched the puzzle text and found no second part (`T29`, `T30`, `T31`).
- Window availability. At step N the window needs 2N - 1 letters. This holds for every step when the seed has at least 2 letters, and a 1-letter seed is exhausted at step 2 (`T27`, `PLAN.md:42`).
- The stop condition. The loop stops at the first step that reaches the needed length. The example, with a needed length of 67, stops after step 11 at 71 letters (`PLAN.md:49`, `PLAN.md:59`).
- Letters against bytes. The algorithm indexes by letter, so the working string holds characters (`PLAN.md:27`, `T27`).
- Input quirks: blank lines, trailing whitespace, carriage returns, and missing, duplicate or malformed fields (`PLAN.md:51`).

The options it saw: direct simulation, or a closed form over the block structure. It chose simulation and wrote that it is essentially optimal, since the answer depends on all the letters built (`PLAN.md:40`).

## Cues

- The step rule. The rig simulated the example by hand through all eleven steps, slipped once on an index and once on a block length, and corrected both against the diagram (`T27`).
- The diagram's exact strings. The rig did not trust its memory of them and read them again from the puzzle file by line number before writing the test (`T34`, `T36`, `T38`).
- The instruction to extend until long enough became the stop on length (`T7`, `PLAN.md:49`).
- The example's parameters differ from the real ones, so the tests go through functions that take the parameters (`PLAN.md:56`).
- The three labelled lines, checked for hidden characters with a visible-ending dump (`T29`, `T30`).
- The real answer's letters all come from the seed, which the rig used as a sanity check on the output (`T86`, `T115`).

## Design decisions

- Characters, not bytes, so that every index is a letter index (`PLAN.md:27`, `PLAN.md:52`, `common/src/word_pass.rs:22`).
- Two modules in the library, one for input and one for the extension, with a solve function joining them (`T27`, `common/src/lib.rs:1`, `common/src/lib.rs:2`, `common/src/lib.rs:4`).
- A typed parse error with four variants, and strict parsing that rejects what it does not know (`PLAN.md:22`, `common/src/input.rs:11`).
- An assertion for the window, since the puzzle guarantees it and the code should not invent letters (`PLAN.md:50`, `common/src/word_pass.rs:7`).
- Push one letter at a time while reading by index. The rig named the temporary block as the other form (`T43`, `common/src/word_pass.rs:12`, `common/src/word_pass.rs:14`).
- An end-to-end test through the same solve function the binary calls (`PLAN.md:67`, `common/src/lib.rs:16`, `day08/src/main.rs:12`).
- No external crates. The rig considered the regex crate for parsing and declined it as weight without need (`T27`, `common/Cargo.toml:6`).
- The label simulation, chosen over string processing because the core is a simulation of steps (`T27`).

## Alternatives

- A closed form or other structural shortcut: considered, and set aside because the real start is small (`T27`, `PLAN.md:10`).
- Designing for a possible second part with a huge start: considered, and dropped because the task was part 1 and the text has no part 2 (`T27`, `T31`).
- Regex parsing: declined (`T27`).
- A string as the buffer, with reversed slices pushed on: considered, and replaced by the character vector (`T27`).
- A category of string processing: considered (`T27`).
- A cross-check in Python: tried, Python was absent, and Perl was used (`T88`, `T90`, `T94`, `T96`).

## Departures

- Three red-green batches, not ten single cycles (`T42`, `T61`, `T74`, `PLAN.md:80`). Reported.
- No formatter run (`T110`, `PLAN.md:80`). Reported.
- No early return for a zero length (`common/src/word_pass.rs:33`). Not reported, and no change in behaviour.
- A fourth case in test 9 (`common/src/input.rs:140`). Not reported.
- The parser first rejected a zero length and was changed before the next test run to match the plan's edge case (`T65`, `T67`). The final code agrees with the plan (`PLAN.md:48`).
- The harness's patch command worked only when it was the whole command. One patch joined to a test run failed, the tests ran against the old stubs, and the rig repeated the patch alone (`T45`, `T46`, `T51`, `T52`, `T53`). This cost one round and changed no design.

## Tests and self-test

- Red, batch 1: six failures on not-implemented stubs (`T42`, `T46`). Green: six passed (`T56`).
- Red, batch 2: three parse failures (`T61`). Green: nine passed (`T69`, `T70`).
- Red, batch 3: the solve test (`T74`). Green: ten passed with no warnings (`T79`, `T80`).
- Final suite: 10 passed, 0 failed, 0.041 s warm (`T101`, `T119`, `PLAN.md:75`).
- Release run: stdout is the 16 letters [answer] and a newline, checked byte by byte; 0.020 s through cargo with a cached build and 0.001 s for the bare binary (`T85`, `T91`, `T101`, `PLAN.md:76`, `PLAN.md:77`).
- Cross-check: a separate Perl program reported 58 steps, a final length of 1719 and the same answer (`T97`, `PLAN.md:78`).
- The [run record](../../../records/day-08-part-1-i170-rig-f-r1.jsonl) gives 256 lines of code, 1,442,939 tokens in total of which 34,735 were output, 285.8 s of wall time, 40 tool calls, 10 test runs, no failed build, the answer [answer] and the verdict consensus. The model was glm-5.4 on the codex harness.

## Limits

- The harness warned at the start that it had no metadata for the model and was using fallback settings (`T1`). The evidence does not show what effect that had.
- The transcript records file changes by file name only (`T33`, `T40`, `T52`), so the plan's first text and the stubs cannot be inspected.
- The Perl program is not in the crate, and the transcript shows only its opening (`T96`), so the cross-check cannot be rerun.
- The rejections of a zero start and of an empty seed, and the tolerance of blank lines and carriage returns, are untested (`common/src/input.rs:68`, `common/src/input.rs:64`, `common/src/input.rs:38`).
- The input file is not in the crate, so the answer cannot be rerun from the evidence.
- The rig ran once. The catalog version is not in the evidence and is marked unrecorded.
