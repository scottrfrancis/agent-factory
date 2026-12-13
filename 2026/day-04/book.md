# Day 4: Perilous Pier

## Part 1

**Category:** string processing (rig-b, rig-c, rig-d, rig-e) and number theory (rig-f). **Principle:** the shortest repeating prefix that agrees with every known character, where an unknown character matches anything. A prefix length `p` is feasible when no residue class mod `p` holds two different known characters. The rigs differ in how they test that condition. Four of them scan the residue classes. Two of them, rig-c and rig-f, reduce the test to divisibility of distances.

[Day 2](day-02.md) shares the idea that a position in a repeating pattern is a residue, and rig-f's label, number theory, is also that chapter's label for its Part 1. [Day 3](day-03.md) shares the habit of keeping a second, independent method beside the fast one, which rig-c and rig-d use here. [Day 1](day-01.md) shares neither the principle nor the category. The figures come from the five decision records: [rig-b](../rigs/rig-b/day-04/DECISION.md), [rig-c](../rigs/rig-c/day-04/DECISION.md), [rig-d](../rigs/rig-d/day-04/DECISION.md), [rig-e](../rigs/rig-e/day-04/DECISION.md) and [rig-f](../rigs/rig-f/day-04/DECISION.md).

### The principle: a period is a set of residue classes

Take a word `s` of length `n`. Some characters are known, and the rest, written `?`, are unknown. Repeat a word `t` of length `p` and cut the result at length `n`. Then position `i` of the output is `t[i mod p]`. The output agrees with `s` exactly when, for each residue `r` in `0..p`, every known character of `s` at positions `r, r+p, r+2p, ...` is the same. Each class pins one character of `t`. A class with no known character leaves that character free.

Two facts shape every solution.

1. **The cut-off tail.** `p` need not divide `n`. Only the first `n` characters of the repetition matter.
2. **The search always ends.** With `p = n` each class has one position, so `p = n` is feasible and the answer is at most `n`.

The test for one `p` has two equivalent forms.

- **Residue scan.** For each class, keep the first known character seen, and fail on any later known character that differs.
- **Divisor form.** Positions `i < j` fall in the same class exactly when `p` divides `j - i`. Let `D` be the set of distances `j - i` between known positions with different characters. Then `p` is feasible iff `p` divides no element of `D`. The answer is the smallest positive integer that divides nothing in `D`.

**Worked example.** Take `g??b?g`, with `n = 6`. The known characters are `g` at 0, `b` at 3 and `g` at 5.

- `p = 1`: one class holds `g` and `b`. Not feasible.
- `p = 2`: class 1 holds positions 1, 3, 5, so `?`, `b`, `g`. Not feasible.
- `p = 3`: class 0 holds positions 0 and 3, so `g` and `b`. Not feasible.
- `p = 4`: classes are {0,4}, {1,5}, {2}, {3} holding `g`, `g`, nothing and `b`. Feasible, so the answer is 4.
- Divisor form: the differing pairs are (0,3) with `d = 3` and (3,5) with `d = 2`. The pair (0,5) is two `g`s and adds nothing. The divisors of 3 and 2 are {1, 2, 3}, so the smallest length that divides neither is 4.

**The trap.** Compatibility is not transitive: in `r?g`, `r` matches `?` and `?` matches `g`, but `r` does not match `g`. Comparing each position only with the one `p` before it misses this. For `r?g` it would accept `p = 1`, where the true answer is 3. The class must be compared as a whole. Rig-d's first cross-check made exactly this mistake and got 7347 instead of [answer] (`../rigs/rig-d/day-04/DECISION.md`, Alternatives).

**Cost.** The residue scan costs O(n) per candidate `p`, so O(n²) per word in the worst case. The divisor form costs O(k²) for k known positions to find the distances, plus the work to mark divisors, so O(n²) to O(n³). With `n` at most 8 all of these are tiny.

```mermaid
flowchart TD
  W["word s of length n"] --> P["try p = 1, 2, ..., n"]
  P --> C{"every residue class<br/>has at most one known colour?"}
  C -- "no" --> P
  C -- "yes" --> A["answer p"]
  P -. "p = n always passes" .-> A
```

```mermaid
flowchart LR
  S["scan form: pin one colour per class"] --> T["same answer"]
  D["divisor form: bad distances D, p divides none"] --> T
  T --> X["checked against each other by rig-c's oracle test"]
```

### How the puzzle poses it

Each line of the input is a barcode over six colours and the unknown mark `?`. A printer repeats a list of colour instructions and stops at the barcode's length. The task is the smallest list length that can print each barcode, summed over all barcodes. The input has 4006 lines of length 2 to 8, with no blank lines (`../rigs/rig-b/day-04/PLAN.md:27`, `../rigs/rig-d/day-04/PLAN.md:32-33`). Six small examples fix the reading: the cut-off tail may end a repetition early, and a fully unknown barcode costs one instruction. Their total is 16 (`../rigs/rig-b/day-04/PLAN.md:68`). All five rigs reached [answer] (`../rigs/rig-b/day-04/PLAN.md:85`, `../rigs/rig-c/day-04/PLAN.md:116-118`, `../rigs/rig-d/day-04/PLAN.md:127-128`, `../rigs/rig-e/day-04/PLAN.md:87-88`, `../rigs/rig-f/day-04/PLAN.md:100-102`).

```mermaid
flowchart TD
  I["input.txt: 4006 lines, each 2 to 8 characters"] --> P["parse: trim, skip blank lines"]
  P --> B["one barcode"]
  B --> M["min_instructions: smallest feasible p"]
  M --> S["running sum over all barcodes"]
  S --> O["[answer]"]
```

### Five designs, two tests

