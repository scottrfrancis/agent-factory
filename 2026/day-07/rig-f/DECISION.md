---
principle: fixpoint constraint propagation
category: constraint solving
principle_part2: exact Gaussian elimination over a sparse linear system
category_part2: constraint solving
catalog_version: unrecorded
---

## Plan check

This record covers Part 2. The plan checked is the `Part 2` section of `PLAN.md` (`PLAN.md:173`). It is the only plan of the seven whose Part 2 section repeats the five section headings: `Approach` (`PLAN.md:175`), `Input` (`PLAN.md:219`), `Data structures` (`PLAN.md:225`), `Algorithm` (`PLAN.md:240`), `Edge cases` (`PLAN.md:268`), then `Tests` (`PLAN.md:289`). The Part 2 self-test is at `PLAN.md:373`. The section was written once, after a study of the input in throwaway scripts and before any Rust code for this part (`T91`, `T93`, `T108`).

### Sections

- `Approach`: followed. Derivation rules are replaced by exact linear algebra on one augmented matrix with two right-hand-side columns, reduced to reduced row echelon form (`PLAN.md:189`, `PLAN.md:198`); `locate` builds the rows and calls the reduction (`common/src/lib.rs:428`, `common/src/lib.rs:449`).
- `Input`: followed. The parser and its types are reused, and the binary now prints Part 2's answer (`PLAN.md:221`, `common/src/lib.rs:478`, `day07/src/main.rs:20`).
- `Data structures`: followed. A table of names in order of first appearance (`PLAN.md:227`, `common/src/lib.rs:322`); an equation with integer terms, combined when a name occurs twice in one instruction (`PLAN.md:229`, `common/src/lib.rs:246`, `common/src/lib.rs:347`); a rational of two 64-bit integers with 128-bit intermediates that gives no value on overflow (`PLAN.md:232`, `common/src/lib.rs:170`, `common/src/lib.rs:186`); a sparse row sorted by variable index with binary search (`PLAN.md:234`, `common/src/lib.rs:254`, `common/src/lib.rs:269`); a list of pivot columns in row order (`PLAN.md:237`, `common/src/lib.rs:388`).
- `Algorithm`: followed. For each column in index order, the first row at or below the pivot position with a non-zero entry is swapped up, scaled to a unit pivot and subtracted from every other row (`PLAN.md:247`, `common/src/lib.rs:390`, `common/src/lib.rs:394`, `common/src/lib.rs:401`, `common/src/lib.rs:405`). An empty row with a non-zero right-hand side gives no answer (`PLAN.md:252`, `common/src/lib.rs:450`). The target must be a pivot column whose row holds no other variable, and both coordinates must have denominator one (`PLAN.md:254`, `common/src/lib.rs:457`, `common/src/lib.rs:459`, `common/src/lib.rs:463`). Cost: the plan says rows keep three entries or fewer, the whole reduction needs about 10^4 coefficient updates and runs well under a millisecond (`PLAN.md:261`); the self-test times the binary at 0.007 s (`PLAN.md:386`, `T140`).
- `Edge cases`: followed. Names never defined are ordinary variables (`PLAN.md:270`, `common/src/lib.rs:364`). A target whose row mentions a free variable gets no value (`PLAN.md:273`, `common/src/lib.rs:459`). Contradictory instructions give no value and the binary prints a failure message (`PLAN.md:275`, `common/src/lib.rs:454`, `day07/src/main.rs:26`). A target that is determined but not whole gets no value (`PLAN.md:278`, `common/src/lib.rs:418`). Duplicate definitions are two equations (`PLAN.md:281`, `common/src/lib.rs:432`).

### Planned tests

- Test 1 (Part 1), the worked example: found, passed (`PLAN.md:136`, `common/src/lib.rs:542`, `T156`).
- Test 2 (Part 1), parsing of the three forms and a malformed line: found as four tests, passed (`PLAN.md:149`, `common/src/lib.rs:486`, `common/src/lib.rs:497`, `common/src/lib.rs:512`, `common/src/lib.rs:530`, `T156`).
- Test 3 (Part 1), chained offsets: found, passed (`PLAN.md:152`, `common/src/lib.rs:563`, `T156`).
- Test 4 (Part 1), a midpoint: found, passed (`PLAN.md:154`, `common/src/lib.rs:577`, `T156`).
- Test 5 (Part 1), a non-integer midpoint: found, passed (`PLAN.md:157`, `common/src/lib.rs:593`, `T156`).
- Test 6 (Part 1), a broken chain and noise: found as two tests, passed (`PLAN.md:159`, `common/src/lib.rs:603`, `common/src/lib.rs:612`, `T156`).
- Test 7 (Part 1), a duplicate definition: found, passed (`PLAN.md:162`, `common/src/lib.rs:629`, `T156`).
- Test 8 (Part 1), the binary on the real input printing Part 1's answer: not found. The plan replaces it with test 13 (`PLAN.md:165`, `PLAN.md:324`).
- Test 9, the target inside a two-variable cycle: found, passed (`PLAN.md:295`, `common/src/lib.rs:641`, `T116`).
- Test 10, a name never defined, recovered by eliminating between two equations: found, passed (`PLAN.md:306`, `common/src/lib.rs:653`, `T116`).
- Test 11, a target not uniquely determined: found, passed (`PLAN.md:318`, `common/src/lib.rs:667`, `T116`).
- Test 12, a target that is not an integer point: found, passed (`PLAN.md:320`, `common/src/lib.rs:676`, `T116`).
- Test 13, the binary on the real input printing exactly the answer and a newline, with empty stderr: found, passed after one bug fix (`PLAN.md:322`, `day07/tests/cli.rs:5`, `day07/tests/cli.rs:18`, `T135`).
- Test 14, Part 1's answer on the real input at the library level: found, passed on its first run (`PLAN.md:325`, `common/src/lib.rs:686`, `T120`).

