---
principle: dependency-graph resolution by fixed-point relaxation
category: graph search
principle_part2: Gaussian elimination on the exact rational equation system
category_part2: constraint solving
catalog_version: unrecorded
---

## Plan check

This record covers Part 2. The plan checked is the part of `PLAN.md` that begins at `PLAN.md:139`: the section on what changes (`PLAN.md:141`), the Part 2 tests (`PLAN.md:210`), the Part 2 self-test (`PLAN.md:304`) and its departures (`PLAN.md:352`). Part 1's five sections stand above it (`PLAN.md:10`, `PLAN.md:36`, `PLAN.md:62`, `PLAN.md:73`, `PLAN.md:89`).

Two facts frame the check. The Part 2 section was first written before the code (`T79`) and then rewritten after the build to match what had been built: the third step of the algorithm, the interface listing, the test list and the self-test (`T252`, `T253`). And the session was stopped by the wall clock while the rig was reading its own library for a last review (`T271`, `T272`); the run record holds no answer ([run record](../../../records/day-07-part-2-i140-rig-c-r1.jsonl)).

### Sections

- `Approach`: followed. Part 1's relaxation is replaced, for the answer, by an exact solution of the linear system (`PLAN.md:152`); `solve_system` does it (`crates/common/src/lib.rs:470`) and the binary calls it (`crates/sol/src/main.rs:12`).
- `Input`: followed. The Part 2 section changes nothing in parsing; Part 1's `Input` section still describes it (`PLAN.md:36`) and the same parser feeds both solvers (`crates/common/src/lib.rs:201`, `crates/common/src/lib.rs:553`).
- `Data structures`: followed. A row is a sorted list of name and coefficient with a point as right-hand side and the list of instructions it was built from (`PLAN.md:167`, `PLAN.md:192`, `crates/common/src/lib.rs:350`). Coefficients are reduced fractions on 128-bit integers (`PLAN.md:162`, `crates/common/src/lib.rs:18`). The result holds one optional point per name, the contradictions and a derivation per value (`PLAN.md:194`, `crates/common/src/lib.rs:428`).
- `Algorithm`: followed, as the plan now reads. Each row is reduced on its highest-numbered variable until that variable has no pivot row, then normalised and stored (`PLAN.md:168`, `crates/common/src/lib.rs:482`, `crates/common/src/lib.rs:491`, `crates/common/src/lib.rs:503`). An ascending sweep then clears each pivot variable from every higher row (`PLAN.md:176`, `crates/common/src/lib.rs:514`). A pivot row with a single coefficient gives a value; every other name is left without one (`PLAN.md:179`, `crates/common/src/lib.rs:536`). Cost: the Part 2 section gives no estimate at the input's size. The departures note speaks of a few hundred thousand merges of short sorted vectors, all inside 23 ms (`PLAN.md:356`), and the binary was timed at about 23 ms a run (`PLAN.md:322`, `T240`).
- `Edge cases`: followed. The Part 2 text has no list under that name; it states three cases in the algorithm. A row that reduces to zero equals non-zero is recorded and dropped (`PLAN.md:171`, `crates/common/src/lib.rs:483`). A name that is not forced has no value (`PLAN.md:181`, `crates/common/src/lib.rs:536`). Asking for the string of such a name panics (`PLAN.md:186`, `crates/common/src/lib.rs:562`).

### Planned tests

