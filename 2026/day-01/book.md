# Day 1: Dusty Shed

## Part 1

**Category:** sorting and selection. **Principle:** frequency counting with top-k selection (a histogram, then the k largest buckets).

This is the first chapter, so there are no earlier chapters to cross-reference. Later chapters that share this principle or the category *sorting and selection* will link back here. The figures below come from the six decision records: [rig-a](../rigs/rig-a/day-01/DECISION.md), [rig-b](../rigs/rig-b/day-01/DECISION.md), [rig-c](../rigs/rig-c/day-01/DECISION.md), [rig-d](../rigs/rig-d/day-01/DECISION.md), [rig-e](../rigs/rig-e/day-01/DECISION.md) and [rig-f](../rigs/rig-f/day-01/DECISION.md).

### The principle: count, then select

Many questions about a collection ask how often each value occurs, not where it sits. The recipe has two stages.

1. **Histogram.** Reduce n items to one count per distinct value with a hash map. This costs O(n) expected time and O(d) space, where d is the number of distinct values.
2. **Top-k selection.** Pick the k buckets with the largest counts. There are three usual ways:
   - Sort all d buckets: O(d log d).
   - Keep a bounded structure of k best-so-far, either a min-heap (O(d log k)) or a sorted vector with ordered insert (O(d·k)).
   - Quickselect: O(d) on average.

Which one pays depends on d and k. When d is a few hundred and k is 3, they are all too fast to measure, so the simplest wins.

**Worked example.** Take the list `a b a c a b`.

- The histogram is {a:3, b:2, c:1}.
- Sorted by count, descending, the buckets are a, b, c.
- For k = 2 the answer is {a, b}.

**Cost.** The total is O(n + d log d) with a sort, O(n + d log k) with a heap and O(n + d·k) with a small sorted vector.

**The one subtlety is ties.** If the k-th and (k+1)-th buckets have equal counts, "the k most common" is not defined by the counts alone. An implementation needs a secondary key, such as the ID, or it must refuse to answer. Otherwise the hash map's iteration order decides the result.

```mermaid
flowchart LR
  A[list of values] --> B[hash map: value to count]
  B --> C[vector of value, count pairs]
  C --> D[order by count desc, then tie key]
  D --> E[take first k]
  E --> F[fold into the answer]
```

### How the puzzle poses it

The input is a flat list of container IDs, one integer per line. The question asks for the three IDs that occur most often, multiplied together. There is no order, no adjacency and no window: only frequency matters. The puzzle's own example has 21 lines whose top three, in order of count, are 57, 43 and 76, and the product is [puzzle example removed] (`rigs/rig-a/day-01/PLAN.md:30`).

The real input has 1990 lines and 500 distinct IDs, all of three digits (`rigs/rig-b/day-01/PLAN.md:19`). The top counts are 7, 6, 6 and then 5 (`rigs/rig-a/day-01/PLAN.md:26`). The third place strictly beats the fourth, so the set of three IDs is forced, whichever tie rule is used. Every rig checked this in the shell and found 908 × 812 × 447 = [answer].

```mermaid
flowchart TD
  I[input.txt, 1990 lines] --> P[trim, skip blanks, parse integer]
  P --> H[histogram, 500 buckets]
  H --> S[order by count, tie key]
  S --> T[top 3: 908 x7, 812 x6, 447 x6]
  T --> M[product [answer]]
```

### Six designs, one shape

All six rigs chose the same pipeline: a hash-map histogram, an ordering of the buckets, the first three, and a product. One rig, [rig-d](../rigs/rig-d/day-01/DECISION.md), replaced the sort with a running best-k vector. One rig, [rig-b](../rigs/rig-b/day-01/DECISION.md), added a refusal to answer on a boundary tie. The table lists the rest.