| | rig-b | rig-c | rig-d | rig-e | rig-f |
|---|---|---|---|---|---|
| Principle label | smallest period of a string with wildcards | shortest wildcard-compatible period | wildcard-tolerant string periodicity | minimal period with wildcards | divisor avoidance (minimal repeat period) |
| Category | string processing | string processing | string processing | string processing | number theory |
| Data structures | `Vec<Vec<u8>>`, a `Vec<Option<u8>>` of length `p` per check | `Vec<bool>` of distances, `Vec<usize>` of known positions | one `Vec<Option<u8>>` of length `L` per barcode, cleared per `p` | `&[u8]`, a fresh `Vec<Option<u8>>` per `k` | `Vec<Option<u8>>` per barcode, `blocked: Vec<bool>` of length `N+1` |
| Test of one `p` | residue scan | divisor form: no flagged multiple of `p` | residue scan | residue scan | divisor form: mark divisors of each bad distance |
| Cost (from the plan) | O(n²) per barcode | O(n²) time, O(n) space | at most O(L² log L), O(L) space | O(n²) per barcode | at most O(N³) per barcode, O(N) space |
| Independent check | none | scan oracle, exhaustive on 9 840 short barcodes and on the real input | throwaway program, deleted | none | Perl brute force, outside the crate |
| Lines of code | 121 | 224 | 105 | 94 | 107 |
| Tokens | 125,976 | 564,873 | not recorded (0) | 121,052 | 623,966 |
| Wall time (s) | 77.8 | 399.8 | 402.8 | 47.1 | 123.1 |
| Binary time (self-test) | about 2 ms | about 3 ms | about 2 ms | sub-millisecond compute | about 18 ms |
| Tests in the suite | 13 | 17 | 10 | 12 | 9 |
| Result | [answer] | [answer] | [answer] | [answer] | [answer] |

Sources: the plans `../rigs/rig-b/day-04/PLAN.md:29-44`, `../rigs/rig-c/day-04/PLAN.md:35-56`, `../rigs/rig-d/day-04/PLAN.md:38-64`, `../rigs/rig-e/day-04/PLAN.md:25-49`, `../rigs/rig-f/day-04/PLAN.md:32-50`. The code is `../rigs/rig-b/day-04/common/src/lib.rs:29`, `../rigs/rig-c/day-04/common/src/lib.rs:50`, `../rigs/rig-d/day-04/common/src/lib.rs:15`, `../rigs/rig-e/day-04/common/src/lib.rs:8` and `../rigs/rig-f/day-04/common/src/lib.rs:25`. Lines of code, tokens and wall time are from the run records [rig-b](../records/day-04-part-1-i63-rig-b-r1.jsonl), [rig-c](../records/day-04-part-1-i63-rig-c-r1.jsonl), [rig-d](../records/day-04-part-1-i63-rig-d-r1.jsonl), [rig-e](../records/day-04-part-1-i63-rig-e-r1.jsonl) and [rig-f](../records/day-04-part-1-i63-rig-f-r1.jsonl). Rig-d ran on a different harness and its record shows no token count. Binary times and suite sizes are from each plan's self-test (`../rigs/rig-b/day-04/PLAN.md:84-86`, `../rigs/rig-c/day-04/PLAN.md:107-122`, `../rigs/rig-d/day-04/PLAN.md:123-131`, `../rigs/rig-e/day-04/PLAN.md:85-90`, `../rigs/rig-f/day-04/PLAN.md:94-102`). The wall times are far above the binary times: they count the rig's working time, not the program's run.

```mermaid
flowchart LR
  subgraph scan["rig-b, rig-d, rig-e: residue scan"]
    s1["slot: Vec of Option colour, length p"] --> s2["for each known i: slot[i mod p]"]
    s2 --> s3{"empty, equal or different"}
    s3 -- "different" --> s4["next p"]
  end
  subgraph div["rig-c, rig-f: divisor form"]
    d1["pairs of known positions with different colours"] --> d2["distance d = j - i"]
    d2 --> d3["rig-c: flag d, test multiples of p"]
    d2 --> d4["rig-f: block every divisor of d"]
  end
```

**Rig-b** pins one colour per class in a `Vec<Option<u8>>` of length `p` and stops at the first clash (`../rigs/rig-b/day-04/common/src/lib.rs:29-45`). It is the only design with a `Result` parser that rejects bytes outside the colour set and names the line (`../rigs/rig-b/day-04/common/src/lib.rs:6-23`). It tests the whole class and says in its doc comment why neighbours are not enough. See its [decision record](../rigs/rig-b/day-04/DECISION.md).

**Rig-c** takes the divisor form. It marks `conflict_dist[j - i]` for each differing pair, and `p` is feasible when no multiple of `p` below `n` is flagged (`../rigs/rig-c/day-04/common/src/lib.rs:56-77`). Its plan says why: the form makes the cut-off tail and `?` handling obviously correct (`../rigs/rig-c/day-04/PLAN.md:54-56`). It keeps the residue scan as an oracle and tests the two against each other on every short barcode over three symbols and on all real lines (`../rigs/rig-c/day-04/common/tests/day04.rs:93-134`). See its [decision record](../rigs/rig-c/day-04/DECISION.md).

**Rig-d** is the plainest scan. It allocates `seen` once per barcode and clears only the first `p` slots per candidate (`../rigs/rig-d/day-04/common/src/lib.rs:23-28`). It dropped a stack-array variant from an earlier plan draft as over-engineering. Its test list includes a barcode of length 20, to show nothing depends on the real input's maximum length of 8 (`../rigs/rig-d/day-04/PLAN.md:107-110`). See its [decision record](../rigs/rig-d/day-04/DECISION.md).

**Rig-e** is the same scan with the smallest code, 94 lines. It allocates a fresh `Vec` per `k` and returns from inside the loop (`../rigs/rig-e/day-04/common/src/lib.rs:11-24`). It did no cross-check. See its [decision record](../rigs/rig-e/day-04/DECISION.md).

