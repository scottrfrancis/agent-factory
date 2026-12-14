---
principle: frequency counting with top-k selection
category: sorting and selection
principle_part2: frequency counting with bottom-k selection
category_part2: sorting and selection
---

# Day 1: Dusty Shed — Plan

## Approach

Count how often each container ID occurs with a hash map, then pick the three
IDs with the highest counts (top-k selection with k = 3) and multiply them.
The puzzle presumes the "three most common" are well defined, so the
selection also checks that the third-highest count is strictly greater than
the fourth-highest (otherwise the answer would depend on tie-breaking) and
reports an error instead of guessing.

## Input

`input.txt` is one decimal ID per line (the real input: 1990 lines, every ID
three digits, 100..=999, 500 distinct values). Parsing: `str::lines()`, trim
each line, skip empty lines (tolerates a trailing newline / CRLF), and parse
each with `str::parse::<u64>()`. A line that does not parse is an error
(`Result<Vec<u64>, String>` naming the bad line). IDs are kept as `u64` so the
product of three of them cannot overflow for any realistic ID width
(three 6-digit IDs < 10^18).

## Data structures

- `Vec<u64>` — the parsed IDs.
- `rustc_hash::FxHashMap<u64, usize>` — ID → occurrence count.
- `Vec<(u64, usize)>` — the (id, count) pairs, sorted by count descending,
  then by id ascending (only to make the order deterministic).

## Algorithm

All in the `common` library crate:

1. `parse_ids(input: &str) -> Result<Vec<u64>, String>` — as above. O(n).
2. `count_ids(ids: &[u64]) -> FxHashMap<u64, usize>` — one pass. O(n).
3. `top_k(ids: &[u64], k: usize) -> Result<Vec<u64>, String>` — build counts,
   collect into a vector, sort by `(Reverse(count), id)`, and take the first
   `k` ids. Errors if there are fewer than `k` distinct IDs, or if the k-th and
   (k+1)-th counts are equal (ambiguous selection). O(d log d) for d distinct
   IDs (d = 500 here; a full sort is simpler than a heap and costs nothing at
   this size).
4. `solve_part1(input: &str) -> Result<u64, String>` — `parse_ids`, then
   `top_k(.., 3)`, then the product of the three IDs.

The binary (`day01`) reads `input.txt` from the working directory, calls
`solve_part1` and prints the number alone; on error it prints the message to
stderr and exits non-zero. Total cost is linear in the input (~2000 lines),
well under a millisecond.

## Edge cases

- Trailing newline, blank lines, CRLF line endings, surrounding whitespace:
  ignored by trimming and skipping empty lines.
- Ties *within* the top three (e.g. two IDs both with the highest count) are
  fine — the set of three is still unique and multiplication is commutative.
- A tie straddling the 3rd/4th place makes "the three most common" ambiguous:
  error rather than an arbitrary pick. (The real input is unambiguous:
  counts 7, 6, 6, then 5.)
- Fewer than three distinct IDs: error.
- Non-numeric line: parse error naming the line.
- Overflow: IDs and product are `u64`.

## Tests

In `common` (unit tests):

1. **Example (puzzle):** the 21-line list
[puzzle example removed]
   45→2, 55→1.
4. **Parsing robustness:** `parse_ids("1\r\n2\n\n 3 \n")` → `[1, 2, 3]`;
   `parse_ids("1\nx\n")` → error.
5. **Tie inside top three is fine:** `"5\n5\n7\n7\n9\n9\n9\n1\n"` → top three
   {9, 5, 7}, product `315`.
6. **Ambiguous tie at the boundary:** `"1\n1\n2\n2\n3\n4\n"` asks for
   top 3 while 3 and 4 both occur once → `top_k(.., 3)` is an error.
7. **Too few distinct IDs:** `"1\n2\n"` → `solve_part1` is an error.

The example uses the same parameter as the real puzzle (k = 3), so no special
parameterised entry point is needed beyond `top_k`; the binary uses k = 3.

## Part 2

Part 2 asks for the three *least* common IDs instead: the same counting,
but bottom-k selection (k = 3) by count. "Least common" ranges only over
IDs that actually appear in the list (count ≥ 1); IDs absent from the list
are not candidates.

What changes in the design:

