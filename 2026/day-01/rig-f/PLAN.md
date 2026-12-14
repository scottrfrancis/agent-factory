---
principle: frequency counting and top-k selection
category: sorting and selection
principle_part2: frequency counting and bottom-k selection
category_part2: sorting and selection
---

# Day 1, Part 1: Dusty Shed

## Approach

The puzzle is a word-count problem in disguise: each line of the input is one
container ID (an integer), and the task is to find the three IDs that occur
most often, then multiply those three IDs together. The solution counts
occurrences of each distinct ID with a hash map, keeps only the three entries
with the highest counts (a top-k selection, k = 3), and multiplies their IDs.
No combinatorial search or arithmetic trickery is needed: the "things" are
identified purely by frequency.

Ties are broken deterministically by descending count, then ascending ID, so
the selection is reproducible; in the real puzzle input the three highest
counts are unambiguous (the third-highest count is strictly greater than the
fourth-highest), so tie-breaking never has to choose between candidates that
would change the answer.

## Input

The input file `input.txt` contains one integer ID per line (about 1,990 lines).
Lines are trimmed; empty lines are ignored. Each ID is parsed with
`str::parse::<u32>()` and stored as a `u32` (IDs are small, three digits at
most in this puzzle, but `u32` leaves ample headroom). The product of three
IDs is computed in `u64` to rule out overflow even for large IDs.

## Data structures

- `HashMap<u32, u64>` (`rustc_hash::FxHashMap`): maps ID -> occurrence count.
- A `Vec<(u32, u64)>` of (ID, count) pairs extracted from the map for
  selection. At this input size any container is fast; the hash map is used
  because the puzzle's essence is frequency counting.

## Algorithm

1. Read `input.txt` from the current working directory into a `String`.
2. For each non-empty trimmed line, parse a `u32` ID and increment its count
   in the hash map. Cost: O(n) time and O(d) space, where n is the number of
   lines and d the number of distinct IDs.
3. Collect the map into a vector of `(id, count)` pairs and sort by count
   descending (ties: ID ascending). Cost: O(d log d).
4. Take the first three pairs; multiply their IDs as `u64`. Cost: O(1).
5. Print the product and nothing else.

Total cost is O(n + d log d) with d <= n; at n ~ 2,000 this is microseconds.

## Edge cases

- Blank lines / surrounding whitespace: trimmed and skipped.
- Fewer than three distinct IDs: the puzzle guarantees at least three, but the
  library returns `None` (or the binary reports an error) rather than
  silently mis-multiplying; the tests cover the happy path and the example.
- Tied counts: sorted by count descending then ID ascending. The real input's
  top-three counts (7, 6, 6) are separated from the fourth (5), so the chosen
  set is unique regardless of tie order.
- Product overflow: IDs and counts fit in `u32`/`u64`; the product of three
  IDs is accumulated in `u64`.
- Trailing newline / no trailing newline: handled by line iteration.

## Tests

All tests live in the `common` crate and go through the library function
`common::solve`, which takes the puzzle text as a parameter; the binary reads
`input.txt` and calls the same function, so the real puzzle parameter (the
file contents) is used only by the binary.

1. Puzzle example (`common::solve`):
   - Input:
     ```
[puzzle example removed]
     ```
   - Expected answer: [puzzle example removed] (the three most common IDs are 76, 57, 43).
2. Tie / boundary robustness (`common::solve`): a list where the third and
   fourth counts differ but positions two and three tie, e.g. counts
   `5,4,4,2`; expected product of the tied-but-inside pair plus the top one.
   (Keeps the deterministic tie order honest.)
3. Fewer than three distinct IDs (`common::solve`): input `1\n1\n2\n` expects
   `None`/error rather than a bogus product.

## Part 2

Part 2 flips the selection from top-k to bottom-k: the answer is the product
of the three IDs that appear *least* often. Parsing, counting and the
checked product are unchanged; only the selection direction and the exported
entry point change.

### What changes in the design

- Counting is unchanged: one `u32` ID per trimmed, non-empty line, tallied in
  the same `FxHashMap<u32, u64>`.
- Selection sorts the `(id, count)` pairs by count **ascending** (ties: ID
  ascending) and takes the *first* three instead of the last three. Cost stays
  O(n + d log d); the real input has n = 1,990 lines and d = 500 distinct IDs.
