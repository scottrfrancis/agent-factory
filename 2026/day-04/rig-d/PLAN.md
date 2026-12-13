---
principle: wildcard-tolerant string periodicity
category: string processing
principle_part2: conflict-distance sieving (word-parallel difference set)
category_part2: bit manipulation
---

# Day 4: Perilous Pier - part 1

## Approach

Printing with `p` instructions produces the length-`L` truncation of the infinite
repetition of a pattern `t` of length `p`. So a barcode `s` of length `L` can be
reprinted with `p` instructions exactly when some pattern `t` of length `p` agrees
with every legible character of `s`: for each position `i` in `[0, L)`, `t[i mod p]`
must equal `s[i]` whenever `s[i]` is not `?`.

Fixing `p`, the pattern positions are independent: pattern position `j` is
constrained by the *residue class* `j, j+p, j+2p, ...` of the barcode, and all
legible characters in that class must be the same single colour (illegible `?`
positions constrain nothing and may take any colour). Hence `p` is feasible iff no
residue class contains two different legible colours. `p = L` is always feasible
(the pattern is the barcode itself with `?` filled in arbitrarily), so a feasible
`p` always exists and the answer for one barcode is the smallest feasible `p` in
`1..=L`. We scan `p` upward and stop at the first feasible one. No divisibility is
assumed, since the repetition is truncated rather than required to tile exactly
(`rgbrgbrgbr` has length 10 yet needs only `rgb`).

The final answer is the sum of the per-barcode minima.

## Input

`input.txt` in the binary's working directory: one barcode per line, each line a
non-empty string over `r`, `o`, `y`, `g`, `b`, `v` and `?`. Real input: 4006 lines,
lengths 2-8, 20000 characters total. Parsing is `lines()` + `trim()` + skip empty
lines; each barcode stays a `String` and is viewed as bytes inside the solver, where
`b'?'` marks "unconstrained" and any other byte is a colour. Lengths are tiny, so no
crates are needed (`itertools`, `regex`, `rustc-hash` go unused).

## Data structures

- `Vec<String>`: the barcodes, only used to total them in one call.
- Inside the solver, one `Vec<Option<u8>>` of length `L` indexed by residue `j < p`:
  `Some(colour)` once the class is fixed, `None` while it is still unconstrained.
  It is allocated once per barcode and reset to `None` for each candidate `p`
  (the first legible character of each class also re-seeds it, so the reset is the
  only clearing needed).

## Algorithm

`min_instructions(s) -> usize`:
1. `L = s.len()`; if `L == 0` return 0 (defensive; the input has no blank lines).
2. allocate `seen = vec![None; L]`; for `p` in `1..=L`:
   - set `seen[0..p]` to `None`;
   - for `i` in `0..L` with `s[i] != b'?'`: `j = i % p`; if `seen[j]` is `None`
     store `s[i]`, else if `seen[j] != s[i]` mark `p` infeasible and break;
   - if no clash occurred, return `p`.
3. Unreachable: `p = L` always succeeds (each residue class holds one position), so
   the function is total.

`total_instructions(text) -> usize` = sum of `min_instructions` over the non-empty
trimmed lines.

Cost per barcode: at most `O(L^2 log L)` byte visits and `O(L)` space; here `L <= 8`,
so a few hundred comparisons per line and roughly 2*10^4 character visits in total -
well under a millisecond for all 4006 lines.

## Edge cases

- Fully illegible barcode (`???`): no class ever clashes, so `p = 1`, matching the
  puzzle's 1.
- Barcode with no `?`: reduces to the truncated-period notion; `rgbrgbrgbr` gives 3
  even though 3 does not divide 10.
- A class containing a single legible character (typical for large `p`) is never a
  clash.
- Conflicting colours in *different* classes are fine; only within-class clashes
  matter (`o??v???y` puts `v` and `y` at positions 3 and 7, which rules out `p = 4`
  but not `p = 5`).
- Length-`L` patterns and `p = L` fall back to "print the barcode verbatim", so the
  minimum is always in `1..=L` even for a barcode with no repeats at all.
