---
principle: dependency-graph evaluation with memoized recursion
category: graph search
principle_part2: exact rational linear-system solving by variable elimination
category_part2: constraint solving
catalog_version: unrecorded
---

## Plan check

This record covers Part 2. The plan checked is the `Part 2` part of `PLAN.md` (`PLAN.md:88`), with its design (`PLAN.md:114`), edge cases (`PLAN.md:152`), tests (`PLAN.md:166`) and self-test (`PLAN.md:211`). Part 1's five sections stand above it (`PLAN.md:10`, `PLAN.md:20`, `PLAN.md:40`, `PLAN.md:47`, `PLAN.md:63`). The principle and category are in a fenced block and not in front matter (`PLAN.md:3`); the values in this record's front matter are read from that block (`PLAN.md:6`, `PLAN.md:7`).

The Part 2 section was written twice. The first text said the algorithm is unchanged and only the target's name differs (`T31`, `T33`); the rig built that, saw it fail on the real input (`T64`), studied the input, and rewrote the section as a linear system (`T92`). Only the second text is in the file.

### Sections

- `Approach`: followed. Every line is an equation over the coordinates of the named locations, and the system is solved exactly (`PLAN.md:97`, `PLAN.md:107`); `solve_system` does it (`common/src/lib.rs:36`).
- `Input`: followed. All lines are parsed into a list that keeps duplicates, through a new function that shares the line parser with Part 1 (`PLAN.md:118`, `common/src/lib.rs:120`); Part 1's map is now built from that list (`common/src/lib.rs:115`).
- `Data structures`: followed. Sparse rows as a hash map from variable index to rational, with two constant columns (`PLAN.md:127`, `common/src/lib.rs:167`); a rational of two 64-bit integers kept normalised (`PLAN.md:131`, `common/src/lib.rs:221`, `common/src/lib.rs:231`); a remembered expression per eliminated variable (`PLAN.md:136`, `common/src/lib.rs:59`).
- `Algorithm`: followed. The connected component of the target is extracted over the graph of names and the equations that mention them (`PLAN.md:121`, `common/src/lib.rs:140`). A row with a coefficient is picked, solved for a pivot variable, and substituted into every other row and every remembered expression (`PLAN.md:133`, `common/src/lib.rs:60`, `common/src/lib.rs:74`, `common/src/lib.rs:83`). A leftover row with a non-zero constant is a contradiction and panics (`PLAN.md:137`, `common/src/lib.rs:97`). The target's expression must hold no variable, else panic (`PLAN.md:139`, `common/src/lib.rs:106`). A whole value prints bare and a fraction as numerator over denominator (`PLAN.md:141`, `common/src/lib.rs:211`). Cost: at most about 661 rows and 600 variables, each substitution touching only rows that mention the pivot, far below a second (`PLAN.md:145`); the release run took about 0.03 s with cargo's overhead (`PLAN.md:228`, `T147`).
- `Edge cases`: followed. Names never defined are ordinary variables (`PLAN.md:154`, `common/src/lib.rs:43`). Duplicate definitions are all kept as equations (`PLAN.md:157`, `common/src/lib.rs:120`). Instructions not connected to the target are excluded by the component search (`PLAN.md:164`, `common/src/lib.rs:38`). Fractional results print as a fraction (`PLAN.md:162`, `common/src/lib.rs:215`).

### Planned tests

- Test 1 (Part 1), the worked example: found, passed (`PLAN.md:76`, `common/src/lib.rs:334`, `T158`).
- Test 2 (Part 1), a direct absolute: found, passed (`PLAN.md:79`, `common/src/lib.rs:349`, `T158`).
- Test 3 (Part 1), an offset chain: found, passed (`PLAN.md:80`, `common/src/lib.rs:354`, `T158`).
- Test 4 (Part 1), a midpoint: found, passed (`PLAN.md:82`, `common/src/lib.rs:364`, `T158`).
- Test 5 (Part 1), an unreachable instruction: found, passed (`PLAN.md:84`, `common/src/lib.rs:374`, `T145`).
- Part 2 test 1, a backward offset: found, passed (`PLAN.md:168`, `common/src/lib.rs:388`, `T158`).
- Part 2 test 2, a reverse midpoint: found, passed (`PLAN.md:169`, `common/src/lib.rs:399`, `T145`).
- Part 2 test 3, two midpoints that share an endpoint: found, passed (`PLAN.md:171`, `common/src/lib.rs:413`, `T145`).
- Part 2 test 4, a three-variable cycle: found, passed (`PLAN.md:175`, `common/src/lib.rs:429`, `T145`).
- Part 2 test 5, fractional output: found, passed (`PLAN.md:178`, `common/src/lib.rs:440`, `T158`).
- Part 2 test 6, Part 1's example through the system solver: found, passed (`PLAN.md:180`, `common/src/lib.rs:451`, `T158`).
- Part 2 test 7, a crafted system with the motifs of the real input: found, passed (`PLAN.md:182`, `common/src/lib.rs:472`, `T158`).
- Part 2 test 8, two regressions on the real input, the shovel and the target: found as two tests, both passed (`PLAN.md:193`, `common/src/lib.rs:495`, `common/src/lib.rs:501`, `T145`).