### Added tests

- None for Part 2. The library holds 17 tests and the binary's crate 1 (`PLAN.md:380`, `T156`). One Part 1 test that the plan never listed, on blank lines and surrounding whitespace, is still present and passes (`common/src/lib.rs:523`).

### Departures

- Reported: tests 9 to 12 were written together and failed as one group, on a missing function, so tests 11 and 12 never ran against a solver without the guards (`PLAN.md:400`, `T110`).
- Reported: test 13 found a bug. The first reduction returned early when a column had no pivot candidate, so the real input gave no answer though every small test passed; such a column must be skipped (`PLAN.md:405`, `T128`, `T133`, `common/src/lib.rs:395`).
- Reported: test 14 passed on its first run, since it pins existing behaviour (`PLAN.md:410`, `T120`).
- Reported: the formatter is not installed, so formatting is manual (`PLAN.md:413`, `T142`).
- Unreported: after the library tests were green, the row arithmetic was rewritten to pass an overflow up as a missing value where the first version masked it (`T122`, `T123`). The self-test does not mention the second version.
- Unreported: the plan's cost claim, well under a millisecond for the reduction (`PLAN.md:264`), was not measured on its own. The only timing is 0.007 s for the whole binary (`PLAN.md:387`), and the self-test does not compare the two.

### Gaps

- The reason for a missing value. The plan returns no value for a contradiction, a free target, a fractional target alike (`PLAN.md:253`, `PLAN.md:256`, `PLAN.md:258`); the builder kept one message for all, and an overflow is a fourth silent cause (`day07/src/main.rs:26`, `common/src/lib.rs:186`).
- A test for contradictory instructions. The edge case is listed (`PLAN.md:275`) and no planned test covers it; none was written (`common/src/lib.rs:640`).
- A test for a name that occurs twice in one instruction. The data structure provides for it (`PLAN.md:230`) and no test exercises it.
- A target that no line mentions. The builder returns no value before any elimination (`common/src/lib.rs:434`).

## Design problem

The rig found that the target has one definition, a midpoint, and that one endpoint never appears on the left of any line; that endpoint is used in only one other line, a midpoint definition (`PLAN.md:177`, `T16`, `T29`). It first expected to recover the endpoint by inverting that one line, if the other two names in it were known (`T29`). They are not: the midpoint is defined twice with the same first endpoint, and neither the midpoint nor that endpoint has any other source (`T36`, `T43`, `T44`).

It measured. 306 names are referenced and never defined (`T38`). The component of the target holds 765 names, 661 equations and 68 anchors (`T52`). An exact elimination in a script gave 915 variables, 811 equations, rank 811, no inconsistent row, and the target as a pivot with a whole value (`T56`). Propagation with all four inversion rules stalls after 11 passes with 296 of 915 names known, the target not among them, and no violation (`T60`, `PLAN.md:183`).

It then tested what "determined" must mean. A pivot row can still hold free variables, so being a pivot is not enough. The rig set the 104 free variables to random values, solved again, and found the target unchanged and all 811 equations satisfied (`T62`, `T64`, `PLAN.md:207`).

Last, it measured what the arithmetic needs. Numerators stay within 22 bits and denominators within 10 (`T68`). Rows never hold more than 3 entries during the reduction, about 10,400 operations in all, and eliminating in reverse column order gives the same target (`T74`, `PLAN.md:201`).

The forces it named: the instructions are a system of equations and not a tree of derivations (`PLAN.md:185`); a pivot row may still mention a free variable (`PLAN.md:213`); the reduced form yields rationals and a location must be an integer point (`PLAN.md:216`); fractions could grow, which the measurement answered (`T65`, `T68`).

