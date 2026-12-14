---
principle: frequency counting plus top-k selection
category: sorting and selection
principle_part2: bottom-k selection by frequency (the mirrored comparator)
category_part2: sorting and selection
---

# Plan, Day 1: Dusty Shed (parts 1 and 2)

## Approach

The input is a flat list of container ID numbers, one per line. The question asks
for the product of the three IDs that appear most often, which is a pure
frequency-analysis problem: tally how many times each distinct ID occurs, then
pick the `k = 3` IDs with the largest tallies and multiply those IDs (the
counts themselves are only used for ranking, never in the product).

We tally into a hash map `id -> count` while streaming over the whitespace
tokens of the input, then select the top `k` entries by count. Because the list
is tiny (under a few thousand IDs, at most a few thousand distinct ones), the
selection is done with a single linear scan that keeps the best `k` pairs in a
small sorted vector - no heap, no full sort needed, though a full sort of the
distinct entries would cost the same at this size. The design is parameterised
on `k` so the puzzle example is exercised through exactly the same code path the
binary uses.

Ordering rule: count descending, and for equal counts ID ascending. This makes
the selection deterministic; the chosen *set* of three IDs is unambiguous
whenever the count at rank 3 differs from the count at rank 4 (true for the
real input), and the product is unaffected by the tie-break in every case where
the set is unique.

## Input

`input.txt` is read from the binary's working directory via
`common::read_input` (`std::fs::read_to_string`, erroring with a clear message
if the file is missing).

The file has no header, no separators other than newlines, and a trailing
newline. Parsing: `common::parse_ids(&str) -> Vec<u64>` splits on any run of
whitespace (`str::split_whitespace`, so blank lines and stray spaces/tabs are
harmless) and parses each token as `u64`, panicking with the offending token on
a malformed line. `u64` for the IDs means the product of three IDs (worst case
`999^3 < 10^9`, and generally far below `2^64`) cannot overflow.

## Data structures

- `Vec<u64>` - the parsed ID list (the whole input fits comfortably in memory).
- `rustc_hash::FxHashMap<u64, usize>` - `id -> occurrences`; the only structure
  that actually holds the data during the solve.
- `Vec<(u64, usize)>` of length at most `k` - the running top-`k` winners as
  `(id, count)` pairs, kept in the output order (count descending, ID
  ascending).

## Algorithm

`common::top_k_product(ids: &[u64], k: usize) -> Option<u64>`:

1. Reject `k == 0` (no meaningful product); reject an empty tally below.
2. For each ID, increment `counts[id]`. Cost `O(n)` with `n` IDs.
3. Scan the `d` distinct entries once, inserting each into the top-`k` vector if
   it outranks the current worst kept entry (compare count descending, then ID
   ascending, truncating to `k`). Cost `O(d * k)` = `O(d)` for fixed `k`.
4. If fewer than `k` distinct IDs exist, return `None`; else multiply the `k`
   kept IDs together and return `Some(product)`. Cost `O(k)`.

Total: `O(n + d)` time, `O(d)` extra space. At the real size (`n = 1990` lines,
`d <= 999` distinct 3-digit IDs) this is a few thousand hash operations -
microseconds; the run is dominated by process start-up.