**Rig-f** takes the divisor form and the number theory label. It marks every divisor of each bad distance in a `blocked` table (`../rigs/rig-f/day-04/common/src/lib.rs:33-54`). Its first draft marked multiples instead of divisors, which failed 5 of 9 tests before the fix (`../rigs/rig-f/day-04/PLAN.md:108-111`). See its [decision record](../rigs/rig-f/day-04/DECISION.md).

### Where the rigs read the puzzle differently

- **Which test to use.** Rigs b, d and e read the question as "do the classes clash" and scan them. Rigs c and f read it as "which `p` divide no bad distance". Both readings give [answer].
- **Bad input.** Rig-b rejects a bad byte with an error (`../rigs/rig-b/day-04/common/src/lib.rs:13-19`). Rig-c panics on one (`../rigs/rig-c/day-04/common/src/lib.rs:24-27`). Rig-d and rig-e treat any non-`?` byte as a colour. Rig-f treats it as a wildcard (`../rigs/rig-f/day-04/common/src/lib.rs:14`).
- **The empty barcode.** Rigs c, d and f return 0 (`../rigs/rig-c/day-04/common/src/lib.rs:52-54`, `../rigs/rig-d/day-04/common/src/lib.rs:18-20`, `../rigs/rig-f/day-04/common/src/lib.rs:28-30`). Rig-b returns 0 through its fall-through (`../rigs/rig-b/day-04/common/src/lib.rs:48-52`). Rig-e asserts in debug builds and returns 1 in release builds (`../rigs/rig-e/day-04/common/src/lib.rs:10-11`). The input has none, so none of this changes the answer.
- **The category label.** Rig-f alone filed the work under number theory, because its reduction is divisibility (`../rigs/rig-f/day-04/PLAN.md:2-3`). The others filed it under string processing.

### Plan check, Part 1

| Rig | Sections followed (of 5) | Sections departed | Planned tests found | Tests added | Departures reported | Departures unreported | Gaps |
|---|---:|---:|---:|---:|---:|---:|---:|
| rig-b | 5 | 0 | 13 of 13 | 0 | 2 | 0 | 4 |
| rig-c | 4 | 1 | 16 of 16 | 3 | 5 | 2 | 4 |
| rig-d | 5 | 0 | 10 of 10 | 0 | 3 | 2 | 4 |
| rig-e | 5 | 0 | 11 of 11 | 1 | 0 | 2 | 4 |
| rig-f | 4 | 1 | 10 of 11 | 0 | 3 | 4 | 4 |

Rig-c's departed section is Input: its plan rejects `\r`, while its code trims it (`../rigs/rig-c/day-04/PLAN.md:30-31`, `../rigs/rig-c/day-04/common/src/lib.rs:22`). Rig-f's departed section is Approach: the paragraph still says to sieve multiples after the algorithm was corrected to divisors (`../rigs/rig-f/day-04/PLAN.md:20-21`, `../rigs/rig-f/day-04/PLAN.md:44-45`). Rig-f's missing planned test is `??`, which became `????` (`../rigs/rig-f/day-04/common/src/lib.rs:115`). The unreported items are:

- rig-c: the trimmed `\r`, and a parse test that its self-test does not count (`../rigs/rig-c/day-04/common/tests/day04.rs:81-88`);
- rig-d: empty lines scored 0 instead of skipped, and a cross-check program that was deleted (`../rigs/rig-d/day-04/common/src/lib.rs:54-57`, `../rigs/rig-d/day-04/PLAN.md:132-136`);
- rig-e: the added blank-line test, and the empty-barcode handling (`../rigs/rig-e/day-04/common/src/lib.rs:10-11`, `../rigs/rig-e/day-04/common/src/lib.rs:100-102`);
- rig-f: the stale Approach text, the `??` swap, bad bytes read as wildcards, and a brute-force check that lives outside the crate (`../rigs/rig-f/day-04/PLAN.md:20-21`, `../rigs/rig-f/day-04/common/src/lib.rs:14`, `../rigs/rig-f/day-04/common/src/lib.rs:115`, `../rigs/rig-f/day-04/PLAN.md:103-104`).

Rig-b reports a guard for `p = 0` and the absence of a cross-check, and finds nothing further (`../rigs/rig-b/day-04/PLAN.md:87-89`). The gaps are mostly the same four across the rigs: the empty barcode, bytes outside the colour set, where `input.txt` comes from, and whether a cross-check was required. Rig-c's integration test pulls the real input with `include_str!`, so its test file does not compile from the crate as stored (`../rigs/rig-c/day-04/common/tests/day04.rs:4`).

## Part 2

**Category:** string processing (rig-a, rig-b, rig-c, rig-e, rig-f) and bit manipulation (rig-d). Part 1 used string processing for four rigs and number theory for rig-f, so rig-f changed its label and rig-d changed its label. **Principle:** the smallest period of one long string with wildcards. The question of Part 1 is unchanged, but its input is now a single string of 20 000 characters, and the way a period is tested decides whether the method is a scan, a set of pair distances or a word-parallel difference set. The rigs' own labels were `smallest period of a string with wildcards (one long string)` (rig-a), `smallest wildcard period via divisors of conflicting-pair distances` (rig-b), `smallest feasible period by early-abort residue scan` (rig-c), `conflict-distance sieving (word-parallel difference set)` (rig-d), `minimal period with wildcards on one joined barcode` (rig-e) and `minimal wildcard period (residue-class consistency)` (rig-f).

