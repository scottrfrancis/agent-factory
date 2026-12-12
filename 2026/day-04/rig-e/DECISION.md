---
principle: "minimal period with wildcards"
category: "string processing"
catalog_version: 1
principle_part2: "minimal period with wildcards on one joined barcode"
category_part2: "string processing"
---

# Decision record: rig-e, day 4, parts 1 and 2

## Plan check

### Sections

- Approach: followed. A length `k` is feasible iff every two known positions congruent mod `k` carry the same colour. The plan scans `k = 1..=n` and returns the first feasible one (`PLAN.md:10-18`, `common/src/lib.rs:8-26`). At Part 2 the same function runs on one joined barcode (`PLAN.md:127-130`, `common/src/lib.rs:52-59`).
- Input: followed. Part 1 reads, splits with `lines()`, trims and skips empty lines. Part 2 joins the trimmed non-empty lines into one `Vec<u8>` (`PLAN.md:22-25`, `PLAN.md:121-126`, `common/src/lib.rs:30-37`, `common/src/lib.rs:41-47`). The binary prints `joined_min_instructions` (`PLAN.md:131-132`, `day04/src/main.rs:5`).
- Data structures: followed. `&[u8]` for the barcode and a fresh `Vec<Option<u8>>` of length `k` for each candidate; Part 2 adds a joined `Vec<u8>` (`PLAN.md:29-32`, `PLAN.md:121-123`, `common/src/lib.rs:12`, `common/src/lib.rs:42`).
- Algorithm: followed, cost included. Fresh `classes` per `k`, pin the first known colour per class, move to the next `k` on a clash (`PLAN.md:36-45`, `common/src/lib.rs:11-23`). The plan's cost is O(n²) per barcode at Part 1 and O(m²) with m = 20 000 at Part 2, with early exits making the real cost far smaller (`PLAN.md:47-51`, `PLAN.md:134-139`). The code has that shape. The release run took 0.021 s including start-up (`PLAN.md:111-113`).
- Edge cases: followed. `???` gives 1, `k` need not divide `n`, one known colour gives 1, all-different gives `n`, empty and blank input is skipped or gives 0 (`PLAN.md:53-63`, `PLAN.md:141-148`, `common/src/lib.rs:54-55`, `common/src/lib.rs:122`, `common/src/lib.rs:152`, `common/src/lib.rs:157`).

### Planned tests

The plan lists 11 Part 1 checks and 6 Part 2 checks (`PLAN.md:67-83`, `PLAN.md:152-163`). All 17 are found and pass: 18 passed in all (`T56`, `T78`). Two Part 2 checks changed their expected value in the code, as noted below.

[puzzle example removed]
- example total 16: found, pass (`PLAN.md:76`, `common/src/lib.rs:96`).
- `rb` → 2: found, pass (`PLAN.md:80`, `common/src/lib.rs:102`).
- `rr` → 1: found, pass (`PLAN.md:81`, `common/src/lib.rs:107`).
- `b` → 1: found, pass (`PLAN.md:82`, `common/src/lib.rs:112`).
- `?` → 1: found, pass (`PLAN.md:83`, `common/src/lib.rs:117`).
- Part 2 example document → 16: found, pass (`PLAN.md:152-155`, `common/src/lib.rs:135`).
- Join fidelity, the 70-character barcode: found, pass (`PLAN.md:156-159`, `common/src/lib.rs:129`).
- `rr\nbb`: found, pass with expected 4. The plan's list still says 2 (`PLAN.md:160`, `common/src/lib.rs:140`, `common/src/lib.rs:142`).
- `rr\n\nbb\n`: found, pass with expected 4. The plan's list still says 2 (`PLAN.md:161`, `common/src/lib.rs:146`, `common/src/lib.rs:148`).
- `??\n??` → 1: found, pass (`PLAN.md:162`, `common/src/lib.rs:152`).
- empty document → 0: found, pass (`PLAN.md:163`, `common/src/lib.rs:157`).

### Added tests

- `blank_lines_are_skipped`: pass, a Part 1 test the plan's list does not have. The plan's self-test counts 5 sanity tests where the list gives 4 (`common/src/lib.rs:122`, `PLAN.md:78-83`, `PLAN.md:87-88`).

### Departures

