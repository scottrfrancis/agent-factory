---
principle: graph center by minimum eccentricity (all-pairs BFS)
category: graph search
catalog_version: unrecorded
principle_part2: grid embedding via BFS distances from two corners, then matching one of 8 isometries
category_part2: geometry
---

# Day 6 decision record: rig-a

## Plan check

### Sections

- **Approach: followed.** The plan names the middle light as the node of least eccentricity and, for Part 2, an embedding from two corners followed by a match of the 8 symmetries (`PLAN.md:11-16`, `PLAN.md:49-53`). The code does both: `middle_light` takes the minimum of `eccentricity` (`common/src/lib.rs:40-46`), `local_coords` embeds (`common/src/lib.rs:67-95`) and `locate` orients and maps the target (`common/src/lib.rs:120-127`).
- **Input: followed.** One `ID-A,B,C` line is split on the first `-`, both directions are added, and IDs get dense indices in order of first appearance (`PLAN.md:19-22`). The parser does this and sorts and dedups each list (`common/src/lib.rs:9-34`).
- **Data structures: departed.** The plan names a `HashMap<u32, usize>` and a `dist` vector "reused per source" (`PLAN.md:25-27`). The code uses `FxHashMap` (`common/src/lib.rs:1`, `common/src/lib.rs:11`) and `bfs` allocates a fresh `dist` on every call (`common/src/lib.rs:50`). `Graph { ids, adj }` and the `VecDeque` queue are as planned (`common/src/lib.rs:4-7`, `common/src/lib.rs:51`).
- **Algorithm: followed.** Part 1 is one BFS per node and an argmin (`PLAN.md:30-33`, `common/src/lib.rs:36-46`). Part 2 is two BFS runs and the closed form `x = (d0-d1+m)/2`, `y = (d0+d1-m)/2` (`PLAN.md:55-59`, `common/src/lib.rs:80-94`), then a first-match search over 8 signed permutation matrices (`PLAN.md:61-64`, `common/src/lib.rs:101-118`). The cost statements, N BFS runs of about 8M steps for Part 1 and O(N+E) for the embedding, hold for this code (`PLAN.md:33`, `PLAN.md:59`, `common/src/lib.rs:42-44`, `common/src/lib.rs:82-86`). The binary runs only the Part 2 path (`day06/src/main.rs:1-4`).
- **Edge cases: followed.** Blank lines are skipped and tokens trimmed (`PLAN.md:36-38`, `common/src/lib.rs:20-23`). A 1x1 grid returns `(0,0)` (`PLAN.md:39`, `common/src/lib.rs:77-79`). A missing orientation panics (`PLAN.md:71-72`, `common/src/lib.rs:124`).

### Planned tests

- `example_middle` (plan test 1, `PLAN.md:43`): found, passes (`common/src/lib.rs:140`, `T16`).
- `example_parse` (plan test 2, `PLAN.md:44`): found, passes (`common/src/lib.rs:145`, `T16`).
- `example_eccentricity` (plan test 3, `PLAN.md:45`): found, passes (`common/src/lib.rs:153`, `T16`).
- `dedup_edges` (plan test 4, `PLAN.md:46`): found, passes (`common/src/lib.rs:160`, `T16`).
- `example_locate` (plan test 5, `PLAN.md:75`): found, passes; it fails first against the stub (`common/src/lib.rs:167`, `T13`, `T16`).
- `example_local_coords` (plan test 6, `PLAN.md:76-77`): found, passes; red first (`common/src/lib.rs:172`, `T13`, `T16`).
- `identity_placement` (plan test 7, `PLAN.md:78-79`): found, passes; red first (`common/src/lib.rs:189`, `T13`, `T16`).
- `rotated_placement` (plan test 8, `PLAN.md:80`): found, passes; red first (`common/src/lib.rs:194`, `T13`, `T16`).

### Added tests

- None. The suite holds the 8 planned tests and no more (`common/src/lib.rs:139-196`, `T16`).

### Departures