The options it saw: forward propagation (cannot produce the endpoint, `PLAN.md:180`); propagation with inversion rules (measured, stalls, `PLAN.md:183`); and exact elimination, for which it weighed fraction-free integers and floating point against rationals (`T65`) and chose rationals on machine integers once the magnitudes were known (`T69`).

## Cues

- The target's line and the endpoint that is never defined (`PLAN.md:178`).
- The one other line that mentions that endpoint, and its twin with the same first endpoint (`T43`, `T44`). Test 10 mirrors the pattern (`PLAN.md:306`).
- The stall of the inversion experiment at 296 names (`T60`). The plan gives it as the reason the instructions are a system (`PLAN.md:184`).
- Rank 811 with no inconsistent row (`T56`). The rig took it to mean that all lines may be enforced together, noise included (`T57`).
- The small magnitudes and the tiny fill-in (`T68`, `T74`). They decide the number type and the sparse row.

## Design decisions

- One variable per name with two unknowns that share a coefficient pattern, so one matrix with two right-hand-side columns (`PLAN.md:190`, `common/src/lib.rs:256`).
- Reduce the whole system, in column order, with the standard swap, scale and subtract (`PLAN.md:247`, `common/src/lib.rs:387`).
- Local rational type, no external crate, 128-bit intermediates, and a missing value on overflow (`PLAN.md:233`, `PLAN.md:266`, `common/src/lib.rs:179`).
- Report the target only when its row holds nothing else (`PLAN.md:214`, `common/src/lib.rs:459`).
- Report the target only when both coordinates are whole (`PLAN.md:217`, `common/src/lib.rs:463`).
- A contradiction anywhere gives no answer (`PLAN.md:252`, `common/src/lib.rs:450`).
- Keep Part 1's functions; move Part 1's real-input check from the binary's test to the library and point the binary's test at Part 2 (`PLAN.md:322`, `PLAN.md:325`).

## Alternatives

- Inverting single instructions. First idea (`T29`), then measured as a full experiment with all four rules (`T59`, `T60`), and set aside because it stalls (`PLAN.md:183`).
- Fraction-free integer elimination, and floating point. Named beside rationals when the rig turned to the Rust design (`T65`). The measurement of magnitudes settled it for rationals (`T68`, `T69`).
- A structure of unions with linear expressions. Mentioned as possible given the tiny fill-in, and set aside for the method that is simple and proven (`T75`).

## Departures

The build follows the plan in all five sections. The reported departures concern the order of tests and one bug (`PLAN.md:398`). Unreported are a rewrite of the arithmetic after green (`T123`) and the absence of a measurement behind the cost claim (`PLAN.md:264`).

## Tests and self-test

- Red: the four library tests of Part 2 failed to compile for want of the new function (`T110`, `PLAN.md:402`).
- Two compile errors in the first implementation (`T113`, `T114`), then 16 library tests green (`T116`).
- The binary's test went red while the binary still printed Part 1's answer, and the library regression passed at once: 17 library tests (`T120`).
- The binary's test stayed red after the switch: the solver gave no answer on the real input (`T124`, `T128`). The fix, to skip a column without a pivot, made all green: 17 and 1 passed, 0 failed (`T133`, `T135`, `PLAN.md:380`).
- Release run on the real input: exactly `[answer]` and a newline, stderr empty, exit status 0; the binary alone takes 0.007 s (`T139`, `T140`, `PLAN.md:383`).
- Order independence: the input shuffled and reversed gives the same line (`T152`, `PLAN.md:388`).
- Cross-check outside the build: a script's elimination with rank 811, 104 free variables and the target's row holding only the target; random values for the free variables leave the target unchanged and satisfy every equation (`T64`, `PLAN.md:391`).
- Run record: 676 lines of code, 2,543,172 tokens (62,558 output), 654.3 s wall time, 10 test runs, verdict consensus, answer [answer], model glm-5.4 on the codex harness ([run record](../../../records/day-07-part-2-i140-rig-f-r1.jsonl)).

## Limits

- The exploration scripts lived outside the workspace and are not in the crate; the counts of 306, 765, 661, 296, 104 and the fill-in rest on `T38`, `T52`, `T60`, `T64` and `T74`.
- The script reports 21 right-hand sides that are not whole (`T68`); the rig did not follow this up, and the evidence does not say which names they belong to.
- input.txt is not in the crate; test 13 and test 14 read it from the workspace root (`day07/tests/cli.rs:11`, `common/src/lib.rs:687`), so the suite cannot be rerun from the evidence.
- The harness warned that it had no metadata for the model (`T1`) and its patch tool was missing, so edits were made with Perl and shell (`T97`, `T104`). A cleanup command was refused by policy (`T161`). What effect these had on time or tokens is not shown.
- The catalog version is not in the evidence.
