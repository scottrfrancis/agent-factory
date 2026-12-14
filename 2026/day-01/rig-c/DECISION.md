---
principle: frequency counting + top-k selection
category: sorting and selection
catalog_version: unrecorded
principle_part2: frequency counting + bottom-k selection
category_part2: sorting and selection
---

# Decision record: rig-c, day 1, Parts 1 and 2

## Plan check

### Sections

- Approach: followed. Count in a hash map, sort the entries, take `k = 3` and multiply, with `k` a parameter (`PLAN.md:16`, `PLAN.md:25`); Part 2 expresses both directions through one private core, `select_ids(ids, k, rarest_first)` (`PLAN.md:119`, `PLAN.md:120`, `common/src/lib.rs:35`).
- Input: followed. `split_whitespace`, parse each token as `u32`, panic on a bad token (`PLAN.md:36`, `PLAN.md:38`); `parse_ids` does this (`common/src/lib.rs:10`, `common/src/lib.rs:15`).
- Data structures: followed. `Vec<u32>`, `FxHashMap<u32, u32>`, a `Vec<(count, id)>` and a `u64` accumulator (`PLAN.md:44`, `PLAN.md:46`, `PLAN.md:48`, `PLAN.md:50`); the code has all four (`common/src/lib.rs:21`, `common/src/lib.rs:40`, `common/src/lib.rs:61`).
- Algorithm: followed, cost included. O(n + d log d) time and O(d) space, unchanged in Part 2 (`PLAN.md:65`, `PLAN.md:127`); the two sorts are one `sort_unstable_by` each, one per direction, and the `None` for `d < k` is the guard (`common/src/lib.rs:37`, `common/src/lib.rs:42`, `common/src/lib.rs:44`).
- Edge cases: followed, with one claim the code does not meet. Too few IDs, ties, blanks, a non-numeric token, `k` equal to the distinct count, and the boundary-tie check on the real input (`PLAN.md:70`, `PLAN.md:73`, `PLAN.md:77`, `PLAN.md:78`, `PLAN.md:80`, `PLAN.md:131`) are in the code or tests (`common/src/lib.rs:37`, `common/src/lib.rs:141`, `common/src/lib.rs:171`). The claim about silent overflow is under Departures (`PLAN.md:82`).

### Planned tests

- Part 1 puzzle example gives [puzzle example removed]: found as `puzzle_example_product_is_[puzzle example removed]`, passed (`PLAN.md:88`, `common/src/lib.rs:93`, `T47`).
- Counting on the example, six entries: found as `counts_every_id_in_the_example`, passed (`PLAN.md:95`, `common/src/lib.rs:98`, `T47`).
- Ordering `[57, 43, 76]`: found as `top_ids_sorted_by_count_descending`, passed (`PLAN.md:98`, `common/src/lib.rs:107`, `T47`).
- Tie-break `[9, 5, 7]`: found as `ties_are_broken_by_larger_id_first`, passed (`PLAN.md:99`, `common/src/lib.rs:112`, `T47`).
- Small `k`, 57 and 2451: found as `smaller_k_uses_the_largest_k_ids`, passed (`PLAN.md:101`, `common/src/lib.rs:118`, `T47`).
- Not enough distinct IDs gives `None`: found as `not_enough_distinct_ids_yields_none`, passed (`PLAN.md:102`, `common/src/lib.rs:124`, `T47`).
- Single repeated ID: found as `single_repeated_id`, passed (`PLAN.md:103`, `common/src/lib.rs:130`, `T47`).
- Parsing with a blank line and a trailing newline: found as `parses_one_id_per_line_tolerating_blank_and_trailing_newlines`, passed (`PLAN.md:104`, `common/src/lib.rs:135`, `T47`).
- Real input through the binary: found as `prints_only_the_answer_for_the_puzzle_input`, which now pins the Part 2 value, passed (`PLAN.md:106`, `PLAN.md:109`, `day01/tests/cli.rs:7`, `T44`).
- Part 2 puzzle example gives [puzzle example removed]: found as `puzzle_example_product_of_rarest_is_[puzzle example removed]`, passed (`PLAN.md:142`, `common/src/lib.rs:149`, `T47`).
- Selection order `[55, 45, 78]`: found as `bottom_ids_sorted_by_count_ascending`, passed (`PLAN.md:149`, `common/src/lib.rs:154`, `T47`).
- Tie-break `[7, 9, 5]`: found as `bottom_ties_are_broken_by_larger_id_first`, passed (`PLAN.md:151`, `common/src/lib.rs:159`, `T47`).
- Smaller `k`, 55 and 2475: found as `bottom_smaller_k_uses_the_rarest_k_ids`, passed (`PLAN.md:153`, `common/src/lib.rs:165`, `T47`).
- Whole population agrees from both ends, 35,960,581,800: found as `selecting_every_distinct_id_agrees_from_both_ends`, passed (`PLAN.md:155`, `common/src/lib.rs:171`, `T47`).
- Degenerate sizes, `None` and `Some(7)`: found as `bottom_degenerate_sizes`, passed (`PLAN.md:157`, `common/src/lib.rs:177`, `T47`).
- Part 2 real input through the binary prints [answer]: found in the same CLI test, passed (`PLAN.md:159`, `day01/tests/cli.rs:19`, `T44`).

### Added tests

- `rejects_non_numeric_tokens`: the plan lists a panic on a bad token as an edge case but no test for it; passed with `should_panic` (`PLAN.md:78`, `common/src/lib.rs:141`, `T47`).

### Departures