Rig-a joins this chapter in Part 2. Its workspace held code for a different puzzle, so it wrote one plan for both parts and has no Part 1 record (`../rigs/rig-a/day-04/PLAN.md:49-50`). The Part 1 section above therefore covers five rigs and this section six. The figures come from the six decision records, now covering both parts: [rig-a](../rigs/rig-a/day-04/DECISION.md), [rig-b](../rigs/rig-b/day-04/DECISION.md), [rig-c](../rigs/rig-c/day-04/DECISION.md), [rig-d](../rigs/rig-d/day-04/DECISION.md), [rig-e](../rigs/rig-e/day-04/DECISION.md) and [rig-f](../rigs/rig-f/day-04/DECISION.md).

Earlier chapters share parts of this. [Day 2](day-02.md) filed a repeating pattern as a residue and used the label number theory for its Part 1, as rig-f did here in Part 1. [Day 3](day-03.md) is the other chapter with the label bit manipulation, and its rigs c and d packed a grid into machine words, as rig-d packs a barcode here. Day 3 also kept a second, independent method beside the fast one, and four of the six rigs here did the same. [Day 1](day-01.md) shares neither the category nor the principle.

### The principle: one long string, three ways to test a period

Take one word `s` of length `n`, with known characters and wildcards, as in Part 1. Part 1 asked for the smallest period of each short word and summed the answers. Part 2 asks for the smallest period of the whole text, with the line breaks removed. Two things change.

1. **The lines couple.** Positions that sat on different lines now share residue classes. The sum of the per-line answers is no longer the answer. Take the two lines `rr` and `oo`. Each alone needs 1 instruction, so Part 1's rule would give 2. Joined they make `rroo`, and the smallest period is 4.
2. **The size.** With `n` at most 8, any test was free. With `n = 20 000` the cost of the test matters, so the principle has to say how a period is tested.

Three tests are available, and they agree.

- **Residue scan with early abort.** For each `p`, pin the first known character of each class and abandon `p` at the first clash. The cost is at most `n` steps per candidate, so `O(n · p*)` for answer `p*`.
- **Pair distances.** Collect the set `D` of distances between known positions of different characters. A period `p` is feasible iff it divides no element of `D`. Building `D` from all pairs of `K` known positions costs `O(K²)`. Then each `p` tests its multiples below `n`, which costs `n/p` steps, so `n ln n` over all `p`.
- **Word-parallel difference set.** Build `D` with bitsets instead of pairs. Store the legibility of each position as one bitset and the colour index as three bit planes. Positions `i` and `i + d` conflict when both are legible and differ in some plane, so `D[d]` is whether `(⋁ over planes of (P_b >> d) ⊕ P_b) ∧ A ∧ (A >> d)` is nonzero. One pass over `n/64` words per distance costs `O(n² / 64)` word operations in all.

**Worked example.** Take `rroo`, so `n = 4`. The known positions are `r` at 0 and 1 and `o` at 2 and 3.

- Scan: `p = 1` clashes at position 2, `p = 2` pins class 0 to `r` and then meets `o` at position 2, `p = 3` pins class 0 to `r` and meets `o` at position 3, and `p = 4` has one position per class. The answer is 4.
- Pair distances: the differing pairs are (0,2), (0,3), (1,2) and (1,3), with distances 2, 3, 1 and 2. So `D = {1, 2, 3}`. The divisors of these are 1, 2 and 3, and the smallest `p` that divides none is 4.
- Bit planes: give `r` index 0 and `o` index 1. Plane 0 then has bits at positions 2 and 3, and the legibility set has bits at 0 to 3. For `d = 1`, the plane shifted by 1 differs from itself at positions 1 and 3, and only position 1 has a legible neighbour in range, so `D[1]` is set.

**The cost at this size.** For the puzzle's text, `n = 20 000`, of which `K = 6 599` characters are known (`../rigs/rig-b/day-04/PLAN.md:80-81`). The answer is [answer], and `20 000 = 10 · [answer] + 720`, so the last copy is cut off after 720 instructions (`../rigs/rig-c/day-04/PLAN.md:139-140`). The worst cases are `n · p*` = 3.9·10⁷ steps for the scan (`../rigs/rig-c/day-04/PLAN.md:121-124`), `K²/2` = 2.2·10⁷ pair steps (`../rigs/rig-b/day-04/PLAN.md:100-101`) and about 2.5·10⁷ word operations for the bitsets (`../rigs/rig-d/day-04/PLAN.md:216-218`). All are small, which is why a scan that looks quadratic still runs in milliseconds here.

```mermaid
flowchart TD
  I["input.txt: 4006 lines"] --> J["drop line breaks: one string, n = 20 000"]
  J --> T{"how is a period p tested?"}
  T -- "scan" --> S["pin one colour per class, abort at first clash"]
  T -- "pair distances" --> P["D = distances between differing known pairs"]
  T -- "bit planes" --> B["D from shifted XOR of three planes"]
  P --> M["p is feasible iff it divides no element of D"]
  B --> M
  S --> A["smallest feasible p"]
  M --> A
  A --> O["[answer]"]
```

```mermaid
stateDiagram-v2
  [*] --> Free
  Free --> Pinned: first known colour c in the class
  Pinned --> Pinned: same colour c
  Pinned --> Clash: a different known colour
  Free --> Free: wildcard
  Pinned --> Pinned: wildcard
  Clash --> [*]: p is rejected
```

### How the puzzle poses it

The text is one barcode whose lines were split by stray line breaks, and the task is the smallest list length that prints it. The input is the same 4006 lines, which join to 20 000 characters (`../rigs/rig-b/day-04/PLAN.md:80-81`). The example document of 14 lines joins to a 70-character barcode, and its answer is 16 (`../rigs/rig-b/day-04/PLAN.md:122-123`). The real answer is [answer], reached by all six rigs (`../rigs/rig-a/day-04/TRANSCRIPT.md` `T19`, `../rigs/rig-b/day-04/PLAN.md:154-155`, `../rigs/rig-c/day-04/PLAN.md:191-193`, `../rigs/rig-d/day-04/PLAN.md:331-332`, `../rigs/rig-e/day-04/PLAN.md:106-107`, `../rigs/rig-f/day-04/PLAN.md:199-200`).

