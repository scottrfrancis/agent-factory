---
principle: fixpoint constraint propagation over a dependency graph
category: graph search
principle_part2: solving a linear system by Gaussian elimination over a prime field
category_part2: constraint solving
catalog_version: unrecorded
---

## Plan check

This record covers Part 2. The plan checked is the `Part 2` section of the final `PLAN.md` (`PLAN.md:66`) with its test list (`PLAN.md:100`) and its self-test (`PLAN.md:128`). The Part 2 section is one block of prose and bullets, so each of the five section names below is matched to the lines of that block which speak to it. Part 1's sections stand unchanged above it (`PLAN.md:8`, `PLAN.md:20`, `PLAN.md:29`, `PLAN.md:33`, `PLAN.md:43`), and Part 1's code is still in the library (`common/src/lib.rs:43`).

The Part 2 section was written twice. The first text described propagation in both directions (`T23`, `T25`, `T87`); the rig built it, saw it fail on the real input (`T39`), and replaced the section with the linear-system design (`T67`). Only the second text is in the file.

### Sections

- `Approach`: followed. Every instruction is one linear equation, the same for x and for y, and the whole system is solved at once (`PLAN.md:69`, `PLAN.md:77`); `solve_mod` builds one row per instruction and eliminates over all of them (`common/src/lib.rs:108`, `common/src/lib.rs:115`).
- `Input`: followed. The plan changes nothing in parsing and says Part 1 is unchanged (`PLAN.md:98`); `linear_solve` calls the Part 1 `parse` (`common/src/lib.rs:177`, `common/src/lib.rs:33`).
- `Data structures`: followed. One column per name, defined or only referenced, one row per instruction, and two extra columns for the x and y right-hand sides (`PLAN.md:81`, `PLAN.md:85`); the name-to-column map is at `common/src/lib.rs:109`, the rows at `common/src/lib.rs:114` and the matrix of width names plus two at `common/src/lib.rs:125`.
- `Algorithm`: followed. Gauss-Jordan elimination modulo the prime 2^61 - 1 in 128-bit integers (`PLAN.md:84`); the column loop is at `common/src/lib.rs:140`, the pivot is scaled to one by a modular inverse at `common/src/lib.rs:145`, and the pivot column is cleared from every other row at `common/src/lib.rs:150`. The solve is repeated with the prime 2^31 - 1 and accepted only if both give the same integer below 2^29 in magnitude (`PLAN.md:92`, `common/src/lib.rs:178`, `common/src/lib.rs:181`). Cost: the plan gives rank times rows times columns, about 6 x 10^8 cheap operations, well under a second (`PLAN.md:86`); the built binary ran both eliminations in about 45 ms (`PLAN.md:131`, `T83`).
- `Edge cases`: followed. A zero row with a non-zero right-hand side is an error (`PLAN.md:88`, `common/src/lib.rs:163`). A name is determined only if its column is a pivot and its pivot row holds no other variable (`PLAN.md:90`, `common/src/lib.rs:167`). A residue above half the prime is read as negative (`PLAN.md:92`, `common/src/lib.rs:170`). A value that is not an integer fails the two-prime test (`PLAN.md:94`, `common/src/lib.rs:182`).

### Planned tests

- Test 1 (Part 1), the worked example: found, passed (`PLAN.md:53`, `common/src/lib.rs:207`, `T83`).
- Test 2 (Part 1), three intermediate points: found, passed (`PLAN.md:55`, `common/src/lib.rs:212`, `T83`).
- Test 3 (Part 1), a signed zero offset: found, passed (`PLAN.md:57`, `common/src/lib.rs:219`, `T83`).
- Test 4 (Part 1), a cycle under the target: found, passed (`PLAN.md:58`, `common/src/lib.rs:227`, `T83`).
- Test 5 (Part 1), a duplicate whose first definition cannot resolve: found, passed (`PLAN.md:60`, `common/src/lib.rs:233`, `T83`).
- Test 6 (Part 1), conflicting duplicates: found, passed (`PLAN.md:63`, `common/src/lib.rs:239`, `T83`).
- Test 7, an offset solved backward for its source: found, passed (`PLAN.md:101`, `common/src/lib.rs:245`, `T83`).
- Test 8, a midpoint solved backward through a shared endpoint: found, passed (`PLAN.md:103`, `common/src/lib.rs:251`, `T83`).
- Test 9, a backward conflict gives an error: found, passed (`PLAN.md:105`, `common/src/lib.rs:257`, `T83`).
- Test 10, Part 1's example still answers and has no target for Part 2: found, passed (`PLAN.md:107`, `common/src/lib.rs:263`, `T83`).
- Test 11, two equations that only solve together: found, passed (`PLAN.md:109`, `common/src/lib.rs:269`, `T83`).
- Test 12, an underdetermined target gives an error: found, passed (`PLAN.md:111`, `common/src/lib.rs:275`, `T83`).
- Test 13, the linear solver gives Part 1's example answer for the shovel: found, passed (`PLAN.md:112`, `common/src/lib.rs:280`, `T83`).