### Added tests

- None. The library holds 14 tests: Part 1's 5 and the 9 that the eight Part 2 entries produce (`PLAN.md:213`, `T145`). Three tests written for the first, naive design were removed in the redesign (`T40`, `T94`, `PLAN.md:237`).

### Departures

- Reported: the first Part 2 design, the same evaluation with a new target, was replaced after the real input showed undefined names on the target's chain and names defined several times; the section was rewritten before the red phase of the final design (`PLAN.md:229`, `T64`, `T92`).
- Reported: a sign slip found by the tests. Rows are equations, so the pivot's constant is subtracted from the right-hand side; remembered expressions are assignments, so it is added (`PLAN.md:216`, `T129`, `T135`, `common/src/lib.rs:79`, `common/src/lib.rs:88`).
- Reported: scaffolding of the first design was removed and the parser refactored to share the duplicate-preserving function (`PLAN.md:236`, `common/src/lib.rs:115`).
- Unreported: the plan says the target's expected value is baked in after the first release run (`PLAN.md:196`); it was taken from the failing test's output, before any release run of the final design (`T140`, `T142`, `T147`).
- Unreported: the plan's principle and category sit in a fenced block, and the run record reads the front matter as missing ([run record](../../../records/day-07-part-2-i140-rig-e-r1.jsonl), `PLAN.md:3`).

### Gaps

- Which variable is the pivot. The plan says to choose one (`PLAN.md:134`); the builder takes whichever the hash map yields first (`common/src/lib.rs:62`).
- Which row is next. The plan says to pick a row with a coefficient (`PLAN.md:133`); the builder takes the first such row and fills the hole with the last (`common/src/lib.rs:60`, `common/src/lib.rs:61`).
- Overflow. The plan fixes 64-bit parts for the rational (`PLAN.md:131`) and says nothing of overflow; the builder multiplies unchecked (`common/src/lib.rs:251`, `common/src/lib.rs:259`).
- An instruction that names one location twice. The plan does not consider it; the builder's row is a map filled by insertion, so a repeated name keeps only its last coefficient (`common/src/lib.rs:191`, `common/src/lib.rs:193`).
- Errors. The plan says panic for a contradiction and for an underdetermined target (`PLAN.md:137`, `PLAN.md:140`); the builder also panics on a malformed line and on a target that no line mentions (`common/src/lib.rs:272`, `common/src/lib.rs:48`).

## Design problem

The rig first read Part 2 as Part 1 with another target. It found the one line that defines the target and planned to pass the target's name as a parameter (`T16`, `T19`, `T31`). It wrote three tests, saw them fail, made them pass, and ran the binary, which stopped on a location with no instruction (`T40`, `T46`, `T64`).

It then studied the input for the first time on this puzzle. The target's chain meets names that are never defined (`T68`, `PLAN.md:92`). Many names are defined more than once, about 190 of them (`T72`, `PLAN.md:95`); Part 1's parser had been keeping the last definition of each without the rig knowing that duplicates exist (`T72`). Hundreds of names are referenced and never defined (`T79`). The target's forward closure is 8 names with 4 undefined leaves (`T82`, `T83`).

From there it reasoned to the reading that every line is an equation. An undefined name can be pinned by another line that mentions it, if the name that line defines is anchored elsewhere (`PLAN.md:98`, `T83`). One pair of lines defines the same midpoint with the same first endpoint and two different second endpoints; the first endpoint is never determined, so the two second endpoints are equal only by subtracting the equations (`PLAN.md:102`, `T91`). The rig concluded that propagation of single unknowns cannot be enough (`PLAN.md:104`). It measured the equation-connected component of the target at 661 of 811 lines, and the shovel's at 150 (`T89`, `PLAN.md:123`).

The forces it named: undefined names, repeated names, equations that must be solved together, two independent axes with the same coefficients (`PLAN.md:107`), and junk that is not connected to the target and may be underdetermined (`PLAN.md:125`).

The options it saw: forward evaluation of the target (built, fails, `T64`); propagation of single unknowns (reasoned away, not run, `T91`); and elimination with exact rationals on the target's component (chosen, `PLAN.md:108`).

## Cues

