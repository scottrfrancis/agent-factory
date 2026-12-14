---
principle: frequency counting and top-k selection
category: sorting and selection
catalog_version: unrecorded
principle_part2: frequency counting and bottom-k selection
category_part2: sorting and selection
---

# Decision record: rig-f, day 1, Parts 1 and 2

## Plan check

### Sections

- Approach: followed. Count in a hash map, keep three entries by count, multiply; ties by count then ascending ID (`PLAN.md:14`, `PLAN.md:20`); Part 2 flips the direction and delegates to one helper (`PLAN.md:109`, `PLAN.md:121`, `PLAN.md:123`). The code is `product_of_extreme` with `solve` and `solve_least_common` over it (`common/src/lib.rs:10`, `common/src/lib.rs:42`, `common/src/lib.rs:49`).
- Input: followed. Trim, skip blanks, parse `u32`, multiply in `u64` (`PLAN.md:29`, `PLAN.md:31`, `PLAN.md:32`); the code does so (`common/src/lib.rs:13`, `common/src/lib.rs:17`, `common/src/lib.rs:33`). The plan is silent on a bad line (see Gaps).
- Data structures: followed. `FxHashMap<u32, u64>` and a `Vec<(u32, u64)>` (`PLAN.md:36`, `PLAN.md:37`); the code has both (`common/src/lib.rs:11`, `common/src/lib.rs:21`, `common/Cargo.toml:7`).
- Algorithm: departed (reported). The plan multiplies the three IDs "as `u64`" and counts O(n + d log d) (`PLAN.md:49`, `PLAN.md:52`); the cost holds (`common/src/lib.rs:22`), but the product uses `checked_mul` and returns `None` on overflow (`PLAN.md:194`, `PLAN.md:196`, `common/src/lib.rs:36`).
- Edge cases: followed. Blanks trimmed, fewer than three IDs gives `None`, ties by ascending ID, overflow guarded (`PLAN.md:56`, `PLAN.md:57`, `PLAN.md:60`, `PLAN.md:63`, `PLAN.md:126`); the code has the `< 3` check and the checked product (`common/src/lib.rs:29`, `common/src/lib.rs:36`).

### Planned tests

- Part 1 puzzle example gives [puzzle example removed]: found as `puzzle_example_multiplies_three_most_common_ids`, passed (`PLAN.md:74`, `common/src/lib.rs:80`, `T62`).
- Part 1 tie inside the selected three, counts 5, 4, 4, 2: found as `tie_between_second_and_third_is_deterministic`, passed (`PLAN.md:100`, `common/src/lib.rs:85`, `T62`).
- Part 1 fewer than three distinct IDs gives `None`: found as `fewer_than_three_distinct_ids_returns_none`, passed (`PLAN.md:104`, `common/src/lib.rs:91`, `T62`).
- Part 2 puzzle example gives [puzzle example removed]: found as `puzzle_example_multiplies_three_least_common_ids`, passed (`PLAN.md:132`, `common/src/lib.rs:96`, `T62`).
- Part 2 boundary tie gives 6000: found as `boundary_tie_in_least_common_picks_smallest_id`, passed (`PLAN.md:134`, `common/src/lib.rs:101`, `T62`).
- Part 2 fewer than three distinct IDs gives `None`: found as `least_common_fewer_than_three_distinct_ids_returns_none`, passed (`PLAN.md:138`, `common/src/lib.rs:106`, `T62`).

### Added tests

- None. The suite has the six planned tests (`PLAN.md:172`, `common/src/lib.rs:80`, `common/src/lib.rs:106`).

### Departures

- Reported: `apply_patch` was missing, so files were written with shell heredocs (`PLAN.md:187`, `PLAN.md:188`).
- Reported: the vendored crates had no checksum manifests, so the build added empty ones, a `.cargo/config.toml` and a regenerated `Cargo.lock` (`PLAN.md:189`, `PLAN.md:193`, `T50`, `T51`, `T57`).
- Reported: the product uses `checked_mul` (`PLAN.md:194`, `PLAN.md:196`, `common/src/lib.rs:36`).
- Reported: in the Part 2 red run the "fewer than three" test passes against the `None` stub, so only two tests were meaningful red (`PLAN.md:168`, `PLAN.md:171`, `T58`).
- Unreported: a bad line makes `product_of_extreme` return `None`, the same value as "too few IDs", so a malformed file looks like a short one (`common/src/lib.rs:17`, `PLAN.md:57`, `PLAN.md:59`).
- Unreported: an `awk` script cut `PLAN.md` to its Part 2 text and the rig rewrote the file from memory of the first read (`T35`, `T37`, `T38`, `T40`); the self-test does not mention it.
- Unreported: the Part 1 self-test calls the output 11 bytes, but `[answer]` with a newline is 10 bytes, and the Part 2 self-test and `T65` show 10 for the same shape (`PLAN.md:159`, `PLAN.md:178`, `T65`).
- Unreported: the Part 1 tie test selects both tied IDs, so it passes under either tie rule, while the Part 2 boundary test separates them (`PLAN.md:100`, `common/src/lib.rs:85`, `common/src/lib.rs:101`).
- Unreported: Part 2's plan says it takes the first three "instead of the last three", but the code takes the first three in both directions (`PLAN.md:119`, `common/src/lib.rs:33`, `common/src/lib.rs:35`).