- `select_by_count(ids: &[u64], k: usize, order: CountOrder) ->
  Result<Vec<u64>, String>` — new shared helper in `common`, with
  `pub enum CountOrder { MostCommon, LeastCommon }`. It builds the counts,
  sorts the (id, count) pairs by `(Reverse(count), id)` for `MostCommon` or
  `(count, id)` for `LeastCommon`, and applies the same two checks as before
  (fewer than `k` distinct IDs → error; k-th and (k+1)-th counts equal →
  ambiguous, error). O(d log d), d = 500.
- `top_k(ids, k)` becomes `select_by_count(ids, k, MostCommon)` (behaviour
  unchanged, part 1 tests keep passing).
- `bottom_k(ids, k)` = `select_by_count(ids, k, LeastCommon)`, least common
  first, ties broken by smaller id.
- `solve_part2(input: &str) -> Result<u64, String>` — `parse_ids`,
  `bottom_k(.., 3)`, product of the three IDs (`u64`).
- The binary now calls `solve_part2` and prints that answer alone.

Part 2 edge cases: ties inside the bottom three are fine; a tie straddling
the 3rd/4th least common count is an error. The real input is unambiguous:
640×1, 741×1, 335×2, then many IDs at 3.

Part 2 tests (in `common`, example first):

8. **Example (puzzle):** the same 21-line example → `solve_part2` =
   [puzzle example removed].
9. **Example bottom three:** `bottom_k(example, 3)` = `[55, 45, 78]`
   (counts 1, 2, 3).
10. **Tie inside bottom three is fine:** `"1\n2\n3\n3\n4\n4\n4\n"` →
    `bottom_k(.., 3)` = `[1, 2, 3]`, `solve_part2` = `6`.
11. **Ambiguous tie at the boundary:** `"1\n2\n3\n3\n4\n4\n"` (3 and 4
    both occur twice) → `bottom_k(.., 3)` is an error.
12. **Too few distinct IDs:** `"1\n2\n"` → `solve_part2` is an error.

The example uses the same k = 3 as the real puzzle, so `bottom_k` with k = 3
serves both; the binary uses k = 3.

## Self-test

- Layout: cargo workspace `/work` with `common` (library: `parse_ids`,
  `count_ids`, `top_k`, `solve_part1`, plus unit tests) and one binary
  `day01`. Only vendored `rustc-hash` used; toolchain 1.100.0, offline.
- `cargo test`: 7 passed, 0 failed (all tests listed above), no warnings.
- `cargo run --release` in `/work` (reads `/work/input.txt`, a copy of
  `/puzzle/input.txt`): prints `[answer]` followed by a newline and nothing
  else; exit code 0; about 0.02 s wall time with the build already done
  (release build itself took ~0.3 s incremental).
- Cross-check: `sort | uniq -c | sort -rn` on the input gives 908×7, 812×6,
  447×6, then several IDs at 5, so the top three are unambiguous and
  908 × 812 × 447 = [answer], same as the binary's output.
- Red/green: test 1 failed on `todo!()` stubs and then passed with the core
  implementation. Tests 2–5 (top-three order, counts, parsing, tie inside the
  top three) passed the first time they ran, because that core code already
  handled them, so they never went red. Tests 6–7 failed (no ambiguity or
  too-few check yet) and passed once those checks went into `top_k`.
- Where the build departed from the plan: nowhere in the design. One small
  detail the plan left open: `top_k` checks for "too few distinct IDs" before
  checking for ties, and the boundary-tie check only runs when there is a
  (k+1)-th ID.

### Part 2 self-test

- `cargo test --offline`: 12 passed, 0 failed (7 part 1 tests + 5 part 2
  tests 8–12), no warnings.
- Red/green: tests 8–12 were added first against `todo!()` stubs for
  `bottom_k` / `solve_part2`. All 5 failed (panicked), and the 7 part 1 tests
  still passed. Then `top_k` was refactored into `select_by_count` with
  `CountOrder`, `bottom_k` and `solve_part2` were added, and all 12 passed.
- The binary now calls `solve_part2`. `cargo run --release --offline` in
  `/work` (with `/work/input.txt` copied from `/puzzle/input.txt`, since the
  copy was missing from the workspace) prints `[answer]` plus a newline and
  nothing else; exit code 0; 0.024 s wall time with the build already done
  (incremental release build 0.44 s).
- Cross-check: `sort | uniq -c | sort -n` gives 640×1, 741×1, 335×2, then
  many IDs at 3, so the bottom three are unambiguous, and
  640 × 741 × 335 = [answer], which matches the binary.
- Where the build departed from the plan: nowhere. The ambiguity error
  message now names the ordering (`MostCommon`/`LeastCommon`) instead of
  "top".
