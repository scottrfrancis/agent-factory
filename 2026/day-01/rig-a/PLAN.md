---
principle: frequency counting with top-k selection
category: sorting and selection
principle_part2: frequency counting with bottom-k selection
category_part2: sorting and selection
---

# Day 1: Dusty Shed, plan

## Approach
Count how many times each ID appears using a hash map. Then sort the (id, count) pairs by count, highest first, take the first three, and multiply their IDs together.

## Input
The input has one unsigned integer ID per line. Trim each line, skip blank ones, and parse the rest as `u64`. A line that won't parse is a bug, so panic on it. `parse(&str) -> Vec<u64>`.

## Data structures
- `HashMap<u64, usize>` (std) maps ID to count.
- `Vec<(u64, usize)>` holds the pairs for sorting.

## Algorithm
1. `counts(ids) -> HashMap<u64, usize>`: one pass, O(n). Here n = 1990.
2. `top_k(counts, k) -> Vec<u64>`: sort by count descending, with ties broken by ID ascending so the result is deterministic. Return the first k IDs. Cost is O(m log m), where m ≤ n distinct IDs.
3. `solve_part1(input) -> u64`: the product of `top_k(counts(parse(input)), 3)`. Use `u64`, since three IDs of about 1000 each give about 1e9.
The binary reads `input.txt` and prints `solve_part1`.

## Edge cases
- Trailing newline or blank lines: skip them.
- Ties at the 3rd place: the puzzle assumes the top three are unique. The real input has counts 7, 6, 6, then 5, so there is no tie at the cutoff. The tie-break rule only keeps the output deterministic.
- Fewer than 3 distinct IDs: the puzzle doesn't allow for this. Multiply whatever there is.

## Tests
1. Puzzle example (21 lines: 57 57 55 57 76 78 57 45 43 78 43 76 43 78 57 45 57 76 43 43 76). `counts` gives 57→6, 43→5, 76→4, 78→3. `top_k(...,3)` = [57, 43, 76]. `solve_part1` = **[puzzle example removed]**.
2. `parse` ignores a trailing newline and blank lines: "1\n\n2\n" → [1, 2].
3. `top_k` breaks ties by ID ascending: ids [5,5,3,3,9] with k=2 → [3, 5].

## Part 2
Part 2 wants the product of the three *least* common IDs, so only the selection order changes. Parsing and `counts` stay the same.
- Add `bottom_k(counts, k) -> Vec<u64>`: sort by count ascending, with ties broken by ID ascending, and take the first k IDs. Cost is O(m log m).
- Add `solve_part2(input) -> u64`: the product of `bottom_k(counts(parse(input)), 3)`, as a `u64`.
- The binary now prints `solve_part2`.
- Edge cases: the puzzle assumes the bottom three are unique. The real input's lowest counts are 1 (640), 1 (741), 2 (335), then 3 for several IDs, so there is no tie at the cutoff.
- Tests:
  4. Puzzle example, same 21 lines: counts 55→1, 45→2, 78→3. `bottom_k(...,3)` = [55, 45, 78]. `solve_part2` = **[puzzle example removed]**.
  5. `bottom_k` breaks ties by ID ascending: ids [5,3,9,9] with k=2 → [3, 5].

## Self-test
- `cargo test --offline`: all 3 tests passed (example → [puzzle example removed], blank-line parsing, tie-break). Each test was first seen failing against `unimplemented!()` stubs.
- `cargo run --release --offline` on `input.txt` printed `[answer]` and nothing else, in about 0.02 s wall time. This matches an independent check with `sort | uniq -c`: 908×812×447, with counts 7, 6, 6.
- Departures from plan: none. I used only std, so no vendored crates were needed. `input.txt` was copied into `/work` because the binary reads it from its working directory.

### Part 2 self-test
- `cargo test --offline`: all 5 tests passed. The two new part 2 tests (example → [puzzle example removed], bottom_k tie-break) were first seen failing against `unimplemented!()` stubs.
- `cargo run --release --offline` printed `[answer]` and nothing else. The binary itself ran in about 0.001 s. This matches an independent check with `sort | uniq -c`: 640×741×335, with counts 1, 1, 2.
- Departures from plan: none. The `input.txt` in `/work` had to be copied in again.
