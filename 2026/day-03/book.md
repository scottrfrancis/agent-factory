# Day 3: Foggy Forest

## Part 1

**Category:** grid (rig-b), bit manipulation (rig-c, rig-d) and data structures (rig-f). **Principle:** fix the few numbers that determine a square, enumerate them, and test the remaining corners in constant time. The rigs differ in what they enumerate and in how they test.

No earlier chapter shares this category or principle. [Day 1](day-01.md) counted values in a hash map and [Day 2](day-02.md) folded a cycle of residues, so neither is a grid problem. Two habits carry over. Day 1 used a hash structure for constant-time questions, which is what rig-f uses here. Day 2 kept a naive method as the cross-check, and every rig here keeps one too. The figures come from the four decision records: [rig-b](../rigs/rig-b/day-03/DECISION.md), [rig-c](../rigs/rig-c/day-03/DECISION.md), [rig-d](../rigs/rig-d/day-03/DECISION.md) and [rig-f](../rigs/rig-f/day-03/DECISION.md).

### The principle: enumerate the determining part, verify the rest

An axis-aligned square on a grid is fixed by three numbers: a top row `r`, a left column `c` and a side `k`. Its four corners are `(r, c)`, `(r, c+k)`, `(r+k, c)` and `(r+k, c+k)`. Counting the squares whose four corners are all marked cells is therefore a search over `(r, c, k)`, and the design question is how to spread that search over loops and machine words.

1. **By corner and side.** For every marked cell and every side that fits, test the three other corners. This is O(T·n) for T marked cells on an n-wide map.
2. **By row pair.** Fix the top row `r1` and bottom row `r2`. The side is forced to `d = r2 - r1`. Pack each row into a bitset with bit `c` for column `c`. Then `I = row[r1] & row[r2]` marks the columns marked in both rows, and `I & (I >> d)` has one bit for each left column `c` where `c` and `c+d` are both in `I`. Its popcount is the number of squares on that row pair.
3. **By pair in a row, with a set.** Take two marked cells in one row as the top corners, so `d` is their column gap. Ask a hash set whether the two cells `d` rows below are marked.

**Worked example.** Take a 3x3 map with every cell marked.

- By corner and side: the corner `(0,0)` has sides 1 and 2, the corners `(0,1)`, `(1,0)` and `(1,1)` have side 1 each. That is 2 + 1 + 1 + 1 = 5.
- By row pair: for the pairs `(0,1)` and `(1,2)`, `d = 1`, `I = 0b111`, `I >> 1 = 0b011`, and the AND has popcount 2. Two pairs give 4. For the pair `(0,2)`, `d = 2`, `I >> 2 = 0b001`, and the popcount is 1. The total is 5.
- By pair in a row with a set: row 0 has the pairs of columns (0,1), (1,2) and (0,2), and all three bottom corners are in the set. Row 1 has two pairs whose bottom rows exist. Row 2 has none. That is 3 + 2 = 5.

**Cost.** By corner and side O(T·n). By row pair, about n²/2 row pairs times ⌈n/64⌉ words. By pair with a set, the sum over rows of C(k, 2) pairs for k marked cells in the row, each with two hash lookups. All three count each square once, because `(r, c, k)` is unique.

```mermaid
flowchart LR
  S["square: top row r, left column c, side k"] --> A["corner and side: loop over (r, c) then k"]
  S --> B["row pair: d = r2 - r1, then popcount of I and I shifted by d"]
  S --> C["row pair of trees: d = c2 - c1, then 2 set lookups"]
  A --> T["3 lookups per (r, c, k)"]
  B --> U["3 words of AND, shift, popcount per row pair"]
  C --> V["2 hash lookups per pair"]
```

### How the puzzle poses it

