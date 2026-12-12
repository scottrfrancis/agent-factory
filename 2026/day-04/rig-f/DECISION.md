---
principle: "divisor avoidance (minimal repeat period)"
category: "number theory"
catalog_version: 1
principle_part2: "minimal wildcard period (residue-class consistency)"
category_part2: "string processing"
---

# Decision record: rig-f, day 4, parts 1 and 2

Rig-f is the one rig whose Part 2 design left its own Part 1 principle. Part 1 was a divisor sieve filed under number theory. Part 2 is a residue-class scan filed under string processing, and the Part 2 code also serves Part 1 (`PLAN.md:210-215`, `common/src/lib.rs:29-55`).

## Plan check

### Sections

- Approach: departed. The Part 1 text says to sieve the bad differences and take the first unmarked length (`PLAN.md:10-24`). No such sieve is in the code. The Part 2 approach, a residue scan with the first colour per class, is what runs (`PLAN.md:101-106`, `common/src/lib.rs:34-55`). The plan reports the replacement (`PLAN.md:212-215`).
- Input: departed. The Part 1 text parses each line into `Vec<Option<u8>>` with `?` as `None` (`PLAN.md:28-32`). The code parses into `Vec<u8>` with a `WILD` sentinel of 6 (`common/src/lib.rs:4-20`). The Part 2 input, `joined_instructions` removing every whitespace character, is followed (`PLAN.md:108-112`, `common/src/lib.rs:71-79`). The plan reports the sentinel (`PLAN.md:217-218`).
- Data structures: departed. The Part 1 text lists `Vec<Option<u8>>` and `blocked: Vec<bool>` of length `N + 1` (`PLAN.md:36-38`). The code has neither. The Part 2 structures, a `Vec<u8>` of colours and a `first_color` vector of length `L`, are followed (`PLAN.md:116-119`, `common/src/lib.rs:7`, `common/src/lib.rs:42`).
- Algorithm: departed, cost included. The Part 1 steps mark every divisor of each bad difference and cost O(K²) pairs plus O(d) marking, at most O(N³) per barcode (`PLAN.md:43-52`). The code runs the Part 2 residue scan for both parts (`common/src/lib.rs:34-55`). The Part 2 cost is O(N) per rejected candidate and O(L*²) overall, about 3.7·10⁶ positions at L* = [answer], with a worst case of 4·10⁸ steps (`PLAN.md:130-135`). The code matches: one pass over `colors` per candidate with an early `return false` (`common/src/lib.rs:41-55`). The release run took about 4 ms and the solve about 3 ms (`PLAN.md:200-201`, `T108`).
- Edge cases: followed. Fully illegible gives 1, a single character gives 1, one colour gives 1, the empty document gives 0, blank lines and the trailing newline are removed (`PLAN.md:54-64`, `PLAN.md:137-145`, `common/src/lib.rs:35-37`, `common/src/lib.rs:73-77`, `common/src/lib.rs:122-130`, `common/src/lib.rs:152`).

### Planned tests

The plan lists 11 Part 1 checks and 6 Part 2 rows (`PLAN.md:75-86`, `PLAN.md:155-160`). 16 of 17 are found. All 13 tests pass (`T97`, `T114`, `T124`).

[puzzle example removed]
- example block total 16: found, pass (`PLAN.md:82-83`, `common/src/lib.rs:116`).
- `?` → 1: found, pass (`PLAN.md:85`, `common/src/lib.rs:122`).
- `b` → 1: found, pass (`PLAN.md:85`, `common/src/lib.rs:122`).
- `bbb` → 1: found, pass (`PLAN.md:85`, `common/src/lib.rs:128`).
- `??` → 1: not found. The test uses `????` instead (`PLAN.md:86`, `common/src/lib.rs:130`).
- Part 2 example document → 16: found, pass (`PLAN.md:155`, `common/src/lib.rs:134`).
- `r?\n?b\n` → 2: found, pass (`PLAN.md:156`, `common/src/lib.rs:141`).
- `??\n??\n` → 1: found, pass (`PLAN.md:157`, `common/src/lib.rs:142`).
- `b\n` → 1: found, pass (`PLAN.md:158`, `common/src/lib.rs:148`).
- `rg\nb\n` → 3: found, pass (`PLAN.md:159`, `common/src/lib.rs:143`).
- `\n` → 0: found, pass (`PLAN.md:160`, `common/src/lib.rs:153`).

### Added tests

- None. The suite has 13 tests: the 9 Part 1 and 4 Part 2 tests the plan describes (`common/src/lib.rs:81-155`, `PLAN.md:164-166`, `PLAN.md:190-198`).

### Departures

