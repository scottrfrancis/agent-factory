---
principle: "shortest wildcard-compatible period"
category: "string processing"
catalog_version: 1
principle_part2: "smallest feasible period by early-abort residue scan"
category_part2: "string processing"
---

# Decision record: rig-c, day 4, parts 1 and 2

## Plan check

### Sections

- Approach: followed. A length `p` is feasible iff every residue class holds at most one known colour, tested as "`p` divides no distance between two different known colours" (`PLAN.md:10-25`, `common/src/lib.rs:58-87`). At Part 2 the plan promotes the residue scan to the main path and keeps the divisor form as the oracle (`PLAN.md:118-125`, `common/src/lib.rs:114-116`, `common/src/lib.rs:125-148`).
- Input: departed. The plan says non-alphabet bytes, with `\r` as the example, are rejected (`PLAN.md:32-33`). The code trims trailing whitespace including `\r`, then asserts on any other bad byte (`common/src/lib.rs:25-33`). The Part 2 parser follows its plan: it drops all whitespace and asserts the rest (`PLAN.md:112-117`, `common/src/lib.rs:101-111`).
- Data structures: followed. `conflict_dist: Vec<bool>` of length `n`, a `Vec<usize>` of known positions and a `u64` total (`PLAN.md:39-43`, `common/src/lib.rs:66-67`, `common/src/lib.rs:90-95`). The Part 2 scan keeps one `Option<u8>` per class walk (`common/src/lib.rs:132`).
- Algorithm: followed, cost included. Part 1 marks `conflict_dist[j - i]` for each differing pair and returns the first `p` with no flagged multiple (`PLAN.md:47-53`, `common/src/lib.rs:66-86`). Part 2 walks each residue class and abandons `p` at the first clash (`PLAN.md:118-125`, `common/src/lib.rs:130-146`). The plan's Part 2 cost is O(p*·n) worst case, 3.9·10⁷ probes, and about 2·10⁵ on the real input (`PLAN.md:121-124`). The loops have that shape (`common/src/lib.rs:130-144`). The plan's Self-test puts the release binary near 1 ms (`PLAN.md:195-198`).
- Edge cases: followed. Fully illegible, truncated periods, a gap that hides a clash (`r?r?v`), single character, blank lines, and for Part 2 whitespace removal, a join that creates a conflict, an all-wildcard document and the empty document (`PLAN.md:62-71`, `PLAN.md:136-144`, `common/tests/day04.rs:37`, `common/tests/day04.rs:22`, `common/tests/day04.rs:79`, `common/tests/day04.rs:47`, `common/tests/day04.rs:190`, `common/tests/day04.rs:200`, `common/tests/day04.rs:206`).

### Planned tests

The plan lists 16 Part 1 inputs and 9 Part 2 rows (`PLAN.md:78-86`, `PLAN.md:90-100`, `PLAN.md:148-158`). All 25 are found. The suite passed 25 plus 1 binary test in the transcript (`T97`). In this evidence copy the integration file does not compile, because `include_str!("../../input.txt")` needs an input file that is not stored in the crate (`common/tests/day04.rs:7`). The results below rest on `T97`.

