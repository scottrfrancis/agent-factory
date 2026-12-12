---
principle: "wildcard-tolerant string periodicity"
category: "string processing"
catalog_version: 1
principle_part2: "conflict-distance sieving (word-parallel difference set)"
category_part2: "bit manipulation"
---

# Decision record: rig-d, day 4, parts 1 and 2

## Plan check

### Sections

- Approach: followed. Part 1 scans `p` upward and accepts the first one whose residue classes never hold two different legible colours (`PLAN.md:12-29`, `common/src/lib.rs:22-58`). Part 2 restates infeasibility as "`p` divides a conflict distance" and builds the conflict set word-parallel (`PLAN.md:135-193`, `common/src/lib.rs:111-189`).
- Input: followed. Part 1 uses `lines()`, `trim()` and skips empty lines. Part 2 deletes every whitespace character (`PLAN.md:31-38`, `PLAN.md:195-201`, `common/src/lib.rs:61-65`, `common/src/lib.rs:72-74`). The binary reads `input.txt` (`day04/src/main.rs:4`).
- Data structures: departed. Part 2 has four `Vec<u64>` bitsets, `legible` and three bit planes, and a `Vec<bool>` of length `L`, as planned (`PLAN.md:203-209`, `common/src/lib.rs:113-119`, `common/src/lib.rs:132`). The plan also lists a shift scratch buffer (`PLAN.md:207`). The code has none, because `shifted_word` computes each shifted word on the fly (`common/src/lib.rs:92-100`).
- Algorithm: followed, cost included. Part 1 is the class scan (`PLAN.md:49-66`, `common/src/lib.rs:22-58`). Part 2 fills the planes once, folds `((P_b >> d) ^ P_b) & A & (A >> d)` for each `d`, and sieves multiples with an early break (`PLAN.md:211-222`, `common/src/lib.rs:121-147`, `common/src/lib.rs:157-173`). The plan's cost is at worst Θ(L²/64), about 2.5·10⁷ word operations, with the sieve at about 2·10⁵ tests (`PLAN.md:216-221`). The inner word loop breaks at the first witness (`common/src/lib.rs:142-145`). The plan measures the sieve at 0.30 ms and the class scan at 3.6 ms on the real barcode (`PLAN.md:333-336`).
- Edge cases: followed. Empty and whitespace-only documents give 0, all-`?` gives 1, one legible character gives 1, re-wrapping and CRLF do not change the answer, and `p = L` always passes (`PLAN.md:224-240`, `common/src/lib.rs:179-181`, `common/src/lib.rs:157-173`, `common/src/lib.rs:336-365`).

### Planned tests

The plan lists 10 Part 1 tests and 8 Part 2 tests (`PLAN.md:91-114`, `PLAN.md:248-283`). All 18 are found and pass (`T96`, `T126`, `PLAN.md:326-330`). None reads `input.txt` (`PLAN.md:246`).

- 1 `example_rgbrgbrgbr`: found, pass (`PLAN.md:91`, `common/src/lib.rs:232`).
- 2 `example_question_rv`: found, pass (`PLAN.md:92`, `common/src/lib.rs:237`).
[puzzle example removed]
- 7 `example_total` → 16: found, pass (`PLAN.md:97-108`, `common/src/lib.rs:262`).
- 8 `beyond_real_input_length`: found, pass (`PLAN.md:109-112`, `common/src/lib.rs:268`).
- 9 `single_colour_repeat`: found, pass (`PLAN.md:113`, `common/src/lib.rs:274`).
- 10 `empty_text_totals_zero`: found, pass (`PLAN.md:114`, `common/src/lib.rs:280`).
- P2-1 `part2_example_document` → 16: found, pass (`PLAN.md:248`, `common/src/lib.rs:322`).
- P2-2 `part2_example_joined_barcode`: found, pass (`PLAN.md:250`, `common/src/lib.rs:327`).
- P2-3 `part2_whitespace_insensitive`, with the joined Part 1 examples giving 29: found, pass (`PLAN.md:254`, `common/src/lib.rs:336`).
- P2-4 `part2_degenerates`: found, pass (`PLAN.md:261`, `common/src/lib.rs:359`).
- P2-5 `part2_matches_part1_on_examples`: found, pass (`PLAN.md:263`, `common/src/lib.rs:368`).
- P2-6 `part2_sieve_matches_class_scan`: found, pass (`PLAN.md:267`, `common/src/lib.rs:383`).
- P2-7 `part2_witness_round_trip`: found, pass (`PLAN.md:273`, `common/src/lib.rs:414`).
- P2-8 `part2_longer_than_part1_lengths`: found, pass (`PLAN.md:276`, `common/src/lib.rs:427`).