- Trailing newline / a possible blank final line: skipped, contributes 0.
- Comparison is byte-wise; `?` is the only wildcard.

## Tests

All in `common`'s test module, driving `min_instructions(&str) -> usize` (the period
is found by the function itself; no parameter differs between the examples and the
real puzzle, so the same entry point serves both) and `total_instructions(&str) ->
usize` for the aggregate.

[puzzle example removed]
7. `example_total` - input, the six example lines in order:

   ```
[puzzle example removed]
   ```

   -> `16`.
8. `beyond_real_input_length` - longer barcodes, to show nothing depends on the real
   input's max length of 8: `ryryryryryryryryryry` (length 20) -> `2`, and
   `ryryryryryryryryryyr` (length 20, the tail `yr` breaks every smaller period) ->
   `19`.
9. `single_colour_repeat` - input `rrrrrrr` -> `1`; `rrrrrry` -> `7`.
10. `empty_text_totals_zero` - input `` (and a text of only blank lines) -> `0`.

## Part 2

### What changes in the design

Two things, one trivial and one not.

1. **Input assembly.** The document is *one* barcode: delete every whitespace
   character (newlines, and defensively `\r`, tabs and spaces) and the remainder is
   the barcode, i.e. the whitespace-filtered `text`. For the real input that is
   4006 lines and 24006 bytes folded into a single 20000-character barcode. The
   question asked is then exactly part 1's question for that one string, so the
   answer is a single number rather than a sum of 4006 numbers.
2. **Scale.** Part 1's up-scan is fine at length ≤ 8 but is `O(L^2)` character visits
   in the worst case (a barcode like `rrrr…r` with a single legible `y` at the end
   clashes only at the last position, so every candidate `p` costs `Θ(L)`). At
   `L = 20000` that is 4·10^8 visits. Part 2 therefore gets a different algorithm
   whose cost is a *fixed* `Θ(L^2 / 64)` word operations, independent of how dense
   the clashes are, and which never inspects candidate periods one class at a time.

### Reframing: periods as divisors of conflict distances

The key observation is that the residue-class test can be restated without residue
classes at all. A period `p` is **infeasible** exactly when some class holds two
different legible colours, i.e. exactly when there are positions `i < i'` with

- `s[i]` and `s[i']` both legible and of different colours, and
- `i ≡ i' (mod p)`, i.e. `p | (i' - i)`.

So let `D = { d in 1..L-1 : ∃ i, s[i] and s[i+d] legible and of different colours }`,
the *conflict-distance set*, and the answer becomes

> `p*` = the smallest `p` in `1..=L` with no multiple of `p` inside `D`.

This formulation is what makes part 2 fast, and it is stated over **all** pairs in a
class, not merely pairs `p` apart, so it is immune to part 1's trap: a class
`r ? b` is a clash because the pair `(r, b)` sits at distance `2p`, which lands in
`D`; `?` breaking transitivity cannot hide it. Note `p = L` has no multiple in
`1..L`, so a feasible `p` always exists (the barcode verbatim).

### Building `D` word-parallel

`D` is a difference set of six position sets, and difference sets are what bitsets are
good at. Store the barcode as four bitsets over `W = ceil(L / 64)` `u64` words:

- `A` - legibility: bit `i` set iff `s[i] != '?'`;
- `P0, P1, P2` - the three bit planes of the colour index (`r=0, o=1, y=2, g=3, b=4,
  v=5`), bit `i` set iff that plane of `s[i]`'s index is 1. Illegible positions carry
  index 0 and are masked out by `A`, so they never produce a conflict.

With `shr(P, d)` the bitset whose bit `i` is `P`'s bit `i + d` (word shift `d / 64`,
bit shift `d % 64`, carrying in the next word; `d % 64 == 0` skips the carry to avoid
a shift-by-64), two positions `i` and `i + d` are both legible and differently
coloured exactly when they both lie in `A` and differ in at least one bit plane:

```
conflict[d] = ( OR over b in 0..3 of ((P_b >> d) ^ P_b)  &  A  &  (A >> d) ) != 0
```