The input is a map of 141 rows and 141 columns, each cell a tree or ground, with 1,560 trees (`rigs/rig-c/day-03/PLAN.md:32-33`, `rigs/rig-d/day-03/PLAN.md:31-33`). The question is how many times four trees stand on the corners of a square whose sides run along the rows and columns. The examples make the reading plain: the all-tree 5x5 map holds 30 squares, as 16 + 9 + 4 + 1, so every side counts and squares may share trees (`rigs/rig-b/day-03/PLAN.md:12-14`). All four rigs reached [answer] (`rigs/rig-b/day-03/PLAN.md:166-168`, `rigs/rig-c/day-03/PLAN.md:154`, `rigs/rig-d/day-03/PLAN.md:382`, `rigs/rig-f/day-03/PLAN.md:125`).

```mermaid
flowchart TD
  I["input.txt: 141 lines of # and ."] --> P["parse: trim, drop blank lines, # is a tree"]
  P --> G["grid: bools, row bitsets, or row lists plus a set"]
  G --> E["enumerate (row pair | corner and side | pair in a row)"]
  E --> N["count squares"]
  N --> O["[answer]"]
```

### Four designs, three enumerations

| | rig-b | rig-c | rig-d | rig-f |
|---|---|---|---|---|
| Label | brute-force enumeration by top-left corner | bitset pairwise masking | row-pair bitset shift-and-popcount | pair enumeration with set membership |
| Data structures | `Vec<Vec<bool>>` | `Vec<RowBits>` of `u64` words and a scratch buffer | `Vec<Vec<u64>>` | `row_trees` lists and a `HashSet` |
| Enumerates | each tree, then each side | each side `d`, then each top row | each row pair | each pair of trees in a row |
| Test per unit | 3 lookups | AND, shift, popcount over 3 words | the same | 2 hash lookups |
| Cost | at most 140 sides per tree, about 220 thousand checks | 9,870 row pairs by 3 words | 9,870 row pairs by 3 words | sum of C(k, 2) pairs, 2 lookups each |
| Tests in the Part 1 suite | 13 | 19 | 16 | 20 |
| Result | [answer] | [answer] | [answer] | [answer] |

Sources: `rigs/rig-b/day-03/PLAN.md:40-53`, `rigs/rig-c/day-03/PLAN.md:52-70`, `rigs/rig-d/day-03/PLAN.md:58-86`, `rigs/rig-f/day-03/PLAN.md:47-63`; the code is `rigs/rig-b/day-03/common/src/lib.rs:59`, `rigs/rig-c/day-03/common/src/lib.rs:93`, `rigs/rig-d/day-03/common/src/lib.rs:91` and `rigs/rig-f/day-03/common/src/lib.rs:44`. The run records in the evidence are Part 2 runs, so lines of code, tokens and wall time are given in Part 2 only. The Part 1 suite sizes are from each plan's self-test (`rigs/rig-b/day-03/PLAN.md:162-163`, `rigs/rig-c/day-03/PLAN.md:138-139`, `rigs/rig-d/day-03/PLAN.md:370-372`, `rigs/rig-f/day-03/PLAN.md:118-121`).

**Rig-b** is the plainest design. It loops over trees and sides with strict bounds, with no early exit (`rigs/rig-b/day-03/common/src/lib.rs:61-75`). It is the only rig that labelled the work *grid*. See its [decision record](../rigs/rig-b/day-03/DECISION.md).

**Rig-c** keeps the rows as bitsets and, for each side `d`, ANDs two rows that are `d` apart with the shifted copy (`rigs/rig-c/day-03/common/src/lib.rs:106-131`). It works in a scratch buffer with a zero tail so the shift needs no bounds check, and masks the padding once per row pair (`rigs/rig-c/day-03/PLAN.md:167-170`). See its [decision record](../rigs/rig-c/day-03/DECISION.md).

**Rig-d** loops over row pairs and takes the side from the gap. It skips a word whose AND is zero, which its plan does not show (`rigs/rig-d/day-03/common/src/lib.rs:95-122`, `rigs/rig-d/day-03/PLAN.md:69-73`). See its [decision record](../rigs/rig-d/day-03/DECISION.md).

