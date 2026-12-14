---
principle: top-k selection by frequency counting
category: sorting and selection
catalog_version: unrecorded
principle_part2: bottom-k selection by frequency counting
category_part2: sorting and selection
---

# Decision record: rig-e, day 1, Parts 1 and 2

## Plan check

### Sections

- Approach: departed (unreported, minor). The plan says the ranking function is parameterised on `k` and on the ID type (`PLAN.md:17`, `PLAN.md:19`); the code is parameterised on `k` only and fixed to `u64` (`common/src/lib.rs:32`, `common/src/lib.rs:44`). The rest follows: count in a hash map, rank by a full sort, and in Part 2 flip the direction (`PLAN.md:14`, `PLAN.md:124`, `common/src/lib.rs:34`, `common/src/lib.rs:46`).
- Input: followed. Lines, trim, skip blanks, `u64`, `expect` on a bad line (`PLAN.md:24`, `PLAN.md:26`); `parse_ids` is that (`common/src/lib.rs:9`, `common/src/lib.rs:14`).
- Data structures: followed. `Vec<u64>`, `FxHashMap<u64, u32>` and a `Vec<(u64, u32)>` (`PLAN.md:31`, `PLAN.md:33`, `PLAN.md:35`); the code has all three (`common/src/lib.rs:19`, `common/src/lib.rs:20`, `common/src/lib.rs:33`, `common/Cargo.toml:7`).
- Algorithm: followed, cost included, with one structural gap. A count at O(n), a collect at O(d) and a sort at O(d log d), for O(n + d log d) in total, unchanged in Part 2 (`PLAN.md:40`, `PLAN.md:45`, `PLAN.md:49`, `PLAN.md:127`); the sorts are one `sort_unstable_by` per direction (`common/src/lib.rs:34`, `common/src/lib.rs:46`). The plan says Part 2 shares "the same count-then-rank helper" (`PLAN.md:129`, `PLAN.md:130`); only the counting is shared, and the rank step is copied (`common/src/lib.rs:19`, `common/src/lib.rs:44`).
- Edge cases: followed. Ties broken deterministically, fewer than `k` IDs multiplies all, empty input gives 1, blanks trimmed (`PLAN.md:57`, `PLAN.md:62`, `PLAN.md:64`, `PLAN.md:132`, `PLAN.md:134`); the code multiplies via `take(k)` and `product()` (`common/src/lib.rs:36`, `common/src/lib.rs:48`) and tests the empty and short cases (`common/src/lib.rs:101`, `common/src/lib.rs:106`, `common/src/lib.rs:134`, `common/src/lib.rs:139`).

### Planned tests

- Part 1 puzzle example gives [puzzle example removed]: found as `puzzle_example`, passed (`PLAN.md:71`, `common/src/lib.rs:80`, `T31`).
- Part 1 tie-break pinned with `[10, 10, 20, 20, 30]`: found as `tie_break_is_higher_id`, passed (`PLAN.md:75`, `common/src/lib.rs:94`, `T31`).
- Fewer distinct than `k` gives 63: found as `fewer_distinct_than_k`, passed (`PLAN.md:80`, `common/src/lib.rs:101`, `T31`).
- Parsing with blanks and leading spaces: found as `parsing_skips_blanks_and_whitespace`, passed (`PLAN.md:82`, `common/src/lib.rs:112`, `T31`).
- End-to-end on the assembled example through `parse_ids`: found as `example_ids_directly`, passed, but it builds the `Vec` directly and bypasses `parse_ids` (`PLAN.md:84`, `PLAN.md:85`, `common/src/lib.rs:86`, `T31`).
- Part 2 puzzle example gives [puzzle example removed]: found as `part2_puzzle_example`, passed (`PLAN.md:139`, `common/src/lib.rs:120`, `T31`).
- Part 2 tie-break, two assertions giving 200: found as `part2_tie_break_lowest_id_first`, passed (`PLAN.md:141`, `common/src/lib.rs:126`, `T31`).
- Part 2 fewer distinct than `k` gives 63: found as `part2_fewer_distinct_than_k`, passed (`PLAN.md:145`, `common/src/lib.rs:134`, `T31`).
- Part 2 empty input gives 1: found as `part2_empty_input_product_is_one`, passed (`PLAN.md:146`, `common/src/lib.rs:139`, `T31`).

### Added tests

- `empty_input_product_is_one`, Part 1: covers `top_k_product(&[], 3)` and `parse_ids` of blanks; the plan lists no such test for Part 1; passed (`PLAN.md:99`, `PLAN.md:101`, `common/src/lib.rs:106`, `T31`).

### Departures

