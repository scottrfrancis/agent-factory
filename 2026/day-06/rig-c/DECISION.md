---
principle: grid-graph embedding by collinearity (straight-line walks from adjacency)
category: graph search
catalog_version: unrecorded
principle_part2: rigid-registration of the layout to three anchor points (search over the 8 dihedral symmetries)
category_part2: geometry
---

# Day 6 decision record: rig-c

## Plan check

### Sections

- **Approach: followed.** Part 1 lays the grid out from adjacency alone, telling "straight on" from "turn" by counting common neighbours (`PLAN.md:12-36`). The code has that rule in `common` and `straight`, then `walk` and `embed_from` (`common/src/lib.rs:178-217`, `common/src/lib.rs:223-271`). Part 2 registers the layout with one of 8 matrices (`PLAN.md:206-230`, `common/src/lib.rs:350-427`).
- **Input: followed.** The node set is every ID on either side of a dash, IDs are sorted and indexed, and each list is sorted and deduplicated (`PLAN.md:40-55`, `common/src/lib.rs:124-176`).
- **Data structures: departed.** The plan says the validation pass builds a `pos: Vec<[usize; 2]>` once so the check is O(V+E) (`PLAN.md:62-67`). `is_valid_embedding` calls the linear scan `cell_of` for every light and every neighbour (`common/src/lib.rs:113-118`, `common/src/lib.rs:296-298`). `Graph`, `Embedding` and the Part 2 types `Point`, `Orientation` and `dihedrals()` are as planned (`PLAN.md:59-64`, `PLAN.md:241-247`, `common/src/lib.rs:20-30`, `common/src/lib.rs:316-340`).
- **Algorithm: departed.** Steps 2 to 6 and 8 are followed (`PLAN.md:73-95`, `common/src/lib.rs:178-271`, `common/src/lib.rs:430-435`). Step 7, the validation, runs only inside `debug_assert!`, so the release binary skips it (`PLAN.md:90-94`, `common/src/lib.rs:392`, `common/src/lib.rs:433`). The O(V+E) cost the plan states does not hold for it (`PLAN.md:97-99`, `common/src/lib.rs:296-298`). The `walk` guard that the Part 1 self-test reports is not in the code (`PLAN.md:190-191`, `common/src/lib.rs:208-217`). Part 2's steps 1 to 5 are in `position_of` and `orientations_matching` (`PLAN.md:255-265`, `common/src/lib.rs:354-427`).
- **Edge cases: followed.** Lights with no line of their own, doubly listed pairs, sparse IDs, `n >= 3` and the independence from the starting corner each have code or a test (`PLAN.md:103-115`, `PLAN.md:269-282`, `common/src/lib.rs:129-173`, `common/src/lib.rs:229`, `common/src/lib.rs:541-552`, `common/src/lib.rs:631-650`). The one exception is the `Option` return, listed under Departures.

### Planned tests

- Test 1, `example_manual_centre_is_6` (`PLAN.md:123-133`): found, passes (`common/src/lib.rs:454`, `T137`).
- Test 2, `example_manual_is_a_3x3_grid` (`PLAN.md:134-135`): found, passes (`common/src/lib.rs:459`, `T137`).
- Test 3, `straight_walks_are_rows_and_columns` (`PLAN.md:136-138`): found, passes (`common/src/lib.rs:469`, `T137`).
- Test 4, `example_layout_matches_the_drawn_picture` (`PLAN.md:139-142`): found, passes (`common/src/lib.rs:484`, `T137`).
- Test 5, `real_input_is_a_41x41_grid` (`PLAN.md:143-145`): found, passes (`common/src/lib.rs:508`, `T137`).
- Test 6, `real_centre_agrees_with_eccentricity_centre` (`PLAN.md:146-149`): found, passes (`common/src/lib.rs:521`, `T137`).
- Test 7, `centre_is_independent_of_corner_choice` (`PLAN.md:150-152`): found, passes (`common/src/lib.rs:542`, `T137`).
- Test 8, `real_answer` (`PLAN.md:153`): found, passes (`common/src/lib.rs:555`, `T137`).
- Test 9, `example_anchors_place_light_7_at_12_22` (`PLAN.md:290-291`): found, passes; red first (`common/src/lib.rs:577`, `T45`, `T137`).
- Test 10, `orientation_is_unique_for_the_example` (`PLAN.md:292-296`): found, passes; red first. Its mirror half was rewritten as a synthetic diagonal case (`common/src/lib.rs:582`, `T45`, `T137`).
- Test 11, `real_anchors_pick_one_orientation` (`PLAN.md:297-299`): found, passes; red first (`common/src/lib.rs:602`, `T45`, `T137`).
- Test 12, `oriented_layout_is_independent_of_the_anchor_corner` (`PLAN.md:300-302`): found, passes; red first (`common/src/lib.rs:631`, `T45`, `T137`).
- Test 13, `real_answer_part2` (`PLAN.md:303-304`): found, passes (`common/src/lib.rs:560`, `T137`).
- Test 14, `oriented_coordinates_match_graph_hop_counts` (`PLAN.md:305-308`): found, passes (`common/src/lib.rs:659`, `T137`).

