---
principle: graph center via BFS distances from grid corners
category: graph search
catalog_version: unrecorded
principle_part2: grid embedding from BFS distances, then fitting a dihedral (D4) isometry
category_part2: geometry
---

# Day 6 decision record: rig-b

## Plan check

### Sections

- **Approach: followed.** Part 1 finds the four degree-2 corners, runs one BFS from each and takes the node whose largest corner distance is least (`PLAN.md:10-21`, `common/src/lib.rs:109-134`). Part 2 embeds the grid from two adjacent corners and fits one of 8 matrices (`PLAN.md:178-190`, `common/src/lib.rs:145-207`, `common/src/lib.rs:227-268`).
- **Input: followed.** Lines are trimmed, split once on `-`, parsed as `u32` and mapped to dense indices in first-seen order; malformed lines and self-loops are errors naming the line (`PLAN.md:23-36`, `common/src/lib.rs:31-72`).
- **Data structures: followed.** `Graph { ids, adj }` with sorted, deduplicated lists, an `FxHashMap` during parsing, and a `Vec<u32>` distance array with a `VecDeque` (`PLAN.md:38-45`, `common/src/lib.rs:8-13`, `common/src/lib.rs:32`, `common/src/lib.rs:75-90`).
- **Algorithm: followed.** Part 1 steps 1 to 5 are in `parse` and `middle_light` (`PLAN.md:47-75`, `common/src/lib.rs:93-134`). Part 2 steps 1 and 2 are in `grid_positions` and `light_position` (`PLAN.md:192-244`, `common/src/lib.rs:145-268`). The cost is as stated: four BFS runs for Part 1, two BFS runs and a linear check for Part 2, and 8 small products for the fit (`PLAN.md:62-65`, `PLAN.md:214-215`, `PLAN.md:237`, `common/src/lib.rs:113`, `common/src/lib.rs:163`, `common/src/lib.rs:168`, `common/src/lib.rs:247`).
- **Edge cases: followed.** Duplicate edges, IDs that head no line, sparse IDs, `n == 1`, an even `n` for Part 2, anchors that disagree or do not pin the orientation, and missing IDs each have a branch (`PLAN.md:77-89`, `PLAN.md:246-259`, `common/src/lib.rs:36-42`, `common/src/lib.rs:149`, `common/src/lib.rs:178-183`, `common/src/lib.rs:234-243`, `common/src/lib.rs:258-267`).

### Planned tests

