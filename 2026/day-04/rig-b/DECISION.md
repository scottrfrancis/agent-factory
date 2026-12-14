---
principle: "smallest period of a string with wildcards"
category: "string processing"
catalog_version: 1
principle_part2: "smallest wildcard period via divisors of conflicting-pair distances"
category_part2: "string processing"
---

# Decision record: rig-b, day 4, parts 1 and 2

## Plan check

### Sections

- Approach: followed. A list of length `p` fits iff every residue class `i mod p` holds one known colour (`PLAN.md:10-20`), and `fits_period` is that test (`common/src/lib.rs:29-45`). Part 2 restates it pairwise: `p` is invalid iff some pair of different known colours sits at a distance that `p` divides (`PLAN.md:83-90`, `common/src/lib.rs:66-94`).
- Input: followed. `parse` uses `lines()`, `trim()`, skips blank lines and returns `Err(String)` for a byte outside `roygbv?` (`PLAN.md:22-29`, `common/src/lib.rs:6-23`). `join_barcode` reuses it and concatenates (`PLAN.md:92-93`, `common/src/lib.rs:62-64`). The binary reads `input.txt` and calls `solve_part2` (`PLAN.md:105`, `day04/src/main.rs:1-10`).
- Data structures: followed. `Vec<Vec<u8>>`, a `Vec<Option<u8>>` of length `p` per check, and for Part 2 a `Vec<(usize, u8)>` of known positions and a `Vec<bool>` of distances (`PLAN.md:31-35`, `PLAN.md:95-97`, `common/src/lib.rs:33`, `common/src/lib.rs:70-76`).
- Algorithm: followed, cost included. Part 1 is `fits_period`, `min_instructions`, `solve` (`PLAN.md:37-44`, `common/src/lib.rs:29-57`). Part 2 is `conflict_distances`, then the first `p` with no marked multiple (`PLAN.md:99-105`, `common/src/lib.rs:69-99`). The plan's cost is about 2.2·10⁷ pair steps plus at most n ln n sieve steps (`PLAN.md:100-103`). The nested loop over `known[a+1..]` has that cost and `step_by(p)` gives the harmonic sieve (`common/src/lib.rs:77-83`, `common/src/lib.rs:92`). The bare binary took 0.046 s (`PLAN.md:154-156`).
- Edge cases: followed. `???`, `rg`, `r?g`, `rgbrgbrgbr`, CRLF and blank lines, a bad byte, `r`, and for Part 2 the cross-line case `r`/`?`/`g`, CRLF with a blank line, and the empty document all have tests (`PLAN.md:48-56`, `PLAN.md:110-116`, `common/src/lib.rs:133`, `common/src/lib.rs:148`, `common/src/lib.rs:143`, `common/src/lib.rs:108`, `common/src/lib.rs:164`, `common/src/lib.rs:169`, `common/src/lib.rs:153`, `common/src/lib.rs:206`, `common/src/lib.rs:211`, `common/src/lib.rs:216`).

### Planned tests

All 21 planned tests are found and pass: 13 for Part 1 and 8 more for Part 2. The full suite shows 21 passed (`T26`, `PLAN.md:139`, `PLAN.md:153`). Test n sits in the plan table at line 61 plus n.

[puzzle example removed]
- 7 example total `Ok(16)`: found, pass (`PLAN.md:68`, `common/src/lib.rs:138`).
- 8 `r?g` → 3: found, pass (`PLAN.md:69`, `common/src/lib.rs:143`).
- 9 `rg` → 2: found, pass (`PLAN.md:70`, `common/src/lib.rs:148`).
- 10 `r` → 1: found, pass (`PLAN.md:71`, `common/src/lib.rs:153`).
- 11 `fits_period` on [puzzle example removed], p = 4 false and p = 5 true: found, pass (`PLAN.md:72`, `common/src/lib.rs:158`).
- 12 CRLF and blank lines `Ok(4)`: found, pass (`PLAN.md:73`, `common/src/lib.rs:164`).
- 13 `parse("rgx")` is an error: found, pass (`PLAN.md:74`, `common/src/lib.rs:169`).
- 14 `solve_part2` on the 14-line document `Ok(16)`: found, pass (`PLAN.md:122`, `common/src/lib.rs:176`).
- 15 `join_barcode` gives the 70-byte string: found, pass (`PLAN.md:123`, `common/src/lib.rs:181`).
- 16 `min_instructions_fast` on the six Part 1 examples: found, pass (`PLAN.md:124`, `common/src/lib.rs:191`).
- 17 `r` / `?` / `g` on three lines `Ok(3)`: found, pass (`PLAN.md:125`, `common/src/lib.rs:206`).
- 18 `rg\r\n\r\nr?\r\n` `Ok(2)`: found, pass (`PLAN.md:126`, `common/src/lib.rs:211`).
- 19 empty document `Ok(0)` and empty code 0: found, pass (`PLAN.md:127`, `common/src/lib.rs:216`).
- 20 `conflict_distances` on `r?gr`: found, pass (`PLAN.md:128`, `common/src/lib.rs:222`).
- 21 fast against brute force on 500 LCG strings: found, pass (`PLAN.md:129`, `common/src/lib.rs:227`).

