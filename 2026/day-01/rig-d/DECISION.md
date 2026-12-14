---
principle: frequency counting plus top-k selection
category: sorting and selection
catalog_version: unrecorded
principle_part2: bottom-k selection by frequency (the mirrored comparator)
category_part2: sorting and selection
---

# Decision record: rig-d, day 1, Parts 1 and 2

## Plan check

### Sections

- Approach: followed. Tally into a hash map, keep the best `k` in a small sorted vector, multiply (`PLAN.md:18`, `PLAN.md:21`); Part 2 changes only the ranking key, `(count, Reverse(id))` to `(Reverse(count), Reverse(id))` (`PLAN.md:128`, `PLAN.md:131`). The code has the two keys as `most_frequent` and `least_frequent` (`common/src/lib.rs:92`, `common/src/lib.rs:97`).
- Input: followed. `read_input` and a `split_whitespace` parse into `u64`, panicking on a bad token (`PLAN.md:35`, `PLAN.md:42`, `PLAN.md:151`); the code has both, plus a path-taking `read_input_from` (`common/src/lib.rs:8`, `common/src/lib.rs:13`, `common/src/lib.rs:19`).
- Data structures: departed (reported). The plan holds the winners as `(id, count)` pairs; the code holds `(K, u64)` key and ID pairs (`PLAN.md:51`, `PLAN.md:157`, `PLAN.md:341`, `common/src/lib.rs:59`). The `Vec<u64>` and `FxHashMap<u64, usize>` are as planned (`PLAN.md:48`, `PLAN.md:49`, `common/src/lib.rs:31`).
- Algorithm: followed, cost included. A tally at O(n) and a scan with ordered insert at O(d·k), so O(n + d) in total for fixed `k`, the same for both ends (`PLAN.md:60`, `PLAN.md:63`, `PLAN.md:67`, `PLAN.md:178`, `PLAN.md:180`); the scan uses `partition_point`, `insert` and `truncate` (`common/src/lib.rs:60`, `common/src/lib.rs:66`, `common/src/lib.rs:68`) with the `k == 0` guard and the too-few guard (`common/src/lib.rs:52`, `common/src/lib.rs:71`).
- Edge cases: followed. Whitespace, `k == 0`, too few IDs, a tie at the cut, a count-1 tie at the bottom, selecting by ID by mistake, and `d == k` (`PLAN.md:77`, `PLAN.md:83`, `PLAN.md:185`, `PLAN.md:193`, `PLAN.md:197`); each has a branch or a test (`common/src/lib.rs:52`, `common/src/lib.rs:208`, `common/src/lib.rs:216`, `common/src/lib.rs:231`).

### Planned tests

- `example_from_puzzle`: found, passed (`PLAN.md:98`, `common/src/lib.rs:136`, `T88`).
- `top_k_ordering_is_count_then_id`: found, passed (`PLAN.md:102`, `common/src/lib.rs:141`, `T88`).
- `parameterized_k_one`: found, passed (`PLAN.md:105`, `common/src/lib.rs:146`, `T88`).
- `parameterized_k_two`: found, passed (`PLAN.md:108`, `common/src/lib.rs:151`, `T88`).
- `tie_break_prefers_smaller_id`: found, passed (`PLAN.md:110`, `common/src/lib.rs:159`, `T88`).
- `fewer_distinct_ids_than_k`: found, passed (`PLAN.md:113`, `common/src/lib.rs:165`, `T88`).
- `whitespace_tolerant_parsing`: found, passed (`PLAN.md:115`, `common/src/lib.rs:171`, `T88`).
- `example_from_puzzle_bottom`, [puzzle example removed]: found, passed (`PLAN.md:213`, `common/src/lib.rs:180`, `T88`).
- `bottom_ordering_is_count_then_id`, `[55, 45, 78]`: found, passed (`PLAN.md:216`, `common/src/lib.rs:185`, `T88`).
- `bottom_parameterized_k_one`: found, passed (`PLAN.md:219`, `common/src/lib.rs:194`, `T88`).
- `bottom_parameterized_k_two`: found, passed (`PLAN.md:222`, `common/src/lib.rs:200`, `T88`).
- `bottom_tie_break_at_the_cut`, `[4, 6]` and 24: found, passed (`PLAN.md:224`, `common/src/lib.rs:208`, `T88`).
- `bottom_picks_rarest_not_smallest`, `[2, 3]` while the top-1 is `[1]`: found, passed (`PLAN.md:228`, `common/src/lib.rs:216`, `T88`).
- `bottom_fewer_distinct_ids_than_k`: found, passed (`PLAN.md:233`, `common/src/lib.rs:225`, `T88`).
- `top_and_bottom_coincide_when_distinct_equals_k`: found, passed (`PLAN.md:235`, `common/src/lib.rs:231`, `T88`).
- `top_and_bottom_disjoint_when_counts_are_distinct`: found, passed (`PLAN.md:239`, `common/src/lib.rs:243`, `T88`).
- `whitespace_tolerant_parsing_bottom`: found, passed (`PLAN.md:242`, `common/src/lib.rs:254`, `T88`).

### Added tests

- None. The suite has 17 tests, 7 from Part 1 and 10 from Part 2, and all are planned (`PLAN.md:313`, `PLAN.md:314`, `common/src/lib.rs:136`, `common/src/lib.rs:254`).

### Departures

