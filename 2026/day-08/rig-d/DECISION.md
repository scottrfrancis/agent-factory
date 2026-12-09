---
principle: append-only string growth simulation
category: simulation
catalog_version: unrecorded
---

# Day 8, Part 1: decision record for rig-d

## Plan check

The plan has five design sections, a table of seven tests and a self-test (`PLAN.md:8`, `PLAN.md:25`, `PLAN.md:48`, `PLAN.md:57`, `PLAN.md:76`, `PLAN.md:95`, `PLAN.md:115`). A section is marked departed when the code behaves differently from what the section states, and followed otherwise.

### Sections

- **Approach**: followed. The plan simulates steps until the string contains the password and slices with a fixed index range (`PLAN.md:15`, `PLAN.md:16`). The code loops on length and slices (`common/src/lib.rs:37`, `common/src/lib.rs:52`). Parsing and generation are separate functions, as planned (`PLAN.md:21`, `common/src/lib.rs:15`, `common/src/lib.rs:34`).
- **Input**: followed. One regular expression with three capture groups reads the three labelled lines (`PLAN.md:27`, `common/src/lib.rs:17`). The seed group takes lowercase letters and the numbers take digits (`PLAN.md:45`, `common/src/lib.rs:17`). A malformed input panics (`PLAN.md:46`, `common/src/lib.rs:22`).
- **Data structures**: followed. The working string is a vector of characters (`PLAN.md:51`, `common/src/lib.rs:35`). The block is built in reverse before it is appended (`PLAN.md:53`, `common/src/lib.rs:41`, `common/src/lib.rs:42`). The result is a string (`PLAN.md:55`, `common/src/lib.rs:52`).
- **Algorithm**: followed. The two planned functions exist with the planned signatures (`PLAN.md:59`, `PLAN.md:60`, `common/src/lib.rs:34`, `common/src/lib.rs:49`). The window check is a debug assertion (`PLAN.md:66`, `common/src/lib.rs:40`). The planned cost is 58 steps and time and space linear in the needed length (`PLAN.md:72`, `PLAN.md:73`). A separate Perl run counted 58 steps and a final length of 1719 (`T75`), and the release run took 0.001 s (`PLAN.md:127`).
- **Edge cases**: followed. Generation stops at start plus length minus one and overshoot is ignored (`PLAN.md:79`, `PLAN.md:81`, `common/src/lib.rs:50`). A seed that is long enough is returned untouched (`PLAN.md:83`, `common/src/lib.rs:82`). Only the appended copy is reversed (`PLAN.md:85`, `common/src/lib.rs:41`). The block is read before the append (`PLAN.md:87`, `common/src/lib.rs:41`). The window's existence is asserted (`PLAN.md:89`, `common/src/lib.rs:40`). The buffer indexes by character (`PLAN.md:93`, `common/src/lib.rs:35`).

### Planned tests

- Test 1, example_password (`PLAN.md:103`): found (`common/src/lib.rs:63`). Passed (`T65`).
- Test 2, example_final_string (`PLAN.md:104`): found (`common/src/lib.rs:68`). Passed (`T65`).
- Test 3, per_step_diagram (`PLAN.md:105`): found (`common/src/lib.rs:74`). Passed (`T65`).
- Test 4, seed_long_enough_is_untouched (`PLAN.md:106`): found (`common/src/lib.rs:81`). Passed (`T65`).
- Test 5, parses_puzzle_input (`PLAN.md:107`): found (`common/src/lib.rs:86`). Failed once on the first regular expression, then passed (`T54`, `T65`).
- Test 6, parses_example_input (`PLAN.md:108`): found (`common/src/lib.rs:95`). Failed once on the first regular expression, then passed (`T54`, `T65`).
- Test 7, password_via_parsed_params (`PLAN.md:109`): found (`common/src/lib.rs:101`). Failed once on the first regular expression, then passed (`T54`, `T65`).

### Added tests

- None in the final suite. A temporary test file was written to debug the regular expression and then deleted (`T57`, `T64`).

### Departures