### Six designs, three tests

| | rig-a | rig-b | rig-c | rig-d | rig-e | rig-f |
|---|---|---|---|---|---|---|
| Part 2 principle label | smallest period (one long string) | divisors of conflicting-pair distances | early-abort residue scan | conflict-distance sieving, word-parallel | minimal period on one joined barcode | residue-class consistency |
| Category | string processing | string processing | string processing | bit manipulation | string processing | string processing |
| Data structures | `&[u8]`, scratch `Vec<u8>` | `Vec<(usize, u8)>`, `bad: Vec<bool>` | `Vec<u8>`, one `Option<u8>` per class walk | four `Vec<u64>` (legibility and 3 planes), `Vec<bool>` | joined `Vec<u8>`, `Vec<Option<u8>>` per `k` | `Vec<u8>` with sentinel 6, `first_color` per `L` |
| Test of one `p` | scan in position order | no marked multiple of `p` | scan, class by class | no multiple of `p` in `D` | scan in position order | scan in position order |
| Cost (from the plan) | `O(n·p*)`, at most `O(n²)` | `K²/2` pairs, then `n ln n` | `O(p*·n)` worst, about 2·10⁵ probes on the input | `Θ(n²/64)` word operations, then `n ln n` | `O(m²)` worst, early exits | `O(L*²)`, about 3.7·10⁶ positions |
| Independent check | none | Part 1 scan on the real input, temporary | pair/divisor form, in the suite | generate-and-compare for every `p` below [answer], deleted | Perl divisor program, outside the crate | pair enumeration and bitsets, deleted |
| Lines of code | 53 | 235 | 348 | 407 | 142 | 139 |
| Tokens | 58,197 | 129,239 | 771,493 | not recorded (0) | 317,542 | 2,202,332 |
| Wall time (s) | 46.9 | 79.2 | 498.9 | 756.0 | 88.5 | 589.9 |
| Binary time (self-test) | about 22 ms through `cargo run` | 46 ms | about 1 ms | about 2.8 ms | about 21 ms through `cargo run` | about 4 ms |
| Tests in the suite | 3 | 21 | 26 | 18 | 18 | 13 |
| Result | [answer] | [answer] | [answer] | [answer] | [answer] | [answer] |

Sources: the plans `../rigs/rig-a/day-04/PLAN.md:20-29`, `../rigs/rig-b/day-04/PLAN.md:95-108`, `../rigs/rig-c/day-04/PLAN.md:118-125`, `../rigs/rig-d/day-04/PLAN.md:203-222`, `../rigs/rig-e/day-04/PLAN.md:121-139` and `../rigs/rig-f/day-04/PLAN.md:114-135`. Lines of code, tokens and wall time are from the run records [rig-a](../records/day-04-part-2-i70-rig-a-r1.jsonl), [rig-b](../records/day-04-part-2-i70-rig-b-r1.jsonl), [rig-c](../records/day-04-part-2-i70-rig-c-r1.jsonl), [rig-d](../records/day-04-part-2-i70-rig-d-r1.jsonl), [rig-e](../records/day-04-part-2-i70-rig-e-r1.jsonl) and [rig-f](../records/day-04-part-2-i70-rig-f-r1.jsonl). Binary times are from the self-tests (`../rigs/rig-a/day-04/TRANSCRIPT.md` `T19`, `../rigs/rig-b/day-04/PLAN.md:154-156`, `../rigs/rig-c/day-04/PLAN.md:195-198`, `../rigs/rig-d/day-04/PLAN.md:333-336`, `../rigs/rig-e/day-04/PLAN.md:111-113`, `../rigs/rig-f/day-04/PLAN.md:200-201`). Suite sizes are from the test runs (`../rigs/rig-a/day-04/TRANSCRIPT.md` `T19`, `../rigs/rig-b/day-04/TRANSCRIPT.md` `T26`, `../rigs/rig-c/day-04/TRANSCRIPT.md` `T97`, `../rigs/rig-d/day-04/TRANSCRIPT.md` `T96`, `../rigs/rig-e/day-04/TRANSCRIPT.md` `T56`, `../rigs/rig-f/day-04/TRANSCRIPT.md` `T97`). The run records name the models `claude-opus-5-5` (rig-a, rig-b), `coder` (rig-c, rig-d), `kimi-k3` (rig-e) and `glm-5.4` (rig-f), on four harnesses, so wall times and token counts do not measure the designs against each other. Rig-d's token count is 0 in its record and is shown as not recorded. Rig-f's count is mostly cached input in one turn.

```mermaid
flowchart LR
  subgraph scan["scan: rig-a, rig-c, rig-e, rig-f"]
    s1["slot per class: Free, Pinned, Clash"] --> s2["abort p at the first Clash"]
  end
  subgraph pairs["pair distances: rig-b"]
    p1["known = (position, colour) list"] --> p2["bad[j - i] = true for differing pairs"]
    p2 --> p3["p feasible iff no bad multiple below n"]
  end
  subgraph words["bit planes: rig-d"]
    w1["A: legible bits, P0 P1 P2: colour bits"] --> w2["per d: OR of (P >> d) xor P, and A, and A >> d"]
    w2 --> w3["conflict[d], then sieve of multiples"]
  end
```

**Rig-a** keeps the Part 1 function and changes only the input. It drops every whitespace byte, joins the rest and calls `min_period` once, and the plan costs the scan at 4·10⁸ steps and judges that acceptable (`../rigs/rig-a/day-04/PLAN.md:17-18`, `../rigs/rig-a/day-04/PLAN.md:27-28`, `../rigs/rig-a/day-04/common/src/lib.rs:32-35`). It is the smallest build, at 53 lines. See its [decision record](../rigs/rig-a/day-04/DECISION.md).

