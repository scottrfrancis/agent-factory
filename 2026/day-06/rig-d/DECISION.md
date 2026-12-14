---
principle: BFS Manhattan distance fields recover grid coordinates
category: graph search
catalog_version: unrecorded
principle_part2: similarity fit from three anchors (rotation/reflection + uniform scale + translation)
category_part2: geometry
---

# Day 6 decision record: rig-d

## Plan check

### Sections

- **Approach: followed.** Part 1 runs two methods, a corner-distance centre and an embedding, and asserts they agree; Part 2 fits a similarity from three anchors (`PLAN.md:14-47`, `PLAN.md:186-196`). The code has `centre_by_corner_distances`, `embed` and `solve` for Part 1 and `fit_similarity`, `place_all` and `try_solve_part2` for Part 2 (`common/src/lib.rs:144-160`, `common/src/lib.rs:162-243`, `common/src/lib.rs:298-309`, `common/src/lib.rs:417-450`, `common/src/lib.rs:486-488`, `common/src/lib.rs:578-590`).
- **Input: followed.** The plan's text writes the line as `ID,n1,n2,...` but then says to split once on the first `-`, and the code splits on `-` (`PLAN.md:51-54`, `common/src/lib.rs:74-76`). The types `Graph`, `grid_side`, `embed` and the anchor array are as planned (`PLAN.md:55-59`, `common/src/lib.rs:9-16`, `common/src/lib.rs:106`, `common/src/lib.rs:162`, `common/src/lib.rs:546-549`).
- **Data structures: followed.** `Graph` with sorted lists built from `BTreeSet`s, `Vec<usize>` distance fields, a ranked disjoint-set `Parent`, board slots and `Point` and `Similarity` with `i128` fields (`PLAN.md:61-73`, `common/src/lib.rs:66-103`, `common/src/lib.rs:245-283`, `common/src/lib.rs:316-320`, `common/src/lib.rs:385-392`).
- **Algorithm: departed.** The steps are in the code, but the build folded `is_similarity` into `fit_similarity`, dropped `slots_of`, added `try_placement` and `try_solve_part2`, and compares spacing through an exact identity (`PLAN.md:75-91`, `PLAN.md:198-243`, `PLAN.md:304-313`, `common/src/lib.rs:417-450`, `common/src/lib.rs:561-596`). The cost statement of about six BFS runs and an O(V+E) Part 2 holds for `solve` and `try_placement`; the binary also runs `solve` and a second `embed` for its diagnostics (`PLAN.md:90-91`, `day6/src/main.rs:13-38`).
- **Edge cases: followed.** Missing-line IDs, doubled wires, self-wires, blank lines, a bad side or degree signature, collinear anchors and a failed similarity test are handled (`PLAN.md:93-110`, `common/src/lib.rs:66-123`, `common/src/lib.rs:125-143`, `common/src/lib.rs:95`, `common/src/lib.rs:435-437`, `common/src/lib.rs:446-448`, `common/src/lib.rs:356-359`).

### Planned tests