| | rig-a | rig-b | rig-c | rig-d | rig-e | rig-f |
|---|---|---|---|---|---|---|
| Map | std `HashMap` | `FxHashMap` | `FxHashMap` | `FxHashMap` | `FxHashMap` | `FxHashMap` |
| Selection | full sort | full sort | full sort | running best-k vector | full sort | full sort |
| Selection cost | O(m log m) | O(d log d) | O(d log d) | O(d·k) | O(d log d) | O(d log d) |
| Tie-break | smaller ID | smaller ID, error on a boundary tie | larger ID | smaller ID | larger ID | smaller ID |
| `k` a parameter | yes | yes | yes | yes | yes | no, fixed at 3 |
| Fewer than k distinct | multiplies what exists | `Err` | `None`, then panic | `None`, then panic | multiplies what exists | `None`, exit 1 |
| Malformed line | panic | `Err` | panic | panic | panic | `None` |
| Product | `product()` | `product()` | plain fold | `product()` | `product()` | `checked_mul` |
| Lines of code | 51 | 113 | 133 | 117 | 100 | 191,818 (includes a vendored copy of crates) |
| Tokens | 46,036 | 156,541 | 379,296 | not recorded (0) | 124,444 | 353,352 |
| Wall time (s) | 38.8 | 87.7 | 353.8 | 354.3 | 55.6 | 91.8 |
| Tests in the suite | 3 | 7 | 10 | 7 | 6 | 3 |
| Result | [answer] | [answer] | [answer] | [answer] | [answer] | [answer] |