**Rig-b** changes the method. It marks `bad[d]` for each pair of known positions with different colours, then takes the first `p` with no marked multiple below `n` (`../rigs/rig-b/day-04/PLAN.md:88-90`, `../rigs/rig-b/day-04/common/src/lib.rs:69-94`). It counted 2.2·10⁷ pairs before choosing, and it considered an FFT in its reasoning (`../rigs/rig-b/day-04/TRANSCRIPT.md` `T6`). The Part 1 scan stays as an oracle, and a test compares the two on 500 random strings (`../rigs/rig-b/day-04/common/src/lib.rs:227-256`). See its [decision record](../rigs/rig-b/day-04/DECISION.md).

**Rig-c** reverses its Part 1 roles. In Part 1 the divisor form was primary and the scan an oracle. At Part 2 the scan becomes the main path and the divisor form the oracle (`../rigs/rig-c/day-04/PLAN.md:118-125`, `../rigs/rig-c/day-04/common/src/lib.rs:114-148`). Its scan walks each residue class by stride, so a rejected `p` is found after a few probes. It measured the pair method at 46 ms and the scan at 100 µs on the real text (`../rigs/rig-c/day-04/TRANSCRIPT.md` `T18`). It also notes that feasibility is monotone along divisibility but not along the natural order, so no bisection applies (`../rigs/rig-c/day-04/PLAN.md:128-132`). See its [decision record](../rigs/rig-c/day-04/DECISION.md).

**Rig-d** builds the largest design. It measured the plain scan at 4.1 ms (`../rigs/rig-d/day-04/TRANSCRIPT.md` `T27`) and still chose a word-parallel difference set, for a cost that does not depend on how dense the clashes are (`../rigs/rig-d/day-04/PLAN.md:128-133`, `../rigs/rig-d/day-04/TRANSCRIPT.md` `T28`). The colour index lives in three planes and a legibility bitset, and each distance costs one XOR-OR pass over 313 words (`../rigs/rig-d/day-04/common/src/lib.rs:111-147`). Its probe measured 0.30 ms for the sieve against 3.57 ms for the scan on the real text, and also showed the scan faster on two periodic test shapes (`../rigs/rig-d/day-04/TRANSCRIPT.md` `T55`). It labelled Part 2 bit manipulation. See its [decision record](../rigs/rig-d/day-04/DECISION.md).

**Rig-e** reuses `min_instructions` unchanged and adds `join_lines` and `joined_min_instructions` (`../rigs/rig-e/day-04/PLAN.md:127-132`, `../rigs/rig-e/day-04/common/src/lib.rs:41-59`). It derived the divisor form in its reasoning, called the scan fine, and ran the divisor form once as a Perl cross-check (`../rigs/rig-e/day-04/TRANSCRIPT.md` `T15`, `../rigs/rig-e/day-04/TRANSCRIPT.md` `T72`). See its [decision record](../rigs/rig-e/day-04/DECISION.md).

**Rig-f** dropped its Part 1 design. It measured three methods on the real text: the scan at 3.49 ms, its own bitset version at 86 ms and pair enumeration at 264 ms (`../rigs/rig-f/day-04/TRANSCRIPT.md` `T49`, `../rigs/rig-f/day-04/TRANSCRIPT.md` `T53`). It then used the scan for both parts and refiled the work from number theory to string processing (`../rigs/rig-f/day-04/PLAN.md:101-106`, `../rigs/rig-f/day-04/PLAN.md:212-215`, `../rigs/rig-f/day-04/common/src/lib.rs:34-55`). See its [decision record](../rigs/rig-f/day-04/DECISION.md).

### How each rig changed its design

```mermaid
flowchart LR
  subgraph part1["Part 1 test"]
    a1["rig-a: scan"]
    b1["rig-b: scan"]
    c1["rig-c: divisor form"]
    d1["rig-d: scan"]
    e1["rig-e: scan"]
    f1["rig-f: divisor sieve"]
  end
  subgraph part2["Part 2 test"]
    a2["scan, position order"]
    b2["pair distances"]
    c2["scan, class order"]
    d2["bit-plane difference set"]
    e2["scan, position order"]
    f2["scan, position order"]
  end
  a1 --> a2
  b1 --> b2
  c1 --> c2
  d1 --> d2
  e1 --> e2
  f1 --> f2
```

- Two rigs kept the scan and changed only the input: rig-a and rig-e (`../rigs/rig-a/day-04/PLAN.md:41-43`, `../rigs/rig-e/day-04/PLAN.md:127-130`).
- Two rigs left the scan for the distance form: rig-b with pair marking and rig-d with bit planes (`../rigs/rig-b/day-04/PLAN.md:107-108`, `../rigs/rig-d/day-04/PLAN.md:128-133`).
- Two rigs went the other way, from the divisor form to the scan: rig-c and rig-f. Of the six, four finished on the scan (`../rigs/rig-c/day-04/PLAN.md:118-125`, `../rigs/rig-f/day-04/PLAN.md:210-215`).
- The two moves came with measurements. Rig-c and rig-f each timed the pair method and the scan on the real text, and both timed the scan faster (`../rigs/rig-c/day-04/TRANSCRIPT.md` `T18`, `../rigs/rig-f/day-04/TRANSCRIPT.md` `T49`, `../rigs/rig-f/day-04/TRANSCRIPT.md` `T53`). Rig-d timed the scan at 4.1 ms and chose the sieve anyway, for its fixed bound (`../rigs/rig-d/day-04/TRANSCRIPT.md` `T27`, `../rigs/rig-d/day-04/TRANSCRIPT.md` `T28`).
- The scan has two orders. Rigs a, e and f pass over the barcode in position order (rig-d did too in Part 1), so a rejected `p` costs at least `p` steps, which rig-f's plan says gives about `L*²` in all (`../rigs/rig-f/day-04/PLAN.md:130-133`). Rig-c walks one class at a time, and its plan counts about 2·10⁵ probes (`../rigs/rig-c/day-04/PLAN.md:121-124`). Its timing of 100 µs against about 3.5 ms for the others fits that difference. The evidence does not isolate it, because the rigs ran on different harnesses and probes (`../rigs/rig-c/day-04/TRANSCRIPT.md` `T18`, `../rigs/rig-f/day-04/TRANSCRIPT.md` `T49`).