- Test 1 (Part 1), `puzzle_example`: found, passed (`PLAN.md:113`, `crates/sol/tests/day07.rs:7`, `T245`).
- Test 2 (Part 1), `absolute_shovel`: found, passed (`PLAN.md:125`, `crates/sol/tests/day07.rs:22`, `T245`).
- Test 3 (Part 1), `offset_after_use`: found, passed (`PLAN.md:126`, `crates/sol/tests/day07.rs:31`, `T245`).
- Test 4 (Part 1), `between_is_exact_half`: found, passed, after failing once on the new decimal printing (`PLAN.md:128`, `crates/sol/tests/day07.rs:40`, `T113`, `T245`).
- Test 5 (Part 1), `unanchored_distractors_ignored`: found, passed (`PLAN.md:130`, `crates/sol/tests/day07.rs:53`, `T245`).
- Test 6 (Part 1), `usable_rule_may_come_second`: found, passed (`PLAN.md:133`, `crates/sol/tests/day07.rs:64`, `T245`).
- Test 7 (Part 1), `consistent_duplicates`: found, passed (`PLAN.md:136`, `crates/sol/tests/day07.rs:74`, `T245`).
- Part 2 test 1, `p2_alias_shared_partner`: found, passed (`PLAN.md:214`, `crates/sol/tests/day07.rs:94`, `T245`).
- Part 2 test 2, `p2_backwards_from_two_definitions`: found, passed (`PLAN.md:224`, `crates/sol/tests/day07.rs:107`, `T245`).
- Part 2 test 3, `p2_duplicate_body_alias`: found, passed (`PLAN.md:232`, `crates/sol/tests/day07.rs:118`, `T245`).
- Part 2 test 4, `p2_undetermined_is_none`: found as two tests, one for the missing value and one for the panic; both passed (`PLAN.md:241`, `crates/sol/tests/day07.rs:130`, `crates/sol/tests/day07.rs:139`, `T245`).
- Part 2 test 5, `p2_contradiction_dropped`: found, passed (`PLAN.md:243`, `crates/sol/tests/day07.rs:144`, `T245`).
- Part 2 test 6, `p2_linear_agrees_with_relaxation`: found, passed (`PLAN.md:245`, `crates/sol/tests/day07.rs:158`, `T245`).
- Part 2 test 7, `p2_answer_is_order_independent`: found, passed on its first run (`PLAN.md:247`, `crates/sol/tests/day07.rs:173`, `T137`).
- The cross-check file, a second solver over two prime fields run on the real input: found as three tests, all passed (`PLAN.md:252`, `crates/sol/tests/crosscheck.rs:133`, `crates/sol/tests/crosscheck.rs:171`, `crates/sol/tests/crosscheck.rs:198`, `T245`).

### Added tests

- None beyond the plan as it now reads. That is so because the test list was rewritten after the build to name the tests that exist (`T252`). Against the first text of the plan, `p2_answer_is_order_independent` and the whole cross-check file were additions, written after the solver was green (`T135`, `T173`).

### Departures

- Reported: the third step once carried free unknowns as symbols in the target's expression; the build does a full ascending sweep (`PLAN.md:354`, `crates/common/src/lib.rs:514`).
- Reported: the fraction type left the dyadic rationals, because elimination divides by pivot coefficients that are not powers of two (`PLAN.md:359`, `crates/common/src/lib.rs:69`).
- Reported: the result grew a derivation field, used only to count the 617 instructions behind the target (`PLAN.md:363`, `crates/common/src/lib.rs:433`).
- Reported: the binary no longer reports Part 1's answer, and its only possible stderr line is the contradiction warning (`PLAN.md:365`, `crates/sol/src/main.rs:13`).
- Reported: three vendored crates are still unused (`PLAN.md:368`).
- Reported: one test was added after the build as verification and never went red (`PLAN.md:315`, `T137`).
- Unreported: the plan's own text was changed to agree with the build. The first departure above describes wording that is no longer in the file; the file now states the sweep (`PLAN.md:176`, `T253`). The test list and the cross-check paragraph were rewritten in the same edit (`T252`).
- Unreported: the cross-check file was written after the answer was known and never went red (`T128`, `T173`). The self-test presents it as an independent implementation and does not say when it was written (`PLAN.md:335`).
- Unreported: the plan says the binary prints through `named_str` (`PLAN.md:186`); the binary calls `solve_system` itself and reads the value (`crates/sol/src/main.rs:12`, `crates/sol/src/main.rs:24`).
- Unreported: a scratch test file was written to print the solver's state on the real input and later removed (`T150`, `T195`).
- Unreported: the run did not end; it was stopped by the wall clock after the self-test was written (`T254`, `T272`).

### Gaps

