---
principle: frequency counting with top-k selection
category: sorting and selection
catalog_version: unrecorded
principle_part2: frequency counting with bottom-k selection
category_part2: sorting and selection
---

# Decision record: rig-b, day 1, Parts 1 and 2

## Plan check

### Sections

- Approach: followed. Count with a hash map, select k = 3 by count and refuse to answer when the third and fourth counts are equal (`PLAN.md:12`, `PLAN.md:14`); Part 2 keeps that and only changes the end of the ranking (`PLAN.md:94`). `select_by_count` takes a `CountOrder` and returns an error on a boundary tie (`common/src/lib.rs:31`, `common/src/lib.rs:41`, `common/src/lib.rs:53`).
- Input: followed. `lines`, trim, skip blanks, parse `u64`, with an error naming the bad line (`PLAN.md:21`, `PLAN.md:24`); `parse_ids` is that function (`common/src/lib.rs:8`).
- Data structures: followed. `Vec<u64>`, `FxHashMap<u64, usize>` and a sorted `Vec<(u64, usize)>` (`PLAN.md:31`, `PLAN.md:32`, `PLAN.md:33`); all three are in the code (`common/src/lib.rs:22`, `common/src/lib.rs:42`, `common/Cargo.toml:7`). Part 2 adds the `CountOrder` enum to the plan and the code (`PLAN.md:102`, `common/src/lib.rs:31`).
- Algorithm: followed, cost included. A full sort at O(d log d) with d = 500, now inside `select_by_count`, with `top_k` and `bottom_k` as thin wrappers (`PLAN.md:42`, `PLAN.md:107`, `PLAN.md:108`, `PLAN.md:110`); the sort is one `sort_unstable_by_key` per order (`common/src/lib.rs:44`, `common/src/lib.rs:45`) and the wrappers are two lines each (`common/src/lib.rs:65`, `common/src/lib.rs:70`).
- Edge cases: followed. CRLF and blanks, a tie inside the selected three, a tie across the boundary, too few IDs, a bad line (`PLAN.md:58`, `PLAN.md:60`, `PLAN.md:62`, `PLAN.md:65`, `PLAN.md:66`, `PLAN.md:116`); each has a branch or a test (`common/src/lib.rs:47`, `common/src/lib.rs:53`, `common/src/lib.rs:111`, `common/src/lib.rs:147`).

### Planned tests

- Part 1 puzzle example gives [puzzle example removed]: found as `example_part1`, passed (`PLAN.md:73`, `common/src/lib.rs:92`, `T25`).
- Example top three `[57, 43, 76]`: found as `example_top_three`, passed (`PLAN.md:77`, `common/src/lib.rs:97`, `T25`).
- Counts 57→6 down to 55→1: found as `example_counts`, passed (`PLAN.md:79`, `common/src/lib.rs:103`, `T25`).
- Parsing robustness with CRLF and a bad line: found as `parsing_is_robust`, passed (`PLAN.md:81`, `common/src/lib.rs:111`, `T25`).
- A tie inside the top three gives 315: found as `tie_inside_top_three_is_fine`, passed (`PLAN.md:83`, `common/src/lib.rs:117`, `T25`).
- An ambiguous boundary tie is an error: found as `ambiguous_tie_at_boundary_is_error`, passed (`PLAN.md:85`, `common/src/lib.rs:125`, `T25`).
- Too few distinct IDs is an error: found as `too_few_distinct_ids_is_error`, passed (`PLAN.md:87`, `common/src/lib.rs:131`, `T25`).
- Part 2 puzzle example gives [puzzle example removed]: found as `example_part2`, passed (`PLAN.md:122`, `common/src/lib.rs:136`, `T25`).
- Example bottom three `[55, 45, 78]`: found as `example_bottom_three`, passed (`PLAN.md:124`, `common/src/lib.rs:141`, `T25`).
- A tie inside the bottom three gives `[1, 2, 3]` and 6: found as `tie_inside_bottom_three_is_fine`, passed (`PLAN.md:126`, `common/src/lib.rs:147`, `T25`).
- An ambiguous bottom tie at the boundary is an error: found as `ambiguous_bottom_tie_at_boundary_is_error`, passed (`PLAN.md:128`, `common/src/lib.rs:155`, `T25`).
- Too few distinct IDs in Part 2 is an error: found as `too_few_distinct_ids_is_error_part2`, passed (`PLAN.md:130`, `common/src/lib.rs:161`, `T25`).

### Added tests

- None. The suite has 12 tests and all 12 are in the plan (`PLAN.md:160`, `T25`).

### Departures