- `example_middle_is_6` (`PLAN.md:119`): found, passes (`day6/tests/part1_solve.rs:14`, `T138`).
- `example_embedding_is_a_valid_square_layout` (`PLAN.md:120-122`): found, passes (`day6/tests/part1_solve.rs:19`, `T138`).
- `synthetic_grids` (`PLAN.md:123-125`): found, passes (`day6/tests/part1_solve.rs:76`, `T138`).
- `shifted_ids_still_work` (`PLAN.md:123-125`): found, passes (`day6/tests/part1_solve.rs:88`, `T138`).
- `non_square_light_count_is_rejected` (`PLAN.md:126-127`): found, passes (`day6/tests/part1_solve.rs:95`, `T138`).
- `grid_side_round_trip` (`PLAN.md:126-127`): found, passes (`day6/tests/part1_units.rs:48`, `T138`).
- Parsing unit: undirected and deduplicated, and IDs that appear only on the right (`PLAN.md:128`): found as `parse_is_undirected_and_deduped`, passes (`day6/tests/part1_units.rs:4-19`, `T138`).
- Parsing unit: blank lines and whitespace (`PLAN.md:128-129`): found as `parse_tolerates_blank_lines_and_whitespace`, passes (`day6/tests/part1_units.rs:22`, `T138`).
- Parsing unit: self-wire rejection (`PLAN.md:129`): not found. No test sends a self-wire and no test uses `should_panic`; the rejection is an assert in the parser (`common/src/lib.rs:95`).
- `bfs_uses_the_grid_metric` (`PLAN.md:130`): found, passes (`day6/tests/part1_units.rs:29`, `T138`).
- `degree_signature_identifies_corners` (`PLAN.md:131`): found, passes (`day6/tests/part1_units.rs:40`, `T138`).
- `integer_answer_never_prints_as_float` (`PLAN.md:132`): found, passes (`day6/tests/part1_units.rs:58`, `T138`).
- Real manual, 41 x 41 with both methods agreeing (`PLAN.md:133-134`): found as `real_input_is_a_41_grid_and_both_methods_agree`, passes (`day6/tests/part1_solve.rs:103`, `T138`).
- Real manual, 40 steps from every corner (`PLAN.md:133-134`): found as `real_answer_is_40_steps_from_every_corner`, passes (`day6/tests/part1_solve.rs:117`, `T138`).
- `example_light_7_lands_on_12_22` (`PLAN.md:137-141`): found, passes (`day6/tests/part2.rs:38`, `T138`).
- `example_placement_is_rigid_and_every_light_lands` (`PLAN.md:142-145`): found, passes (`day6/tests/part2.rs:43`, `T138`).
- `example_rejects_perturbed_anchor` (`PLAN.md:146-150`): found, passes (`day6/tests/part2.rs:59`, `T138`).
- `similarity_fit_recovers_scale_and_axes` (`PLAN.md:151-154`): found, passes (`day6/tests/part2.rs:70`, `T138`).
- `similarity_fit_rejects_non_similar_anchors` (`PLAN.md:155-157`): found, passes (`day6/tests/part2.rs:90`, `T138`).
- `collinear_anchors_are_rejected` (`PLAN.md:158-159`): found, passes (`day6/tests/part2.rs:101`, `T138`).
- `scaled_rotated_reflected_grids_round_trip` (`PLAN.md:160-166`): found, passes (`day6/tests/part2.rs:133`, `T138`).
- `every_orientation_of_the_board_gives_the_same_answer` (`PLAN.md:167-171`): found, passes, with the expectation rewritten after a red run (`day6/tests/part2.rs:172`, `T69`, `T70`, `T138`).
- `real_anchors_match_the_board_distances` (`PLAN.md:172-175`): found, passes (`day6/tests/part2.rs:211`, `T138`).
- `real_placement_is_a_rigid_square_grid` (`PLAN.md:176-178`): found, passes (`day6/tests/part2.rs:231`, `T138`).
- `real_answer_for_[puzzle example removed]` (`PLAN.md:179-182`): found, passes (`day6/tests/part2.rs:243`, `T138`).
- `binary_prints_only_the_answer` (`PLAN.md:183-184`): found, passes (`day6/tests/part2.rs:275`, `T138`).

### Added tests

- None. All 25 tests are in the plan's list, and the one planned test not written is named above (`PLAN.md:112-184`, `T138`).

### Departures

- Reported: the workspace was reshaped to `common` plus `day6`, and Part 1's two test files moved under `day6/tests/` (`PLAN.md:294-299`, `T39`, `T42`).
- Reported: the binary prints only the answer, with the part chosen by an optional argument and diagnostics on stderr (`PLAN.md:300-303`, `day6/src/main.rs:40-77`).
- Reported: `is_similarity` was folded into `fit_similarity`, and the perpendicularity test pairs `m`'s columns correctly (`PLAN.md:304-307`, `common/src/lib.rs:444-448`).
- Reported: `slots_of` was not needed, and `try_placement` and `try_solve_part2` were added (`PLAN.md:308-310`, `common/src/lib.rs:346-365`, `common/src/lib.rs:561-590`).
- Reported: the spacing check uses `sq == wire_len_sq * den^2` (`PLAN.md:311-313`, `common/src/lib.rs:566`).
- Reported: the orientation test's expectation was wrong as planned, and pre-turning the board succeeds for all eight turns (`PLAN.md:314-318`, `day6/tests/part2.rs:172`, `T69`, `T70`).
- Reported: the example's expected plane points were guesses and were replaced by derived ones (`PLAN.md:319-322`, `day6/tests/part2.rs:43`).
- Unreported: the plan lists a self-wire rejection test and none exists (`PLAN.md:129`, `common/src/lib.rs:95`, `day6/tests/part1_units.rs:1-63`).
- Unreported: the binary runs the whole of Part 1 and a second embedding on every run, even for Part 2, to print diagnostics (`day6/src/main.rs:29-35`, `day6/src/main.rs:41`). The self-test mentions the diagnostics but not the extra work (`PLAN.md:283-285`).
- Unreported: the plan's input line reads `ID,n1,n2,...` while the code and the rest of the plan use `ID-a,b,c` (`PLAN.md:51`, `common/src/lib.rs:74-76`).
- Unreported: the sandbox reset replaced the Part 1 plan and code before the build, and the plan was rewritten from scratch; the self-test lists only the layout change (`T9`, `T27`, `PLAN.md:294-299`).

### Gaps