### The plan checks side by side

Each record holds the whole plan, Part 1 and Part 2, against its code, tests and self-test. The counts are for the whole plan.

| | rig-a | rig-b | rig-c | rig-d | rig-e | rig-f |
|---|---|---|---|---|---|---|
| Sections followed (of 5) | 4 | 5 | 4 | 4 | 5 | 1 |
| Sections departed | 1 | 0 | 1 | 1 | 0 | 4 |
| Planned tests found | 8 of 8 | 21 of 21 | 25 of 25 | 18 of 18 | 17 of 17 | 16 of 17 |
| Tests added beyond the plan | 0 | 0 | 5 | 0 | 1 | 0 |
| Departures reported | 2 | 3 | 6 | 5 | 1 | 6 |
| Departures unreported | 1 | 0 | 4 | 3 | 3 | 4 |
| Gaps in the plan | 3 | 4 | 4 | 4 | 4 | 4 |

Rig-a's departed section is Data structures: the plan gives a scratch vector of length `p` and the code allocates length `n` (`../rigs/rig-a/day-04/PLAN.md:21`, `../rigs/rig-a/day-04/common/src/lib.rs:4`). Rig-c's is Input, because its plan rejects `\r` and its code trims it (`../rigs/rig-c/day-04/PLAN.md:32-33`, `../rigs/rig-c/day-04/common/src/lib.rs:26`). Rig-d's is Data structures, because the planned shift buffer does not exist (`../rigs/rig-d/day-04/PLAN.md:207`, `../rigs/rig-d/day-04/common/src/lib.rs:92-100`). Rig-f's four are Approach, Input, Data structures and Algorithm, where its plan still describes the Part 1 divisor sieve that its code no longer has; the plan reports the algorithm and parser change itself (`../rigs/rig-f/day-04/PLAN.md:10-52`, `../rigs/rig-f/day-04/PLAN.md:212-218`). The other differences:

- **Stale expectations in a plan.** Rig-e's plan still lists 2 for `rr\nbb` and `rr\n\nbb\n`, and its tests assert 4, after the self-test says the expectation was wrong (`../rigs/rig-e/day-04/PLAN.md:160-161`, `../rigs/rig-e/day-04/common/src/lib.rs:142`, `../rigs/rig-e/day-04/common/src/lib.rs:148`).
- **A claim the rig's own probe contradicts.** Rig-f's plan says the Part 1 pair solver cannot run on 20 000 characters. Its probe ran pair enumeration in about 264 ms (`../rigs/rig-f/day-04/PLAN.md:97-99`, `../rigs/rig-f/day-04/TRANSCRIPT.md` `T53`).
- **A planned test swapped.** Rig-f's `??` became `????` (`../rigs/rig-f/day-04/PLAN.md:86`, `../rigs/rig-f/day-04/common/src/lib.rs:130`).
- **Test mix changed.** Rig-d's plan gives wildcard densities of 0, 50, 90 and 100 percent, and the code uses 0, 1/1, 1/2, 1/4 and 1/8 (`../rigs/rig-d/day-04/PLAN.md:267-270`, `../rigs/rig-d/day-04/common/src/lib.rs:385-387`).
- **Tests added.** Rig-c added five, two of them unreported (`../rigs/rig-c/day-04/common/tests/day04.rs:84`, `../rigs/rig-c/day-04/common/tests/day04.rs:206`). Rig-e added one Part 1 test (`../rigs/rig-e/day-04/common/src/lib.rs:122`).
- **Plan after probes.** Rigs c, d and f ran scratch programs on the real text before they edited the plan, and their run records show `plan_first` as false (`../rigs/rig-c/day-04/TRANSCRIPT.md` `T17`, `../rigs/rig-d/day-04/TRANSCRIPT.md` `T26`, `../rigs/rig-f/day-04/TRANSCRIPT.md` `T45`, `../records/day-04-part-2-i70-rig-c-r1.jsonl`, `../records/day-04-part-2-i70-rig-d-r1.jsonl`, `../records/day-04-part-2-i70-rig-f-r1.jsonl`).
- **Gaps** are choices the plans left open. The commonest are the byte outside the colour set, where `input.txt` comes from, and what an empty barcode returns (`../rigs/rig-a/day-04/PLAN.md:16-18`, `../rigs/rig-e/day-04/PLAN.md:20-25`, `../rigs/rig-f/day-04/PLAN.md:28-32`).
- **Tests that cannot run from the crate.** Rig-c's integration tests include the real input with `include_str!`, and the file is not stored in the crate (`../rigs/rig-c/day-04/common/tests/day04.rs:7`).

### Where the rigs read the puzzle differently

