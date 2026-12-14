---
principle: "frequency counting + top-k selection"
category: "sorting and selection"
principle_part2: "frequency counting + bottom-k selection"
category_part2: "sorting and selection"
---

# Day 1: Dusty Shed (parts 1 & 2)

Given a list of container ID numbers, find the three IDs that occur most often (part 1)
and the three that occur least often (part 2), and print the product of the selected IDs.
The binary currently answers **part 2**.

## Approach

The problem is a straight frequency analysis: count how many times each ID appears,
then pick the `k = 3` IDs with the largest counts and multiply them.

Counting is done with a hash map from ID to occurrence count (one pass over the
input). Selecting the top `k` is done on the map's entries, which are far fewer than
the input lines, so a plain sort of the entries is cheapest and simplest. The order
used is by count descending, breaking ties by ID descending, which makes the result
deterministic; the puzzle's own example lists its winners as `76, 57, 43`, i.e. ID
descending, and the product does not depend on the tie-break at the real input's cut
line anyway (see Edge cases). The top-`k` size is a parameter (`k`), so the worked
example and hypothetical variants can be tested through the same function the binary
calls; the binary uses `k = 3`.

## Input

`input.txt` in the working directory (a copy of `/puzzle/input.txt`, kept at the
workspace root, which is where `cargo run` is invoked): one decimal ID per line,
`1990` lines, every line a 3-digit number in `103..=999`, `500` distinct values, no
blank lines, trailing newline present.

Parsing: read the whole file to a `String`, `split_whitespace()` (tolerates blank
lines, `\r`, and a missing or present final newline), parse each token with
`str::parse::<u32>()`. A token that does not parse is a hard error — the puzzle
guarantees bare integers, so silently skipping bad tokens could hide a malformed
file. Result: `Vec<u32>` of IDs.

## Data structures

- `Vec<u32>` — the parsed IDs (only needed transiently; the counter could also be fed
  line by line).
- `rustc_hash::FxHashMap<u32, u32>` — ID -> occurrence count; at most `500` entries
  for the real input.
- `Vec<(u32 /*count*/, u32 /*id*/)>` — the map's entries, sorted for selection; only
  the first `k` are used.
- `u64` accumulator for the product.

## Algorithm

1. Parse input into `Vec<u32>` (cost `O(n)`).
2. `count_ids`: for each ID, increment its entry in the `FxHashMap` (`O(n)` expected,
   `n = 1990`).
3. `top_product(ids, k)`:
   - collect `(count, id)` pairs from the map: `O(d)` with `d` = distinct IDs (`500`);
   - sort by `count` descending, then `id` descending: `O(d log d)` ≈ `500 * 9`
     comparisons;
   - if `d < k`, return `None`;
   - fold the first `k` IDs with multiplying `u64`s, return `Some(product)`.
4. Print the product.

Total: `O(n + d log d)` time, `O(d)` extra space — microseconds at `n = 1990`. The
product is at most `999^3 < 1e9`, comfortably inside `u64` (and even `u32`).

## Edge cases

- Fewer than `k` distinct IDs in the list: `top_product` returns `None`; the binary
  reports the failure rather than printing a bogus number. (Not present in the real
  input: `500` distinct IDs.)
- Ties around the `k`-th place: broken by ID descending. In the real input the counts
  are `7` (id `908`), `6` (ids `812` and `447`), then `5` for the rest, so both
  count-`6` IDs fall inside the top three and the tie-break does not change the
  product.
- Trailing newline, blank lines, CRLF: handled by `split_whitespace`.
- Non-numeric token: parse error, propagated as a panic with a clear message rather
  than a silent skip.
- Repeated single ID (`[7,7,7]` with `k = 1` → `7`), and `k` equal to the number of
  distinct IDs (whole population multiplied).
- Product uses `u64` so a larger ID range could not overflow silently.

## Tests

Unit tests in `common/src/lib.rs`, plus a binary integration test:

1. Puzzle example (21 IDs, `k = 3` — same `k` as the real puzzle, different data):

   ```
   57 57 55 57 76 78 57 45 43 78 43 76 43 78 57 45 57 76 43 43 76
   ```

   expected `top_product(&ids, 3) == Some([puzzle example removed])` (the three IDs are `76`, `57`, `43`).
2. Frequency counting on the same example: `count_ids` gives `57 -> 6`, `43 -> 5`,
   `76 -> 4`, `78 -> 3`, `45 -> 2`, `55 -> 1`, and `500`/`1990` style totals are not
   asserted here — only these six entries and `map.len() == 6`.
3. Ordering/tie-break: `top_ids` on the example returns `[57, 43, 76]` (count desc),
   and on `[(id 5 x3), (id 9 x3), (id 7 x2)]` returns `[9, 5, 7]` (ties broken by ID
   descending).
4. Small `k`: example with `k = 1` → `Some(57)`, `k = 2` → `Some(57 * 43) = Some(2451)`.
5. Not enough distinct IDs: `top_product(&[4, 4, 9], 3) == None`.
6. Single repeated ID: `top_product(&[7, 7, 7], 1) == Some(7)`.
7. Parsing: `parse_ids("[puzzle example removed]\n\n")` → `vec![57, 57, 55]` (blank line and
   trailing newline tolerated).
8. Real input (`day01` binary integration test, runs the compiled binary with the
   workspace root as cwd so it picks up `./input.txt`): exits successfully, prints a
   single line matching `^\d+$`; part 1's expected value was `[answer]`, part 2's is
   `[answer]` (see `Part 2` below).

## Part 2

The Elf now needs the three *least* common IDs: the rarest containers are the ones that
are hard to find, and the answer is the product of those three IDs. For the example list
that is `55`, `45`, `78`, i.e. `[puzzle example removed]`.

**What changes in the design.** Nothing about counting: part 1 already builds the full
frequency table, so part 2 is the same selection with the comparison flipped —
`bottom-k` instead of `top-k`. Both are therefore expressed through one private core,
`select_ids(ids, k, rarest_first: bool)`, which sorts the `(count, id)` pairs by count in
the requested direction (ties still broken by ID descending, so the choice stays
deterministic) and takes the first `k`; `top_ids`/`top_product` and the new
`bottom_ids`/`bottom_product` are thin wrappers that set that flag. Keeping the sharing
here matters because the two parts must agree on how they count: any drift between the
part 1 and part 2 frequency tables would be an invisible bug.

Cost is unchanged: `O(n + d log d)` time, `O(d)` extra space, with `n = 1990` and
`d = 500`. The binary calls `bottom_product(&ids, 3)`; `k` stays a parameter so the
example is tested through the same function.

**Part 2 edge cases.** The boundary tie question is the interesting one: if more IDs
share the `k`-th-smallest count than there are remaining slots, the answer would be
ambiguous. In the real input it is not — the count histogram is `1:2 IDs, 2:1 ID, 3:166,
4:171, 5:157, 6:2, 7:1`, so the rarest two IDs (count `1`) plus the single count-`2` ID
fill exactly three slots and the next count up is `3`; no tie-break is involved and the
answer is forced. The rarest IDs are `741` and `640` (once each) and `335` (twice),
giving `[answer]`. Everything else from part 1 carries over: fewer than `k` distinct IDs
or `k == 0` → `None`; the product fits `u64`.

**Part 2 tests** (in `common/src/lib.rs`, same `example()` helper as part 1):

1. Puzzle part-2 example (21 IDs, `k = 3` — same `k` as the real puzzle, different data):

   ```
   57 57 55 57 76 78 57 45 43 78 43 76 43 78 57 45 57 76 43 43 76
   ```

   expected `bottom_product(&example(), 3) == Some(193_050)` (the IDs are `55`, `45`, `78`).
2. Selection order: `bottom_ids(&example(), 3) == Some(vec![55, 45, 78])` — counts
   ascending, the exact mirror of `top_ids(&example(), 3) == Some(vec![57, 43, 76])`.