### Gaps

- The plan does not say what a malformed line does; the code returns `None` (`PLAN.md:26`, `PLAN.md:57`, `common/src/lib.rs:17`).
- The plan does not say how to make the offline build work with the vendored crates; the build wrote the checksum manifests and a cargo config (`PLAN.md:189`, `T31`, `T51`).
- The plan does not make `k` a parameter; both entry points fix 3 and the helper picks the first three entries (`PLAN.md:16`, `PLAN.md:121`, `common/src/lib.rs:33`).
- The plan does not say what the binary does when no answer exists; it prints a message and exits 1 (`PLAN.md:57`, `PLAN.md:58`, `day01/src/main.rs:6`, `day01/src/main.rs:7`).

## Cues

- The rig read the real input's lowest counts, 1, 1, 2, then 3, from the shell and saw that the set of three is forced (`T14`, `PLAN.md:127`, `PLAN.md:128`).
- It asked whether "least common" could mean something other than the smallest count among IDs that appear, and moved on because every listed ID occurs at least once (`T10`).
- It tied a boundary-tie test to the ascending-ID rule so the rule would be pinned (`T14`, `PLAN.md:134`, `PLAN.md:137`).
- Its first count of the example was wrong, 78 counted twice, and the answer was unaffected because the example's three rarest IDs are the same set (`T10`, `PLAN.md:133`).

## Design decisions

- One private `product_of_extreme(input, descending)` for parsing, counting and the product, so the parts "are shared rather than duplicated" (`PLAN.md:121`, `PLAN.md:124`, `common/src/lib.rs:10`).
- Take the text as the input of the solving function, so tests and the binary use the same path (`PLAN.md:69`, `PLAN.md:72`, `common/src/lib.rs:42`, `day01/src/main.rs:2`).
- Rank by count and then ascending ID in both directions, with a full sort of the pairs (`PLAN.md:47`, `PLAN.md:126`, `common/src/lib.rs:22`).
- Return `Option<u64>` and use a checked product, so a short input or an overflow is a refusal and not a bogus number (`PLAN.md:57`, `PLAN.md:196`, `common/src/lib.rs:36`).
- Use `FxHashMap` with `u32` IDs (`PLAN.md:36`, `PLAN.md:30`, `common/src/lib.rs:11`).

## Alternatives

- A top-3 structure is set aside for a sort of `(id, count)` pairs: "at this input size any container is fast" (`PLAN.md:38`, `PLAN.md:47`).
- A separate function for each direction, or a `k`-parameterised helper, was named in the thinking and the flag helper was taken (`T10`, `PLAN.md:123`).
- A stub that returns `None` was preferred to a compile error as the red state (`T10`, `T58`).

## Departures

- The reported departures are the shell heredocs, the vendor manifests and `checked_mul` (`PLAN.md:187`, `PLAN.md:196`).
- The unreported ones are the clobbered and rewritten plan, the conflated `None`, the 11-byte miscount, the Part 1 tie test and the "last three" wording (see Plan check).

## Tests and self-test

- Red: with the stub, 4 passed and 2 failed (`T58`, `PLAN.md:168`, `PLAN.md:171`).
- Green: 6 tests passed (`T62`, `PLAN.md:172`).
- The release binary printed `[answer]`, 10 bytes, no stderr, at 0.355 s for build and run (`T65`, `PLAN.md:175`, `PLAN.md:178`).
- The shell check gave 640 ×1, 741 ×1, 335 ×2 and the same product (`T65`, `PLAN.md:179`, `PLAN.md:181`).
- Run record: 189,553 lines of code, which includes the vendored crates under `vendor/`; 395,891 tokens; 77.5 s wall time; suite passed; answer [answer] ([record](../../../records/day-01-part-2-i23-rig-f-r1.jsonl)).

## Limits

- The 189,553 lines are dominated by the vendored crates and say nothing about the solution, which is `common/src/lib.rs` ([record](../../../records/day-01-part-2-i23-rig-f-r1.jsonl)).
- The record's model-time field is 0.0, so only wall time is quoted ([record](../../../records/day-01-part-2-i23-rig-f-r1.jsonl)).
- The Part 1 transcript is not in the evidence, so Part 1 claims rest on the plan's self-test (`PLAN.md:148`, `PLAN.md:164`).
- `T10` is the only reasoning shown for the choice of a flag helper; why `u32` was chosen over `u64` is not shown.
- The `catalog_version` is not in the evidence, so it is marked unrecorded.