- Reported: Part 1 added one test beyond the five listed, and says the structure is as planned (`PLAN.md:99`, `PLAN.md:102`).
- Reported: Part 2 factored out `count_by_id`, "as planned", and says there are no other departures (`PLAN.md:116`, `PLAN.md:118`, `common/src/lib.rs:19`).
- Reported: `input.txt` was copied from `/puzzle` into `/work` (`PLAN.md:109`, `PLAN.md:111`, `T38`).
- Unreported: the plan's "parameterised on the ID type" is not in the code (`PLAN.md:18`, `PLAN.md:19`, `common/src/lib.rs:32`).
- Unreported: the plan says Part 2 shares a count-then-rank helper, but the two sorts are separate copies (`PLAN.md:129`, `PLAN.md:130`, `common/src/lib.rs:34`, `common/src/lib.rs:46`). `T21` names a shared rank helper as an option and takes the simpler route.
- Unreported: the Part 1 tie test uses data in which both tied IDs are selected, so it passes under either tie rule (`PLAN.md:75`, `PLAN.md:78`, `common/src/lib.rs:98`). The Part 2 tie test does separate the rules (`common/src/lib.rs:129`, `common/src/lib.rs:131`).
- Unreported: the plan's end-to-end test is meant to go through `parse_ids`, and the code's test does not (`PLAN.md:84`, `common/src/lib.rs:88`).

### Gaps

- The plan does not name the Rust edition; the crate uses 2024 and the workspace resolver is 3 (`common/Cargo.toml:4`, `T9`).
- The plan does not say what `k = 0` does; the code yields an empty product of 1 (`PLAN.md:64`, `common/src/lib.rs:36`).
- The plan does not say where `input.txt` sits; the build copied it into `/work` (`PLAN.md:92`, `T38`).

## Cues

- The rig counted the real input in the shell and saw 640 and 741 once, 335 twice, then 3, and so judged the cutoff unambiguous (`T36`, `PLAN.md:113`, `PLAN.md:115`).
- It noted that the two count-1 IDs are both needed, so the order inside the tie cannot matter on the real input (`T36`).
- It chose ascending ID for the bottom ranking as "the natural deterministic choice", although Part 1 used descending (`T11`, `PLAN.md:125`, `PLAN.md:126`).

## Design decisions

- Rank all distinct IDs with a full sort, since the distinct count is small: "cheap and simpler than a dedicated selection algorithm" (`PLAN.md:15`, `PLAN.md:17`).
- Add `bottom_k_product` beside `top_k_product`, with the same signature, and return `u64` with no `Option` (`PLAN.md:129`, `common/src/lib.rs:32`, `common/src/lib.rs:44`).
- Define short and empty inputs as products over what exists, with 1 for none (`PLAN.md:62`, `PLAN.md:64`, `common/src/lib.rs:31`).
- Break ties by descending ID for the top and ascending ID for the bottom (`PLAN.md:44`, `PLAN.md:125`, `common/src/lib.rs:34`, `common/src/lib.rs:46`).
- Use `FxHashMap` with `u32` counts (`PLAN.md:33`, `common/src/lib.rs:19`).

## Alternatives

- A dedicated selection algorithm is set aside for a full sort (`PLAN.md:16`, `PLAN.md:17`).
- A shared rank helper is named in the thinking and not built (`T21`, `common/src/lib.rs:44`).
- Counting while parsing is noted as possible and not taken (`PLAN.md:32`).

## Departures

- The unreported departures are the missing ID-type parameter, the unshared rank step, the non-separating Part 1 tie test, and the end-to-end test that skips `parse_ids` (see Plan check).
- The first Part 2 implementation edit failed because the old text had been mistyped, and was redone (`T24`, `T25`, `T26`).
- Stale wording remains: the plan title and the library's module doc still say Part 1 (`PLAN.md:8`, `common/src/lib.rs:1`).

## Tests and self-test

- Red: the Part 2 tests failed to compile with five `E0425` errors (`T20`, `PLAN.md:106`, `PLAN.md:107`).
- Green: 10 tests passed (`T31`, `PLAN.md:106`).
- The release binary printed `[answer]` plus a newline, checked with `od -c`, at 0.38 s including startup (`T39`, `PLAN.md:109`, `PLAN.md:112`).
- The shell check gave 640 ×1, 741 ×1, 335 ×2 and the same product (`T35`, `PLAN.md:113`, `PLAN.md:115`).
- Run record: 134 lines of code, 124,167 tokens, 38.4 s wall time, suite passed, answer [answer] ([record](../../../records/day-01-part-2-i23-rig-e-r1.jsonl)).

## Limits

- The record's model-time field is 0.0, so only wall time is quoted ([record](../../../records/day-01-part-2-i23-rig-e-r1.jsonl)).
- The transcript does not show why the build kept the rank step unshared beyond `T21`.
- The Part 1 transcript is not in the evidence, so Part 1 claims rest on the plan's self-test (`PLAN.md:87`, `PLAN.md:102`).
- The `catalog_version` is not in the evidence, so it is marked unrecorded.