**Rig-f** is the only rig that needs a hash set. It pairs trees along each row, and keeps a brute-force scan as an oracle for the tests (`rigs/rig-f/day-03/common/src/lib.rs:44-59`, `rigs/rig-f/day-03/common/src/lib.rs:123-142`). See its [decision record](../rigs/rig-f/day-03/DECISION.md).

### Plan check, Part 1

| Rig | Sections followed (of 5) | Sections departed | Planned tests found | Tests added | Departures reported | Departures unreported |
|---|---:|---:|---:|---:|---:|---:|
| rig-b | 5 | 0 | 13 of 13 | 0 | 1 | 0 |
| rig-c | 5 | 0 | 19 of 19 | 0 | 3 | 0 |
| rig-d | 5 | 0 | 16 of 16 | 0 | 3 | 1 |
| rig-f | 5 | 0 | 18 of 18 | 2 | 2 | 1 |

Rig-c's plan first expected 3 squares for a three-row lattice. Its own brute-force check showed the answer is 2, because the side must equal the row gap (`rigs/rig-c/day-03/PLAN.md:158-163`). The unreported items are rig-d's zero-word skip and rig-f's two extra tests, a shared-corner test and a line-ending test (`rigs/rig-d/day-03/common/src/lib.rs:112-114`, `rigs/rig-f/day-03/common/tests/squares.rs:126-141`).

## Part 2

**Category:** geometry (all four rigs; Part 1 used grid, bit manipulation and data structures). **Principle:** a square is determined by two of its corners, and a 90-degree turn of an integer vector gives integer points. Enumerate pairs of trees, test the other two corners in constant time, and control how many times each square is seen. The principle is stated per rig as `lattice squares from tree pairs by 90-degree vector rotation` (rig-b), `rotate-the-diagonal pair enumeration with O(1) point lookup` (rig-c), `side-vector enumeration with 4-fold symmetry division` (rig-d) and `pair enumeration with 90-degree rotation` (rig-f).