The lines of code, tokens, wall time and result come from the run records, which each decision record links, for example [rig-a's record](../records/day-01-part-1-i21-rig-a-r1.jsonl). The suite count for rig-c is 9 library tests and 1 binary test (`rigs/rig-c/day-01/PLAN.md:116`).

**Rig-a** is the smallest design that works, and has three tests. Its data are a `HashMap<u64, usize>` and a vector of pairs, and the pairs are sorted by count and then by ascending ID (`rigs/rig-a/day-01/PLAN.md:15`, `rigs/rig-a/day-01/PLAN.md:20`). Its tie test compares a vector, so the order of equal counts is pinned (`rigs/rig-a/day-01/common/src/lib.rs:53`). The plan names no alternative to the sort. [decision record](../rigs/rig-a/day-01/DECISION.md).

**Rig-b** is the only one to turn the tie into an error. `top_k` fails if the k-th and (k+1)-th counts are equal, or if there are fewer than k distinct IDs (`rigs/rig-b/day-01/PLAN.md:12`, `rigs/rig-b/day-01/common/src/lib.rs:41`). It plans seven tests for these cases and finds all seven (`rigs/rig-b/day-01/PLAN.md:71`). Four of the seven passed on the first run, so they were never red (`rigs/rig-b/day-01/PLAN.md:103`). [decision record](../rigs/rig-b/day-01/DECISION.md).

**Rig-c** breaks ties by the larger ID because it saw that the puzzle's example lists its winners in descending ID order (`rigs/rig-c/day-01/PLAN.md:19`). It makes `k` a function argument so `k = 1` and `k = 2` run through the same code, and adds a test of the compiled binary's output (`rigs/rig-c/day-01/PLAN.md:22`, `rigs/rig-c/day-01/PLAN.md:103`). [decision record](../rigs/rig-c/day-01/DECISION.md).

**Rig-d** keeps a sorted vector of at most k pairs and inserts each bucket in order (`rigs/rig-d/day-01/PLAN.md:59`, `rigs/rig-d/day-01/common/src/lib.rs:54`). The plan leaves open what to do while the vector is still short of k, and the first build returned an empty list until the guard was fixed (`rigs/rig-d/day-01/PLAN.md:130`). It states the cost as O(n + d). [decision record](../rigs/rig-d/day-01/DECISION.md).

**Rig-e** sorts all buckets and breaks ties by the larger ID. Its tie test uses data in which both tied IDs are selected, so it would pass under either tie rule (`rigs/rig-e/day-01/common/src/lib.rs:81`). [decision record](../rigs/rig-e/day-01/DECISION.md).

**Rig-f** puts the whole solution in one function, `solve`, that takes the text and returns an `Option`, and multiplies with `checked_mul` (`rigs/rig-f/day-01/common/src/lib.rs:8`, `rigs/rig-f/day-01/common/src/lib.rs:28`). A malformed line is folded into the same `None` as "too few IDs" (`rigs/rig-f/day-01/common/src/lib.rs:15`). Its line count in the run record includes a copy of the vendored crates. [decision record](../rigs/rig-f/day-01/DECISION.md).

```mermaid
flowchart TD
  T[tokens or lines] --> C[count into hash map]
  C --> Q{how to pick k}
  Q -->|sort all buckets| S[a, b, c, e, f: O of d log d]
  Q -->|ordered insert into k slots| R[d: O of d times k]
  S --> B{boundary tie}
  R --> B
  B -->|refuse| X[b: Err]
  B -->|tie key decides| Y[smaller ID: a, d, f. larger ID: c, e]
  X --> Z[product of k IDs]
  Y --> Z
```

### The plan checks side by side

Each rig wrote its design before its code and ended it with a self-test. The decision records hold each plan against the code, section by section.

| | rig-a | rig-b | rig-c | rig-d | rig-e | rig-f |
|---|---|---|---|---|---|---|
| Sections followed (of 5) | 5 | 5 | 5 | 4 | 5 | 4 |
| Sections departed | 0 | 0 | 0 | 1 | 0 | 1 |
| Planned tests found | 3 of 3 | 7 of 7 | 9 of 9 | 7 of 7 | 5 of 5 | 3 of 3 |
| Tests added beyond the plan | 0 | 0 | 1 | 0 | 1 | 0 |
| Unreported departures | 0 | 0 | 1 | 0 | 1 | 3 |
| Gaps in the plan | 2 | 3 | 2 | 3 | 3 | 4 |

The departures are small. Rig-d added a path-taking `read_input_from` that its plan did not list (`rigs/rig-d/day-01/common/src/lib.rs:13`). Rig-f swapped a plain product for `checked_mul`, and reported it (`rigs/rig-f/day-01/PLAN.md:129`). The unreported ones are findings of the check, not of the rigs:

- Rig-c's plan says its `u64` product cannot overflow silently, but the fold is a plain multiply (`rigs/rig-c/day-01/PLAN.md:79`, `rigs/rig-c/day-01/common/src/lib.rs:47`).
- Rig-e's tie test does not distinguish the two tie rules (`rigs/rig-e/day-01/PLAN.md:73`, `rigs/rig-e/day-01/common/src/lib.rs:84`).
- Rig-f treats a malformed line as "too few IDs", and its self-test miscounts the output as 11 bytes where the transcript shows 10 (`rigs/rig-f/day-01/common/src/lib.rs:15`, `rigs/rig-f/day-01/PLAN.md:120`).

The gaps are choices the builders made because the plans were silent: where `input.txt` sits, what `k = 0` does, which edition to use, which checks come first and, for rig-d, what to do while the best-k vector is short.

```mermaid
stateDiagram-v2
  [*] --> Parse
  Parse --> Count: valid line
  Parse --> Failed: malformed line
  Count --> Parse: next line
  Parse --> Select: end of input
  Select --> Ambiguous: boundary tie, rig-b only
  Select --> NoAnswer: fewer than k distinct
  Select --> Product: k buckets chosen
  Product --> [*]
  Ambiguous --> [*]
  NoAnswer --> [*]
  Failed --> [*]
```

In the diagram, "Failed" is a panic for rigs a, c, d and e, an `Err` for rig-b and a `None` for rig-f. "NoAnswer" is a product over fewer IDs for rigs a and e.

### Where the rigs read the puzzle differently

- **Tie rule.** The text does not say what to do with equal counts. Rigs a, b, d and f chose the smaller ID, rigs c and e the larger, and rig-b also refuses to answer at a boundary tie. On this input none of it matters, because the tie of 6 and 6 lies inside the top three (`rigs/rig-d/day-01/PLAN.md:82`).
- **Failure handling.** Too few IDs is a product over what exists in rigs a and e, a `None` in c, d and f, and an error in b. The input has 500 distinct IDs, so it is never reached.
- **Selection.** Five rigs sort every bucket. Rig-d keeps a bounded list, though its own plan says a sort costs the same at this size (`rigs/rig-d/day-01/PLAN.md:20`).
- **Verification.** Every rig ran an independent shell count. For the tie rule, rigs a, c and d wrote tests whose data separate the two rules, rig-b tests its refusal, and the tie tests of rig-e and rig-f pass under either rule (`rigs/rig-a/day-01/common/src/lib.rs:53`, `rigs/rig-f/day-01/common/src/lib.rs:64`).

### Cost at this size

For n = 1990 and d = 500 the work is about 1990 hash updates plus a sort of 500 pairs, or an ordered insert into 3 slots. Rig-c and rig-d timed the bare release binary at about 1 ms (`rigs/rig-c/day-01/PLAN.md:121`, `rigs/rig-d/day-01/PLAN.md:145`). The wall times in the table are dominated by the model's work, not the program, and range from 38.8 s to 354.3 s. At this scale a heap or quickselect would save nothing measurable; the principle matters when d grows, and the choice of tie rule matters whenever the boundary can tie.

### Limits of this chapter

The token figure for rig-d is zero in its run record, so it is shown as not recorded. The line count for rig-f includes a copy of the vendored crates. The catalog version is not in the evidence, so each decision record marks it unrecorded. Reasons that a transcript withheld are listed under Limits in each decision record.

### Plan check, Part 1

| Rig | Sections followed | Sections departed | Planned tests found | Tests added | Unreported departures | Gaps |
|---|---:|---:|---:|---:|---:|---:|
| rig-a | 5 | 0 | 3 | 1 | 1 | 2 |
| rig-b | 5 | 0 | 7 | 1 | 1 | 3 |
| rig-c | 5 | 0 | 9 | 1 | 1 | 2 |
| rig-d | 4 | 1 | 7 | 1 | 1 | 3 |
| rig-e | 5 | 0 | 5 | 1 | 2 | 3 |
| rig-f | 4 | 1 | 3 | 1 | 3 | 4 |

## Part 2

**Category:** sorting and selection. **Principle:** frequency counting with bottom-k selection (a histogram, then the k smallest buckets). Part 1 used the same category with the principle top-k; the category is unchanged. No earlier chapter exists, so the only cross-reference is to Part 1 of this chapter. The figures below come from the same six decision records, now rewritten to cover both parts: [rig-a](../rigs/rig-a/day-01/DECISION.md), [rig-b](../rigs/rig-b/day-01/DECISION.md), [rig-c](../rigs/rig-c/day-01/DECISION.md), [rig-d](../rigs/rig-d/day-01/DECISION.md), [rig-e](../rigs/rig-e/day-01/DECISION.md) and [rig-f](../rigs/rig-f/day-01/DECISION.md). The principle is taught in [Part 1](#part-1); this part shows what changes when the same histogram is read from the other end.

### The principle: the same histogram, the other end

Bottom-k selection picks the k buckets of a histogram with the smallest counts. The recipe is the one of Part 1, with the comparison turned round.

1. **Histogram.** Reduce n items to one count per distinct value with a hash map: O(n) expected time, O(d) space for d distinct values.
2. **Bottom-k selection.** Order the buckets by count ascending, then by a secondary key, and take the first k. The three usual ways match Part 1:
   - Sort all d buckets: O(d log d).
   - Keep the k smallest seen so far, in a max-heap at O(d log k) or a sorted vector with ordered insert at O(d·k).
   - Quickselect: O(d) on average.

Two facts are new.

- **Only values that occur are candidates.** A histogram has no bucket for a value that never appears, so "least common" means the smallest positive count. A value with count 0 is not in the map to begin with.
- **Ties move to the front.** At the top of a histogram the counts usually thin out, so ties are rare at the cutoff. At the bottom the counts pile up on the small values, where 1, 2 and 3 are shared by many buckets, so a tie that straddles the k-th place is much likelier. The secondary key matters more here than in Part 1, and a program that refuses to answer on a boundary tie may refuse more often.

**Worked example.** Take the list `a b a c a b d d d d`.

- The histogram is {a:3, b:2, c:1, d:4}.
- Sorted by count ascending, the buckets are c, b, a, d.
- For k = 2 the answer is {c, b}.
- Had the list held a second value with count 2, say `e e`, then b and e would tie for the second place, and the secondary key would decide.

**Cost.** O(n + d log d) with a sort, O(n + d log k) with a heap and O(n + d·k) with a small ordered vector. Bottom-k is neither cheaper nor dearer than top-k: it is the same ranking read from the other end, and a sort by count descending reversed gives it.

```mermaid
flowchart LR
  A[list of values] --> B[hash map: value to count]
  B --> C[pairs of value and count]
  C --> D{which end}
  D -->|top-k, Part 1| E[count descending, then tie key]
  D -->|bottom-k, Part 2| F[count ascending, then tie key]
  E --> G[take first k]
  F --> G
  G --> H[fold into the answer]
```

### How the puzzle poses it

The second part asks for the same product of three IDs, but of the three that occur least often. The input is unchanged: 1990 lines and 500 distinct IDs (`rigs/rig-b/day-01/PLAN.md:21`). On the worked example, the three rarest are 55 (once), 45 (twice) and 78 (three times), and their product is [puzzle example removed] (`rigs/rig-a/day-01/PLAN.md:43`).

On the real input the histogram of counts is 1:2 IDs, 2:1 ID, 3:166, 4:171, 5:157, 6:2 and 7:1 (`rigs/rig-c/day-01/PLAN.md:133`). The two IDs seen once are 640 and 741, and the one seen twice is 335. The third place has count 2, which is unique, and the next count is 3, so the set of three IDs is forced and every tie rule gives 640 × 741 × 335 = [answer] (`rigs/rig-a/day-01/PLAN.md:41`, `rigs/rig-d/day-01/PLAN.md:185`). The tie that does occur, 640 against 741 at count 1, lies inside the selection and changes only the order in which they are listed.

```mermaid
flowchart TD
  I[input.txt, 1990 lines] --> P[parse integers]
  P --> H[histogram, 500 buckets]
  H --> S[order by count ascending, tie key]
  S --> T[bottom 3: 640 x1, 741 x1, 335 x2]
  T --> M[product [answer]]
```

```mermaid
flowchart LR
  subgraph counts_of_counts
    c1["count 1: 2 IDs"] --> c2["count 2: 1 ID"] --> c3["count 3: 166 IDs"]
  end
  c1 -->|selected| K[three IDs]
  c2 -->|selected| K
  c3 -->|cutoff falls before this| X[not selected]
```

### Six designs, one change

Every rig kept its Part 1 shape and changed only the end of the ranking. They differ in how they made the change: two copied the sort and flipped the comparison, four shared a helper, and one of those four kept its refusal on a boundary tie.

| | rig-a | rig-b | rig-c | rig-d | rig-e | rig-f |
|---|---|---|---|---|---|---|
| Part 2 change | new `bottom_k`, sort copied with the comparison flipped | `select_by_count` with a `CountOrder` enum | private `select_ids` with a `rarest_first` flag | generic `select_k_ids` with a key closure | new `bottom_k_product`, sort copied | private `product_of_extreme` with a `descending` flag |
| Data structures | std `HashMap`, `Vec` of pairs | `FxHashMap`, `Vec` of pairs | `FxHashMap`, `Vec` of count and ID pairs | `FxHashMap`, best-k vector of key and ID | `FxHashMap`, `Vec` of pairs | `FxHashMap`, `Vec` of pairs |
| Selection | full sort | full sort | full sort | ordered insert into k slots | full sort | full sort |
| Cost | O(m log m) | O(d log d) | O(n + d log d) | O(n + d·k) | O(n + d log d) | O(n + d log d) |
| Tie order in Part 2 | smaller ID | smaller ID | larger ID | smaller ID | smaller ID | smaller ID |
| Boundary tie | ignored | error | ignored | ignored | ignored | ignored |
| Fewer than k distinct | multiplies what exists | `Err` | `None`, then panic | `None`, then panic | multiplies what exists | `None`, exit 1 |
| Lines of code | 69 | 162 | 191 | 230 | 134 | 189,553 (includes vendored crates) |
| Tokens | 66,030 | 137,432 | 350,555 | not recorded (0) | 124,167 | 395,891 |
| Wall time (s) | 41.0 | 54.2 | 317.3 | 421.2 | 38.4 | 77.5 |
| Tests in the suite | 5 | 12 | 16 | 17 | 10 | 6 |
| Result | [answer] | [answer] | [answer] | [answer] | [answer] | [answer] |

The lines of code, tokens, wall time and result come from the Part 2 run records, for example [rig-a's record](../records/day-01-part-2-i23-rig-a-r1.jsonl). Only wall time is quoted, because the model-time field is 0.0 in five of the six records. The suite count for rig-c is 15 library tests and 1 binary test (`rigs/rig-c/day-01/PLAN.md:171`). Compared with Part 1, the code of every rig but rig-f grew, from 51 to 69 lines for rig-a and from 117 to 230 for rig-d; rig-f is left out because its count is dominated by vendored crates.

**Rig-a** added `bottom_k` and `solve_part2` and left `parse` and `counts` as they were (`rigs/rig-a/day-01/PLAN.md:38`). The sort of `top_k` is copied with the count comparison turned round, and ties still go to the smaller ID (`rigs/rig-a/day-01/common/src/lib.rs:32`). Its tie test uses two IDs of equal count, so it pins the ascending order (`rigs/rig-a/day-01/common/src/lib.rs:74`). [decision record](../rigs/rig-a/day-01/DECISION.md).

**Rig-b** turned `top_k` into a call of `select_by_count(ids, k, order)` with `pub enum CountOrder { MostCommon, LeastCommon }` (`rigs/rig-b/day-01/PLAN.md:101`, `rigs/rig-b/day-01/common/src/lib.rs:41`). Both orders share the two refusals: too few IDs, and a boundary tie (`rigs/rig-b/day-01/common/src/lib.rs:47`, `rigs/rig-b/day-01/common/src/lib.rs:53`). Its Part 2 tests include an ambiguous bottom tie and a harmless tie inside the bottom three (`rigs/rig-b/day-01/PLAN.md:126`, `rigs/rig-b/day-01/PLAN.md:128`). It also states that IDs absent from the list are not candidates (`rigs/rig-b/day-01/PLAN.md:95`). [decision record](../rigs/rig-b/day-01/DECISION.md).

**Rig-c** moved both ends behind one private `select_ids(ids, k, rarest_first)`, with the four public functions as wrappers, so the counts of the two parts cannot drift (`rigs/rig-c/day-01/PLAN.md:119`, `rigs/rig-c/day-01/common/src/lib.rs:35`). It kept ID-descending ties, and it first suspected that the bottom would be a wide tie at the minimum count and checked the histogram before designing (`rigs/rig-c/day-01/PLAN.md:121`, [rig-c transcript](../rigs/rig-c/day-01/TRANSCRIPT.md) `T12`). Its red check swapped `main` back to the Part 1 call and watched the binary test fail (`rigs/rig-c/day-01/PLAN.md:168`). [decision record](../rigs/rig-c/day-01/DECISION.md).

**Rig-d** kept its bounded best-k vector and made the comparison a key: `(count, Reverse(id))` for the top and `(Reverse(count), Reverse(id))` for the bottom, with larger meaning better (`rigs/rig-d/day-01/PLAN.md:128`, `rigs/rig-d/day-01/common/src/lib.rs:92`). Adding the ID makes each key a total order, so hash order cannot leak into the result (`rigs/rig-d/day-01/PLAN.md:138`). It saw that the real input's bottom is a plateau and not a slope, and wrote a test that picks the rarest and not the smallest ID (`rigs/rig-d/day-01/PLAN.md:191`, `rigs/rig-d/day-01/PLAN.md:228`). [decision record](../rigs/rig-d/day-01/DECISION.md).

**Rig-e** added `bottom_k_product` beside `top_k_product`, sorting by count ascending with the smaller ID first, though its Part 1 used the larger ID first (`rigs/rig-e/day-01/PLAN.md:125`, `rigs/rig-e/day-01/common/src/lib.rs:46`). Its plan says the two share a rank helper, but only the counting is shared (`rigs/rig-e/day-01/PLAN.md:129`, `rigs/rig-e/day-01/common/src/lib.rs:19`). Its Part 2 tie test separates the two tie rules, unlike its Part 1 test (`rigs/rig-e/day-01/common/src/lib.rs:129`). [decision record](../rigs/rig-e/day-01/DECISION.md).

**Rig-f** added `solve_least_common` next to `solve` and had both call `product_of_extreme(input, descending)` (`rigs/rig-f/day-01/PLAN.md:121`, `rigs/rig-f/day-01/common/src/lib.rs:10`). Its Part 2 boundary test has counts 1, 1, 2, 2, so choosing the smaller ID gives 6000 and the larger would give 8000 (`rigs/rig-f/day-01/PLAN.md:134`, `rigs/rig-f/day-01/common/src/lib.rs:101`). A bad line yields the same `None` as "too few IDs" (`rigs/rig-f/day-01/common/src/lib.rs:17`). Its line count includes the vendored crates. [decision record](../rigs/rig-f/day-01/DECISION.md).

```mermaid
flowchart TD
  P1["Part 1 code: histogram, then top-k by count descending"]
  P1 --> CS["copy the sort, flip the comparison: rig-a, rig-e"]
  P1 --> FL["one helper, direction as an argument: rig-b enum, rig-c flag, rig-f flag"]
  P1 --> KC["one bounded loop, direction as a key: rig-d"]
  CS --> R["bottom-k answer"]
  FL --> R
  KC --> R
```

```mermaid
stateDiagram-v2
  [*] --> Parse
  Parse --> Count: valid line
  Parse --> Failed: bad line
  Count --> Parse: next line
  Parse --> Rank: end of input
  Rank --> NoAnswer: fewer than k distinct
  Rank --> Ambiguous: k-th and next counts equal, rig-b only
  Rank --> Product: k buckets chosen
  Product --> [*]
  Ambiguous --> [*]
  NoAnswer --> [*]
  Failed --> [*]
```

In the state diagram, "Failed" is a panic for rigs a, c, d and e, an `Err` for rig-b and a `None` for rig-f. "NoAnswer" is a product over fewer IDs for rigs a and e. On the real input only "Product" is reached.

### The plan checks side by side

Each rig's plan now covers both parts, and each decision record holds the whole plan against the code. The counts below are for the whole plan, not Part 2 alone.

| | rig-a | rig-b | rig-c | rig-d | rig-e | rig-f |
|---|---|---|---|---|---|---|
| Sections followed (of 5) | 5 | 5 | 5 | 4 | 4 | 4 |
| Sections departed | 0 | 0 | 0 | 1 | 1 | 1 |
| Planned tests found | 5 of 5 | 12 of 12 | 16 of 16 | 17 of 17 | 9 of 9 | 6 of 6 |
| Tests added beyond the plan | 0 | 0 | 1 | 0 | 1 | 0 |
| Unreported departures | 0 | 0 | 2 | 0 | 4 | 5 |
| Gaps in the plan | 3 | 4 | 3 | 3 | 3 | 4 |

All planned tests passed in every rig. Where the plan checks differ:

- **Departed sections.** Rig-d's winner list holds a key and an ID where the plan said an ID and a count, and says so (`rigs/rig-d/day-01/PLAN.md:341`, `rigs/rig-d/day-01/common/src/lib.rs:59`). Rig-e's plan asks for a parameter over the ID type that the code does not have (`rigs/rig-e/day-01/PLAN.md:19`, `rigs/rig-e/day-01/common/src/lib.rs:32`). Rig-f swapped a plain product for `checked_mul` and reports it (`rigs/rig-f/day-01/PLAN.md:196`).
- **Unreported departures** are findings of the check, not of the rigs. Rig-c's plan says its product cannot overflow silently, and the fold is a plain multiply (`rigs/rig-c/day-01/PLAN.md:82`, `rigs/rig-c/day-01/common/src/lib.rs:61`). Rig-e's plan promises a shared rank helper, and the sort is copied (`rigs/rig-e/day-01/PLAN.md:129`, `rigs/rig-e/day-01/common/src/lib.rs:46`). Rig-f lost its plan to an `awk` script and rewrote it from memory ([rig-f transcript](../rigs/rig-f/day-01/TRANSCRIPT.md) `T38`), and its Part 1 self-test counts 11 output bytes where there are 10 (`rigs/rig-f/day-01/PLAN.md:159`).
- **Tests added.** Rig-c added a test of the panic on a bad token (`rigs/rig-c/day-01/common/src/lib.rs:141`). Rig-e added an empty-input test for Part 1 (`rigs/rig-e/day-01/common/src/lib.rs:106`).
- **Gaps** are choices the plans left open: where `input.txt` sits, what `k = 0` does, what a malformed line does, which checks come first, and, for rig-f, how to make the offline build work with the vendored crates (`rigs/rig-f/day-01/PLAN.md:189`).

### Where the rigs read the puzzle differently

- **Tie order at the bottom.** The text does not say what to do with equal counts. Rigs a, b, d, e and f chose the smaller ID, and rig-c the larger. Rig-e changed direction between parts, larger ID in Part 1 and smaller in Part 2, because ascending ID is "the natural deterministic choice" for an ascending ranking ([rig-e transcript](../rigs/rig-e/day-01/TRANSCRIPT.md) `T11`, `rigs/rig-e/day-01/PLAN.md:125`). On this input the choice does not matter: the only tie, 640 against 741, is inside the selection.
- **Refusal on a boundary tie.** Only rig-b refuses to answer when the k-th and next counts are equal, and it applies the refusal to the bottom as it did to the top (`rigs/rig-b/day-01/PLAN.md:116`). The others pick by their tie key. At the bottom this matters more than at the top, but the input's cutoff falls between counts 2 and 3, so the refusal never fires.
- **What "least common" ranges over.** Rig-b writes down that IDs absent from the list are not candidates (`rigs/rig-b/day-01/PLAN.md:95`), and rig-f asked itself the same question in its thinking ([rig-f transcript](../rigs/rig-f/day-01/TRANSCRIPT.md) `T10`). The other plans say nothing, because a histogram built from the list cannot hold a zero.
- **Smallest versus rarest.** Rig-d named the bug this part invites, ranking by ID instead of by count, and wrote a test in which the smallest ID is the most frequent (`rigs/rig-d/day-01/PLAN.md:193`, `rigs/rig-d/day-01/common/src/lib.rs:216`).
- **Sharing.** Rigs b, c, d and f changed Part 1's code to share one core. Rigs a and e left Part 1's functions alone and wrote a second one, at the cost of a copied sort.
- **Verification.** Every rig computed the answer in the shell from `sort | uniq -c` and compared it with the binary. Rigs c and d also looked at the histogram of counts to confirm that no tie decides the answer (`rigs/rig-c/day-01/PLAN.md:183`, `rigs/rig-d/day-01/PLAN.md:328`).

### What the principle costs at this size

For n = 1990 and d = 500, the work is about 1990 hash updates plus a sort of 500 pairs, or an ordered insert into 3 slots. The bare release binary took about 1 ms in the runs that timed it (`rigs/rig-a/day-01/PLAN.md:53`, `rigs/rig-c/day-01/PLAN.md:177`, `rigs/rig-d/day-01/PLAN.md:318`). The wall times in the table, from 38.4 s to 421.2 s, are dominated by the model's work and not the program. Selecting from the other end changes no cost at this scale. Rig-d's bounded vector costs O(d·k) in the plan, against O(d log d) for the sorts, and neither is measurable here.

### Limits of this part

The token count for rig-d is 0 in its run record, so it is shown as not recorded. The line count for rig-f includes the vendored crates. The model-time field is 0.0 in five of six records, so wall time is shown. The catalog version is not in the evidence, so each decision record marks it unrecorded. The Part 1 transcripts are not among the evidence, so the Part 1 facts in the decision records rest on each plan's self-test. Reasons that a transcript withheld are listed under Limits in each decision record.

### Plan check, whole plan

| Rig | Sections followed | Sections departed | Planned tests found | Tests added | Unreported departures | Gaps |
|---|---:|---:|---:|---:|---:|---:|
| rig-a | 5 | 0 | 5 | 0 | 0 | 3 |
| rig-b | 5 | 0 | 12 | 0 | 0 | 4 |
| rig-c | 5 | 0 | 16 | 1 | 2 | 3 |
| rig-d | 4 | 1 | 17 | 0 | 0 | 3 |
| rig-e | 4 | 1 | 9 | 1 | 4 | 3 |
| rig-f | 4 | 1 | 6 | 0 | 5 | 4 |

### Plan check, Part 2

| Rig | Sections followed | Sections departed | Planned tests found | Tests added | Unreported departures | Gaps |
|---|---:|---:|---:|---:|---:|---:|
| rig-a | 5 | 0 | 5 | 1 | 1 | 3 |
| rig-b | 5 | 0 | 12 | 1 | 1 | 4 |
| rig-c | 5 | 0 | 16 | 1 | 2 | 3 |
| rig-d | 4 | 1 | 17 | 1 | 1 | 3 |
| rig-e | 4 | 1 | 9 | 1 | 4 | 3 |
| rig-f | 4 | 1 | 6 | 1 | 5 | 4 |