- Part 1 test 1, `example_middle_is_6` (`PLAN.md:95-104`): found, passes (`common/src/lib.rs:282`, `T62`).
- Part 1 test 2, `parse_example_is_symmetric_and_complete` (`PLAN.md:105-107`): found, passes (`common/src/lib.rs:287`, `T62`).
- Part 1 test 3, `duplicated_edges_do_not_change_degrees` (`PLAN.md:108-110`): found, passes (`common/src/lib.rs:299`, `T62`).
- Part 1 test 4, `scrambled_5x5_middle_is_33` (`PLAN.md:111-146`): found, passes (`common/src/lib.rs:336`, `T62`).
- Part 1 test 5, `even_grid_has_no_middle` (`PLAN.md:147`): found, passes (`common/src/lib.rs:341`, `T62`).
- Part 1 test 6, `single_light_is_its_own_middle` (`PLAN.md:148`): found, passes (`common/src/lib.rs:346`, `T62`).
- Part 1 test 7, `malformed_line_is_an_error` (`PLAN.md:149`): found, passes (`common/src/lib.rs:351`, `T62`).
- Part 1 test 8, the real input as a manual check (`PLAN.md:150-151`): found only as a self-test report of `[answer]`; it is not re-run in this transcript (`PLAN.md:160-161`).
- Part 2 test 1, `example_light_7_is_at_12_22` (`PLAN.md:268`): found, passes (`common/src/lib.rs:365`, `T62`).
- Part 2 test 2, `example_whole_layout_is_reflected` (`PLAN.md:269-272`): found, passes (`common/src/lib.rs:370`, `T62`).
- Part 2 test 3, `example_embedding_is_a_3x3_grid` (`PLAN.md:273-275`): found, passes (`common/src/lib.rs:388`, `T62`).
- Part 2 test 4, `rotated_5x5_grid` (`PLAN.md:276-279`): found, passes (`common/src/lib.rs:435`, `T62`).
- Part 2 test 5, `even_2x2_grid_is_laid_out` (`PLAN.md:280-281`): found, passes (`common/src/lib.rs:443`, `T62`).
- Part 2 test 6, `single_light_sits_on_its_anchor` (`PLAN.md:282`): found, passes (`common/src/lib.rs:449`, `T62`).
- Part 2 test 7, `inconsistent_anchors_are_an_error` (`PLAN.md:283`): found, passes (`common/src/lib.rs:454`, `T62`).
- Part 2 test 8, `ambiguous_anchors_are_an_error` (`PLAN.md:284-285`): found, passes; it was red against the first-fit code (`common/src/lib.rs:460`, `T41`, `T62`).
- Part 2 test 9, `missing_ids_are_an_error` (`PLAN.md:286`): found, passes (`common/src/lib.rs:466`, `T62`).
- Part 2 test 10, `non_grid_wiring_is_an_error` (`PLAN.md:287-288`): found, passes (`common/src/lib.rs:473`, `T62`).
- Part 2 test 11, the real input as a manual check (`PLAN.md:289-290`): found as a run of the binary, which prints `[answer]` (`T62`).
- Part 2 test 12, `extra_wire_on_5x5_is_an_error` (`PLAN.md:291-293`): found, passes. The plan lists it as "added during the build"; it was appended to the plan after the code and the test were written (`common/src/lib.rs:479`, `T58`, `T65`).

### Added tests

- None beyond the plan as it now stands. The one test the build added, `extra_wire_on_5x5_is_an_error`, was written into the plan at `T65` and is counted above (`PLAN.md:291-293`, `T58`).

### Departures

- Reported: red-then-green is loose. Test 1 went red against stubs and the tests after it passed on first run, so each was shown red by a temporary mutation instead (`PLAN.md:313-323`, `T26`, `T36`, `T37`).
- Reported: the duplicate-position and unit-edge checks went in with the ambiguity fix, before a test needed them. A throwaway probe showed the duplicate check is needed and the unit-edge check never fires alone (`PLAN.md:324-330`, `common/src/lib.rs:187-205`, `T50`, `T54`, `T55`).
- Reported: Part 1 added `Graph::index_of` and `Graph::neighbours`, which the plan does not name (`PLAN.md:173-174`, `common/src/lib.rs:15-28`).
- Reported: the workspace is `common` plus one binary `day06`, no clippy ran, and `input.txt` was copied in (`PLAN.md:175-176`, `PLAN.md:305-307`, `T11`).
- Reported: the binary now prints only the Part 2 answer (`PLAN.md:331-333`, `day06/src/main.rs:11-14`).
- Unreported: none found. The plan and code agree section by section, and the checks the plan lists are all present (`PLAN.md:192-244`, `common/src/lib.rs:145-268`).

### Gaps

- The plan fixes unit spacing from the example and never says what to do for a different spacing (`PLAN.md:187-190`).
- The plan does not say how many anchors are allowed; the code accepts any number of at least one and errors on none (`PLAN.md:224-225`, `common/src/lib.rs:244`).
- The plan leaves the error type open; the build uses `String` (`PLAN.md:49-52`, `common/src/lib.rs:31`).
- The plan leaves open whether the 8 matrices are generated or listed; the code lists them in a table (`PLAN.md:226-228`, `common/src/lib.rs:210-219`).
- The plan could not foresee the extra-wire case that only the duplicate check catches; it came from a probe during the build (`PLAN.md:208-211`, `T54`, `T55`).