[puzzle example removed]
- 6-line example total 16: found, pass (`PLAN.md:86`, `common/tests/day04.rs:42`).
- `r` → 1: found, pass (`PLAN.md:92`, `common/tests/day04.rs:47`).
- `??` → 1: found, pass (`PLAN.md:93`, `common/tests/day04.rs:52`).
- `ro` → 2: found, pass (`PLAN.md:94`, `common/tests/day04.rs:57`).
- `rrrr` → 1: found, pass (`PLAN.md:95`, `common/tests/day04.rs:62`).
- `roror` → 2: found, pass (`PLAN.md:96`, `common/tests/day04.rs:62`).
- `rorov` → 5: found, pass (`PLAN.md:97`, `common/tests/day04.rs:68`).
- `r?r` → 1: found, pass (`PLAN.md:98`, `common/tests/day04.rs:73`).
- `r?r?v` → 3: found, pass (`PLAN.md:99`, `common/tests/day04.rs:79`). The plan's first draft used `s`, which is not a colour, and became `v`.
- `b??b??b` → 1: found, pass (`PLAN.md:100`, `common/tests/day04.rs:73`).
- Part 2 example document → 16: found, pass (`PLAN.md:150`, `common/tests/day04.rs:172`).
[puzzle example removed]
[input removed]
- `rr\noo` → 4: found, pass (`PLAN.md:154`, `common/tests/day04.rs:190`).
- `?\n?\n?` → 1: found, pass (`PLAN.md:155`, `common/tests/day04.rs:200`).
- `rr??\n?y?b` → 8: found, pass (`PLAN.md:156`, `common/tests/day04.rs:200`).
- `parse_giant_barcode("[puzzle example removed]\n")` → `rro???g`: found, pass (`PLAN.md:157`, `common/tests/day04.rs:163`).
- Real input is one barcode of 20 000 with minimum [answer] and both methods agreeing: found, pass (`PLAN.md:158`, `common/tests/day04.rs:212`).

### Added tests

- `parsing_yields_one_barcode_per_line`: pass, not in the plan and not counted in its self-test (`common/tests/day04.rs:84`).
- `oracle_agrees_on_every_short_barcode`: pass, divisor rule against residue scan on all 9 840 barcodes of length 1 to 8 over `r`, `o`, `?` (`common/tests/day04.rs:96`, `PLAN.md:183-185`).
- `oracle_agrees_on_the_real_input`: pass, the same comparison on all 4006 real lines, with [answer] pinned (`common/tests/day04.rs:124`, `PLAN.md:185-187`).
- `part2_empty_document`: pass. The plan names the empty document as an edge case but not as a test row (`PLAN.md:144`, `common/tests/day04.rs:206`).
- `binary_prints_the_answer_alone`: pass, spawns the binary and checks stdout is exactly `[answer]\n` (`day04/tests/run.rs:6`, `PLAN.md:186-188`, `T97`).

### Departures

- Reported: `min_for(&[u8])` split out of `min_instructions(&str)` (`PLAN.md:202-203`, `common/src/lib.rs:49-51`, `common/src/lib.rs:58`).
- Reported: `min_for_scan`, made in Part 1 as an oracle, is the Part 2 main path, and its doc comment says so (`PLAN.md:204-206`, `common/src/lib.rs:114-125`).
- Reported: `parse_giant_barcode` filters all ASCII whitespace and asserts, as `parse_barcode` does, instead of returning a `Result` (`PLAN.md:207-209`, `common/src/lib.rs:101-111`).
- Reported: a copy of the input at the workspace root, read by the binary from its working directory and by the tests through `include_str!` (`PLAN.md:210-213`, `common/tests/day04.rs:7`).
- Reported: three tests beyond the plan's lists, the two oracle tests and the binary test (`PLAN.md:183-188`).
- Reported: the Part 1 test with `s` became `r?r?v` (`PLAN.md:188-189`, `common/tests/day04.rs:79`).
- Unreported: `parse_barcode` trims `\r` where the plan says it is rejected (`PLAN.md:32-33`, `common/src/lib.rs:26`).
- Unreported: `parsing_yields_one_barcode_per_line` is an added test that the self-test does not count (`PLAN.md:183-188`, `common/tests/day04.rs:84`).
- Unreported: `part2_empty_document` is an added test that the self-test does not count (`PLAN.md:183-188`, `common/tests/day04.rs:206`).
- Unreported: the plan says the Part 2 scan needs O(p) extra space (`PLAN.md:124`). The code keeps one `Option<u8>` and walks each class by stride, so its extra space is constant (`common/src/lib.rs:130-144`).

### Gaps