One `O(W)` pass per distance instead of `O(L)` per distance, and one XOR-OR fold
instead of six per-colour comparisons: about `5 * W` word operations per `d`.

### Sieve

With `conflict[1..L]` materialised as a byte array, `p*` is found by scanning `p`
upward and testing multiples with an early break. Total multiple-tests are
`sum_p L / p = L ln L ≈ 2·10^5`, negligible next to building `D`.

### Approach (code)

`common` gains: `giant_barcode(&str) -> String` (whitespace-stripped barcode),
`conflict_distances(&[u8]) -> Vec<bool>` (`D`, bit-parallel),
`period_from_conflicts(&[bool], usize) -> usize` (the sieve) and
`giant_instructions(&str) -> usize` = sieve over `giant_barcode`, the part 2 entry
point the binary calls. `min_instructions` (the part 1 class scan) and
`total_instructions` are untouched and double as the independent oracle the sieve is
cross-checked against in tests. A small `canonical_pattern(&str, p) -> String` and
`reproduces(&str, &str) -> bool` pair let tests verify a reported period by actually
generating the printer output, as in part 1's cross-check.

### Input (part 2)

Same `input.txt`, parsed as `text.chars().filter(|c| !c.is_whitespace())` - strictly
more forgiving than part 1's `lines()` + `trim()`, which would silently accept
mid-line spaces; the puzzle's own wording is "removing all of the newlines" /
"removing the extra whitespace". Barcode characters are ASCII, so character and byte
filtering agree; `L` is then `s.len()` bytes.

### Data structures (part 2)

- `Vec<u64>` × 4 (bit planes `P0..P2` and legibility `A`), each `W = 313` words for
  `L = 20000` - ~10 KiB total, allocated once per call.
- `Vec<bool>` of length `L` for `conflict` (`L` bytes), plus the shift scratch buffer;
  the sieve itself only reads this array and the barcode length, so nothing per
  candidate `p` is allocated.

### Algorithm (part 2), with cost

1. `s = giant_barcode(text)`; if `s.is_empty()` return 0.
2. Fill `A`, `P0..P2` in one `O(L)` pass through a colour-index lookup table.
3. For `d` in `1..L`: fold `((P_b >> d) ^ P_b)` over the three planes, `& A & (A >> d)`,
   store the non-emptiness in `conflict[d]`. Cost at worst `Θ(L^2 / 64)` word ops ≈
   `2.5·10^7` at `L = 20000`; the word loop breaks at the first word that already
   proves a conflict, so in practice it is far below that bound (measured 0.3 ms for
   the whole real barcode).
4. For `p` in `1..=L`: scan `k = p, 2p, 3p, … < L`, break at the first `conflict[k]`;
   the first `p` that scans clean is the answer. Cost `O(L log L)` ≈ `2·10^5` tests.
5. Space `O(L / 64 + L)`.

### Edge cases (part 2)

- Empty document, or a document of only whitespace: empty barcode, 0 instructions.
- A single legible character anywhere (`?`…`x`…`?`): `D` is empty only if there is one
  colour present; the answer is 1 as in part 1 (`p = 1` has no conflict multiple).
- No legible characters at all (all `?`): `A` is empty, so `D` is empty, answer 1.
- Newline position is irrelevant by construction: the concatenation is whitespace
  *deletion*, not a per-line join, so line breaks must not introduce or remove
  constraints. A test asserts that re-wrapping the example document at arbitrary
  widths (and with blank lines, tabs and `\r\n` inserted) never changes the answer.
- `L` not a multiple of 64: bits above `L` in the last word are 0 in both `A` and the
  planes, so `A & (A >> d)` can never report a phantom conflict past the end; the
  `d == 0` case never arises (the loop starts at 1) and `d >= L` never arises either,
  so `shr` is never asked for a shift beyond the array.
- Truncated repetition: still no divisibility requirement, so `p*` need not divide `L`
  (`p* = 16` for the example barcode of length 70).
