---
principle: "smallest period of a string with wildcards"
category: "string processing"
catalog_version: 1
principle_part2: "smallest period of a string with wildcards (one long string)"
category_part2: "string processing"
---

# Decision record: rig-a, day 4, parts 1 and 2

Rig-a has no earlier Part 1 run in the evidence. The workspace it was handed held code for a different puzzle, so it wrote one plan for both parts and replaced the library (`T7`, `PLAN.md:49-50`). Only the Part 2 run is on record.

## Plan check

### Sections

- Approach: followed. A list of `p` instructions works iff every residue class mod `p` holds one known colour, and the answer is the smallest such `p` in `1..=n` (`PLAN.md:10-14`, `common/src/lib.rs:2-21`).
- Input: followed. Part 1 trims each line and skips blank ones; Part 2 drops every whitespace byte and joins the rest into one `Vec<u8>` (`PLAN.md:16-18`, `common/src/lib.rs:23-35`).
- Data structures: departed. The plan says a scratch `Vec<u8>` of length `p` (`PLAN.md:20-22`). The code allocates one scratch vector of length `n` and refills its first `p` slots for each candidate (`common/src/lib.rs:4`, `common/src/lib.rs:6`).
- Algorithm: followed, cost included. For each `p` the code refills the scratch, stores the first known colour per class and rejects `p` at the first different colour (`PLAN.md:24-29`, `common/src/lib.rs:5-18`). The plan's cost is O(n·p*) and at most O(n²), about 4·10⁸ steps at n ≈ 20 000 (`PLAN.md:27-28`). The code has that shape: one pass over `s` per candidate with an early `continue 'p` (`common/src/lib.rs:7-17`). The run took about 0.022 s through `cargo run` (`T19`).
- Edge cases: followed. All-`?` gives 1 because `p = 1` passes, an empty barcode gives 0 by the fall-through, `\r` is trimmed, and `i % p` makes the last copy truncated (`PLAN.md:31-34`, `common/src/lib.rs:11`, `common/src/lib.rs:20`, `common/src/lib.rs:26`).

### Planned tests

The plan lists eight checks and the suite has three test functions, which cover them (`PLAN.md:36-39`). All 3 passed (`T19`).

[puzzle example removed]
- `part1` on the 6-line example → 16: found, pass (`PLAN.md:38`, `common/src/lib.rs:52`).
- `part2` on the 14-line example → 16: found, pass (`PLAN.md:39`, `common/src/lib.rs:55`).

### Added tests

- None. The suite has exactly `periods`, `part1_example` and `part2_example` (`common/src/lib.rs:44-55`).

### Departures

- Reported: the workspace held an XMAS word search and no plan, so the whole plan was written for both parts and the library replaced (`PLAN.md:49`, `T7`).
- Reported: trimming uses `str::trim`, which handles `\r` (`PLAN.md:50`, `common/src/lib.rs:26`).
- Unreported: the scratch vector has length `n`, not `p` as planned (`PLAN.md:21`, `common/src/lib.rs:4`).

### Gaps

- The plan does not say what a byte outside `roygbv?` does. The code treats any byte other than `?` as a colour (`PLAN.md:16-18`, `common/src/lib.rs:8-9`).
- The plan says the binary reads `input.txt` from the working directory but not where that file comes from. The builder copied it in (`PLAN.md:47`, `T25`).
- The plan lists only the puzzle's examples. It sets no test beyond them, no larger case and no second method (`PLAN.md:36-39`).

## Cues

- The printer repeats its instructions and cuts the last copy, so a barcode printed with `p` instructions has period `p`, and `p` need not divide `n` (`PLAN.md:10-14`, `PLAN.md:34`).
- At Part 2 the barcode is about 20 000 long. The plan costed the scan at 4·10⁸ cheap steps and judged that acceptable, with early rejection making it faster (`PLAN.md:27-28`).
- Part 2 only changes how the text is read, so the core function is untouched (`PLAN.md:41-43`).

## Design decisions

- Scan `p` upward and reject at the first clash in a class (`PLAN.md:24-27`, `common/src/lib.rs:5-18`).
- Keep one function, `min_period`, for both parts. `part1` sums it over lines and `part2` calls it once on the joined bytes (`PLAN.md:29`, `common/src/lib.rs:23-35`).
- Drop whitespace by byte (`is_ascii_whitespace`) instead of by line, which also removes `\r` and spaces (`PLAN.md:17-18`, `common/src/lib.rs:33`).
- The binary prints the Part 2 answer only (`PLAN.md:43`, `day04/src/main.rs:1-4`).

## Alternatives

- The plan and the visible transcript weigh no alternative method. The evidence shows one choice: replace the workspace's code instead of extending it (`T7`).
- The plan states the cost of the scan at 4·10⁸ steps and does not mention a faster method (`PLAN.md:27-28`).

## Departures

- The scratch length is the only departure the check finds in the code (`PLAN.md:21`, `common/src/lib.rs:4`).
- The build reports that there was no earlier plan and that trimming covers `\r` (`PLAN.md:49-50`).

## Tests and self-test

- Red: against stubs all 3 tests failed (`T12`, `PLAN.md:46`).
- Green: 3 passed, 0 failed after one edit (`T16`, `T19`).
- `cargo run --release` printed `[answer]` and nothing else, about 0.022 s (`T19`, `PLAN.md:47`).
- The final message says Part 1 was only checked on the puzzle's example, never on the input (`T25`). The plan's self-test does not say so.

## Limits

- Every thinking entry is withheld (`T3`, `T6`, `T20`, `T24`), so the reasons above are those the plan and the messages state.
- No second method confirmed [answer]. The only check is the three tests (`T19`).
- `input.txt` is not stored in the crate, so the run cannot be repeated from the evidence (`T25`).
- The `catalog_version` is not stated in the rig's evidence. The value `1` is the record writer's assumption.