### Added tests

- None. The suite has the 18 tests the plan lists (`common/src/lib.rs:227-449`).

### Departures

- Reported: `total_instructions` takes the whole input and iterates `lines()` itself, so the planned `Vec<String>` is never built (`PLAN.md:352-354`, `common/src/lib.rs:61-65`).
- Reported: `conflict_distances` and `period_from_conflicts` are module-private (`PLAN.md:354-357`, `common/src/lib.rs:111`, `common/src/lib.rs:157`).
- Reported: `main.rs` reads with `fs::read_to_string` and writes to a locked stdout (`PLAN.md:357-358`, `day04/src/main.rs:1-7`).
- Reported: the joined Part 1 example figure, 40 characters and answer 29, was measured and not predicted (`PLAN.md:358-359`, `common/src/lib.rs:352-354`).
- Reported: `input.txt` sits at the workspace root and in the day04 directory (`PLAN.md:360-361`, `T45`).
- Unreported: the plan says random test 6 uses wildcard densities of 0, 50, 90 and 100 percent with 40 barcodes each (`PLAN.md:267-270`). The code uses lengths 0 to 60 and a `?` rate of 0, 1/1, 1/2, 1/4 and 1/8, which is 305 barcodes (`common/src/lib.rs:385-387`). The self-test counts 305 but not the change of densities (`PLAN.md:348-349`).
- Unreported: the planned shift scratch buffer does not exist (`PLAN.md:207`, `common/src/lib.rs:92-100`).
- Unreported: Part 1's `total_instructions` scores an empty line as 0 through `min_instructions`, where the plan says empty lines are skipped. The sums are equal (`PLAN.md:35-36`, `common/src/lib.rs:61-65`).

### Gaps

- The plan does not say where `input.txt` comes from. The builder copied it in at two places (`PLAN.md:33`, `PLAN.md:360-361`, `T45`).
- The plan does not say when to use the sieve and when the scan. It puts the sieve behind `giant_instructions` and leaves the scan for Part 1 and for cross-checks (`PLAN.md:183-193`).
- The plan does not say whether the binary prints Part 1 as well. The builder printed only Part 2 and kept `total_instructions` in the library (`PLAN.md:331-332`, `T19`).
- The plan fixes no wildcard mix for the random cross-check beyond four densities, and the code's mix differs (`PLAN.md:267-270`, `common/src/lib.rs:386`).

## Cues

- Part 2 is one barcode of 20 000 characters, 6 599 legible (`PLAN.md:122-127`). The class scan is Θ(L²) in the worst case: a run of `r` with one `y` at the end clashes only at the last position, so every candidate costs Θ(L) (`PLAN.md:128-133`).
- Infeasibility can be stated over all pairs in a class, so wildcards cannot hide a clash. The plan ties this to Part 1's trap, a class like `r ? b` (`PLAN.md:149-153`, `PLAN.md:311-316`).
- A difference set is what bitsets compute well (`PLAN.md:155-158`).
- The rig first ran the plain scan on the real barcode: [answer] in 4.1 ms (`T26`, `T27`).

## Design decisions