- Cost at the input's size. The section has no estimate; the builder measured after the fact (`PLAN.md:322`).
- Overflow of the 128-bit fractions. The plan says nothing is rounded (`PLAN.md:162`); the builder left the arithmetic unchecked apart from debug assertions (`crates/common/src/lib.rs:41`, `crates/common/src/lib.rs:70`).
- A target that is forced but not whole. The plan gives no rule; the builder prints a decimal, as a test expects (`crates/common/src/lib.rs:83`, `crates/sol/tests/day07.rs:114`).
- What the binary does when a contradiction is dropped. The plan says recorded and dropped (`PLAN.md:171`); the builder chose a warning on stderr and still prints the answer (`crates/sol/src/main.rs:15`, `T193`).
- Which variable is "highest". The plan pivots on the highest-numbered variable (`PLAN.md:168`) and leaves the numbering to the order in which the parser first meets names (`crates/common/src/lib.rs:247`).

## Design problem

The rig began from the observation that the target is a location like any other, defined once as a midpoint, and that neither endpoint can be reached from an anchor, so Part 1's relaxation leaves it blank (`PLAN.md:143`, `T34`). It then looked at how the missing endpoint could still be known. One name is defined twice, as the midpoint of the same first endpoint with two different second endpoints; subtracting the two equations makes the second endpoints equal, though the shared endpoint and the midpoint stay unknown (`PLAN.md:145`, `T40`). Two further patterns carry the rest of the chain: two names defined by an identical body are equal, and two names with the same offset from the same place are equal (`PLAN.md:148`).

It measured the neighbourhood. The connected component of the target holds 765 names and 661 rules, with 306 names never defined, 196 defined more than once and 145 duplicate bodies (`T54`); 28 pairs of midpoint definitions share exactly one partner (`T60`); no name has two anchor lines (`T77`).

The forces it named: the information is present but not in forward form (`PLAN.md:144`); the system is under-determined in general, so a name may have no answer and the solver must say so (`PLAN.md:184`); mutually impossible distractors must not make the system determine everything vacuously (`PLAN.md:172`); nothing may be rounded (`PLAN.md:163`); and x and y never mix, so one elimination can carry both (`PLAN.md:160`).

The options it saw: Part 1's relaxation with a new target (fails, `T34`); local inference with equality classes, which it later built in awk as a third implementation and which also fails to reach the target (`PLAN.md:340`, `T170`); and exact elimination of the whole system (`PLAN.md:153`, `T71`). The plan calls the relaxation a greedy special case of the elimination (`PLAN.md:152`).

## Cues

- The target's line and its two unreachable endpoints (`PLAN.md:143`).
- The name defined twice with a shared endpoint (`PLAN.md:145`). Part 2 test 1 is built on it (`PLAN.md:214`).
- Duplicate bodies and equal offsets from one place (`PLAN.md:149`). Part 2 test 3 is built on the first (`PLAN.md:232`).
- The size of the component, 661 of 811 rules (`T54`). It told the rig the problem is one large entangled system, not a short chain (`T71`).
- The solver's own account of the answer: the target's value is built from 617 of the 811 instructions, so it cannot be checked by hand (`PLAN.md:347`, `T158`).

## Design decisions

- Replace relaxation by exact elimination for the answer path and keep relaxation for Part 1's functions (`PLAN.md:152`, `PLAN.md:207`).
- Generalise the fraction type from powers of two to any reduced fraction on 128-bit integers (`PLAN.md:162`, `crates/common/src/lib.rs:40`).
- Pivot each row on its highest-numbered variable, so a pivot row mentions only lower variables and reduction must end (`PLAN.md:168`, `crates/common/src/lib.rs:475`).
- Finish with an ascending sweep, so every pivot row reads as a constant minus free variables and "determined" is a test on the row's length (`PLAN.md:176`, `crates/common/src/lib.rs:536`).
- Record a contradiction and drop it, where other designs would stop. The first instruction to reach a pivot survives, which reproduces Part 1's rule that the first resolvable definition wins (`PLAN.md:173`, `crates/common/src/lib.rs:484`).
- Answer with an optional value: nothing is invented for a name that is not forced (`PLAN.md:182`, `crates/common/src/lib.rs:552`).
- Carry with each row the instructions it was combined from (`PLAN.md:167`, `crates/common/src/lib.rs:405`).
- Verify with a second implementation that differs on purpose: dense, modulo two primes, leftmost pivot (`PLAN.md:253`, `crates/sol/tests/crosscheck.rs:16`, `crates/sol/tests/crosscheck.rs:37`).