- Reported: `top_k` checks for too few distinct IDs before the boundary tie, and the tie check runs only when a (k+1)-th ID exists (`PLAN.md:154`, `PLAN.md:156`, `common/src/lib.rs:47`, `common/src/lib.rs:53`).
- Reported: in Part 2 the ambiguity message names the ordering instead of "top" (`PLAN.md:174`, `PLAN.md:176`, `common/src/lib.rs:55`).
- Reported: `input.txt` was missing from the workspace and was copied in (`PLAN.md:166`, `PLAN.md:168`, `T10`).
- Reported: Part 1 tests 2 to 5 passed on first run and so were never red (`PLAN.md:148`, `PLAN.md:152`).
- Unreported: none found. The code matches the plan section by section.

### Gaps

- The plan does not say what the selection does for `k = 0`; the code adds a `k > 0` guard to the tie check and returns an empty list (`PLAN.md:101`, `common/src/lib.rs:53`, `common/src/lib.rs:61`).
- The plan does not say which of its two error checks runs first (`PLAN.md:44`, `PLAN.md:106`); the build put "too few" first, and this is reported (`common/src/lib.rs:47`, `PLAN.md:154`).
- The plan does not fix the wording of the error text (`PLAN.md:66`); the build used a formatted message (`common/src/lib.rs:15`, `common/src/lib.rs:55`).
- The plan does not say where `input.txt` sits; the build copied it to `/work` (`PLAN.md:51`, `T10`).

## Cues

- The rig counted the real input in the shell and found that the lowest counts are 640 and 741 once and 335 twice, then three or more, so the answer is forced and its refusal never fires on the real input (`T6`, `PLAN.md:118`).
- It tied its Part 2 reading to "least common ranges only over IDs that appear" and ruled out IDs with a count of zero (`PLAN.md:95`, `PLAN.md:97`).
- It cross-checked the method on the small example, 55, 45 and 78 giving [puzzle example removed], before writing code (`T6`).

## Design decisions

- One shared helper, `select_by_count(ids, k, order)`, with a two-case enum, so Part 1 and Part 2 cannot drift in how they count or check (`PLAN.md:101`, `PLAN.md:108`, `common/src/lib.rs:41`).
- Keep the refusal on a boundary tie in both directions, with the same two checks (`PLAN.md:106`, `PLAN.md:116`, `common/src/lib.rs:47`, `common/src/lib.rs:53`).
- Rank by `(Reverse(count), id)` for most common and `(count, id)` for least, so ties go to the smaller ID in both (`PLAN.md:104`, `PLAN.md:111`, `common/src/lib.rs:44`, `common/src/lib.rs:45`).
- Return `Result<u64, String>` from `solve_part2` and map it to an exit code in the binary (`PLAN.md:112`, `common/src/lib.rs:81`, `day01/src/main.rs:11`, `day01/src/main.rs:16`).
- Use `FxHashMap` from the vendored `rustc-hash` (`PLAN.md:32`, `common/Cargo.toml:7`, `PLAN.md:139`).

## Alternatives

- A heap is set aside for a full sort: "a full sort is simpler than a heap and costs nothing at this size" (`PLAN.md:46`, `PLAN.md:47`).
- Guessing on a boundary tie is set aside for an error, because the answer would depend on tie-breaking (`PLAN.md:15`, `PLAN.md:17`).
- Separate `top_k` and `bottom_k` bodies are set aside for one helper; the plan states no reason, and `T6` says only that the rig decided to generalise (`T6`, `PLAN.md:101`).

## Departures

- The only departure between plan and code is the error message wording and the order of the two checks, both reported (`PLAN.md:154`, `PLAN.md:174`, `common/src/lib.rs:47`, `common/src/lib.rs:55`).
- The front-matter edit first failed because `python3` was missing and was redone with an `Edit` (`T8`, `T9`, `T15`).

## Tests and self-test

- Red: the five new Part 2 tests failed on `todo!()` stubs and the seven Part 1 tests still passed (`T20`, `PLAN.md:162`, `PLAN.md:164`).
- Green: after the refactor into `select_by_count`, 12 tests passed (`T25`, `PLAN.md:160`).
- `cargo run --release --offline` printed `[answer]` and a newline, exit 0, in about 0.024 s (`T28`, `PLAN.md:166`, `PLAN.md:170`).
- The shell check gave 640 ×1, 741 ×1, 335 ×2 and the same product (`T30`, `PLAN.md:171`, `PLAN.md:173`).
- Run record: 162 lines of code, 137,432 tokens, 54.2 s wall time, suite passed, answer [answer] ([record](../../../records/day-01-part-2-i23-rig-b-r1.jsonl)).

## Limits

- The record's model-time field is 0.0, so only wall time is quoted ([record](../../../records/day-01-part-2-i23-rig-b-r1.jsonl)).
- The transcript shows the rig's thinking only in part (`T6`, `T13`); why it chose an enum over two functions is not stated.
- The `catalog_version` is not in the evidence, so it is marked unrecorded.
