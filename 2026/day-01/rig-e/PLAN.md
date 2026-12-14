---
principle: top-k selection by frequency counting
category: sorting and selection
principle_part2: bottom-k selection by frequency counting
category_part2: sorting and selection
---

# Advent of Code 2026, Day 1, Part 1: Dusty Shed

## Approach

The puzzle gives a list of container IDs (one per line) and asks for the
product of the **three IDs that appear most often**. The core idea is
frequency counting with a hash map, then ranking the distinct IDs by their
counts and multiplying the top three. The number of distinct IDs is small
compared to the input length, so ranking by a full sort of the distinct IDs
is cheap and simpler than a dedicated selection algorithm. The ranking
function is parameterized on `k` (the puzzle uses `k = 3`) and on the ID
type so it can be tested directly against the puzzle's example.

## Input

`input.txt` holds one integer ID per line (the real input: 1990 lines,
values up to 3 digits but parsed as `u64` for headroom). Parsing: split the
file on lines, `trim` each line, skip empty lines, parse the rest to `u64`
with `str::parse`. A parse failure is a hard error (`expect` with context) —
the puzzle guarantees a clean integer list.

## Data structures

- `Vec<u64>`: the parsed list of IDs (transient, could also be counted
  while parsing).
- `FxHashMap<u64, u32>` (from vendored `rustc-hash`): frequency map from ID
  to occurrence count.
- `Vec<(u64, u32)>`: the distinct IDs with their counts, materialized for
  sorting.

## Algorithm

1. Parse the input string into IDs — `O(n)` for `n` lines.
2. Count each ID in the hash map — `O(n)` average.
3. Collect the map into a vector of `(id, count)` — `O(d)` for `d` distinct
   IDs.
4. Sort that vector by `count` descending, breaking ties by ID descending
   (deterministic; see Edge cases) — `O(d log d)`.
5. Multiply the IDs of the first `k = 3` entries (or all `d` entries if
   `d < k`) — `O(k)`.

Total: `O(n + d log d)`. With `n = 1990` and small `d`, runtime is well
under a millisecond. The library function is
`common::top_k_product(ids: &[u64], k: usize) -> u64` (takes `k` so both the
example and the real run use the same code path); the binary calls it with
`k = 3`, using `common::parse_ids(&str) -> Vec<u64>` for parsing.

## Edge cases

- **Ties at the cutoff**: if the 3rd and 4th most frequent IDs share a
  count, the puzzle's wording does not disambiguate; the real input is
  expected to be unambiguous (verified during the build). The implementation
  still defines a deterministic tie-break — descending ID — so results are
  stable.
- **Fewer than `k` distinct IDs**: multiply all distinct IDs' IDs together
  (the puzzle input can't hit this, but the function defines it).
- **Empty input**: the empty product is `1`.
- **Blank lines / trailing newline / surrounding whitespace**: skipped or
  trimmed during parsing.
- **Overflow**: three 3-digit IDs fit comfortably in `u64`.

## Tests

1. **Puzzle example** (primary): the 21-line list from the puzzle
   (`57,57,55,57,76,78,57,45,43,78,43,76,43,78,57,45,57,76,43,43,76`)
   gives top-three IDs 76 (×4), 57 (×6), 43 (×5) and product **[puzzle example removed]**.
   Tested via `top_k_product(&ids, 3)`.
2. **Tie-break determinism**: `[10, 10, 20, 20, 30]` with `k = 2` — IDs 10
   and 20 tie at the top-2 boundary with count 2 each; the deterministic
   rule (higher ID first) selects 30 (count 1)? No: counts — 10×2, 20×2,
   30×1 — so top 2 are 20 and 10 → product **200**. The test pins the
   tie-break so any change is visible.
3. **Fewer distinct than k**: `[7, 7, 9]` with `k = 3` → only two distinct
   IDs → product `7 * 9 = 63`.
4. **Parsing**: input string with blank lines, trailing newline and leading
   spaces parses to exactly the intended `Vec<u64>`.
5. **End-to-end** on the assembled list from case 1 via `parse_ids` +
   `top_k_product`, again expecting **[puzzle example removed]**.

## Self-test

- `cargo test` (workspace): 6/6 tests pass in the `common` crate, zero
  elsewhere (`day01` has no tests). First run as a red phase: all 6 failed
  on `todo!()` stubs before the implementation existed.
- `cargo run --release` from `/work` (cwd holds `input.txt`, the 1990-line
  puzzle input): prints `[answer]` and nothing else (stdout is exactly
  `[answer]\n`, checked with `od -c`); wall time ~0.37 s including binary
  startup — the computation itself is sub-millisecond as predicted.
- Cross-check: the top three counts in the real input are 7, 6, 6 for IDs
  908, 447, 812, and 908×447×812 = [answer]; the fourth-highest count is
  5, so the tie-break rule never affects part 1's answer.
- Departures from plan: none. The build added one extra test case
  (`empty_input_product_is_one` covering both functions) beyond the listed
  five tests; structure (workspace, `common` lib, single `day01` binary
  reading `input.txt` from cwd) is exactly as planned.

### Part 2 self-test

- `cargo test` (workspace): 10/10 tests pass in `common` (6 part 1 + 4 part
  2). Red phase first: `bottom_k_product` unresolved (E0425, 5 errors)
  before the implementation existed; green after.
- `cargo run --release` from `/work` (input.txt = the 1990-line puzzle
  input, copied from `/puzzle/input.txt`): prints `[answer]` and nothing
  else (stdout exactly `[answer]\n`, checked with `od -c`); wall time
  0.38 s including startup, computation sub-millisecond as predicted.
- Cross-check: counts ascending in the real input — 640 ×1, 741 ×1, 335 ×2,
  then 3 — so the bottom three are unambiguous (no tie at the cutoff) and
  640×741×335 = [answer] matches independently (`sort | uniq -c`).
- Departures from plan: none. `count_by_id` was factored out of part 1's
  function to be shared by both directions, as planned; the binary now
  prints only part 2's answer via `bottom_k_product(&ids, 3)`.

## Part 2

Part 2 asks for the product of the **three least common** IDs in the same
list (example: IDs 45 ×2, 78 ×3, 55 ×1 → 45×78×55 = **[puzzle example removed]**). The design
changes only in ranking direction: the same frequency map is sorted by
count **ascending** (ties broken by ascending ID for determinism) and the
first `k = 3` IDs are multiplied. Parsing, data structures and complexity
(`O(n + d log d)`) are unchanged from part 1; the code lives next to part
1's in the `common` crate as
`common::bottom_k_product(ids: &[u64], k: usize) -> u64`, sharing the same
count-then-rank helper. The binary now prints only this part's answer.

Edge cases: a tie at the bottom-3 cutoff is broken deterministically by
ascending ID (the real input is checked for ambiguity during the build);
fewer than `k` distinct IDs multiplies all distinct IDs; empty input gives
1.

Tests (written red-first, before the implementation):

1. **Puzzle example**: the same 21-line list — least-three IDs 55 (×1),
   45 (×2), 78 (×3) — gives **[puzzle example removed]** via `bottom_k_product(&ids, 3)`.
2. **Tie-break determinism**: `[10, 20, 30]` all at count 1 with `k = 2`
   → lowest IDs win → product **200**; and an ascending-version of part
   1's case: `bottom_k_product(&[10, 20, 20, 30, 30], 2)` → 10 (×1) then
   20 (×2, lower ID) → **200**.
3. **Fewer distinct than k**: `bottom_k_product(&[7, 7, 9], 3)` = **63**.
4. **Empty input**: `bottom_k_product(&[], 3)` = **1**.