### Added tests

- None. The thirteen tests in the library are the thirteen the plan lists (`common/src/lib.rs:206`, `common/src/lib.rs:280`, `PLAN.md:129`). Four throwaway diagnostic programs were written under an examples directory and deleted before the final run (`T45`, `T49`, `T57`, `T61`, `T80`).

### Departures

- Reported: the first Part 2 design was propagation in both directions. On the real input it reached 297 names and not the target, and gave a half-integer midpoint through a backward step. A diagnostic elimination modulo a prime found the system consistent with rank 811 over 915 unknowns and 615 names determined. The section was rewritten, the two-way propagation code removed, and tests 11 to 13 added (`PLAN.md:134`, `T39`, `T46`, `T62`, `T67`).
- Unreported: the self-test says tests 11 to 13 went red and then green (`PLAN.md:143`), but test 12 was never red. The run against the stub shows four failures, tests 7, 8, 11 and 13; the underdetermined case passed because the stub returned an error (`T76`).
- Unreported: tests 9 and 10 were never red either. They passed against the first stub, which the rig noted in the session and not in the plan (`T32`, `T33`).
- Unreported: code came before the plan. Two probe programs ran on the input before the Part 2 section was written (`T7`, `T10`), and the final section was written after a diagnostic had already printed the answer (`T62`, `T67`). The run record marks the plan as not written first ([run record](../../../records/day-07-part-2-i140-rig-a-r1.jsonl)).

### Gaps

- The order of columns and the choice of pivot. The plan names Gauss-Jordan and nothing more (`PLAN.md:84`); the builder numbered names in order of first mention and took the first row with a non-zero entry (`common/src/lib.rs:110`, `common/src/lib.rs:141`).
- How to invert modulo the prime. The builder used a power with exponent p - 2 (`common/src/lib.rs:93`, `common/src/lib.rs:145`).
- Dense or sparse storage. The cost in the plan is that of a dense pass (`PLAN.md:86`) but the layout is not stated; the builder used one dense vector per row (`common/src/lib.rs:126`).
- A target that no line mentions. The plan covers a target that is not determined (`PLAN.md:91`); the builder added a separate error for a name that never appears (`common/src/lib.rs:123`).
- The error type and what the binary does on an error. As in Part 1, the plan is silent; errors are strings, printed to stderr with exit code 1 (`common/src/lib.rs:164`, `day07/src/main.rs:6`).

## Design problem

Part 2 asks for the coordinates of a second named point, `X`. The rig framed the problem in three steps, each forced by the input.

First, forward evaluation cannot reach the target. Its one definition is a midpoint of two names, and one of the two has no definition of its own (`PLAN.md:67`, `T8`). Part 1's propagation resolves 233 names and the target is not among them (`PLAN.md:69`, `T8`).

Second, that undefined name appears in one other line, a second definition of a name that is already defined as a midpoint with the same first endpoint (`T14`). The rig read this as a constraint that can be solved backward, and planned propagation in both directions: from any known point of an instruction, recover the unknown one (`T16`). Built and run, it added 64 names, stopped at 297, left the target unknown and produced a half-integer point on the way (`T46`, `T48`, `PLAN.md:75`).

Third, the rig stopped and looked for other readings before changing the design. It plotted the resolved points twice to see whether they draw a letter, and found no shape (`T11`, `T50`, `T52`). It counted names: 609 defined, 722 referenced (`T54`). It looked for points that are the midpoint of two different pairs and found nine, none named (`T58`). Only then did it test whether the whole set of equations fixes the target, and it does (`T60`, `T62`).

The forces it named are these: every instruction is linear in the unknown coordinates, with the same coefficients for x and y (`PLAN.md:70`); solving one unknown at a time is not enough, because the target is fixed only by combining several equations (`PLAN.md:77`); the system has 811 rows and 915 unknowns, so it is not square and most names stay free (`PLAN.md:81`, `PLAN.md:139`); exact fractions grow during elimination (`PLAN.md:85`); and a modular answer must be shown to be a true integer (`PLAN.md:93`).

The options it saw: forward propagation with the new target (fails, `T8`); two-way propagation (built, fails, `T39`); a geometric reading (ruled out, `PLAN.md:137`); and elimination of the full system (kept, `PLAN.md:78`).