### Added tests

- None. The suite holds the 14 planned tests (`common/src/lib.rs:437-669`, `T105`). The plan calls tests 4 and 14 additions made during the builds, but it lists both (`PLAN.md:139`, `PLAN.md:195-197`, `PLAN.md:305`, `PLAN.md:348-349`).

### Departures

- Reported: `exactly_one` is taken from `itertools` because the toolchain's `std` lacks it (`PLAN.md:179-180`, `common/src/lib.rs:10`, `common/src/lib.rs:203`).
- Reported: the tests read the real input through `include_str!` (`PLAN.md:181-186`, `common/src/lib.rs:441`).
- Reported: the column walk skips its first element, the axis light (`PLAN.md:187-189`, `common/src/lib.rs:259`).
- Reported: `middle_id` and `embed` share `anchored_at_first_corner` (`PLAN.md:192-194`, `common/src/lib.rs:274-281`, `common/src/lib.rs:430-435`).
- Reported: test 4 was added to check the layout against the drawing, and test 14 was added after the fact (`PLAN.md:195-197`, `PLAN.md:348-349`, `common/src/lib.rs:484`, `common/src/lib.rs:659`, `T85`).
- Reported: test 10 first asserted that two anchors leave two transforms, which is false for both inputs, so it now uses a synthetic diagonal pair (`PLAN.md:336-341`, `common/src/lib.rs:595-598`, `T54`, `T60`).
- Reported: the search runs over all of D4, and the binary now prints the Part 2 answer (`PLAN.md:342-347`, `common/src/lib.rs:325-337`, `airfield/src/main.rs:14-16`).
- Reported: `walk` "grew a `line.len() < g.len()` guard" against a runaway walk (`PLAN.md:190-191`).
- Unreported: the validation `is_valid_embedding` runs only under `debug_assert!`, and without the `pos` table the plan describes (`PLAN.md:62-67`, `PLAN.md:90-94`, `common/src/lib.rs:285-313`, `common/src/lib.rs:392`, `common/src/lib.rs:433`).
- Unreported: `position_of` panics through `assert!` and `assert_eq!` when a light is missing or no unique orientation fits, so its `Option` is always `Some`; the plan says zero fits return `None` (`PLAN.md:259-260`, `PLAN.md:274-275`, `common/src/lib.rs:386-401`, `common/src/lib.rs:416-421`, `common/src/lib.rs:426`).
- Unreported: the Part 2 self-test says the first run went `13 passed → 8 passed; 4 failed`, but the run had 12 tests, 8 passed and 4 failed (`PLAN.md:315-317`, `T45`).
- Unreported: the guard the self-test reports is absent from the code (`PLAN.md:190-191`, `common/src/lib.rs:208-217`).

### Gaps

- The plan does not say whether a missing anchor or a failed fit is an `Option` or a panic; the build mixes both (`PLAN.md:274-275`, `common/src/lib.rs:395-401`).
- The plan does not say how the tests read the real input; the build chose `include_str!` on `../input.txt` (`PLAN.md:143`, `common/src/lib.rs:441`).
- The plan does not say how many anchors a call may pass; `position_of` demands at least 3 and the matcher accepts any number (`PLAN.md:253-260`, `common/src/lib.rs:386-389`, `common/src/lib.rs:358`).
- The plan names `exactly_one` without noting the toolchain lacks it (`PLAN.md:75-77`, `common/src/lib.rs:203`).
- The plan wrote a placeholder answer `13,66` before any code ran; the real value was filled in later (`T29`, `T60`, `PLAN.md:303-304`).

## Cues

- The manual lists some lights only as neighbours, so 104 of 1681 lights head no line, and the node set is every ID on either side (`PLAN.md:44-47`).
- A grid has a local test for "straight on": two neighbours of a light are opposite when they share one common neighbour, and perpendicular when they share two (`PLAN.md:19-24`).
- Part 1 fixed the layout only up to the 8 symmetries of the square, and the three anchors supply the missing choice (`PLAN.md:208-213`).
- The example's anchors are 1 apart and root 5 apart, and the transform is a reflection, which the transcript works out by hand before planning (`T13`, `PLAN.md:269-270`, `PLAN.md:276-278`).