- Reported: the parse pattern was first a multi-line raw string with a backslash before the line break. A raw string keeps the backslash, so the pattern matched nothing and three tests stayed red until it became a single line (`PLAN.md:136`, `T54`, `T59`, `T61`, `common/src/lib.rs:17`). The check finds the same.
- Reported: the manifests use edition 2024 and resolver 3, and the only dependency is the vendored regex crate (`PLAN.md:140`, `Cargo.toml:2`, `common/Cargo.toml:4`, `common/Cargo.toml:7`). The check finds the same.
- Reported: password turns the string returned by extend back into a vector of characters before slicing (`PLAN.md:142`, `common/src/lib.rs:51`). The check finds the same, and the rig had noticed it while writing the code (`T52`).
- Unreported: the first test run did not compile, because the binary crate had no source file yet. The rig added a stub and ran again to get the red result (`T44`, `T45`, `T46`, `T47`). The self-test's account of the red phase does not mention the failed build (`PLAN.md:117`).
- Unreported: the temporary debugging test (`T57`, `T64`). The self-test does not mention it (`PLAN.md:136`).

### Gaps

- The plan does not cover a start of zero or a length of zero. The code subtracts without a check (`common/src/lib.rs:50`, `common/src/lib.rs:52`).
- The plan says the seed group takes lowercase letters (`PLAN.md:45`) and also says the character buffer would handle a non-ASCII seed (`PLAN.md:93`). It does not reconcile the two. In the code the pattern is not anchored after the seed group, so a seed that continues with other characters would be cut at the first one and the rest skipped by the wildcard (`common/src/lib.rs:17`). No test covers this.
- The plan does not say where the input file sits when the binary runs. The builder copied it to both the workspace root and the binary's directory (`T41`, `PLAN.md:125`).
- The plan gives extend a string return type and has password slice by character (`PLAN.md:59`, `PLAN.md:69`), and does not say how the two meet. The builder re-collected the characters (`common/src/lib.rs:51`).
- The plan does not say what the binary does when the input file is missing. The builder chose to panic (`day08/src/main.rs:6`).

## Design problem

Rig-d framed the generator as a purely local, append-only rewrite (`PLAN.md:10`). Two consequences carry the design: letters keep their indices for ever, and the block being copied never overlaps the region being written (`PLAN.md:13`, `PLAN.md:14`). So the password's coordinates are stable while the string grows, and the rig can simulate until the string contains the password and then slice (`PLAN.md:15`, `PLAN.md:16`).

The forces it named:

- Size. The needed length is 1673 + 16 - 1 = 1688. From an 8-letter seed that is 58 steps, since 57 steps reach 1661 and 58 reach 1719 (`T26`, `T30`, `PLAN.md:72`).
- Off-by-one. The start is 1-based, and the example's needed length of 67 is passed at step 11 with length 71 (`T26`, `PLAN.md:78`, `PLAN.md:80`).
- Read before write. The block must be read from the string as it stands at the start of the step (`PLAN.md:11`, `PLAN.md:87`).
- Window availability. Step N needs 2N - 1 letters. The rig checked that an 8-letter seed always has them and that a 1-letter seed would not (`T7`, `PLAN.md:89`, `PLAN.md:90`).
- Testability. The example has a different seed, start and length from the real input, so the functions take those as parameters (`PLAN.md:21`, `PLAN.md:22`, `T26`).

The options it saw: a flat buffer simulated step by step, against folding, cycle detection or a closed form. It judged none of the three needed at 58 steps and about 1.7 thousand characters, and called the flat buffer the simplest correct design (`PLAN.md:17`, `PLAN.md:18`, `PLAN.md:19`).

## Cues

- The step rule, checked by hand against the first four steps of the example before reading the input (`T7`).
- The instruction to extend until the string is long enough became the stop length (`T7`, `PLAN.md:62`).
- The example's diagram gave the full string after step 11 and the strings after the first three steps, which became tests 2 and 3 (`PLAN.md:104`, `PLAN.md:105`).
- The example's different parameters became the reason for parameter-taking functions (`PLAN.md:98`, `PLAN.md:99`).
- The three labelled lines became one regular expression (`PLAN.md:27`).
- The real parameters set the size and ruled out anything cleverer (`T26`, `T31`).

## Design decisions