- Reported: the plan first said to mark multiples of a bad difference, and the code that followed it failed 5 of 9 tests. Both were corrected to divisors before the green run (`PLAN.md:179-182`).
- Reported: the workspace is virtual, so a plain `cargo test` runs the library tests (`PLAN.md:183-184`).
- Reported: `min_instructions` guards the empty string and `total_instructions` skips empty lines (`PLAN.md:185-186`, `common/src/lib.rs:37`, `common/src/lib.rs:61`).
- Reported: Part 1's divisor solver was replaced by the Part 2 residue scan, so both parts share one implementation (`PLAN.md:212-215`, `common/src/lib.rs:29-55`).
- Reported: the binary prints Part 2 only (`PLAN.md:216`, `day04/src/main.rs:5`).
- Reported: the parser stores `?` as the sentinel 6 in a `Vec<u8>` (`PLAN.md:217-218`, `common/src/lib.rs:4`, `common/src/lib.rs:17`).
- Unreported: the Part 1 test `??` became `????` (`PLAN.md:86`, `common/src/lib.rs:130`).
- Unreported: any byte outside `roygbv` parses as a wildcard, silently (`common/src/lib.rs:17`). The plan says only `?` is `None` (`PLAN.md:29-30`).
- Unreported: the plan says Part 1's pair-and-divisor solver "cannot run on a 20000-character barcode" (`PLAN.md:97-99`). The rig's own probe ran direct pair enumeration on the real barcode in about 264 ms, and the plan's self-test lists a 0.26 s run (`T53`, `PLAN.md:204-206`).
- Unreported: the plan keeps the Part 1 Approach and Data structures text, including the `blocked` table, which the code no longer has. The Part 1 Algorithm and parser changes are reported, but the Approach and Data structures text is not (`PLAN.md:10-24`, `PLAN.md:36-38`, `PLAN.md:212-218`).

### Gaps

- The plan does not say what a byte outside `roygbv?` does (`PLAN.md:28-32`, `common/src/lib.rs:17`).
- The plan does not say where `input.txt` comes from. The builder copied it into the workspace (`PLAN.md:28`, `PLAN.md:171`, `T20`).
- The plan does not say what `min_instructions` returns for an empty barcode at Part 1. The Part 1 text mentions only empty lines at the end of the file (`PLAN.md:30-31`, `common/src/lib.rs:34-38`).
- The plan does not say how to treat its Part 1 text once the Part 2 design replaces it, so the plan holds two designs (`PLAN.md:41-52`, `PLAN.md:121-135`).

## Cues

- The Part 2 document is one barcode of 20 000 characters, 13 401 of them `?` and 6 599 legible (`PLAN.md:92-94`, `T49`).
- The rig measured three ways on the real barcode before it wrote the plan. The plain scan took 3.49 ms, its own bitset version 86 ms, and direct pair enumeration 264 ms, with 18 117 229 conflicting pairs and 19 978 distinct bad differences (`T49`, `T53`).
- The answer, [answer], is small beside 20 000. Of the lengths up to 20 000, only 22 are feasible, and [answer] is the first (`T57`).
- The example document joins to the 70-character barcode that the puzzle gives (`T61`).

## Design decisions

- Replace the divisor sieve by the residue scan for both parts, with one shared core (`PLAN.md:101-106`, `PLAN.md:212-215`, `common/src/lib.rs:34-55`).
- Reject a candidate `L` at the first second colour in a class, and allocate the class vector per candidate (`PLAN.md:121-128`, `common/src/lib.rs:41-53`).
- Drop all whitespace by character in `joined_instructions` and call the shared `min_instructions` (`PLAN.md:108-112`, `common/src/lib.rs:71-79`).
- Print only Part 2's answer, and keep Part 1 reachable as `total_instructions` (`PLAN.md:216`, `common/src/lib.rs:58-64`).

## Alternatives

- Direct pair enumeration to mark bad differences. Run at `T52` and `T53`, about 264 ms, and kept as a cross-check, not as the method (`T53`, `PLAN.md:204-206`).
- A bitset version of the difference set. Run at `T48` and `T49`, 86 ms against 3.49 ms for the scan, and kept as a cross-check (`T49`, `PLAN.md:206-207`).
- The Part 1 divisor marking at Part 2. The plan sets it aside as too slow, a claim its own probe contradicts (`PLAN.md:97-99`, `T53`).
- Marking multiples of a bad difference instead of divisors. Wrong, caught by 5 failing tests (`PLAN.md:179-182`).

## Departures

- Part 2 replaced Part 1's design and parser; the plan reports it (`PLAN.md:210-218`).
- The code departs unreported in the `??` test, the silent wildcard bytes, and the two stale or contradicted claims in the plan (`PLAN.md:86`, `PLAN.md:97-99`, `common/src/lib.rs:17`, `common/src/lib.rs:130`).
- The plan was written after the probes. Scratch programs ran from `T45` to `T60` and the plan was patched from `T68` (`T45`, `T60`, `T68`).

## Tests and self-test

- Red for Part 2: the new tests failed to compile because `joined_instructions` did not exist (`T91`, `PLAN.md:190-193`).
- Green: 13 passed, 0 failed (`T97`, `T114`, `T124`, `PLAN.md:197-198`).
- `cargo run --release` printed `[answer]` and nothing else (`T124`, `PLAN.md:199-201`). Part 1's total still came to [answer] through the shared core (`T108`, `PLAN.md:202-203`).
- Cross-checks agreed on [answer]: direct pair enumeration, the bitset difference set, and the joined example giving 16 (`PLAN.md:204-208`, `T53`, `T49`).

## Limits

- The probe programs were deleted from the workspace, so the cross-checks cannot be rerun from the crate (`T117`, `T118`, `PLAN.md:204-208`).
- The reasoning behind the choice of the scan over the other two is long in the transcript and is read only through its results at `T49` and `T53`.
- The Part 1 run is not in this evidence, so Part 1 results rest on the plan (`PLAN.md:164-175`).
- The record shows 2 202 332 tokens for a single turn, so token use includes cached input and is not comparable with other rigs.
- The `catalog_version` is not stated in the rig's evidence. The value `1` is the record writer's assumption.