## Cues

- The text of Part 2 names a location to find, and the input has one line that defines it (`T8`, `PLAN.md:67`).
- One operand of that line is never defined (`PLAN.md:68`). This is the cue that Part 1's method cannot be reused.
- The undefined operand appears in a second definition of an already defined midpoint (`T14`). This is the cue that repeated definitions now carry information.
- The half-integer midpoint that two-way propagation produced (`T39`, `T46`). The rig took it as a sign that the input was not built for that method (`T48`).
- The diagnostic's output: 915 variables, 811 equations, rank 811, no inconsistent row, 615 names determined, and the Part 1 answer reproduced for the shovel (`T62`).

## Design decisions

- Solve the whole system, not the part near the target. Every name gets a column and every instruction a row (`PLAN.md:81`, `common/src/lib.rs:115`).
- Carry x and y together. The two right-hand sides are two extra columns of one matrix, so one elimination serves both (`PLAN.md:85`, `common/src/lib.rs:133`).
- Work modulo a prime. The stated reason is that there is no growth of fractions (`PLAN.md:85`). Entries stay below the prime and products fit in 128 bits (`common/src/lib.rs:147`).
- Confirm with a second prime. A fraction that is not an integer would give unrelated large residues under the two primes, so equal small results show an integer (`PLAN.md:93`, `common/src/lib.rs:181`).
- Decide "determined" from the reduced matrix: the target's column is a pivot and its row has no other variable left (`PLAN.md:90`, `common/src/lib.rs:167`).
- Treat a contradiction anywhere as an error (`PLAN.md:88`, `common/src/lib.rs:163`).
- Keep Part 1's functions and tests, and point the binary at the new function (`PLAN.md:98`, `day07/src/main.rs:3`).

## Alternatives

- Two-way propagation. It was the first Part 2 plan and the first build (`T16`, `T34`). It passed its four tests (`T37`) and failed on the input with an odd midpoint (`T39`). The rig set it aside after the diagnostic showed 297 names reached and the target not among them (`T46`, `PLAN.md:75`).
- A picture in the points. The rig plotted the 233 resolved points at two resolutions and found no letter shape (`T11`, `T50`, `T52`), and checked crossing midpoint pairs (`T56`, `T58`). The self-test records that both were ruled out (`PLAN.md:137`).
- Exact rational arithmetic. The plan mentions fraction growth as the reason for a prime field (`PLAN.md:85`). The evidence shows no trial of rationals.

## Departures

The final code follows the final Part 2 section in all five aspects (see `Plan check`). The departures are in the order of work. The section was rewritten after a build had failed and after a diagnostic had found the answer (`T67`, `PLAN.md:134`), which the self-test reports. Three of the seven Part 2 tests were never seen failing (`T32`, `T76`), which it does not report; it claims red-then-green for one of them (`PLAN.md:143`).

## Tests and self-test

- `cargo test`: 13 passed, 0 failed (`T83`, `PLAN.md:129`).
- First red run, for the two-way design: 2 of 4 new tests failed against a stub (`T32`). Second red run, for the linear design: 4 failed, 9 passed (`T76`).
- One build failed on a borrow error in the column map and was fixed with a lifetime (`T81`, `T82`).
- Release run on the real input: prints `[answer]` and a newline, nothing else, checked byte by byte; the binary alone took 0.044 s (`T83`, `PLAN.md:130`).
- Cross-check inside the design: the linear solver gives Part 1's answer for the shovel, in the diagnostic on the real input (`T62`, `PLAN.md:140`) and in test 13 on the example (`common/src/lib.rs:281`).
- Run record: 267 lines of code, 476,399 tokens (20,322 output), 193.2 s wall time, 7 test runs, no failed build counted, verdict consensus, answer [answer], model claude-opus-5-5 on the claude-code harness ([run record](../../../records/day-07-part-2-i140-rig-a-r1.jsonl)).

## Limits

- The harness withheld the reasoning at `T3`, `T6`, `T9`, `T12`, `T15`, `T21`, `T40`, `T44`, `T47`, `T51`, `T55`, `T59`, `T63`, `T69`, `T84` and `T90`. Why the rig chose a prime field over exact fractions is known only from one clause of the plan (`PLAN.md:85`).
- The first Part 2 section is not in the evidence. The edits at `T23` and `T25` show no content; only its front-matter line survives (`T87`).
- The diagnostic programs were deleted (`T80`), so the counts of 297, 615 and rank 811 rest on `T46` and `T62`.
- input.txt is not in the crate, so no count and no answer can be rerun.
- No test runs the binary or the real input; the answer rests on the hand run at `T83`.
- The catalog version is not in the evidence.