- Characters, not bytes. The rig first leaned to bytes because the input is ASCII, then chose a vector of characters because it removes the assumption at negligible cost (`T26`, `PLAN.md:51`, `PLAN.md:92`).
- The reversed block is materialised before the append, so the append cannot disturb the source (`PLAN.md:53`, `PLAN.md:54`, `common/src/lib.rs:41`).
- Extension takes a needed length. The diagram's early rows are tested by asking for lengths 6, 7 and 9, which stop after 1, 2 and 3 steps (`PLAN.md:105`, `common/src/lib.rs:75`).
- Parsing uses the vendored regex crate, and panics on malformed input (`T26`, `PLAN.md:46`, `common/src/lib.rs:3`).
- The window precondition is a debug assertion, which costs nothing in the release run (`PLAN.md:74`, `common/src/lib.rs:40`).
- The label simulation, chosen as the name for a direct simulation of an append-only growth process (`T26`).
- The input file is placed in two directories so that the run works from either (`T26`, `T78`).

## Alternatives

- Folding, cycle detection or a closed form: named and set aside on size (`PLAN.md:17`).
- A byte vector with an ASCII assumption written into the edge cases: considered and dropped for characters (`T26`).
- A multi-line pattern in extended mode: written first, failed, and replaced by a single line (`T55`, `T59`, `T61`).
- Changing extend's signature to avoid the second collection in password: declined as needless at this size (`PLAN.md:143`).
- A cross-check in Python: tried, Python was absent, and Perl was used (`T71`, `T72`, `T73`, `T74`).

## Departures

- The regular expression went through one failed form (`T54`, `T59`). Reported (`PLAN.md:136`).
- Edition 2024 and resolver 3 (`Cargo.toml:2`, `common/Cargo.toml:4`). Reported (`PLAN.md:140`).
- The extra collection in password (`common/src/lib.rs:51`). Reported (`PLAN.md:142`).
- A failed build before the red run (`T44`). Not reported.
- A temporary test file, added and removed (`T57`, `T64`). Not reported.
- The harness had no file-writing tool, so the plan was written with a shell heredoc (`T32`, `T33`, `T36`). This changed the tooling, not the plan. The plan was written before any code (`T36`, `T40`).

## Tests and self-test

- Red: seven tests, all failing on not-implemented stubs (`T47`, `PLAN.md:119`).
- Partial green: the four generation tests passed and the three parse tests failed (`T54`).
- Green: 7 passed, 0 failed, in 0.114 s for the whole command (`T65`, `T81`, `PLAN.md:122`).
- Release run: one line, [answer], 17 bytes with the newline, empty stderr, from both directories (`T68`, `T78`, `T93`, `PLAN.md:124`).
- Cross-check: a Perl one-liner that shares no code with the build gave 58 steps, length 1719 and the same password, and reproduced the example's password from a string of length 71 (`T75`, `PLAN.md:129`).
- Before the plan, an awk one-liner printed a wrong needed length of 1672 because it read the wrong field. The rig saw the fault and did the sum by hand (`T29`, `T30`).
- The [run record](../../../records/day-08-part-1-i170-rig-d-r1.jsonl) gives 98 lines of code, 297.6 s of wall time, 28 tool calls, 8 test runs, 1 failed build, the answer [answer] and the verdict consensus. Its token total is recorded as 0, beside 21,413 input, 342,130 cached and 14,962 output tokens. The model is named coder, on the claude-code harness.

## Limits

- The run record names the model coder, and nothing in the evidence shows what stands behind the name.
- The record's token total of 0 cannot be compared with other rigs' totals.
- The Perl script is not in the crate, so the cross-check cannot be rerun (`T74`).
- The input file is not in the crate, so the answer cannot be rerun from the evidence.
- The behaviour for a zero start, a zero length, and a seed with characters outside lowercase letters is untested (`common/src/lib.rs:50`, `common/src/lib.rs:17`).
- The transcript shows only the opening of the command that wrote the plan (`T36`), so the plan's first text cannot be compared line by line with the final file. It had 113 lines when written (`T37`), and the self-test begins at line 115 (`PLAN.md:115`).
- The rig ran once. The catalog version is not in the evidence and is marked unrecorded.