- Reported: two Part 2 test expectations were wrong in the first draft, `rr\nbb` is 4 and not 2, since `k = 2` and `k = 3` both collide `r` with `b` (`PLAN.md:103-105`, `common/src/lib.rs:141-142`, `T49`).
- Unreported: the plan's Part 2 test list was not corrected. It still gives 2 for both cases (`PLAN.md:160-161`, `common/src/lib.rs:142`, `common/src/lib.rs:148`).
- Unreported: the added `blank_lines_are_skipped` test is not in the plan's list (`PLAN.md:78-83`, `common/src/lib.rs:122`).
- Unreported: `min_instructions` asserts in debug builds that the barcode is not empty and loops `1..=n.max(1)`, so an empty slice returns 1 in a release build. The plan says only that empty lines are skipped (`PLAN.md:24-25`, `common/src/lib.rs:10-11`).

### Gaps

- The plan does not say what a byte outside `roygbv?` does. The code treats any byte other than `?` as a colour (`PLAN.md:20-25`, `common/src/lib.rs:14`).
- The plan trims only the two ends of each line before joining, so a space inside a line would enter the barcode. The plan says "stray spaces cannot enter" (`PLAN.md:146`, `common/src/lib.rs:43`).
- The plan does not say where `input.txt` comes from. The builder copied it into the day04 directory (`PLAN.md:89`, `T21`).
- The plan does not say what `min_instructions` returns for an empty barcode. The wrapper `joined_min_instructions` handles it with a 0 (`PLAN.md:124-126`, `common/src/lib.rs:54-55`).

## Cues

- The Part 2 document is one barcode of 20 000 characters, so the same minimal-period problem applies to one long string (`PLAN.md:118-130`).
- The worst case is O(m²) = 4·10⁸ residue operations, about a second in release. The rig judged that acceptable and noted that most `k` abort at the first conflict (`PLAN.md:134-139`, `T15`).
- The example document joins to the 70-character barcode that the puzzle states, which the rig checked by hand and by command (`PLAN.md:156-159`, `T21`, `T22`).

## Design decisions

- Reuse `min_instructions` unchanged for Part 2 and add only `join_lines` and `joined_min_instructions` (`PLAN.md:127-130`, `common/src/lib.rs:41-59`).
- Return 0 for a document with no barcode characters (`PLAN.md:124-126`, `common/src/lib.rs:54-55`).
- Allocate a fresh class vector per `k` and return from inside the loop (`PLAN.md:40`, `common/src/lib.rs:11-23`).
- Print only the Part 2 answer (`PLAN.md:131-132`, `day04/src/main.rs:5`).

## Alternatives

- Collect the known positions and test only those. Considered and judged unneeded at this size (`T15`).
- The divisor characterization: `k` is feasible iff it divides no distance between two differently coloured known positions. The rig derived it, called the plain scan fine, and used it only as a cross-check in Perl (`T15`, `T71`, `T73`).
- A smarter method. The rig wrote "no need" in its reasoning (`T15`).

## Departures

- The plan's Part 2 test list is stale for two cases, and the suite has one extra Part 1 test (`PLAN.md:160-161`, `common/src/lib.rs:122`).
- The Part 2 self-test sits before the `# Part 2` section in the plan, because the plan's Part 2 section was written first and the self-test later (`PLAN.md:96`, `PLAN.md:116`, `T25`, `T75`).
- The first edit that added the two functions did not apply, because one block of a multi-edit call failed. The red run therefore showed unresolved names until the edit was redone (`T35`, `T36`, `T43`, `T45`).

## Tests and self-test

- Red: the six new tests failed to compile against the missing functions (`T32`, `PLAN.md:101-103`).
- Green: two expectations were wrong in the test, not the code, and were fixed. Then 18 passed, 0 failed (`T48`, `T49`, `T56`, `T78`).
- `cargo run --release` printed `[answer]` alone on one line, in 0.021 s including start-up (`T78`, `PLAN.md:106-107`, `PLAN.md:111-113`).
- A Perl program using the divisor characterization also gave [answer] (`T72`, `PLAN.md:108-110`).

## Limits

- The Perl program is not in the crate, so the evidence cannot rerun it (`T71`).
- The run record counts one failed build (`T32`, `T36`). The transcript shows the compile errors at `T32` and `T42` but not the count.
- The worst-case time of about a second is the plan's estimate. No run measured it (`PLAN.md:134-139`).
- Some thinking entries are shortened in the transcript, so the reasoning at `T15` is read as shown.
- The `catalog_version` is not stated in the rig's evidence. The value `1` is the record writer's assumption.