## Cues

- Part 1's plan reads the grid as having four degree-2 corners whose BFS distances to the middle are all `n-1` (`PLAN.md:12-21`).
- The example's two lights 1 and 3 sit 1 apart, which the plan reads as unit spacing (`PLAN.md:187-190`).
- The example's transform swaps the axes, a reflection, so the plan tries all 8 matrices and not only the 4 rotations (`PLAN.md:248-249`).
- Light 3 heads no line in the real input, which the transcript checked before planning (`PLAN.md:258-259`, `T7`, `T8`).

## Design decisions

- **Reuse the corner BFS.** Part 1 already ran BFS from the corners, so Part 2 embeds from two of them with `x = (dA-dB+n-1)/2`, `y = (dA+dB-(n-1))/2` (`PLAN.md:20-21`, `PLAN.md:204-206`, `common/src/lib.rs:176`).
- **Validate the embedding.** The layout is checked for parity, range, distinct points and unit-length wires before any orientation is fitted. The plan wants the layout to be provably the grid, not assumed (`PLAN.md:207-215`, `common/src/lib.rs:177-205`).
- **Require agreement among fits.** Every matrix that fits must give the same image of the target, otherwise the answer is an error. The ambiguity test was red against a first-fit version and drove this rule (`PLAN.md:232-235`, `common/src/lib.rs:254-266`, `T41`, `T43`).
- **Error values, not panics.** Every failing path returns `Err(String)`, and the binary prints it to stderr and exits non-zero (`PLAN.md:49-52`, `day06/src/main.rs:6-8`, `day06/src/main.rs:16-19`).
- **Constants in `common`.** The real anchors and target sit beside `light_position` so the example and the puzzle share one function (`PLAN.md:238-244`, `common/src/lib.rs:139-142`, `common/src/lib.rs:270-273`).
- **Probe before trusting a guard.** A brute-force over every extra wire on the 5x5 grid showed which guards matter (`T50`, `T54`, `T55`, `T56`).

## Alternatives

- **All-pairs eccentricity for Part 1.** The plan reaches the middle with four corner BFS runs instead (`PLAN.md:10-21`). The evidence shows no comparison of the two.
- **Four rotations only.** The plan sets this aside because the example needs a reflection (`PLAN.md:248-249`).
- **First fit wins.** The first build returned the first fitting matrix; test 8 showed that two fits can disagree, so it was replaced (`T41`, `T43`, `common/src/lib.rs:256-264`).

## Departures

- The code follows the plan in every section; the departures are in process and extras, listed above (`PLAN.md:313-333`).
- The Part 1 helpers `index_of` and `neighbours` are the one structural addition (`common/src/lib.rs:15-28`).

## Tests and self-test

- All 18 tests pass: 7 from Part 1 and 11 for Part 2 (`T62`, `PLAN.md:297-304`).
- The binary prints exactly `[answer]\n` with exit 0, about 0.02 s through cargo and about 1 ms directly (`T62`, `PLAN.md:305-311`).
- The mutation runs show which tests can fail: dropping the identity-only orientation, the `V == 1` shortcut or a shifted `y` each turn tests red, and a mirrored `x` turns none red, as the D4 fit absorbs it (`T36`, `T37`, `T39`).
- The self-test lists the solver's own checks on the real input: 41 x 41 lights, 4 corners, a bijective embedding and one image of light [puzzle example removed] (`PLAN.md:308-311`).

## Limits

- The reasons behind the plan are read from its text and the visible thinking entries; where a thinking entry is short, the transcript gives only a summary (`T9`, `T42`, `T52`).
- The plan was first written for Part 2 at `T17`, and the self-test was appended at `T65`, so the transcript does not show the plan's state between those entries beyond the edits it lists.
- The Part 1 manual check of `[answer]` is a self-test report only; this transcript covers Part 2 (`PLAN.md:160-161`).
- The catalog version is not in the evidence, so the front matter marks it unrecorded.