- The panic of the first build, naming a location with no instruction (`T64`). This was the decisive cue; before it the rig had not looked past the target's own line (`T19`).
- The list of names defined twice (`T71`, `T72`).
- Two lines with the same offset from the same undefined name, one of whose targets has a second definition (`T83`, `PLAN.md:99`).
- The pair of midpoints with a shared, never determined endpoint (`PLAN.md:102`). Part 2 test 3 is built on it (`PLAN.md:171`).
- The rig's memory of an older puzzle whose second part turned definitions into an equation to solve (`T79`).
- The component sizes, 661 and 150 lines (`T89`).

## Design decisions

- Keep Part 1's solver and tests untouched and add a second entry point that takes the target's name (`PLAN.md:149`, `common/src/lib.rs:22`, `common/src/lib.rs:36`).
- Restrict the system to the target's connected component, so that junk elsewhere cannot disturb the solve (`PLAN.md:125`, `common/src/lib.rs:140`).
- Solve both axes in one pass with two constant columns (`PLAN.md:129`, `common/src/lib.rs:169`).
- Eliminate by substitution: solve a row for one variable, substitute everywhere, remember the expression, and keep remembered expressions reduced as later pivots appear (`PLAN.md:133`, `common/src/lib.rs:56`).
- Exact rationals, with a fraction printed as such if the result is not whole; the plan calls this defensive, since the puzzle promises whole coordinates (`PLAN.md:142`, `common/src/lib.rs:211`).
- Panic on a contradiction or an underdetermined target, both described as not expected for a well-posed puzzle (`PLAN.md:137`, `PLAN.md:140`).
- Pin the real answers in tests that include the input file, the shovel's value as a cross-check of the new engine against Part 1 (`PLAN.md:193`, `common/src/lib.rs:492`).

## Alternatives

- The same evaluation with a new target. It was the first plan and the first build (`T33`, `T43`); its three tests passed and the real input broke it (`T46`, `T64`).
- Propagation of one unknown at a time. Set aside by argument from the shared-endpoint pair (`T91`, `PLAN.md:105`). The evidence shows no run of it, so the rig did not measure how far it gets.
- Solving the whole file. Not chosen; the plan prefers the component so that underdetermined unrelated names never enter (`PLAN.md:125`).

## Departures

The code follows the rewritten section in all five aspects. The self-test reports the redesign, the sign fix and the refactoring (`PLAN.md:229`). Two small things are not reported: the answer was pinned from a test failure and not from a release run (`T140`), and the front matter is not front matter (`PLAN.md:3`).

## Tests and self-test

- First design: 3 new tests red against a stub, then 8 of 8 green (`T40`, `T46`); a placeholder test on the real input failed, and the binary exited with a panic (`T56`, `T60`, `T64`).
- Final design, red: 9 new tests failed against a stub and Part 1's 5 passed (`T104`, `T105`, `PLAN.md:213`).
- Two compile errors on the way (`T99`, `T122`). Then wrong values from a sign error, then negated values from the opposite error, then the fix (`T127`, `T133`, `T139`).
- Green but one: 13 of 14, the placeholder failing with the computed value in its message (`T139`, `T140`). After the value was written in: 14 passed, 0 failed, in debug and release (`T145`, `T147`, `PLAN.md:221`).
- Release binary on the real input: exactly `[answer]` and a newline, checked byte by byte (`T150`, `PLAN.md:226`).
- Cross-check: the system solver gives Part 1's answer for the shovel on the real input (`common/src/lib.rs:497`, `PLAN.md:222`).
- Run record: [puzzle example removed] lines of code, 1,702,821 tokens (44,781 output), 338.2 s wall time, 13 test runs, verdict consensus, answer [answer], model kimi-k3 on the pi harness; plan coverage marked not ok for missing front matter ([run record](../../../records/day-07-part-2-i140-rig-e-r1.jsonl)).

## Limits

- The claim that propagation of single unknowns is not enough rests on an argument (`T91`); this rig ran no experiment on it.
- The rig did not count how many names the system determines, nor whether any determined name is fractional. Its solver looks only at the target's component and the target's expression (`common/src/lib.rs:38`, `common/src/lib.rs:103`).
- The pivot is taken in hash-map order (`common/src/lib.rs:62`). The evidence does not show whether another order would overflow the 64-bit rationals; the run that was made did not.
- Whether the input holds a line that names one location twice is not shown, so the effect of the overwriting insert is unknown (`common/src/lib.rs:193`).
- The first text of the Part 2 section is known only from the rig's summary of it (`T31`).
- input.txt is not in the crate, and two tests include it at compile time (`common/src/lib.rs:492`), so the suite cannot be rerun from the evidence.
- The catalog version is not in the evidence.