- The plan does not say how to number the eight orientations; `transform_slot` uses 0 to 3 for rotations and 4 to 7 for the mirrored ones (`PLAN.md:231-236`, `common/src/lib.rs:394-409`).
- The plan leaves the failure mode open, a panic or a value; the build adds `Option` variants and a `catch_unwind` in the binary (`PLAN.md:216-230`, `day6/src/main.rs:67-77`).
- The plan does not say which part the binary runs by default or how to choose; it picked Part 2 with an optional `1` (`PLAN.md:255-258`, `day6/src/main.rs:52-59`).
- The plan's expected plane points for the full example placement were guesses (`PLAN.md:142-145`, `PLAN.md:319-322`).
- The plan leaves open what the spacing check does for a non-integer spacing; the build uses an exact identity (`PLAN.md:223-225`, `common/src/lib.rs:566`).

## Cues

- The manual lists some lights only as neighbours and the IDs are sparse, so the node set is every ID seen (`PLAN.md:16-23`).
- On a grid, BFS distance from a corner is Manhattan distance, so two adjacent corners give two distance fields that split wires into rows and columns (`PLAN.md:34-44`).
- Part 1's embedding is only known up to the 8 symmetries, and the three anchors pin that freedom (`PLAN.md:188-196`).
- The puzzle's own words, wires of equal length forming squares, led the plan to demand a similarity and to test `L^T L = s^2 I` (`PLAN.md:209-215`).

## Design decisions

- **Two independent methods in Part 1.** The middle is found by equidistance from all four corners and by an embedding, and `solve` asserts they agree (`PLAN.md:34-44`, `common/src/lib.rs:298-309`).
- **Exact integer arithmetic.** The fit is a Cramer solve over a common denominator in `i128`, with no float and no square root (`PLAN.md:22-23`, `PLAN.md:200-206`, `common/src/lib.rs:417-450`).
- **Fit a similarity, not just a symmetry.** The plan allows a uniform spacing `s`, so a wrong anchor triple is refused by the perpendicular and equal-length test and not sheared into a grid (`PLAN.md:193-195`, `PLAN.md:209-215`, `common/src/lib.rs:446-448`).
- **Verify the placement geometrically.** One point per light, no repeats, equal wire lengths and a right angle at every light are re-checked after the algebra (`PLAN.md:220-225`, `common/src/lib.rs:494-542`).
- **An independent orientation check.** `agreeing_orientations` tests the eight symmetries with integer dot and cross products and must list exactly one (`PLAN.md:231-243`, `common/src/lib.rs:603-629`).
- **Synthetic grids for the generalised fit.** Scaled, rotated and mirrored grids with known placements test the scale that the real puzzle never uses (`PLAN.md:160-166`, `day6/tests/part2.rs:111-170`).
- **Red first, by a missing API.** The Part 2 tests failed to compile until the API existed (`T55`, `T56`, `T57`).

## Alternatives

- **Search only the 8 symmetries.** The plan chooses the closed-form similarity and keeps the 8-symmetry test as a cross-check (`PLAN.md:193-196`, `PLAN.md:231-243`).
- **Trust the algebra.** The plan re-checks the placement instead of trusting the fit (`PLAN.md:220-221`).
- **Floating point.** The plan rules it out in its approach (`PLAN.md:22-23`).
- **Union-find versus the plain corner fields.** The plan keeps the corner fields for the middle and uses union-find only for the embedding, so two routes reach the same cell (`PLAN.md:34-44`, `common/src/lib.rs:177-190`).

## Departures

- The workspace and binary were reshaped to the recipe (`PLAN.md:294-303`, `T39`).
- The fit absorbs `is_similarity`, and the spacing comparison uses an exact identity (`PLAN.md:304-313`, `common/src/lib.rs:444-448`, `common/src/lib.rs:566`).
- One test's expectation was corrected after a failing run (`PLAN.md:314-318`, `T69`, `T70`).
- The planned self-wire test is missing (`PLAN.md:129`, `day6/tests/part1_units.rs:1-63`).

## Tests and self-test

- 25 tests pass: 7 in `part1_solve`, 6 in `part1_units` and 12 in `part2` (`T93`, `T138`, `PLAN.md:268-276`).
- The first Part 2 run fails to compile for lack of the API; one test later failed with 8 accepted fits against an expected 1 (`T56`, `T69`).
- `cargo run --release` prints exactly `[answer]`, about 6 ms; `day6 1` prints `[answer]` (`T128`, `PLAN.md:277-285`).
- The failure paths exit 1 with a message: a missing file, and the 3x3 example against the real anchors (`PLAN.md:286-288`, `T131`).
- The Part 2 answer is checked by two routes, the matrix fit and an orientation plus unit spacing from light 1 (`PLAN.md:179-182`, `day6/tests/part2.rs:243-272`).

## Limits

- The record's token count is 0, so no token use is shown for this rig.
- The transcript shows a sandbox reset that wiped the earlier work and replaced the puzzle (`T9`), so the Part 1 build is not in the evidence beyond the plan text.
- The reasons for the choice of union-find over a simpler row and column grouping are not stated in the plan or the transcript (`PLAN.md:38-44`).
- The catalog version is not in the evidence, so the front matter marks it unrecorded.