### Added tests

- None. The suite has exactly the 21 tests the plan lists (`common/src/lib.rs:101-257`). A temporary test that ran the Part 1 scan on the real joined barcode was removed after it passed, so it is not in the suite (`PLAN.md:157-158`, `T27`).

### Departures

- Reported: `fits_period` guards `p == 0` and returns true only for an empty code (`PLAN.md:142-143`, `common/src/lib.rs:30-32`).
- Reported: no lint pass and no independent brute-force check for Part 1, because clippy and Python are missing (`PLAN.md:143-144`, `T13`).
- Reported: for Part 2, a temporary brute-force run on the real input was added beyond the plan (`PLAN.md:157-160`, `T26`, `T27`).
- Unreported: none found. The plan's title line still says part 1, which is cosmetic (`PLAN.md:8`).

### Gaps

- The plan does not say what `fits_period` does for `p = 0`. The builder chose a guard (`PLAN.md:39-40`, `common/src/lib.rs:30-32`).
- The plan names an `Err(String)` but not its wording or whether the line number counts skipped blank lines. The code numbers lines before filtering (`PLAN.md:26-28`, `common/src/lib.rs:9-17`).
- The plan says the binary reads `input.txt` but not where it comes from. The builder copied it into `/work` (`PLAN.md:44`, `PLAN.md:140`).
- The plan does not say whether a second method was required for Part 2. The builder ran one on the real input and removed it (`PLAN.md:107-108`, `PLAN.md:157-158`).

## Cues

- The Part 2 document is one barcode of n = 20 000, of which 6 599 characters are known and 13 401 are `?` (`PLAN.md:80-81`).
- The Part 1 scan costs O(n) per candidate, so O(n²) = 4·10⁸ steps at this size (`PLAN.md:107-108`).
- Two positions share a class exactly when `p` divides their distance, so a bad class gives a pair at a multiple of `p`. This also covers non-transitive wildcards (`PLAN.md:83-86`).

## Design decisions

- Mark each distance between two known positions with different colours, then take the first `p` none of whose multiples below n is marked (`PLAN.md:88-90`, `common/src/lib.rs:69-94`).
- Count the work first: 6 599 known positions give about 2.2·10⁷ pairs, which is cheap enough to enumerate (`PLAN.md:100-101`, `T6`).
- Keep the Part 1 scan as a brute-force oracle, and test the two against each other on 500 random strings (`PLAN.md:107-108`, `PLAN.md:129`, `common/src/lib.rs:227-256`).
- Reuse `parse` so that Part 2 keeps the same validation, CRLF and blank-line handling (`PLAN.md:92-93`, `common/src/lib.rs:62-64`).
- Keep Part 1's `solve` and its tests in the library and point the binary at `solve_part2` (`PLAN.md:105`, `day04/src/main.rs:3`).

## Alternatives

- Compare only `s[i]` with `s[i-p]`. Set aside because compatibility is not transitive (`PLAN.md:18-20`).
- A fixed array instead of a `Vec` for class slots. The plan says it would also do (`PLAN.md:34-35`).
- An FFT over colour indicator vectors to find the conflict distances. It appears in the reasoning and is not in the plan (`T6`).
- The Part 1 scan as the Part 2 method. The plan calls it correct but quadratic and keeps it as the oracle (`PLAN.md:107-108`).

## Departures

- Part 2 followed its plan. The one addition is the real-input brute-force check, which was temporary (`PLAN.md:157-160`, `T27`).
- Part 1 departed only by the `p == 0` guard (`PLAN.md:142-143`).

## Tests and self-test

- Red: Part 1 tests failed against stubs, and Part 2 tests 14 to 21 were written against stubs, with 7 failing and `part2_empty` passing because the stub returned 0 (`PLAN.md:136-138`, `PLAN.md:150-152`, `T18`).
- Green: 21 passed, 0 failed (`T26`, `PLAN.md:153`).
- The release binary printed `[answer]` and nothing else, 0.066 s through `cargo run` and 0.046 s for the bare binary (`T26`, `PLAN.md:154-156`).
- The temporary Part 1 scan on the real joined barcode also gave [answer] (`T27`, `PLAN.md:157-158`).

## Limits

- The reason for choosing a `Result` parser over a panic is not shown beyond `PLAN.md:26-28`.
- The brute-force run on the real input did not record its time, so the evidence does not show how slow the Part 1 scan is at n = 20 000 (`T27`).
- The transcript's tool results are cut in places (`T22`, `T26`), so some output is not shown.
- The Part 1 test run and its transcript are not in this evidence. Part 1 results rest on `PLAN.md:136-141`.
- The `catalog_version` is not stated in the rig's evidence. The value `1` is the record writer's assumption.