- **New algorithm or only new parsing.** Rigs a and e read Part 2 as the same problem with a different input. Rigs b, c, d and f read it as a problem of scale and redesigned the test (`../rigs/rig-a/day-04/PLAN.md:41-43`, `../rigs/rig-e/day-04/PLAN.md:127-130`, `../rigs/rig-b/day-04/PLAN.md:107-108`, `../rigs/rig-c/day-04/PLAN.md:118-121`, `../rigs/rig-d/day-04/PLAN.md:128-133`, `../rigs/rig-f/day-04/PLAN.md:97-99`).
- **How to join.** Rigs a, c, d and f drop every whitespace character. Rig-b joins the lines that its `parse` keeps, which rejects any byte outside the colour set, and rig-e joins trimmed non-empty lines, so a space inside a line would stay in the barcode (`../rigs/rig-a/day-04/PLAN.md:17-18`, `../rigs/rig-c/day-04/PLAN.md:112-117`, `../rigs/rig-d/day-04/PLAN.md:195-201`, `../rigs/rig-f/day-04/PLAN.md:108-112`, `../rigs/rig-b/day-04/PLAN.md:92-93`, `../rigs/rig-e/day-04/PLAN.md:121-126`). The real input holds only colours, `?` and line breaks, so none of this changes the answer.
- **Whether a quadratic scan is acceptable.** Rigs a and e costed 4·10⁸ steps and accepted it. Rig-d gave the same worst case as the reason to leave the scan. Rig-b treated it as too slow to be the main path but kept it as the oracle (`../rigs/rig-a/day-04/PLAN.md:27-28`, `../rigs/rig-e/day-04/PLAN.md:134-139`, `../rigs/rig-d/day-04/PLAN.md:128-133`, `../rigs/rig-b/day-04/PLAN.md:107-108`).
- **How to guard the join.** Each rig tested that the join couples lines: rig-c with `rr` and `oo`, rig-b with `r`, `?`, `g`, rig-f with `r?` and `?b`, rig-e with `rr` and `bb`, and rig-d with the six Part 1 lines joined, which score 29 and not 16 (`../rigs/rig-c/day-04/common/tests/day04.rs:190-197`, `../rigs/rig-b/day-04/common/src/lib.rs:206-208`, `../rigs/rig-f/day-04/common/src/lib.rs:140-144`, `../rigs/rig-e/day-04/common/src/lib.rs:140-143`, `../rigs/rig-d/day-04/common/src/lib.rs:351-355`). Rig-a has only the two examples (`../rigs/rig-a/day-04/PLAN.md:36-39`).
- **How to check the answer.** Rig-a ran no second method. Rig-b ran its Part 1 scan on the real text and removed the test, rig-c keeps the other method as a test, rig-d generated and compared every period below [answer], rig-e wrote a Perl program, and rig-f ran two other methods (`../rigs/rig-a/day-04/PLAN.md:36-39`, `../rigs/rig-b/day-04/PLAN.md:157-158`, `../rigs/rig-c/day-04/common/tests/day04.rs:212-225`, `../rigs/rig-d/day-04/PLAN.md:337-346`, `../rigs/rig-e/day-04/PLAN.md:108-110`, `../rigs/rig-f/day-04/PLAN.md:204-208`).
- **The category.** Rig-d moved from string processing to bit manipulation, and rig-f moved from number theory to string processing. The other four stayed (`../rigs/rig-d/day-04/PLAN.md:4-5`, `../rigs/rig-f/day-04/PLAN.md:2-5`).
- **What the binary prints.** All six print only Part 2's answer and keep Part 1 in the library (`../rigs/rig-a/day-04/day04/src/main.rs:3`, `../rigs/rig-b/day-04/day04/src/main.rs:3`, `../rigs/rig-c/day-04/day04/src/main.rs:6`, `../rigs/rig-d/day-04/day04/src/main.rs:6`, `../rigs/rig-e/day-04/day04/src/main.rs:5`, `../rigs/rig-f/day-04/day04/src/main.rs:5`).

### What the principle costs at this size

Every design finished in milliseconds. The bare binaries took from about 1 ms to 46 ms in the self-tests, and the wall times in the table, from 47 s to 756 s, are the model's work and not the program's. On the real text the scan took 3.5 ms in position order and 0.1 ms in class order, the pair method 46 ms to 264 ms, and the word-parallel method 0.3 ms (`../rigs/rig-d/day-04/TRANSCRIPT.md` `T55`, `../rigs/rig-f/day-04/TRANSCRIPT.md` `T49`, `../rigs/rig-c/day-04/TRANSCRIPT.md` `T18`, `../rigs/rig-f/day-04/TRANSCRIPT.md` `T53`). These came from separate probes on separate machines, so they are not a benchmark. The principle's worst cases separate the methods, and this input does not reach them, because the answer, [answer], is small beside 20 000 and clashes appear early. Rig-d's own probe shows a case where its sieve is slower than the scan: 560 µs against 86 µs on a periodic barcode of 19 982 characters (`../rigs/rig-d/day-04/TRANSCRIPT.md` `T55`). A method pays for its fixed bound on inputs where the scan would have stopped early.

### Limits of this part

The chapter draws only on the decision records and the files they cite. Reasoning that a transcript withheld is not shown, and each record lists those gaps under `Limits`; rig-a's thinking entries are all withheld. `input.txt` is not in the evidence, so no result that reads it can be rerun, and rig-c's integration tests do not compile from the crate as stored. The run records give the model names `claude-opus-5-5`, `coder`, `kimi-k3` and `glm-5.4`, and the evidence does not show what sits behind the last three. Token counts come from different harnesses and are not comparable, and rig-d's is not recorded. Rig-a has no Part 1 run, so its plan check covers the plan it wrote for both parts. The catalog version is not in the evidence, so each record marks it as the writer's assumption.

### Plan check, Part 2

| Rig | Sections followed | Sections departed | Planned tests found | Tests added | Unreported departures | Gaps |
|---|---:|---:|---:|---:|---:|---:|
| rig-a | 4 | 1 | 8 | 0 | 1 | 3 |
| rig-b | 5 | 0 | 21 | 0 | 0 | 4 |
| rig-c | 4 | 1 | 25 | 5 | 4 | 4 |
| rig-d | 4 | 1 | 18 | 0 | 3 | 4 |
| rig-e | 5 | 0 | 17 | 1 | 3 | 4 |
| rig-f | 1 | 4 | 16 | 0 | 4 | 4 |