- Reported: the input copy sits at the workspace root, not in `day01/`, so the CLI test runs the binary from the workspace root (`PLAN.md:193`, `PLAN.md:195`, `day01/tests/cli.rs:3`, `day01/tests/cli.rs:10`).
- Reported: `k == 0` returns `None` for both ends (`PLAN.md:196`, `PLAN.md:197`, `common/src/lib.rs:37`).
- Reported: the tie tests use `[5, 9, 5, 9, 5, 9, 7, 7]` so that they exercise a real tie (`PLAN.md:198`, `PLAN.md:199`, `common/src/lib.rs:114`, `common/src/lib.rs:161`).
- Reported: Part 2 shares a private `select_ids` instead of copying the sort (`PLAN.md:200`, `PLAN.md:203`, `common/src/lib.rs:35`).
- Unreported: the plan says the `u64` product "could not overflow silently" (`PLAN.md:82`), but the fold is a plain multiply with no check, and IDs are `u32`, which can overflow `u64` with three large values (`common/src/lib.rs:61`, `common/src/lib.rs:77`). It cannot happen on three-digit IDs.
- Unreported: the plan's red-first for the CLI test was shown by temporarily pointing `main` back at `top_product`, which the plan reports only as a result (`PLAN.md:168`, `PLAN.md:170`, `T40`).

### Gaps

- The plan does not say what the binary does on `None`; the code panics with a message (`PLAN.md:70`, `day01/src/main.rs:15`).
- The plan does not say which tie rule Part 2 uses; it keeps ID descending for symmetry with Part 1 (`PLAN.md:121`, `PLAN.md:122`, `common/src/lib.rs:42`, `T15`).
- The plan does not say how the CLI test finds `input.txt` (`PLAN.md:106`); the build used `CARGO_MANIFEST_DIR/..` (`day01/tests/cli.rs:4`, `day01/tests/cli.rs:8`).

## Cues

- The rig read the real input's count histogram first, 1:2, 2:1, 3:166 and so on, and saw that the third rarest has a unique count of 2, so no tie arbitrates (`T14`, `PLAN.md:133`, `PLAN.md:136`).
- It first suspected that the bottom of the ranking would be a wide tie at the minimum count and checked for it before designing (`T12`).
- It chose ID descending for ties because the puzzle's Part 1 example lists its winners in descending ID order (`PLAN.md:23`, `PLAN.md:24`).

## Design decisions

- One private `select_ids` with a `rarest_first` flag, and four public wrappers, so the counts of the two parts cannot drift (`PLAN.md:119`, `PLAN.md:124`, `PLAN.md:125`, `common/src/lib.rs:52`, `common/src/lib.rs:68`).
- The wrappers are public and the flag is private, "to keep the direction flag from being mis-set" (`PLAN.md:201`, `PLAN.md:203`, `common/src/lib.rs:35`).
- `k` stays a parameter, so `k = 1`, 2 and the whole population run through the same code (`PLAN.md:25`, `PLAN.md:153`, `PLAN.md:155`).
- Pin the answer with a test of the compiled binary, and prove it red by swapping `main` back (`PLAN.md:166`, `PLAN.md:170`, `T40`).
- Use `FxHashMap` for the counts and a full sort of at most 500 pairs (`PLAN.md:46`, `PLAN.md:20`, `common/src/lib.rs:21`).

## Alternatives

- A heap or selection algorithm is set aside because the entries "are far fewer than the input lines, so a plain sort of the entries is cheapest and simplest" (`PLAN.md:20`, `PLAN.md:21`).
- Feeding the counter line by line is noted but not taken (`PLAN.md:44`, `PLAN.md:45`).
- A rank function with a general ordering parameter, or a second copy of the sort, were weighed in the thinking and set aside for the flag (`T15`, `PLAN.md:200`).
- Silently skipping a bad token is set aside because it could hide a malformed file (`PLAN.md:38`, `PLAN.md:40`).

## Departures

- The reported departures are the input location, `k == 0`, the tie data and the shared `select_ids` (`PLAN.md:193`, `PLAN.md:196`, `PLAN.md:198`, `PLAN.md:200`).
- The unreported ones are the unchecked product and the temporary swap of `main` for the red check (`common/src/lib.rs:61`, `T40`).

## Tests and self-test

- Red twice: 6 of 15 library tests failed on `unimplemented!` stubs, then the CLI test failed with `[answer]` against `[answer]` while `main` called `top_product` (`T29`, `T40`, `PLAN.md:166`, `PLAN.md:170`).
- Green: 15 library tests and 1 CLI test passed (`T47`, `PLAN.md:171`).
- The release binary printed `[answer]`, 10 bytes, in about 1 ms; `cargo run` end to end was 0.039 s (`T47`, `T50`, `PLAN.md:174`, `PLAN.md:178`).
- The shell check gave 741 ×1, 640 ×1, 335 ×2 and the same product; the first `awk` product was wrong because it read the wrong field, and a second run fixed it (`T53`, `T59`, `PLAN.md:180`, `PLAN.md:182`).
- Run record: 191 lines of code, 350,555 tokens, 317.3 s wall time, suite passed, answer [answer] ([record](../../../records/day-01-part-2-i23-rig-c-r1.jsonl)).

## Limits

- The record's model-time field is 0.0, so only wall time is quoted ([record](../../../records/day-01-part-2-i23-rig-c-r1.jsonl)).
- The record's `test_runs` is 5; the transcript shows more commands than that, so I do not know what it counts ([record](../../../records/day-01-part-2-i23-rig-c-r1.jsonl)).
- Why the rig weighed a rank function and a flag is read from `T15` only; no other reasoning is shown for `bool` over an enum.
- The `catalog_version` is not in the evidence, so it is marked unrecorded.
