---
principle: frequency counting with top-k selection
category: sorting and selection
catalog_version: unrecorded
principle_part2: frequency counting with bottom-k selection
category_part2: sorting and selection
---

# Decision record: rig-a, day 1, Parts 1 and 2

## Plan check

### Sections

- Approach: followed. Count with a hash map, sort the pairs by count, take three and multiply (`PLAN.md:11`); Part 2 only flips the selection order (`PLAN.md:37`). The code has `top_k` and `bottom_k` over one `counts` (`common/src/lib.rs:20`, `common/src/lib.rs:30`).
- Input: followed. Trim, skip blanks, parse `u64`, panic on a bad line (`PLAN.md:14`); `parse` does exactly this and Part 2 left it alone (`common/src/lib.rs:3`, `PLAN.md:37`).
- Data structures: followed. A std `HashMap<u64, usize>` and a `Vec<(u64, usize)>` (`PLAN.md:17`, `PLAN.md:18`); both appear in `top_k` and `bottom_k` and no other crate is used (`common/src/lib.rs:12`, `common/src/lib.rs:31`).
- Algorithm: followed, cost included. One counting pass at O(n), then a sort at O(m log m) (`PLAN.md:21`, `PLAN.md:22`); Part 2 adds `bottom_k` with the same cost, sorting by count ascending then ID ascending (`PLAN.md:38`). The code is one `sort_by` per function (`common/src/lib.rs:22`, `common/src/lib.rs:32`) and `solve_part2` takes the product over `bottom_k(.., 3)` (`common/src/lib.rs:37`).
- Edge cases: followed. Blank lines are skipped, a boundary tie only needs a deterministic order, fewer than three IDs multiplies what exists (`PLAN.md:27`, `PLAN.md:28`, `PLAN.md:29`, `PLAN.md:41`); `take(k)` then `product()` does this with no guard (`common/src/lib.rs:33`, `common/src/lib.rs:37`).

### Planned tests

- Puzzle example, `[57, 43, 76]` and [puzzle example removed]: found as `example_part1`, passed (`PLAN.md:32`, `common/src/lib.rs:46`, `T26`).
- `parse` skips a trailing newline and blank lines: found as `parse_skips_blanks`, passed (`PLAN.md:33`, `common/src/lib.rs:57`, `T26`).
- `top_k` ties break by ascending ID, `[5,5,3,3,9]` gives `[3, 5]`: found as `top_k_tie_break`, passed (`PLAN.md:34`, `common/src/lib.rs:62`, `T26`).
- Part 2 puzzle example, `[55, 45, 78]` and [puzzle example removed]: found as `example_part2`, passed (`PLAN.md:43`, `common/src/lib.rs:67`, `T26`).
- `bottom_k` ties break by ascending ID, `[5,3,9,9]` gives `[3, 5]`: found as `bottom_k_tie_break`, passed (`PLAN.md:44`, `common/src/lib.rs:74`, `T26`). Ascending order of the two count-1 IDs is the only thing it can check, so a descending rule would fail it.

### Added tests

- None. The suite holds the five planned tests and no others (`common/src/lib.rs:46`, `common/src/lib.rs:74`, `T26`).

### Departures

- Reported: `input.txt` had to be copied into `/work`, in Part 1 and again in Part 2 (`PLAN.md:49`, `PLAN.md:54`, `T29`).
- Reported: no other departure; only std was used (`PLAN.md:49`, `common/Cargo.toml:1`).
- Unreported: none found. Each section above matches the code.

### Gaps

- The plan does not say how `bottom_k` relates to `top_k`; the build copied the three-line body and flipped the comparison instead of sharing a helper (`PLAN.md:38`, `common/src/lib.rs:30`, `common/src/lib.rs:32`).
- The plan does not say what `bottom_k` returns for `k = 0`; the code yields an empty list and a product of 1 (`PLAN.md:38`, `common/src/lib.rs:33`).
- The plan does not say where `input.txt` sits or how the crates are laid out; the build used a workspace with `common` and `day01` and a copy at the root (`PLAN.md:24`, `PLAN.md:54`, `day01/src/main.rs:2`).

## Cues

- The rig counted the real input in the shell and saw the lowest counts were 1, 1, 2 and then 3, so it judged the bottom three unambiguous and planned no boundary-tie logic (`T6`, `PLAN.md:41`).
- It read Part 2 as the same histogram with the other end selected: "only the selection order changes" (`PLAN.md:37`).
- The principle names changed from top-k to bottom-k and the category stayed `sorting and selection` (`PLAN.md:2`, `PLAN.md:4`, `PLAN.md:5`).

## Design decisions

- Part 2 adds two functions, `bottom_k` and `solve_part2`, and leaves `parse` and `counts` as they were (`PLAN.md:38`, `PLAN.md:39`, `common/src/lib.rs:30`, `common/src/lib.rs:36`).
- Select by sorting every pair, with the ID as the second key so the answer cannot depend on hash order (`PLAN.md:38`, `common/src/lib.rs:32`).
- `k` stays a parameter and 3 is fixed only in the `solve_` functions (`common/src/lib.rs:30`, `common/src/lib.rs:37`).
- The binary switches from `solve_part1` to `solve_part2` by a one-word `sed` edit (`PLAN.md:40`, `day01/src/main.rs:3`, `T25`).
- Keep std `HashMap`; the plan names no hashing crate (`PLAN.md:17`, `common/src/lib.rs:1`).

## Alternatives

- The plan names none. That the rig weighed a heap or a shared helper is not shown (see Limits).

## Departures

- The only departure the build reports is the copy of `input.txt` (`PLAN.md:49`, `PLAN.md:54`, `T29`). The code otherwise follows the plan (`common/src/lib.rs:30`).
- The run record has `red_first` false, but the transcript shows two new tests failing before the implementation was written (`T21`, `T23`, [record](../../../records/day-01-part-2-i23-rig-a-r1.jsonl)).

## Tests and self-test

- Red: the two Part 2 tests failed on stubs, with 3 passing (`T21`, `PLAN.md:52`).
- Green: `cargo test --offline` passed 5 tests (`T26`, `PLAN.md:52`).
- `cargo run --release --offline` printed `[answer]` and nothing else, in about 0.001 s (`T26`, `PLAN.md:53`).
- The shell check gave 640, 741, 335 with counts 1, 1, 2, and the product matches (`T29`, `PLAN.md:53`).
- Run record: 69 lines of code, 66,030 tokens, 41.0 s wall time, suite passed, answer [answer] ([record](../../../records/day-01-part-2-i23-rig-a-r1.jsonl)).

## Limits

- The transcript withholds the rig's reasoning (`T5`). Why it copied the sort instead of sharing it, and why std `HashMap`, is not shown.
- The `Edit` bodies that wrote the code are not in the transcript (`T16`, `T23`); the code read here is the final file (`common/src/lib.rs:1`).
- `red_first` in the run record disagrees with the transcript; I do not know how the harness computed it ([record](../../../records/day-01-part-2-i23-rig-a-r1.jsonl)).
- The `catalog_version` is not in the evidence, so it is marked unrecorded.