## Design decisions

- **Embed by walking straight lines.** Rows and columns are found as maximal straight walks, so the layout is built from adjacency alone, with no distance fields (`PLAN.md:26-31`, `common/src/lib.rs:196-217`).
- **Match differences, not points.** A matrix survives if it carries `p_i - p_0` onto `T_i - T_0`, so the unknown translation never enters (`PLAN.md:219-223`, `common/src/lib.rs:350-371`, `T13`).
- **Generate the 8 matrices.** `dihedrals()` builds them from swap and sign loops so none can be mistyped or left out (`PLAN.md:245-247`, `common/src/lib.rs:323-340`).
- **Derive positions on demand.** No `Placement` structure is added; the oriented position comes from `cell_of` plus the matrix and translation, so Part 1 stays the single source of truth (`PLAN.md:248-251`, `common/src/lib.rs:373-377`, `common/src/lib.rs:422-426`).
- **Require a unique fit and non-collinear anchors.** `position_of` asserts a non-zero cross product and exactly one surviving matrix (`PLAN.md:259-260`, `PLAN.md:272-273`, `common/src/lib.rs:402-421`).
- **Cross-check without the orientation code.** Test 14 compares BFS hop counts from light [puzzle example removed] to the three anchors with the Manhattan distances from `[answer]`. It was added because the thinking found a check that shares no code with the matrix search (`PLAN.md:329-332`, `common/src/lib.rs:659-668`, `T84`, `T85`).
- **Red first, in Rust.** No Python was available, so the exploration was done as tests against `todo!()` stubs (`T33`, `T34`, `T45`).

## Alternatives

- **A Python check of the geometry.** The transcript tried it first and found no `python3`, so it moved the check into Rust tests (`T29`, `T31`, `T33`).
- **Two anchors only.** The thinking notes that two anchors fix the rigid motion up to a mirror and that the third settles it. It also finds that for both inputs two anchors already suffice, so the third is a consistency check there (`PLAN.md:218-223`, `PLAN.md:336-341`, `T60`).
- **Four rotations only.** The plan searches all of D4, since the layout may be a mirror image of the grid and the local `y` direction is a convention (`PLAN.md:276-278`, `PLAN.md:342-345`).
- **Anchor-derived positions.** The plan says it never re-derives positions from the anchors but transforms the validated layout (`PLAN.md:225-228`).

## Departures

- The validation runs only in debug builds, and `walk` has no guard, against what the plan and self-test say (`common/src/lib.rs:392`, `common/src/lib.rs:433`, `common/src/lib.rs:208-217`, `PLAN.md:90-94`, `PLAN.md:190-191`).
- `position_of` panics instead of returning `None` (`common/src/lib.rs:416-421`, `PLAN.md:274-275`).
- Test 10 changed its second half after the run showed the first claim false (`common/src/lib.rs:595-598`, `PLAN.md:336-341`, `T54`).

## Tests and self-test

- Red first: 12 tests, 8 pass and 4 fail on `todo!()` stubs (`T45`).
- All 14 tests pass with no warnings (`T105`, `T137`, `PLAN.md:319-320`).
- The binary prints exactly `[answer]\n`, 6 bytes, about 22 ms through cargo and 2 ms directly (`T105`, `PLAN.md:321-324`).
- The answer is checked three ways: the unique orientation lands lights 1, 2 and 3 on their anchors with unit wires (test 11), each of the four corners gives the same coordinates (test 12), and BFS hops of 29, 18 and 33 equal the Manhattan distances (test 14) (`PLAN.md:326-332`, `common/src/lib.rs:602-668`).
- The local coordinates of lights 1, 2, 3 and [puzzle example removed] and the hand check of the matrix `[[0,-1],[-1,0]]` are in the transcript (`T59`, `T60`).

## Limits

- The Part 1 build is not in this transcript. Its self-test claims, such as the red-then-green order and the `walk` guard, rest on the plan text alone (`PLAN.md:162-197`). The transcript's first read of `lib.rs` is cut, so it does not show whether the guard was ever in the code (`T10`).
- The input file was missing from the workspace and was copied back before the first test run (`T19`, `T22`, `T23`).
- Not every thinking entry is complete; some are truncated in the transcript (`T13`, `T60`).
- The catalog version is not in the evidence, so the front matter marks it unrecorded.