3. Tie-break: `bottom_ids(&[5, 9, 5, 9, 5, 9, 7, 7], 3) == Some(vec![7, 9, 5])` — `7`
   (count `2`) is rarest, then the count-`3` tie `9` before `5`.
4. Smaller `k`: `bottom_product(&example(), 1) == Some(55)`,
   `bottom_product(&example(), 2) == Some(2475)` (`55 * 45`).
5. Whole population: `bottom_product(&example(), 6) == top_product(&example(), 6)`
   (`35_960_581_800`) — selecting every distinct ID from either end must agree.
6. Degenerate sizes: `bottom_product(&[4, 4, 9], 3) == None`, `bottom_ids(&[4, 4, 9], 3)
   == None`, `bottom_ids(&example(), 0) == None`, `bottom_product(&[7, 7, 7], 1) == Some(7)`.
7. Real input (`day01/tests/cli.rs`): the binary prints `[answer]` alone.

## Self-test

Part 2 run (all `cargo --offline`, toolchain `cargo 1.100.0` / `rustc 1.100.0`, no new
external crates — still only `rustc-hash`):

- Red first, twice over: with `bottom_ids`/`bottom_product` stubbed as
  `unimplemented!("part 2 ...")`, `cargo test -p common` gave `9 passed; 6 failed` (the six
  new part-2 tests). Then, with `main` still calling `top_product`, the updated CLI test
  failed with `left: "[answer]", right: "[answer]"`, i.e. it really does pin part 2's
  answer.
- Green: `cargo test --offline` → `15 passed; 0 failed` (lib unit tests, all nine part-1
  tests still passing) and `1 passed; 0 failed` (`day01` CLI test); doc-tests `0 passed`.
  `cargo build --release` is warning-free.
- `cargo run --offline --release` from `/work` (with `input.txt` there) prints
  `[answer]` alone; `./target/release/day01 | wc -c` is `10` bytes (9 digits + newline),
  so the answer and nothing else.
- Timing: the release binary runs in about `1 ms` (`time ./target/release/day01`,
  `real 0m0.001s`); `cargo run --release` end to end is `0.039 s`, dominated by cargo.
  Work performed: `1990` tokens parsed, `500` distinct IDs, one sort of `500` pairs.
- Independent cross-check, without Rust:
  `sort input.txt | uniq -c | sort -k1,1n -k2,2nr | head -3` gives `1 741`, `1 640`,
  `2 335`, and multiplying those IDs with `awk` gives `[answer]`, matching the binary.
  The count histogram from the same pipeline (`1:2 IDs, 2:1, 3:166, 4:171, 5:157, 6:2,
  7:1`) confirms the selection is not decided by a tie-break.

Part 1 self-test (kept for the record): `cargo test --offline` was `9 passed` lib +
`1 passed` CLI, `cargo run --release` printed `[answer]`, cross-checked with
`sort input.txt | uniq -c | sort -k1,1nr -k2,2nr | head -3` → `7 908`, `6 812`, `6 447`.
Those part-1 library tests still pass; only `main` changed.

## Departures from the plan

- The plan said `day01/input.txt`; the copy lives at the workspace root instead,
  because `cargo run` sets the binary's cwd to the directory cargo is invoked from.
  The CLI test therefore runs the binary with `CARGO_MANIFEST_DIR/..` as cwd.
- `top_ids`/`top_product` also return `None` for `k == 0` (an empty selection is not
  an answer), as spelled out under Edge cases; `bottom_ids`/`bottom_product` do the same.
- The tie-break tests use `[5, 9, 5, 9, 5, 9, 7, 7]` (`5` and `9` both count `3`, `7`
  counts `2`) so that the assertions `[9, 5, 7]` and `[7, 9, 5]` actually exercise a tie.
- Part 2 added a private `select_ids(ids, k, rarest_first)` shared by both ends rather than
  a second copy of the sort; `top_ids` is now a two-line wrapper, so part 1's public API,
  semantics and tests are unchanged. `select_ids` is private: the two public wrappers make
  the intent of each call site obvious and keep the direction flag from being mis-set.
- Nothing else: no `regex`/`itertools` needed, only `rustc-hash`.