- Reported: `eccentricity` now calls the shared `bfs` (`PLAN.md:87-88`, `common/src/lib.rs:36-38`).
- Reported: `orient` returns the matrix as a row-major `[i64; 4]` with the translation (`PLAN.md:88`, `common/src/lib.rs:101`).
- Reported: `input.txt` was copied from `/puzzle/input.txt` (`PLAN.md:85`, `T21`).
- Unreported: the plan says `HashMap` and a reused `dist` (`PLAN.md:25-27`); the code has `FxHashMap` and a new `dist` per BFS (`common/src/lib.rs:11`, `common/src/lib.rs:50`). The self-test says "none of substance" (`PLAN.md:87`).
- Unreported: the plan says `n = isqrt(N)`; the code takes a float square root and corrects it by loops, and it asserts a square count (`PLAN.md:55`, `common/src/lib.rs:69-76`).
- Unreported: `orient` returns the first fitting matrix and never checks that lights 1, 2 and 3 are non-collinear, which the plan only assumes "in practice" (`PLAN.md:63-64`, `common/src/lib.rs:109-117`).

### Gaps

- The plan does not say how to compute the integer square root or what to do when N is not a square (`PLAN.md:55`); the build asserts (`common/src/lib.rs:76`).
- The plan does not say what to do when the anchors are collinear and several matrices fit; it returns the first (`PLAN.md:63-64`, `common/src/lib.rs:109`).
- The plan does not say whether `x` is the column or the row for the example check. Only a test comment fixes `x=column, y=row` (`PLAN.md:78`).
- The plan does not say what a malformed line does; the code panics with `expect` (`common/src/lib.rs:21-24`).
- The plan leaves the choice of corner open, "any node of degree 2", and the adjacent-corner search to the builder (`PLAN.md:56-58`, `common/src/lib.rs:81-85`).

## Cues

- The graph is an n x n grid with scrambled labels, so the plan reads the middle light as the unique node of least eccentricity, whose value in a grid is `max(r,n-1-r)+max(c,n-1-c)` (`PLAN.md:11-14`).
- Part 2 asks for real coordinates after "the 8 grid symmetries plus translation", and the example's 1 and 3 land 1 apart, so the plan fixes unit spacing (`PLAN.md:50-53`).
- The example puts light 7 at [puzzle example removed] by a reflection, so the plan checks all 8 matrices (`PLAN.md:75`, `common/src/lib.rs:103-108`).

## Design decisions

- **Reuse part 1's BFS.** The BFS was pulled out of `eccentricity` so Part 2 could share it (`PLAN.md:57`, `PLAN.md:87`, `common/src/lib.rs:36-38`, `T18`).
- **Embed from two adjacent corners.** With c0 at `(0,0)` and c1 at `(m,0)`, `d0 = x+y` and `d1 = (m-x)+y`, so one pass over the nodes gives every coordinate (`PLAN.md:58-59`, `common/src/lib.rs:88-94`).
- **Fit by trial.** Eight candidates are cheap, and the third light checks the second (`PLAN.md:61-64`, `common/src/lib.rs:112-115`).
- **Test only the small example.** All 8 planned tests run on the 3x3 example or on placements derived from its drawing; none reads the real input (`PLAN.md:42-47`, `PLAN.md:74-80`).
- **Test-first.** The stubs were written, the 4 new tests failed, then the code went in (`T12`, `T13`, `T15`, `T16`).

## Alternatives

The evidence shows no alternative weighed. The plan mentions only the all-pairs search for the middle and its cost (`PLAN.md:15-16`, `PLAN.md:33`), and the withheld thinking entries hide any comparison (`T3`, `T6`, `T17`, `T20`).

## Departures

- The build departs from the plan in its hash map, the BFS buffer and the square root (see `Plan check`, Departures; `common/src/lib.rs:11`, `common/src/lib.rs:50`, `common/src/lib.rs:69-76`).
- The binary no longer prints the Part 1 answer (`day06/src/main.rs:1-4`, `T21`).

## Tests and self-test

- All 8 tests pass: 4 from Part 1 and 4 for Part 2 (`T16`, `PLAN.md:83-84`).
- The binary prints `[answer]` and nothing else, in about 1 ms (`T16`, `PLAN.md:85-86`, `day06/src/main.rs:3-4`).
- After the `bfs` refactor the suite still passes and the output is unchanged (`T19`).
- No test reads the real input; the real answer is checked only by the binary's output (`common/src/lib.rs:129-197`, `T16`).

## Limits

- Every thinking entry is withheld, so the reasons for the corner formula, the choice of eccentricity and the rejection of alternatives are inferred from the plan alone (`T3`, `T6`, `T17`, `T20`).
- The transcript does not show when the Part 2 text entered `PLAN.md`; it is already present at `T10`, and `T11` says it was written.
- The transcript shows no check that the answer `[answer]` is right beyond the run itself (`T16`).
- The catalog version is not in the evidence, so the front matter marks it unrecorded.