- `p = L` is always reported feasible, so the sieve is total.

### Tests (part 2)

Through `giant_instructions(&str) -> usize`, `giant_barcode(&str) -> String`, and the
period primitive `min_period(&[u8]) -> usize` (dispatches to the sieve). All are
self-contained; none reads `input.txt`.

1. `part2_example_document` - the puzzle's 14-line document (`rro??` … `?r??v?r`) ->
   `16`.
2. `part2_example_joined_barcode` - the same barcode already joined,
   `rro???g?g?????r???????g???yy?v?o???vb?g???y??v?or????r?o????????r??v?r`
   (length 70) -> `16`, and the puzzle's witness `rrovbrgogryybvro` satisfies
   `reproduces(witness, barcode)`, which also pins `giant_barcode`'s output.
3. `part2_whitespace_insensitive` - that document rewritten with `\r\n` endings,
   leading/trailing spaces, tabs and blank lines, and re-wrapped at widths 1, 5, 13
   and 70 -> still `16`; and the six part 1 example lines joined into one barcode
[puzzle example removed]
   `min_instructions` gives for the same characters - note it is *not* part 1's sum of
   16, since joining couples classes that used to be independent.
4. `part2_degenerates` - `` -> `0`; `   \n\t\r\n` -> `0`; `??????` -> `1`; a barcode
   with one legible colour, `????r????` -> `1`; `r` -> `1`.