- Build the conflict-distance set with bit planes: three planes of the colour index plus a legibility bitset. Two positions conflict iff both are legible and differ in some plane (`PLAN.md:160-175`, `common/src/lib.rs:111-147`). The rig first weighed six per-colour bitsets and chose three planes, which needs about 5 word operations per word and distance (`PLAN.md:174-175`, `T28`).
- Sieve the multiples of each `p` with an early break, about L ln L tests (`PLAN.md:177-181`, `common/src/lib.rs:157-173`).
- Keep Part 1's class scan, and use it as the oracle for the sieve in tests (`PLAN.md:189-193`, `common/src/lib.rs:383-411`).
- Add `canonical_pattern` and `reproduces` so tests can check a reported period by building the printer output (`PLAN.md:191-193`, `common/src/lib.rs:193-225`).
- File Part 2 under bit manipulation, because the word-parallel shift is what makes the method work at this length (`PLAN.md:4-5`, `T28`).
- Print only Part 2's answer (`PLAN.md:331-332`, `day04/src/main.rs:6`).

## Alternatives

- Reuse the Part 1 scan for the giant barcode. The rig measured it at 4.1 ms and called it simple and acceptable, with a worst case of 4·10⁸ visits. It chose the sieve for a fixed bound that does not depend on clash density (`T27`, `T28`, `PLAN.md:128-133`).
- A hybrid that runs the scan under a budget and falls back to the sieve. Called over-engineering (`T28`).
- Incremental divisor rejection while scanning `d`. It still needs every `d` before a candidate can be certified, so it gives no saving (`T28`).
- Enumerate all pairs of legible positions. About 2.2·10⁷ pairs, quadratic again with a smaller constant than the scan, no better than the bitsets (`T28`).
- An FFT autocorrelation. No crate was available (`T28`).
- Six per-colour bitsets instead of three bit planes (`T28`, `PLAN.md:161-163`).
- Compare only positions `p` apart. An early cross-check that did this gave 7347 and was wrong (`PLAN.md:311-316`).

## Departures

- The code departs from its plan in the shift buffer, the random-test densities and the empty-line path (`PLAN.md:207`, `PLAN.md:267-270`, `common/src/lib.rs:92-100`, `common/src/lib.rs:385-387`).
- The plan was written after probes. The probe at `T26` ran before the plan edit at `T30`, and the sieve prototype was checked at `T54` and `T55` (`T26`, `T30`, `T55`).
- The `T28` estimate put the sieve at 30 to 60 ms, slower than the scan. The probe measured 0.30 ms for the sieve against 3.57 ms for the scan on the real barcode, and the plan repeats those figures (`T28`, `T55`, `PLAN.md:333-336`).
- The same probe shows the scan faster on short-period shapes: 86 µs against 560 µs for the sieve on a period-97 barcode of length 19 982, and 81 µs against 917 µs on a period-40 barcode of length 20 000. The sieve buys a fixed bound, not a faster run on every input (`T55`).

## Tests and self-test

- Red: the seven new items were stubbed and `cargo test` gave 10 passed and 8 failed (`T90`, `PLAN.md:320-325`).
- Green: 18 passed, 0 failed, 1.57 s in the unoptimised profile (`T96`, `T126`, `PLAN.md:326-330`).
- `cargo run --release` printed `[answer]` and nothing else (`T126`, `PLAN.md:331-333`). The bare binary took about 2.8 ms; inside the process the sieve took 0.30 ms (`PLAN.md:333-336`, `T118`).
- A throwaway program checked every `p` from 1 to [answer] on the real input and matched only at [answer]. It was then deleted (`PLAN.md:337-346`, `T114`, `T119`).

## Limits

- The 0.30 ms and 3.6 ms timings come from the probe output at `T55` and the plan. The 4.1 ms scan time is at `T27`. Whether a hybrid would have been better is not tested.
- The cross-check program and the earlier probes are not in the crate, so the evidence cannot rerun them (`PLAN.md:337-346`).
- The run record shows 0 tokens, so token use is not recorded.
- No test reads the real input, so the answer [answer] rests on the run and the throwaway check (`PLAN.md:246`, `PLAN.md:350`).
- The `catalog_version` is not stated in the rig's evidence. The value `1` is the record writer's assumption.