The binary (`day01`, the workspace's only binary) calls
`top_k_product(&parse_ids(&input), 3)` and prints the answer alone, with a
trailing newline; it panics if the answer is `None`.

## Edge cases

- Trailing newline on the last line, and any blank lines or extra spaces:
  absorbed by `split_whitespace`.
- IDs repeated adjacently or scattered: irrelevant, the tally is order-free.
- Fewer than three distinct IDs (e.g. a list of one repeated ID): the puzzle
  guarantees six types of things and asks for the three most common, so this is
  out of spec; `top_k_product` returns `None` and the binary would report it.
  `k == 0` likewise returns `None`.
- Ties: the puzzle's example has no tie at the rank-3 cut. In our real input the
  frequencies at the cut are distinct (rank 3 has count 6, rank 4 has count 5),
  so the three winning IDs form a unique set and the product is unambiguous. If
  a tie ever straddled the cut the puzzle's answer would be ill-defined; our
  deterministic tie-break (smaller ID first) merely keeps the output stable.
- Overflow: three IDs from a 3-digit list give a product below `10^9`; `u64`
  arithmetic never overflows here.
- Malformed/non-numeric token: panic naming the token rather than silently
  skipping it.

## Tests

In `common/src/lib.rs` (`cargo test`).

1. `example_from_puzzle` - the puzzle's example list, the 21 IDs
   `57 57 55 57 76 78 57 45 43 78 43 76 43 78 57 45 57 76 43 43 76` as one
   newline-separated string, through `top_k_product(&parse_ids(s), 3)`.
   Expected: `Some([puzzle example removed])` (top three IDs `57`, `43`, `76`).
2. `top_k_ordering_is_count_then_id` - same example string, `k = 3`, via the
   ordering it produces (exposed as `top_k_ids(&parse_ids(s), 3)`):
   expected `vec![57, 43, 76]` (counts 6, 5, 4).
3. `parameterized_k_one` - input `"5\n5\n7\n"`, `k = 1` -> `Some(5)`; confirms
   the same example machinery works for a different `k` than the puzzle's 3
   (`top_k_product` takes `k` as a parameter; the binary passes 3).
4. `parameterized_k_two` - input `"12\n7\n12\n7\n7\n"`, `k = 2` -> `Some(84)`
   (counts: `7` -> 3, `12` -> 2; product `7 * 12`).
5. `tie_break_prefers_smaller_id` - input `"3\n3\n5\n5\n"`, `k = 2`; both have
   count 2, so `top_k_ids(..., 2)` must be `vec![3, 5]` (count descending, ID
   ascending) and `top_k_product(..., 2)` must be `Some(15)`.
6. `fewer_distinct_ids_than_k` - input `"7\n7\n7\n"`, `k = 3` -> `None`; and
   `k = 0` -> `None`.
7. `whitespace_tolerant_parsing` - the example with extra blank lines, spaces
   and CRLF parses to the same 21 IDs and still gives `Some([puzzle example removed])`.

## Part 2

**What the puzzle now asks.** The same list of IDs, but the product of the three
IDs that appear *least* often. On the puzzle's example the answer is
`45 * 78 * 55 = [puzzle example removed]` (counts 2, 3, 1 respectively).

### Approach

Nothing about the question's shape changes: it is still "tally the IDs, then
select `k = 3` entries by frequency and multiply the selected IDs". Part 2 is
the mirrored selection — bottom-`k` instead of top-`k` — so only the *ranking
key* changes. Part 1 ranks a tally entry `(id, count)` by
`(count, Reverse(id))` under "larger key ranks better" (bigger count wins, ties
go to the smaller ID); part 2 ranks it by `(Reverse(count), Reverse(id))`
(smallest count wins, ties still to the smaller ID).

Rather than copy-paste the selection loop, the shared parts move into two
private helpers in `common`: `tally(&[u64]) -> FxHashMap<u64, usize>` and
`select_k_ids(ids, k, key)`, generic in the ranking key `K: Ord + Copy`, with
`key: Fn(u64, usize) -> K` called once per distinct entry. Both keys are total
orders on distinct entries (no two entries share a count *and* an ID), so the
selected set and its order never depend on the hash map's iteration order.
`k_product(ids, k, key)` wraps the selection with the `k == 0` / not-enough-
distinct-IDs guards and the multiplication.

The public API keeps part 1's `top_k_ids` and `top_k_product` unchanged in
name, signature and behaviour, and adds `bottom_k_ids` and `bottom_k_product`
as exact mirrors — two-line wrappers that pass the mirrored key. The binary's
constant is renamed `BOTTOM_K = 3` and it calls `bottom_k_product`, so it now
prints part 2's answer.

### Input

Unchanged. Same `input.txt` in the working directory, same
`common::read_input` and `common::parse_ids(&str) -> Vec<u64>`, same `u64` IDs.
Part 2 needs no new parsing, no new fields, no parameters.

### Data structures

Unchanged apart from one implementation detail: the bounded winner list now
holds `(K, u64)` ranking-key/ID pairs instead of `(u64, usize)` (the count is
consumed when the key is built and never needed again). Still `Vec<u64>` for
the parsed IDs, `FxHashMap<u64, usize>` for the tally, and a `Vec` of length
`<= k` for the winners, kept best-first — i.e. for part 2, increasing count and
then increasing ID.

### Algorithm

`common::bottom_k_ids(ids: &[u64], k: usize) -> Vec<u64>`:

1. `tally`: one pass over the `n` IDs, `counts[id] += 1`. `O(n)`.
2. Scan the `d` distinct entries once; for each build
   `key = (Reverse(count), Reverse(id))`; skip it when `k` entries are already
   held and it does not outrank the worst held one; otherwise `partition_point`
   + `insert` to keep the vector sorted best-first, then `truncate(k)`.
   `O(d * k)`.
3. Return the IDs in best-first order; empty when fewer than `k` distinct IDs
   exist.

`common::bottom_k_product(ids, k)` = product of those `k` IDs, `None` if
`k == 0` or fewer than `k` distinct IDs occur. `O(n + d)` time, `O(d)` extra
space — at `n = 1990`, `d <= 999` this is microseconds, so the measured wall
time is process start-up. Same cost as part 1: bottom-`k` is not cheaper or
dearer than top-`k`, it just reads the other end of the ranking.

### Edge cases

- **Ties now actually occur at the top of the ranking.** In the real input the
  two rarest IDs, `640` and `741`, both occur exactly once, so the tie-break
  (smaller ID first) decides the *order* in which the first two winners are
  reported, though not the winning set: the rank-3 cut falls between count 2
  (`335`) and count 3, a tie-free boundary, so the three least common IDs form a
  unique set and the product is well-defined. This is why the tie-break gets its
  own test here (`bottom_tie_break_at_the_cut`), where part 1's input had a
  slope (7, 6, 6, 5) instead of a plateau.
- **Selecting by ID instead of by count** is the natural bug this part invites
  (a "least common" that is really "smallest"): test
  `bottom_picks_rarest_not_smallest` makes the rarest-vs-smallest distinction
  explicit, with the most frequent ID being the numerically smallest.
- `d == k`: every distinct ID is selected, so bottom and top must agree as sets
  and their products must be equal (`top_and_bottom_coincide_when_distinct_equals_k`)
  — a regression guard that the mirrored key did not, say, invert the order or
  drop an entry.
- Ties straddling the cut generally: the answer would be ill-defined; the
  deterministic key keeps output stable and matches part 1's convention.
- Fewer than three distinct IDs, or `k == 0`: `None`, as in part 1.
- Whitespace/blank-line tolerance, malformed token panic, and `u64` overflow
  (`<= 999^3 < 10^9`): all inherited from part 1, unchanged.

### Tests

All in `common/src/lib.rs`, on top of part 1's seven, which must keep passing
unchanged (`bottom_k_ids` / `bottom_k_product` take `k` as a parameter exactly
as `top_k_*` do; the binary passes the puzzle's 3).

1. `example_from_puzzle_bottom` - the puzzle's 21-ID example string, through
   `bottom_k_product(&parse_ids(EXAMPLE), 3)`. Expected: `Some(193_050)`
   (puzzle's stated answer; IDs `55`, `45`, `78`).
2. `bottom_ordering_is_count_then_id` - same example,
   `bottom_k_ids(&parse_ids(EXAMPLE), 3)`. Expected: `vec![55, 45, 78]`
   (counts 1, 2, 3 - ascending, unlike `top_k_ids`'s `vec![57, 43, 76]`).
3. `bottom_parameterized_k_one` - input `"5\n5\n7\n"`, `k = 1` -> `Some(7)`
   (`7` occurs once, `5` twice); mirrors part 1's `parameterized_k_one`, whose
   answer for the same input is `Some(5)`.
4. `bottom_parameterized_k_two` - input `"12\n7\n12\n7\n7\n"`, `k = 2` ->
   `Some(84)` (counts `12` -> 2, `7` -> 3; both selected, product `12 * 7`).
5. `bottom_tie_break_at_the_cut` - input `"4\n4\n6\n6\n9\n9\n9\n"`, `k = 2`:
   counts `4` -> 2, `6` -> 2, `9` -> 3, so the two winners are a tie broken
   toward the smaller ID: `bottom_k_ids(..., 2) == vec![4, 6]` and
   `bottom_k_product(..., 2) == Some(24)`.
6. `bottom_picks_rarest_not_smallest` - input `"1\n1\n2\n3\n"`, `k = 2`: counts
   `1` -> 2, `2` -> 1, `3` -> 1. Expected `bottom_k_ids(..., 2) == vec![2, 3]`
   and `bottom_k_product(..., 2) == Some(6)`, while
   `top_k_ids(..., 1) == vec![1]` - the numerically smallest ID is the *most*
   frequent and must not be chosen.
7. `bottom_fewer_distinct_ids_than_k` - input `"7\n7\n7\n"`:
   `bottom_k_product(..., 3) == None` and `bottom_k_product(..., 0) == None`.
8. `top_and_bottom_coincide_when_distinct_equals_k` - input
   `"1\n2\n2\n3\n3\n3\n"` with `k = 3` (exactly three distinct IDs):
   `top_k_product == bottom_k_product == Some(6)`, and the two selections are
   the same set of IDs.
9. `top_and_bottom_disjoint_when_counts_are_distinct` - IDs `1..=5` repeated
   `1..=5` times respectively: `bottom_k_ids(..., 2) == vec![1, 2]` and
   `top_k_ids(..., 2) == vec![5, 4]`.
10. `whitespace_tolerant_parsing_bottom` - the messy-space variant of the
    example still yields `Some(193_050)` through `bottom_k_product`, confirming
    the shared parse path.

## Self-test (part 1)

Toolchain: the pinned default, `cargo 1.100.0` / `rustc 1.100.0`
(`x86_64-unknown-linux-gnu`), everything built with `--offline` against the
vendored sources in `/opt/vendor`; the only dependency used is `rustc-hash`
(`itertools` was dropped from `common` since nothing needed it, which removed
the last build warning).

Test-first sequence: `common/src/lib.rs` was written with only the seven tests
from `Tests` above; the first `cargo test --offline` was red with
`error[E0432]: unresolved imports crate::parse_ids, crate::top_k_ids,
crate::top_k_product`. After the implementation went in, two red states were
caught and fixed before going green:

1. Six tests failed with an empty selection — the "is this worse than the
   current worst" guard in `top_k_ids` fired even while fewer than `k` entries
   were still held, so the winner list never filled up. Fixed by only comparing
   against the worst kept entry when `best.len() == k`.
2. `fewer_distinct_ids_than_k` failed — `top_k_product(_, 0)` returned
   `Some(1)` (the empty product) instead of `None`; fixed with the explicit
   `k == 0` guard that step 1 of the Algorithm already promised.

Final state, from a `cargo clean`:

- `cargo test --offline` — all 7 tests pass
  (`test result: ok. 7 passed; 0 failed`), plus the two empty test binaries for
  the `day01` lib/bin targets; whole suite in 0.30 s wall, 0 warnings.
- `cargo run --release --offline -p day01` — prints `[answer]` and nothing
  else (captured stdout is exactly one line, no stderr). Build + run 0.33 s
  wall from a clean tree; the binary alone runs in ~1 ms (`real 0m0.001s`), so
  the wall time is process start-up, as the cost analysis predicted.
- Answer cross-checked independently with `tr | sort | uniq -c | sort -rn`:
  counts are `908` → 7, `812` → 6, `447` → 6, next `999` → 5, over 1990 IDs, so
  `908 * 812 * 447 = [answer]` and, as claimed under *Edge cases*, the rank-3
  cut (6 vs 5) is a tie-free boundary, making the winning set unique.
- The binary was also run from inside `day01/` (which holds its own copy of
  `input.txt`) and printed the same answer, confirming the
  read-`input.txt`-from-the-working-directory contract.

Departures from the plan: only two, both cosmetic. (a) `common::read_input_from`
was added next to `read_input` so the path can be named by callers/tests;
(b) the unused `itertools` dependency was dropped. The functions, types,
ordering rule and test names are as specified above.

## Self-test (part 2)

Toolchain and dependencies as in part 1: the pinned `cargo 1.100.0` /
`rustc 1.100.0`, everything `--offline` against the vendored sources; the only
crate still used is `rustc-hash`. `input.txt` was copied from
`/puzzle/input.txt` into `/work`, since the workspace had no copy and the
binary reads `input.txt` from its working directory.

Test-first sequence:

1. Red: the ten part 2 tests were appended to `common/src/lib.rs` before any
   part 2 code existed; `cargo test --offline` failed with
   `error[E0432]: unresolved imports `super::bottom_k_ids`, `super::bottom_k_product``.
2. Green: the tally/selection loop was generalised into the private `tally`,
   `select_k_ids`, `k_product` helpers plus the `most_frequent` /
   `least_frequent` key functions, `bottom_k_ids` / `bottom_k_product` were
   added as wrappers, and `cargo test --offline` passed all 17 tests on the
   first run - no logic bug survived into the green state this time (part 1's
   two red states were already covered by the kept tests).
3. `day01/src/main.rs` was switched to `bottom_k_product(&ids, BOTTOM_K)`.

What ran, from a `cargo clean`:

- `cargo test --offline` — `test result: ok. 17 passed; 0 failed` (the 7 part 1
  tests, unchanged, plus the 10 part 2 tests), zero warnings; 0.36 s wall
  including compilation of the workspace.
- `cargo build --offline --all-targets` — no warnings.
- `cargo run --release --offline` from `/work` — prints `[answer]`; 0.31 s wall
  for build + process, and `./target/release/day01` alone runs in 0.001 s, i.e.
  start-up only, as the cost analysis predicts.
- Answer-alone check: captured stdout is exactly
  `1 5 8 8 7 0 4 0 0 \n` per `od -c` (10 bytes, one line, no stderr output).

Independent cross-checks (outside the Rust code):

- `sort input.txt | uniq -c | sort -k1,1n -k2,2n | head -3` gives
  `1 640`, `1 741`, `2 335`, and `640 * 741 * 335 = [answer]`, matching the
  binary.
- The count histogram is 2 IDs at count 1, 1 ID at count 2, 166 at count 3, …
  over `n = 1990` IDs and `d = 500` distinct ones, so the rank-3 cut falls
  between count 2 and count 3: the tie-free boundary *Edge cases* predicted, so
  the set of three least common IDs is unique even though the count-1 tie
  between `640` and `741` exercises the tie-break in the output order.
- Part 1 regression: its answer for the real input is still
  `908 * 812 * 447 = [answer]` via `uniq -c | sort -rn`, confirming the
  generic refactor preserved the old behaviour even though the binary no longer
  prints that value.

Departures from the plan: (a) the plan specified the two ranking keys but not
their names, so they became the named functions `most_frequent` and
`least_frequent`, which also keeps `select_k_ids`'s key type inferable in one
place; (b) the winner vector holds `(K, u64)` rather than `(u64, usize)` - the
detail already flagged under *Data structures*; (c) test 9
(`top_and_bottom_disjoint_when_counts_are_distinct`) builds the `Vec<u64>`
directly instead of round-tripping generated text through `parse_ids`, since
only the selection is under test there; (d) the messy-input example is now a
shared `MESSY_EXAMPLE` constant used by both whitespace tests, so part 1 and
part 2 provably parse the identical bytes; (e) part 1's `## Self-test` heading
was renamed `## Self-test (part 1)` to keep both records side by side. The
public functions, the ordering rule and all test names are as specified.