- The plan says "an error" for bad bytes but not whether that is a `Result` or a panic (`PLAN.md:32-33`).
- The plan does not say where `input.txt` lives or how a test reads it. The builder chose the workspace root and `include_str!` (`PLAN.md:29`, `PLAN.md:210-213`).
- The plan gives no alphabet or size for an exhaustive oracle check. The builder chose `r`, `o`, `?` up to length 8 (`PLAN.md:20-25`, `common/tests/day04.rs:96-120`).
- The plan names the scan as an alternative to the divisor form, but at Part 1 does not say it would stay in the code as an oracle. At Part 2 it changes which one is primary (`PLAN.md:56-58`, `PLAN.md:118-125`).

## Cues

- Positions are tied exactly when `p` divides their distance, so the test can be stated over pairs (`PLAN.md:12-15`).
- At Part 2 the document is one barcode of 20 000, of which 6 599 are known (`PLAN.md:104-108`). Positions on different lines now constrain each other, so the answer is not recoverable from Part 1's values: `rr` and `oo` score 1 + 1 for Part 1 and need 4 joined (`PLAN.md:115-117`).
- The rig measured both methods on the real barcode before it wrote the Part 2 plan. The pair method took about 46 ms and the scan about 100 µs (`T18`, `T19`).
- Feasibility is monotone only along divisibility, not along the natural order, so the answer cannot be found by bisection (`PLAN.md:128-132`).

## Design decisions

- At Part 2 make the early-abort residue scan the main path and demote the divisor form to an oracle. The plan's reason is cost: the scan touches each position at most once per candidate and aborts at the first clash (`PLAN.md:118-125`, `T19`).
- Keep the pair/divisor form `min_for` and require it to agree with the scan on the real giant barcode (`PLAN.md:158`, `common/tests/day04.rs:219`).
- Scan `p` upward and stop at the first hit (`PLAN.md:128-132`, `common/src/lib.rs:130-146`).
- Parse the document by dropping every ASCII whitespace byte and asserting the rest (`PLAN.md:112-117`, `common/src/lib.rs:101-111`).
- Pin Part 1's total, [answer], as a regression guard (`PLAN.md:185-187`, `common/tests/day04.rs:137`).

## Alternatives

- Keep the divisor form as the Part 2 primary. At 6 599 known positions it enumerates 2.2·10⁷ pairs, about 46 ms. The plan set it aside as the slower method and kept it as the oracle (`PLAN.md:118-121`, `T19`).
- Binary search on `p`. Set aside because feasibility is not monotone in the natural order (`PLAN.md:128-132`).
- Compare each position only with the one `p` before it. Set aside because a clash across a `?` is missed (`PLAN.md:67-69`).
- A Python cross-check. Python was missing, so the probe moved into Rust (`T11`, `T17`).

## Departures

- The code departs from the plan at the Part 1 `\r` rule and in three places the self-test reports or omits: the split of `min_for`, the promotion of the scan, and the test counts (`PLAN.md:32-33`, `PLAN.md:202-209`, `common/src/lib.rs:26`).
- The plan was written after scratch probes, not before them. The probe programs at `T17` and `T26` ran before the plan edit at `T30` (`T17`, `T26`, `T30`).

## Tests and self-test

- Red for Part 2: the new tests failed to build because `giant_min_instructions` and `parse_giant_barcode` did not exist (`PLAN.md:169-172`, `T43`).
- Green: 25 passed in the library-side integration suite and 1 in the binary suite (`T97`).
- `cargo run --release` printed `[answer]` and nothing else, checked byte by byte (`T97`, `PLAN.md:191-193`). The release binary took about 1 ms (`PLAN.md:195-198`).
- Part 1's total, [answer], is asserted in the suite (`common/tests/day04.rs:137`).

## Limits

- The integration tests cannot be rerun from this crate as stored, because `input.txt` is absent (`common/tests/day04.rs:7`). Their results rest on `T97`.
- The transcript shows the plan wavering on which method is primary (`T19`). It does not show anything beyond the plan's cost argument that settled it.
- Timings of 46 ms and 100 µs come from the rig's own probes and are quoted from `T18` and `PLAN.md:119-123`. The probe programs are not in the crate.
- The record writer cannot see the model behind `coder`; no claim here depends on it.
- The `catalog_version` is not stated in the rig's evidence. The value `1` is the record writer's assumption.