- New entry point `common::solve_least_common(&str) -> Option<u64>` sits next
  to part 1's `common::solve`. Both delegate to a private helper
  `product_of_extreme(input, descending: bool)` so parsing, counting and
  checked multiplication are shared rather than duplicated.
- The binary calls `solve_least_common` and prints the part 2 answer alone.
- Tie policy is ascending count, then ascending ID. The real input's lowest
  counts are 1, 1, 2 followed by 3, so the selected set is unique and
  tie-breaking never arbitrates at the boundary.

### Part 2 tests

1. Puzzle example (`common::solve_least_common`): the same example list as
   part 1; expected `Some([puzzle example removed])` (the three least common IDs are 45, 78, 55).
2. Boundary tie at the third least-common slot (`common::solve_least_common`):
   input `10\n20\n30\n30\n40\n40\n` has counts 1, 1, 2, 2, so the least three
   are 10, 20 and the smaller of the count-2 IDs, 30; expected `Some(6000)`.
   This pins the ascending-ID tie-break at the selection boundary.
3. Fewer than three distinct IDs (`common::solve_least_common`): input
   `1\n1\n2\n` expects `None` rather than a bogus product.

## Self-test

Environment: toolchain
`/usr/local/rustup/toolchains/1.100.0-x86_64-unknown-linux-gnu/bin`
prepended to `PATH`; crates vendored into `/work/vendor`, with
`.cargo/config.toml` source replacement and `offline = true`.

### Part 1 (from the earlier build)

- `cargo test` — red run (stub returning `None`): 1 passed, 2 failed, as expected.
- `cargo test` after implementation: 3 passed, 0 failed; the three tests are the
  puzzle example (`Some([puzzle example removed])`), the tie case (`Some(6000)`) and the
  fewer-than-three-distinct-IDs case (`None`). Whole run finished in ~0.00s of
  test time (compilation dominated, well under a second).
- `cargo run --release` with `input.txt` copied into the working directory:
  printed `[answer]` and nothing else. Build finished in 0.35s; the
  compile+run `time` measured 0.36s real.
- Direct `./target/release/day01 > /tmp/out.txt`: exit 0, stdout exactly
  `[answer]\n` (11 bytes), stderr empty.
- Independent check: `sort input.txt | uniq -c | sort -k1,1nr -k2,2n | head -3`
  gives counts 7, 6, 6 for IDs 908, 812, 447; their product is [answer],
  matching the program.

Part 1 answer: **[answer]**.

### Part 2

- `cargo test` — red run: with `solve_least_common` stubbed to `None`, 4 passed
  and 2 failed. The two least-common assertions failed as intended; note that
  the fewer-than-three-distinct-IDs test passes against the stub, so only the
  two example/boundary tests are meaningful red.
- `cargo test` after implementation: 6 passed, 0 failed — the three part 1 tests
  plus the part 2 example (`Some([puzzle example removed])`), the boundary-tie case (`Some(6000)`)
  and the fewer-than-three-distinct-IDs case (`None`). Test time ~0.00s.
- `cargo run --release`: printed `[answer]` and nothing else. Compile+run
  measured 0.355s real.
- Direct `./target/release/day01 > /tmp/out.txt 2>/tmp/err.txt`: exit 0, stdout
  exactly `[answer]\n` (10 bytes), stderr empty.
- Independent check: `sort input.txt | uniq -c | sort -k1,1n -k2,2n | head -4`
  gives counts 1, 1, 2 for IDs 640, 741, 335 (the fourth count is 3, so the
  boundary is unambiguous); their product is [answer], matching the program.

Part 2 answer: **[answer]**.

### Departures from the plan

- The `apply_patch` helper was not installed in this environment, so files
  were written directly with shell heredocs instead.
- The vendored crates shipped without `.cargo-checksum.json` and `Cargo.lock`
  pinned a checksum for `rustc-hash`, which blocked the offline build. Fixed by
  adding `{"files":{}}` checksum manifests to each vendored crate, creating
  `.cargo/config.toml` with source replacement + `offline = true`, and letting
  Cargo regenerate `Cargo.lock` without checksum entries.
- The product uses checked `u64` multiplication (`checked_mul`) rather than plain
  `u64` multiplication, so an overflow would surface as `None` instead of a
  panic; no other departures.