## Alternatives

- Relaxation with the new target. Run first through an awk copy of Part 1's method; the target has no usable rule (`T32`, `T34`).
- Sound local rules with equality classes: anchors, two-of-three inference forward and backward, and the three alias patterns. Built in awk after the solver; it converges in 11 passes, values 316 equality classes, finds no contradiction and does not reach the target (`PLAN.md:341`, `T211`, `T212`). The rig kept it as evidence that full elimination is needed (`PLAN.md:340`).
- Carrying free unknowns as symbols in the target's expression. This was the first text of step three; the sweep replaced it (`PLAN.md:354`).
- Stopping on a contradiction. Not chosen; the plan's reason is that distractors might contradict each other without touching the target (`PLAN.md:172`). The real input has none (`PLAN.md:324`).

## Departures

The code follows the plan as the plan now reads, because the plan was brought into line with the code after the build (`T253`). The plan's departures section reports the changes of substance (`PLAN.md:352`). It does not report that the test list was rewritten, that the cross-check was written after the answer, or that the binary bypasses the function the plan names (`T252`, `T173`, `crates/sol/src/main.rs:12`). The run was cut off by the wall clock, so the controller recorded no answer, though the binary had printed one (`T236`).

## Tests and self-test

- Red: the first test run did not compile, for want of the new functions (`T84`, `PLAN.md:306`). The next run failed on a debug assertion in the sweep (`T104`); the next on two tests, both from the decimal printer's swapped exponents (`T113`, `T114`, `PLAN.md:311`).
- Green: 14 tests (`T120`), then 15 with the order test (`T146`), then 18 with the cross-check file: 15 passed and 3 passed, 0 failed (`T245`, `PLAN.md:317`).
- Release run on the real input: one line, `[answer]`, exit code 0, stderr empty (`T236`, `PLAN.md:320`). Ten runs took 0.232 s, about 23 ms each (`T239`, `PLAN.md:322`).
- The exact solver forces 615 of 915 names and finds no contradiction (`T155`, `T157`, `PLAN.md:324`).
- Order independence: the input reversed, sorted and shuffled gives the same line (`T193`, `PLAN.md:327`).
- Forced, not guessed: with a line added that anchors the target one unit away, the solver warns of one dropped instruction and prints the same answer (`T193`, `PLAN.md:330`).
- Cross-check: the modular solver finds the same 615 forced locations under each prime and no impossible row (`T231`, `PLAN.md:335`). A first version of that test asserted that every forced coordinate is whole and failed on a half-integer name (`T224`, `T225`).
- Both solvers still give Part 1's answer for the shovel (`T197`, `crates/sol/tests/crosscheck.rs:201`).
- Run record: 930 lines of code, 5,370,091 tokens (85,374 output), 2700.3 s wall time, 19 test runs, 1 failed build, verdict stopped: WallClock, no answer recorded, model coder on the pi harness ([run record](../../../records/day-07-part-2-i140-rig-c-r1.jsonl)).

## Limits

- The transcript carries no times, so the evidence does not show where the 2700 seconds went or how long the finished binary sat before the stop.
- The first text of the Part 2 section is not in the evidence, apart from the few lines shown when the rig reread it (`T251`).
- The awk tools named in the self-test are not in the crate (`PLAN.md:348`); their results rest on `T170` and `T211`.
- input.txt is not in the crate. The cross-check tests read it from the workspace (`crates/sol/tests/crosscheck.rs:128`), so they cannot be rerun from the evidence.
- The workspace was partly reset between the parts: Part 1's tools and the input copy were gone when the session began (`T19`, `PLAN.md:300`). Nothing shows why.
- The run record names the model `coder`; nothing shows what stands behind the name.
- The catalog version is not in the evidence.