5. `part2_matches_part1_on_examples` - each part 1 example line treated as a whole
[puzzle example removed]
   min_instructions(line)` there.
6. `part2_sieve_matches_class_scan` - randomised cross-check of the new sieve against
   part 1's class scan: a deterministic xorshift generator over lengths 0..=60 and
   wildcard densities (0%, 50%, 90%, 100% `?`), 40 barcodes each, asserting
   `min_period(s) == min_instructions(s)`; plus the adversarial shapes
   `r` * 40 + `y`, `r` * 40, `?` * 39 + `y`, and a pattern of length 7 repeated 9 times
   with every 3rd position wildcarded.
7. `part2_witness_round_trip` - for the example barcode, `reproduces(&
   canonical_pattern(barcode, min_period(barcode)), barcode)` is true, and for every
   `p < min_period` the canonical pattern does *not* reproduce it.
8. `part2_longer_than_part1_lengths` - scale, exercising the word-parallel path: an
   aperiodic 97-character pattern repeated 206 times (= 19982 characters) with every
   11th position replaced by `?` -> `97`, and the same barcode with only its first
   legible occurrence of each of the pattern's 97 residues kept (i.e. all other
   positions wildcarded) -> also `97`, since nothing smaller than the true period can
   satisfy the surviving constraints. Both are additionally asserted equal to
   `min_instructions` of the same string, so the large-scale sieve is checked against
   the class scan too.

## Self-test

Built test-first in the `/work` cargo workspace (`common` library + the single
`day04` binary), pinned offline toolchain `cargo 1.100.0 / rustc 1.100.0`, no
dependencies (`itertools`, `regex`, `rustc-hash` unneeded at these sizes).

### Part 1 (unchanged, re-verified)

- **Red:** with `min_instructions`/`total_instructions` stubbed to
  `unimplemented!()`, `cargo test --offline` reported
  `test result: FAILED. 0 passed; 10 failed` - every planned test present and failing.
- **Green:** after implementing, `cargo test --offline` reports
  `test result: ok. 10 passed; 0 failed; 0 ignored` for `common`'s lib, plus two
  `0 passed` results for the binary's (empty) test target and `common`'s doc tests.
  No warnings.
- **Run:** `cargo run --release -p day04` from `/work` prints exactly `[answer]\n` and
  nothing else (verified byte-wise with `od -c`: `7 9 0 2 \n`, 5 bytes, one line).
  The `day04` binary itself runs in about 2 ms per invocation wall time - 200
  consecutive bare-binary runs took 0.393 s, i.e. essentially all process startup;
  `cargo run --release` on a warm target takes ~0.2 s including cargo's own checks.
- **Independent cross-check:** a throwaway program (compiled with `rustc` under
  `target/`, then deleted) recomputed the total by a different route - build the
  canonical pattern per period (first legible colour per residue class, else `r`),
  generate the truncated repetition and match - and also brute-forced *all* 6^p
  colour patterns for every input line of length <= 5 and for all six worked
  examples. Both agreed with the library on every line and on the examples, giving
  the same total **[answer]** over all 4006 lines. (An earlier attempt at a cross-check
  that only compared positions `p` apart gave 7347 and was wrong, not the library:
  `?` breaks transitivity, so a class like `r ? b` is a clash that pairwise
  comparison misses. Worth remembering as the puzzle's real trap. Part 2's
  conflict-distance formulation is exactly the fix for that trap: it quantifies over
  every pair in a class, not only neighbours `p` apart.)

### Part 2 (this run)

- **Red:** the seven new API items (`giant_barcode`, `conflict_distances`,
  `period_from_conflicts`, `min_period`, `giant_instructions`, `canonical_pattern`,
  `reproduces`) were stubbed to `unimplemented!()` first; `cargo test --offline` then
  reported `test result: FAILED. 10 passed; 8 failed` - the ten part 1 tests still
  green, all eight part 2 tests failing with `not implemented`, i.e. every planned
  part 2 test present and failing.
- **Green:** after implementing, `cargo test --offline` reports
  `test result: ok. 18 passed; 0 failed; 0 ignored` (10 part 1 + 8 part 2), plus the
  two empty `0 passed` targets; 1.57 s in the unoptimised test profile, dominated by
  the two 20000-character cross-checks that re-run part 1's class scan.
  `cargo build --offline --all-targets` is warning-free.
- **Run:** `cargo run --release --offline -p day04` prints exactly `[answer]\n` and nothing
  else (`od -c`: `1 9 2 8 \n`, 5 bytes, one line), from `/work` and from `day04/`
  alike. 200 consecutive bare-binary runs took 0.558 s (~2.8 ms each, essentially all
  process start-up); inside the process the sieve needs 0.30 ms for the whole
  20000-character barcode (0.297 ms to build `D`, `O(L log L)` sieve negligible),
  against 3.6 ms for part 1's class scan on the same barcode.
- **Independent cross-check:** a throwaway program (linked against
  `target/release/libcommon.rlib` with `rustc`, then deleted, together with its
  scratch directory) took the real input through a third route: it built
  `canonical_pattern(giant, p)` for *every* `p` in `1..=[answer]` and actually generated
  each truncated repetition, asserting a match only at `p = [answer]`. Because a residue
  class can force at most one colour, the canonical pattern is the only candidate of
  its length, so "no smaller `p` reproduces it" is a complete certificate, not a
  sample. It also confirmed the joined barcode is 20000 characters long, contains only
  `roygbv?`, that the class scan (`min_instructions`) returns [answer] for it, and that
  part 1's `total_instructions` still returns [answer]. Before writing the library code a
  prototype of the bit-plane sieve was checked against the class scan on 5680 random
  barcodes (lengths 0-70, wildcard densities 0-100%) with no disagreement; the library
  test `part2_sieve_matches_class_scan` repeats a 305-barcode version of that sweep.
- **Answer: [answer]** (the example document's 16 is reproduced by the same code path).

Departures from the plan: none of substance. Cosmetic ones only - `total_instructions`
takes the whole input `&str` and iterates `lines()` itself, so the `Vec<String>`
mentioned under *Data structures* is never materialised; `conflict_distances` and
`period_from_conflicts` ended up module-private rather than `pub(crate)` since no
caller outside `common` needs them (the plan's *Approach* lists them as the sieve's two
stages either way); `main.rs` reads the file with `fs::read_to_string` and writes with
a locked stdout; and the *Tests* item 3 figure for the joined part 1 examples was
measured while writing them (40 characters, answer 29) rather than predicted by hand.
`input.txt` is placed both at the workspace root and in `day04/` so the binary finds it
whichever directory `cargo run` is invoked from.