Part 1 of this day supplies the grid, the parser and the Part 1 count, which every rig keeps and tests (`rigs/rig-b/day-03/PLAN.md:126-127`, `rigs/rig-c/day-03/PLAN.md:176-181`, `rigs/rig-d/day-03/PLAN.md:228-229`, `rigs/rig-f/day-03/PLAN.md:245-246`). No other earlier chapter shares the geometry category. The habit of keeping an independent method to check the fast one comes from [Day 2](day-02.md) and is used here in a stronger form. The figures come from the four Part 2 decision records linked in [Part 1](#part-1).

### The principle: from two corners to a square

Let a point be `(r, c)` and an edge from `P` to `Q` be the vector `d = Q - P = (dr, dc)`. Turn `d` by a quarter turn and you get `e = (dc, -dr)`, which has the same length and is perpendicular. The other two corners of the square on that edge are `P + e` and `Q + e`. Because `e` is an integer vector, they are lattice points, and each corner either holds a tree or does not.

1. Collect the trees in row-major order. There are T of them.
2. For each pair of trees, treat the pair as an edge or a diagonal.
3. Compute the other two corners by the rotation, and test them in O(1).
4. Fix the multiplicity. A square has 4 edges, 8 directed edges, and 2 diagonals. A rule that sees it `m` times needs a division by `m`, or a canonical choice that makes `m = 1`.

**Worked example.** Take the diamond `.#./#.#/.#.`. Its trees, as (row, column), are (0,1), (1,0), (1,2) and (2,1).

- Edge (0,1) to (1,2): `d = (1,1)`, `e = (1,-1)`. The corners (1,0) and (2,1) are trees, so the pair is a hit.
- The same square, found from its other three directed edges in the same turning sense, gives 4 hits in all. The reversed edges give none: from (1,2) to (0,1), `d = (-1,-1)`, `e = (-1,1)`, and (0,3) is ground.
- Taken as diagonals, (0,1) with (2,1) has the other corners (1,2) and (1,0), and (1,0) with (1,2) has (0,1) and (2,1). That is 2 hits.
- All counts divide down to one square.

**Cost.** T trees give T(T-1)/2 unordered pairs. For T = 1,560 that is 1,216,020, and a dense 141x141 map with 19,881 trees gives about 2 * 10^8. Each pair costs O(1) lookups, so the work is O(T²) in trees, where a search over every `(position, shape)` costs about 3.3 * 10^7 shape positions on this map (`rigs/rig-c/day-03/PLAN.md:248-252`, `rigs/rig-c/day-03/PLAN.md:240-246`). The pair method wins when the map is sparse, and the real one has 7.8 percent trees.

```mermaid
flowchart TD
  P["tree P"] --> D["edge d = Q - P = (dr, dc)"]
  Q["tree Q"] --> D
  D --> R["quarter turn e = (dc, -dr)"]
  R --> A["corner A = P + e"]
  R --> B["corner B = Q + e"]
  A --> L{"A and B both trees?"}
  B --> L
  L -- yes --> H["a hit"]
  L -- no --> N["no square on this edge"]
  H --> M["fix the multiplicity: canonical edge, divide by 2, or divide by 4"]
```

### How the puzzle poses it

Part 2 lets the squares tilt. Any four trees at the corners of a square, at any angle, now count, and the corners are still map cells. The examples make the reading plain: the all-tree 7x7 map holds [puzzle example removed] squares, the number of lattice squares in a 7-point grid, `sum k * (7 - k)^2` (`rigs/rig-b/day-03/PLAN.md:98-104`). Axis-aligned squares are the special case in which one component of the edge is zero. The eight examples give 1, 1, 1, 1, 6, 6, 5 and [puzzle example removed] (`rigs/rig-b/day-03/PLAN.md:143-150`). The real map gives [answer], which includes Part 1's [answer], so 1,600 squares exist only once tilting is allowed (`rigs/rig-f/day-03/PLAN.md:275-279`).

```mermaid
flowchart LR
  I["input.txt: 141 x 141, 1,560 trees"] --> P["parse, then list the trees in row-major order"]
  P --> E["enumerate tree pairs: about 1.2 million unordered"]
  E --> R["rotate 90 degrees, 2 lookups"]
  R --> H["hits"]
  H --> M["rig-b: 1 per square | rig-c: 2, halve | rig-d: 4, quarter | rig-f: 4, quarter"]
  M --> O["[answer]"]
```

### Four designs, one idea, four multiplicities

All four rigs enumerate pairs of trees and test two corners. They differ in which pairs, in which turn, and in how each square is made to count once. The run lines come from the run records, for example [rig-b's record](../records/day-03-part-2-i55-rig-b-r1.jsonl).

| | rig-b | rig-c | rig-d | rig-f |
|---|---|---|---|---|
| Pair is a | directed edge in a quadrant | diagonal | side, either perpendicular | directed edge, one turn |
| Pairs visited | unordered, 1,216,020 | unordered, 1,216,020 | unordered, 1,216,020 | ordered, 2,432,040 |
| Hits per square | 1 | 2 | 4 | 4 |
| Making it count once | skip unless `dc >= 1` | halve | quarter | quarter, with an assertion |
| Point store | `Vec<Vec<bool>>`, signed `tree_at` | one flat `u64` bitset | row bitsets, signed `tree_at` | `HashSet` of coordinates |
| Cost | O(T²) time, O(T) space | O(T²) time, O(T + hw/64) space | O(T²) time, O(T) space | O(T²) time, O(T) space |
| Independent check | none | shape enumeration over cells | subsets, canonical corner, diagonals | diagonals, four-subsets |
| Lines of code | 242 | 602 | 545 | 525 |
| Tokens | 160,875 | 983,245 | not recorded (0) | 821,486 |
| Wall time (s) | 86.4 | 743.5 | 812.6 | [puzzle example removed].6 |
| Binary time (self-test) | about 4 ms | about 7 ms | about 9 ms | about 0.06 s |
| Tests in the suite | 24 | 36 | 32 | 34 |
| Result | [answer] | [answer] | [answer] | [answer] |

The code is `rigs/rig-b/day-03/common/src/lib.rs:89`, `rigs/rig-c/day-03/common/src/lib.rs:142`, `rigs/rig-d/day-03/common/src/lib.rs:135` and `rigs/rig-f/day-03/common/src/lib.rs:67`. The plans give the costs (`rigs/rig-b/day-03/PLAN.md:130-132`, `rigs/rig-c/day-03/PLAN.md:240-246`, `rigs/rig-d/day-03/PLAN.md:281-285`, `rigs/rig-f/day-03/PLAN.md:[puzzle example removed]-200`). Lines of code, tokens and time are from the run records. The suites include Part 1's tests. Rig-d's token figure is 0 in its record, so it is shown as not recorded. The binary times are from each self-test (`rigs/rig-b/day-03/PLAN.md:183-185`, `rigs/rig-c/day-03/PLAN.md:337-339`, `rigs/rig-d/day-03/PLAN.md:411-414`, `rigs/rig-f/day-03/PLAN.md:272-274`) and are mostly process start-up.

```mermaid
flowchart TD
  subgraph keep["Part 1 code, kept by all four"]
    K1["parser and grid"]
    K2["Part 1 count and its tests"]
  end
  subgraph b["rig-b"]
    B1["trees in row-major order"] --> B2["j after i, dc >= 1"] --> B3["e = (dc, -dr), 2 lookups"]
  end
  subgraph c["rig-c"]
    C1["trees plus flat bitset"] --> C2["parity of dr and dc"] --> C3["corners B and D, total / 2"]
  end
  subgraph d["rig-d"]
    D1["points from row bitsets"] --> D2["both perpendiculars"] --> D3["hits / 4"]
  end
  subgraph f["rig-f"]
    F1["trees plus HashSet"] --> F2["every ordered pair"] --> F3["raw / 4, asserted"]
  end
  K1 --> B1
  K1 --> C1
  K1 --> D1
  K1 --> F1
```

**Rig-b** counts each square once. A square's four directed edges turn by 90 degrees, and exactly one of them lies in the quadrant `dr >= 0, dc >= 1`, so only that edge is accepted. Because the tree list is in row-major order, `dr >= 0` holds for every later tree and the filter is one comparison (`rigs/rig-b/day-03/PLAN.md:106-111`, `rigs/rig-b/day-03/common/src/lib.rs:93-98`). It needs no division and no check of the multiplicity. It is also the one rig with no independent method on the real map (`rigs/rig-b/day-03/TRANSCRIPT.md` `T32`). See its [decision record](../rigs/rig-b/day-03/DECISION.md).

**Rig-c** treats each pair as a diagonal. The parity of the two components must match, or the half-way corners are not lattice points, and the check discards only pairs that no square can use (`rigs/rig-c/day-03/PLAN.md:200-206`, `rigs/rig-c/day-03/common/src/lib.rs:177-183`). It weighed a hash set and chose a flat bitset of 423 words so every lookup stays in cache (`rigs/rig-c/day-03/PLAN.md:227-230`, `rigs/rig-c/day-03/TRANSCRIPT.md` `T16`). It checked the answer against a separate enumeration over every shape and position (`rigs/rig-c/day-03/common/tests/rotated_squares.rs:134-156`). See its [decision record](../rigs/rig-c/day-03/DECISION.md).

**Rig-d** takes each unordered pair as a side and tests both perpendiculars, so each square gives four hits (`rigs/rig-d/day-03/PLAN.md:249-253`, `rigs/rig-d/day-03/common/src/lib.rs:140-150`). It keeps Part 1's row bitsets as the point store and adds only a signed lookup (`rigs/rig-d/day-03/PLAN.md:273-279`). It wrote three independent solvers, one of them a canonical-corner count with no division, and one added after the plan was drafted (`rigs/rig-d/day-03/PLAN.md:430-434`). See its [decision record](../rigs/rig-d/day-03/DECISION.md).

**Rig-f** visits every ordered pair with one fixed turn, so each square gives four hits and the reverse turn gives none (`rigs/rig-f/day-03/PLAN.md:154-159`, `rigs/rig-f/day-03/common/src/lib.rs:69-85`). It asserts that the raw count divides by 4. Its second method counts diagonals and halves (`rigs/rig-f/day-03/common/src/lib.rs:93-121`). See its [decision record](../rigs/rig-f/day-03/DECISION.md).

### How each rig changed its design

- **Rig-b** kept `Grid` and Part 1's loops, and replaced the search over `(corner, side)` by a pair loop over a tree list. It added a signed lookup because a rotated corner can fall left of column 0 (`rigs/rig-b/day-03/PLAN.md:113-118`, `rigs/rig-b/day-03/common/src/lib.rs:22-38`).
- **Rig-c** could not extend its bit-parallel pass, which depends on the side equalling the row gap, so it added a second function beside it. The new function builds a flat bitset and a tree list on each call (`rigs/rig-c/day-03/PLAN.md:176-181`, `rigs/rig-c/day-03/common/src/lib.rs:148-161`).
- **Rig-d** dropped the row-pair pass for the same reason, since a tilted square's corners sit in three or four rows. It kept the row bitsets as storage (`rigs/rig-d/day-03/PLAN.md:224-229`, `rigs/rig-d/day-03/common/src/lib.rs:37-59`).
- **Rig-f** kept its hash set and `row_trees`, added a `trees` list, and moved from pairs inside one row to every ordered pair (`rigs/rig-f/day-03/PLAN.md:177-180`, `rigs/rig-f/day-03/common/src/lib.rs:15`).

The change is the same one in all four. Part 1's designs split into two kinds. Rigs b and f enumerate points and ask for the other corners, so the new rule only changes which corners to ask for. Rigs c and d had tied the count to the row gap, and for them the design changed. Their Part 1 principle did not carry over, and each said so in its plan.

### The plan checks side by side

Each record holds the plan against its code, tests and self-test. The counts are for Part 2.

| | rig-b | rig-c | rig-d | rig-f |
|---|---|---|---|---|
| Sections followed (of 5) | 5 | 5 | 5 | 5 |
| Sections departed | 0 | 0 | 0 | 0 |
| Planned tests found | 11 of 11 | 17 of 17 | 16 of 16 | 15 of 15 |
| Tests added beyond the plan | 0 | 1 | 0 (3 listed late) | 0 |
| Departures reported | 0 | 3 | 4 | 1 |
| Departures unreported | 0 | 2 | 2 | 0 |
| Gaps in the plan | 4 | 3 | 3 | 3 |

Rig-f's 15 counts the Part 1 examples run again as a regression, which the plan lists. Rig-b reported nothing for Part 2 and the check found nothing (`rigs/rig-b/day-03/PLAN.md:186`, `rigs/rig-b/day-03/DECISION.md`). All planned tests were found and passed. The differences:

- **Arithmetic in two plans.** Rig-c gives 1,215,960 tree pairs and rig-d gives 1,215,720, where 1560 * 1559 / 2 is 1,216,020. Neither code is affected (`rigs/rig-c/day-03/PLAN.md:240`, `rigs/rig-d/day-03/PLAN.md:281`).
- **Reports that overstate.** Rig-c's self-test calls two tests additions that its plan already listed (`rigs/rig-c/day-03/PLAN.md:300-304`, `rigs/rig-c/day-03/PLAN.md:359-362`). Rig-d's Part 1 loop has a skip its plan does not show, and its Part 1 pin test is missing from its report (`rigs/rig-d/day-03/common/src/lib.rs:112-114`, `rigs/rig-d/day-03/TRANSCRIPT.md` `T77`).
- **Plan edited after code.** Rig-d put its diagonal-oracle tests and the Part 1 pin into the plan after the first green run (`rigs/rig-d/day-03/TRANSCRIPT.md` `T70`, `rigs/rig-d/day-03/TRANSCRIPT.md` `T77`).
- **Gaps** are choices the plans left open. Rigs b, d and f list where the real map is found as a gap, and rig-c's test skips silently when it is absent while rig-f's fails (`rigs/rig-c/day-03/common/tests/real_input.rs:68-73`, `rigs/rig-f/day-03/common/tests/squares.rs:415-418`).

### Where the rigs read the puzzle differently

- **The multiplicity.** Rig-b made each square appear once by a half-plane rule. Rig-c saw it twice, and rigs d and f four times. The puzzle does not force any of these (`rigs/rig-b/day-03/PLAN.md:106-111`, `rigs/rig-c/day-03/PLAN.md:207-213`, `rigs/rig-d/day-03/PLAN.md:249-253`, `rigs/rig-f/day-03/PLAN.md:154-159`).
- **Edge or diagonal.** Rigs b, d and f took a pair as an edge, rig-c as a diagonal. Rig-f and rig-d also built a diagonal method as a test oracle, so the other reading was in the work of each (`rigs/rig-f/day-03/PLAN.md:161-167`, `rigs/rig-d/day-03/PLAN.md:354-361`).
- **The point store.** A boolean grid, a flat bitset, row bitsets and a hash set, one for each rig (`rigs/rig-b/day-03/PLAN.md:30-33`, `rigs/rig-c/day-03/PLAN.md:227-230`, `rigs/rig-d/day-03/PLAN.md:273-279`, `rigs/rig-f/day-03/PLAN.md:177-180`).
- **The category.** Part 1 had three labels, grid, bit manipulation and data structures. In Part 2 all four chose geometry (`rigs/rig-b/day-03/PLAN.md:5`, `rigs/rig-c/day-03/PLAN.md:5`, `rigs/rig-d/day-03/PLAN.md:5`, `rigs/rig-f/day-03/PLAN.md:5`).
- **How much to cross-check.** Rig-b ran no second method, rig-c one, rig-f two and rig-d three. The answer was the same in all of them (`rigs/rig-b/day-03/TRANSCRIPT.md` `T32`, `rigs/rig-c/day-03/PLAN.md:340-344`, `rigs/rig-f/day-03/PLAN.md:275-277`, `rigs/rig-d/day-03/PLAN.md:415-420`).
- **The red state.** Rig-b stubbed the function and saw 11 failures. Rigs c, d and f saw compile errors for the missing function (`rigs/rig-b/day-03/TRANSCRIPT.md` `T24`, `rigs/rig-c/day-03/TRANSCRIPT.md` `T43`, `rigs/rig-d/day-03/TRANSCRIPT.md` `T44`, `rigs/rig-f/day-03/TRANSCRIPT.md` `T66`).

### What the principle costs at this size

For 1,560 trees the work is about 1.2 million pairs, or 2.4 million for rig-f's ordered pairs, each with at most a few lookups. The bare binary took from about 4 ms to about 0.06 s in the self-tests, and most of that is process start-up. The wall times in the table, from 86.4 s to 812.6 s, are the model's work and not the program's. Rig-f's hash set is the slowest of the four stores, and its time is the longest, but no rig measured the pair loop alone, so the evidence does not say what the store costs.

### Limits of this part

The chapter draws only on the decision records and the files they cite. Reasoning that a transcript withheld is not shown, and each record lists those gaps under `Limits`. Rig-d's token count is 0 in its record and is shown as not recorded. The run records name the models `claude-opus-5-5`, `coder` and `glm-5.4`, and the evidence does not show what sits behind the last two. `input.txt` is not in the evidence, so no result that reads it can be rerun. The catalog version is not in the evidence, so each record marks it unrecorded. The Part 1 figures for lines of code, tokens and time are not in the evidence, because the records given are the Part 2 runs.

### Plan check, Part 2

| Rig | Sections followed | Sections departed | Planned tests found | Tests added | Unreported departures | Gaps |
|---|---:|---:|---:|---:|---:|---:|
| rig-b | 5 | 0 | 11 | 0 | 0 | 4 |
| rig-c | 5 | 0 | 17 | 1 | 2 | 3 |
| rig-d | 5 | 0 | 16 | 0 | 2 | 3 |
| rig-f | 5 | 0 | 15 | 0 | 0 | 3 |