- Reported: Part 1 added `read_input_from` next to `read_input` (`PLAN.md:285`, `PLAN.md:286`, `common/src/lib.rs:13`).
- Reported: Part 1 dropped the unused `itertools` dependency (`PLAN.md:286`, `PLAN.md:287`, `common/Cargo.toml:7`).
- Reported: Part 2 named the two key functions `most_frequent` and `least_frequent` (`PLAN.md:338`, `PLAN.md:340`, `common/src/lib.rs:92`, `common/src/lib.rs:97`).
- Reported: the winner vector holds `(K, u64)` (`PLAN.md:341`, `PLAN.md:342`, `common/src/lib.rs:59`).
- Reported: test 9 builds its `Vec<u64>` directly instead of generating text (`PLAN.md:342`, `PLAN.md:345`, `common/src/lib.rs:246`).
- Reported: both whitespace tests share one `MESSY_EXAMPLE` constant (`PLAN.md:345`, `PLAN.md:347`, `common/src/lib.rs:131`, `common/src/lib.rs:173`, `common/src/lib.rs:256`).
- Reported: the Part 1 self-test heading was renamed (`PLAN.md:347`, `PLAN.md:348`, `PLAN.md:246`).
- Reported: `input.txt` was copied into `/work` because there was no copy (`PLAN.md:294`, `PLAN.md:296`, `T65`).
- Unreported: none found. The plan names no outcome the code misses.

### Gaps

- The plan does not say what the scan does while fewer than `k` entries are held; the first Part 1 build compared against the worst entry too early and returned an empty list (`PLAN.md:61`, `PLAN.md:260`, `PLAN.md:263`, `common/src/lib.rs:63`).
- The plan does not say what the selection returns when too few IDs exist; the code returns an empty `Vec` and the product function turns that into `None` (`PLAN.md:174`, `common/src/lib.rs:71`, `common/src/lib.rs:88`).
- The plan does not say where `input.txt` sits; there was no copy in the workspace and the build copied one (`PLAN.md:35`, `PLAN.md:294`, `T17`, `T65`).

## Cues

- The rig counted the real input in the shell and wrote that the rank-3 cut, count 2 against count 3, is tie-free, though the two count-1 IDs tie for the first two places (`T12`, `PLAN.md:185`, `PLAN.md:190`).
- It saw that this was the first time the tie-break shows up in the real input, since Part 1 had a 7, 6, 6, 5 slope, and gave the tie its own test (`PLAN.md:191`, `PLAN.md:192`).
- It named the bug the part invites, a "least common" that is really "smallest", and wrote a test aimed at it (`PLAN.md:193`, `PLAN.md:196`).

## Design decisions

- Keep the running best-`k` vector from Part 1 and make its comparison a key function, `K: Ord + Copy`, so one loop serves both ends (`PLAN.md:134`, `PLAN.md:137`, `common/src/lib.rs:47`).
- Make each key a total order by adding the ID, so the result cannot depend on hash iteration order (`PLAN.md:138`, `PLAN.md:139`, `common/src/lib.rs:43`).
- Keep `top_k_*` unchanged and add `bottom_k_*` as two-line wrappers (`PLAN.md:143`, `PLAN.md:145`, `common/src/lib.rs:103`, `common/src/lib.rs:115`).
- Guard `k == 0` and too few IDs with `None`, and have the binary panic on `None` (`PLAN.md:177`, `common/src/lib.rs:84`, `day01/src/main.rs:8`).
- Rename the binary's constant to `BOTTOM_K` (`PLAN.md:146`, `day01/src/main.rs:4`).

## Alternatives

- A full sort of the distinct entries is named as costing the same at this size, and set aside for the bounded vector (`PLAN.md:22`, `PLAN.md:23`).
- A heap is set aside: "no heap, no full sort needed" (`PLAN.md:22`).
- A `Rank` enum with two cases was drafted in the thinking and set aside for a key closure so the plan's Part 1 names could stay (`T17`, `PLAN.md:143`).
- Copy-pasting the selection loop is set aside for shared helpers (`PLAN.md:134`).

## Departures

- The reported departures are listed under Plan check; all are small and none changes behaviour (`PLAN.md:338`, `PLAN.md:349`).
- The first red state in Part 2 was a compile error on missing names, not a failing assertion (`T55`, `PLAN.md:300`, `PLAN.md:302`).
- A first edit of the test module dropped the import line and one test's text build was wrong; the rig noticed and fixed both before running (`T40`, `T43`).

## Tests and self-test

- Red: the ten Part 2 tests were appended first and the build failed with `E0432` (`T55`, `PLAN.md:300`, `PLAN.md:302`).
- Green: 17 tests passed on the first run after the refactor (`T75`, `PLAN.md:306`, `PLAN.md:313`).
- The release binary printed `[answer]`, exactly 10 bytes, in about 1 ms (`T66`, `T69`, `PLAN.md:317`, `PLAN.md:321`).
- The shell check gave 640 ×1, 741 ×1, 335 ×2 and the same product, and Part 1's answer was re-derived to confirm the refactor kept it (`T21`, `PLAN.md:325`, `PLAN.md:333`).
- Run record: 230 lines of code, tokens recorded as 0, 421.2 s wall time (417.3 s model time), suite passed, answer [answer] ([record](../../../records/day-01-part-2-i23-rig-d-r1.jsonl)).

## Limits

- The token count in the record is 0, so it is shown as not recorded ([record](../../../records/day-01-part-2-i23-rig-d-r1.jsonl)).
- The transcript shows long thinking (`T12`, `T17`, `T29`), but this record relies on it only where quoted; the rest is not claimed.
- The `catalog_version` is not in the evidence, so it is marked unrecorded.
