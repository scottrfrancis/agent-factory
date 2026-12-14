# Day 2: Fulminating Farmland

## Part 1

**Category:** number theory (rig-a), simulation (rig-b, rig-c, rig-d) and other (rig-f). The rigs chose three different labels for one design. **Principle:** modular arithmetic on a cyclic sequence: a position in a repeating pattern is a residue, and the distance to the next occurrence of a value is a difference of residues.

[Day 1](day-01.md) is the only earlier chapter. It shares neither this principle nor a category, since it is *sorting and selection*. What the two days share is the habit of working out the one subtle case before writing code: a tie there, a repeat here. The figures below come from the five decision records: [rig-a](../rigs/rig-a/day-02/DECISION.md), [rig-b](../rigs/rig-b/day-02/DECISION.md), [rig-c](../rigs/rig-c/day-02/DECISION.md), [rig-d](../rigs/rig-d/day-02/DECISION.md) and [rig-f](../rigs/rig-f/day-02/DECISION.md).

### The principle: a cycle is a residue

Suppose a sequence repeats with period *p*. Two positions that differ by a multiple of *p* look the same, so a position can be replaced by its residue in `0..p-1`. Questions about "the next item of kind *k*" then need no list at all.

1. Give each kind an index in `0..p-1`, in the order of the pattern.
2. From a position with index *c*, the next item of kind *t* lies `(t - c) mod p` steps ahead.
3. If that is 0, the target is the kind you stand on, and the *next* one is a full period away. So the distance is taken in `1..p`, not `0..p-1`. One form is `((t - c - 1) mod p) + 1`, which needs no special case.
4. Add the distances, and carry *t* forward as the new *c*.

**Worked example.** Take the pattern `a b c`, with *p* = 3, start at `a` (0) and the program `c a a`.

- `c` is 2: `(2 - 0) mod 3 = 2`, so the distance is 2. The new state is 2.
- `a` is 0: `(0 - 2) mod 3 = 1`, so the distance is 1. The new state is 0.
- `a` again: `(0 - 0) mod 3 = 0`, which is read as 3.
- The total is 2 + 1 + 3 = 6.

**Cost.** Each instruction is a few integer operations, so n instructions cost O(n) time. The state is one residue and one sum, so the extra space is O(1). The sum is at most *p*·n, which bounds the integer size needed. The naive alternative builds the strip and scans forward for each instruction. That costs O(n·p) time and O(n·p) space for the strip, and it is the natural cross-check.

```mermaid
flowchart TD
  S[state: current index c, total T] --> R[read next instruction t]
  R --> D["d = ((t - c - 1) mod p) + 1"]
  D --> U["T = T + d ; c = t"]
  U --> M{more instructions?}
  M -- yes --> R
  M -- no --> A[answer T]
```

### How the puzzle poses it

A robot stands on a strip of waypoints that repeat `r o y g b v` forever, with period 6. It starts on a red waypoint. The input is a single program of about 950 color letters, one per instruction. Each instruction sends the robot to the very next waypoint of that color, and the answer is the total distance travelled. The puzzle's four examples give 16, 11, 30 and 35 (`rigs/rig-a/day-02/PLAN.md:38`). The program [puzzle example removed] costs 1, 3, 6, 1 and 5 (`rigs/rig-b/day-02/PLAN.md:71`).

Two things make the puzzle a test of the principle. A repeated color costs 6, not 0. A color that lies behind the robot is reached by wrapping forward, so `v` then `b` costs 5, not 1 (`rigs/rig-a/day-02/PLAN.md:40`). All five rigs reached [answer] on the real input, which is 950 or 951 bytes depending on the trailing newline (`rigs/rig-b/day-02/PLAN.md:20`, `rigs/rig-c/day-02/PLAN.md:22`).

```mermaid
flowchart LR
  I["input.txt: one line of r o y g b v"] --> T[trim whitespace]
  T --> P["map each letter to an index 0..5"]
  P --> F["fold: d = ((t - c - 1) mod 6) + 1"]
  F --> O["total [answer]"]
```

The state the fold carries is small, as the second diagram shows.

```mermaid
stateDiagram-v2
  [*] --> Red : start, c = 0
  Red --> Orange : o, d = 1
  Orange --> Yellow : y, d = 1
  Yellow --> Green : g, d = 1
  Green --> Blue : b, d = 1
  Blue --> Violet : v, d = 1
  Violet --> Red : r, d = 1
  Red --> Red : r, d = 6
```

Only the edges around `Red` are drawn. Every color has a self-loop of 6 and a forward edge for each of the other five colors, of 1 to 5.

### Five designs, one shape

All five rigs wrote the same fold. They differ in how the step is written, what they build, and how they treat bad input. The run lines come from the run records, each linked in its decision record, for example [rig-a's record](../records/day-02-part-1-i37-rig-a-r1.jsonl).

| | rig-a | rig-b | rig-c | rig-d | rig-f |
|---|---|---|---|---|---|
| Data structures | `u8` current, `u64` total; no vector built | `Vec<u8>` program, `u8`, `u64` | `u8` color, `u64` total | `Vec<u8>` program, `u8` color, `usize` total | `u8` current and target, `u64` total |
| Step | `(to + 6 - from) % 6`, 0 becomes 6 | `(to + 6 - 1 - from) % 6 + 1` | `(target + 6 - colour) % 6`, 0 becomes 6 | `(to + 6 - from - 1) % 6 + 1` | `rem_euclid(6)` on `i16`, 0 becomes 6 |
| Cost | O(n) time, O(1) space | O(n) time, O(n) space | O(n) time, O(1) space | O(n) time, O(n) space | O(n) time, O(1) space |
| Bad character | panic | `Err` with offset, exit 1 | `ParseError` with offset, exit 1 | `ParseError` with offset, then panic | panic |
| Lines of code | 57 | 115 | 117 | 127 | 46 |
| Tokens | 65,797 | 146,418 | 209,602 | not recorded (0) | 477,124 |
| Wall time (s) | 43.7 | 77.5 | 218.3 | 252.2 | 120.4 |
| Tests in the suite | 6 | 8 | 9 | 11 | 5 |
| Result | [answer] | [answer] | [answer] | [answer] | [answer] |

Sources: the step, the data and the error handling are in each rig's `common/src/lib.rs`, for example `rigs/rig-a/day-02/common/src/lib.rs:7`, `rigs/rig-b/day-02/common/src/lib.rs:35`, `rigs/rig-c/day-02/common/src/lib.rs:51`, `rigs/rig-d/day-02/common/src/lib.rs:52` and `rigs/rig-f/day-02/common/src/lib.rs:15`. The token figure for rig-d is 0 in its record, so it is shown as not recorded.

**Rig-a** is the leanest of the checked designs. It keeps one function, `total_distance`, that filters whitespace and folds over the characters, so the plan's vector of indices is never built (`rigs/rig-a/day-02/PLAN.md:21`, `rigs/rig-a/day-02/common/src/lib.rs:18`). It is also the only rig that labelled the work *number theory*. See its [decision record](../rigs/rig-a/day-02/DECISION.md).

**Rig-b** parses into a vector of `Color` values and returns a `Result`, so a bad letter is an error with an offset, not a panic (`rigs/rig-b/day-02/common/src/lib.rs:23`). It uses the branch-free form of the step. Only its first test was red. It then planted a bug, in which a same-color step costs 0, and watched 5 of 8 tests fail (`rigs/rig-b/day-02/TRANSCRIPT.md:250`). See its [decision record](../rigs/rig-b/day-02/DECISION.md).

**Rig-c** keeps a typed `ParseError` and a state of just the color and the sum (`rigs/rig-c/day-02/common/src/lib.rs:5`, `rigs/rig-c/day-02/common/src/lib.rs:40`). Its plan carried an absolute position that the code dropped. Its plan also said the input has no `y`, and its own scan shows `y` is present (`rigs/rig-c/day-02/PLAN.md:70`, `rigs/rig-c/day-02/TRANSCRIPT.md:98`). See its [decision record](../rigs/rig-c/day-02/DECISION.md).

**Rig-d** splits the work into `parse`, `distance` and `travel`, and tests each alone in an integration file (`rigs/rig-d/day-02/common/src/lib.rs:30`, `rigs/rig-d/day-02/common/tests/day02.rs:1`). It is the only rig with a separate step function under test. A wrong expectation of its own, `yellow` to `green` as 5, was the only red it had to fix (`rigs/rig-d/day-02/TRANSCRIPT.md:446`). See its [decision record](../rigs/rig-d/day-02/DECISION.md).

**Rig-f** is the smallest at 46 lines. It uses a signed `rem_euclid` and one integration test file with five tests (`rigs/rig-f/day-02/common/src/lib.rs:15`, `rigs/rig-f/day-02/common/tests/travel_distance.rs:1`). It checked the branch-free step by hand and set it aside to stay with its plan (`rigs/rig-f/day-02/TRANSCRIPT.md:383`). It labelled the work `other`. See its [decision record](../rigs/rig-f/day-02/DECISION.md).

### The plan checks side by side

Each record holds the plan against its code, tests and self-test. The counts below come from the `Plan check` section of each record.

| | rig-a | rig-b | rig-c | rig-d | rig-f |
|---|---|---|---|---|---|
| Sections followed (of 5) | 4 | 5 | 3 | 5 | 5 |
| Sections departed | 1 (data structures) | 0 | 2 (input, data structures) | 0 | 0 |
| Planned tests found | 6 of 6 | 8 of 8 | 9 of 9 | 11 of 11 | 5 of 5 |
| Tests added beyond the plan | 0 | 0 | 0 | 0 (extra assertions only) | 0 |
| Departures reported | 2 | 3 | 2 | 4 | 0 |
| Departures unreported | 1 | 0 | 4 | 2 | 2 |
| Gaps in the plan | 3 | 3 | 3 | 3 | 3 |

The plans were sound, and every planned test was found and passed. The differences are in the self-reports. Rig-b reported all of its departures and found none besides. Rig-c left four unreported, and one of them is a wrong claim about the input in its plan. Rig-f reported none, and its red run was a compile error, not a failing test (`rigs/rig-f/day-02/TRANSCRIPT.md:337`). Rigs a, c, d and f each wrote their whole test set before the implementation, so red-first held for the set and not test by test. Rig-b is the exception, with one red test and a planted bug to show the others could fail.

### Where the rigs read the puzzle differently

- **The category.** The same fold was labelled number theory by rig-a, simulation by rigs b, c and d, and other by rig-f (`rigs/rig-a/day-02/PLAN.md:3`, `rigs/rig-b/day-02/PLAN.md:3`, `rigs/rig-f/day-02/PLAN.md:3`). Rig-d and rig-f record weighing the labels, and the records show no rule that settled it (`rigs/rig-d/day-02/TRANSCRIPT.md:178`, `rigs/rig-f/day-02/TRANSCRIPT.md:48`).
- **What to build.** Rigs b and d parse into a vector first. Rigs a, c and f walk the text directly.
- **Bad input.** The puzzle promises only the six letters. Rigs b, c and d turn a stray letter into an error with an offset. Rigs a and f panic, and rig-f's plan puts such input outside the contract (`rigs/rig-f/day-02/PLAN.md:38`).
- **Whitespace.** Rigs a and c skip any whitespace, even inside the line. Rigs b, d and f trim only the ends. Rig-b and rig-d reject an interior space (`rigs/rig-d/day-02/common/tests/day02.rs:76`).
- **The step.** Rigs a, c and f write a branch for 0. Rigs b and d fold the shift into the formula.

### Limits of this chapter

The chapter draws only on the decision records and the files they cite. Reasoning that a transcript withheld is not shown, and each record lists those gaps under `Limits`. Rig-d's token count is not recorded. The run records name the models `coder` and `glm-5.4`, and the evidence does not show what sits behind those names. The catalog version is not in the evidence, so each record marks it unrecorded.

### Plan check, Part 1

| Rig | Sections followed | Sections departed | Planned tests found | Tests added | Unreported departures | Gaps |
|---|---:|---:|---:|---:|---:|---:|
| rig-a | 4 | 1 | 6 | 0 | 1 | 3 |
| rig-b | 5 | 0 | 8 | 0 | 0 | 3 |
| rig-c | 3 | 2 | 9 | 0 | 4 | 3 |
| rig-d | 5 | 0 | 11 | 2 | 2 | 3 |
| rig-f | 5 | 0 | 5 | 0 | 2 | 3 |

## Part 2

**Category:** sorting and selection (rig-c, rig-d, rig-e) and simulation (rig-b, rig-f). **Principle:** greedy selection over counts. The order of the program is gone and only the multiset of colors remains. At every move, the robot spends the remaining color that carries it furthest. Rig-a has no Part 2 run in the evidence, so this part covers five rigs. The figures come from the five Part 2 decision records: [rig-b](../rigs/rig-b/day-02/DECISION.md), [rig-c](../rigs/rig-c/day-02/DECISION.md), [rig-d](../rigs/rig-d/day-02/DECISION.md), [rig-e](../rigs/rig-e/day-02/DECISION.md) and [rig-f](../rigs/rig-f/day-02/DECISION.md).

Two earlier chapters share ground with this part. [Part 1 of this day](#part-1) supplies the step rule that Part 2 reuses: the distance from a color to the next occurrence of a target is a residue in `1..p`. [Day 1](day-01.md) shares the category *sorting and selection*. Its Part 2 chose the other end of a ranking; here the choice is made again at every move, over six counts and not over five hundred.

### The principle: spend the best remaining item, one move at a time

A greedy algorithm builds an answer by making the locally best choice at each step and never revisiting it. It is right when the best local choice cannot hurt later steps, or when the problem simply defines the answer as the result of the rule. To be a rule at all, "best" must name one choice. A tie needs a second key, or the result depends on how the data happened to be stored.

The state here is small. The items are interchangeable within a kind, so a list of items is replaced by a count per kind.

1. Count the items of each of the *p* kinds. This is O(n) time and O(*p*) space.
2. From the current kind *c*, the distance to kind *t* is `d(c, t) = ((t - c - 1) mod p) + 1`. As *t* runs over the *p* kinds, *d* takes each value in `1..p` exactly once. The map is a bijection, so there are never ties.
3. The preference order is therefore fixed. Kind *c* itself costs *p*, kind *c − 1* costs *p − 1*, and so on down to kind *c + 1*, which costs 1. Walking backwards round the cycle from *c* visits the kinds in strictly decreasing distance.
4. Take the first kind on that walk whose count is above zero. Decrement its count, add its distance, and make it the new *c*. Repeat until all counts are zero.

**Worked example.** Take *p* = 3 with kinds `a b c` (0, 1, 2), the multiset `{a, a, b, c}` and the start `a`.

- From `a`, the walk is `a` (3), `c` (2), `b` (1). `a` is available: take it for 3.
- From `a` again: take the second `a` for 3.
- From `a`, `a` is gone. `c` is next on the walk: take it for 2. The state is `c`.
- From `c`, the walk is `c` (3), `b` (2), `a` (1). `c` is gone, so take `b` for 2.
- The arrangement is `a a c b` and the total is 3 + 3 + 2 + 2 = 10.

**Cost.** Each move probes at most *p* counts, so n moves cost O(*p*·n) time. With *p* fixed that is O(n). The extra space is O(*p*) if only the total is kept, and O(n) if the arrangement is also built. Sorting the program or searching over arrangements is not needed: the counts and the walk give the whole answer.

**What the rule does not promise.** Greedy is not optimal in general. Here the puzzle defines the answer as the greedy result, so optimality is not required. Two rigs went further and recorded evidence that it is also optimal on this puzzle: rig-d's exact search over count vectors matched greedy on the examples and on 400 random multisets (`rigs/rig-d/day-02/PLAN.md:276`), and rig-c argued that on the real input the losses telescope to 5 modulo 6, so 5 is the least possible (`rigs/rig-c/day-02/PLAN.md:261`). Neither check is a test in the crate.

```mermaid
flowchart TD
  S["state: counts[0..p-1], current kind c, total T"] --> W["walk k = 0..p-1 over kind (c - k) mod p"]
  W --> F{"counts[kind] > 0?"}
  F -- no --> W
  F -- yes --> U["counts[kind] -= 1 ; T += p - k ; c = kind"]
  U --> M{"any count left?"}
  M -- yes --> W
  M -- no --> A[answer T]
```

### How the puzzle poses it

Part 2 changes one rule. The program is no longer followed in order. The Elves may rearrange it, and the robot is to get, at every move, the unused instruction that carries it furthest. The step rule is Part 1's, with a same-color step costing 6. The puzzle's examples give 32 for `rybryb`, which becomes `rrbbyy`, and 33 for [puzzle example removed], which becomes [puzzle example removed]. The other two give 55 for [puzzle example removed] and [puzzle example removed] for [puzzle example removed] (`rigs/rig-b/day-02/PLAN.md:106`, `rigs/rig-b/day-02/PLAN.md:110`).

The real input has 244 `r`, 153 `o`, 176 `y`, 243 `b`, 134 `v` and no `g` (`rigs/rig-b/day-02/PLAN.md:141`). The greedy rule makes five runs: all the `r`, then the `v`, then the `b`, the `y` and the `o`. Each switch loses 1, 1, 2 and 1 against a step of 6, so the total is 5 below the maximum of 6 per instruction (`rigs/rig-c/day-02/PLAN.md:260`, `rigs/rig-c/day-02/PLAN.md:261`). All five rigs reached [answer].

```mermaid
flowchart LR
  I["input.txt: one line of r o y g b v"] --> P["trim; map each letter to an index 0..5"]
  P --> C["count per color: r 244, o 153, y 176, g 0, b 243, v 134"]
  C --> G["greedy walk: pick the first color with a count"]
  G --> R["runs: r x244, v x134, b x243, y x176, o x153"]
  R --> T["sum of steps = [answer]"]
```

The state of the walk, for the real input, changes only when the current color runs out.

```mermaid
stateDiagram-v2
  [*] --> R : start on red
  R --> R : r left, step 6
  R --> V : r gone, step 5
  V --> V : v left, step 6
  V --> B : v gone, step 5
  B --> B : b left, step 6
  B --> Y : b gone, step 4
  Y --> Y : y left, step 6
  Y --> O : y gone, step 5
  O --> O : o left, step 6
  O --> [*] : o gone
```

### Five designs, one rule

All five rigs counted the colors and walked the preference order. They differ in what they keep besides the counts, how they pick the winner, and how they score the result. The run lines come from the run records, each linked in its decision record, for example [rig-b's record](../records/day-02-part-2-i39-rig-b-r1.jsonl).

| | rig-b | rig-c | rig-d | rig-e | rig-f |
|---|---|---|---|---|---|
| Counts | `[usize; 6]` | `[u32; 6]` | `[usize; 6]` | `[u64; 6]` | `[usize; 6]` |
| Also kept | `Vec<Color>` arrangement | `String` arrangement | `Vec<u8>` arrangement | nothing | nothing |
| How the winner is found | `find` over `(cur + 6 - k) % 6` | largest `d` in 6 down to 1 with a count at `(c + d) % 6` | `best_from`, first count along the backward walk | `find` over `(c + 6 - k) % 6`, with `6 - k` as the distance | compare every candidate's `rem_euclid(6)` step, keep the largest |
| How the total is made | Part 1's `total_distance` over the arrangement | Part 1's `travel_distance` over the string | Part 1's `travel` over the vector | added inside the loop | added inside the loop |
| Cost | O(n) time, O(n) space | O(n) time, O(n) space | O(n) time, O(n) space | O(n) time, O(1) space | O(n) time, O(1) space |
| Lines of code | 180 | 240 | 274 | 139 | 105 |
| Tokens | 122,520 | 454,347 | not recorded (0) | 228,367 | 324,262 |
| Wall time (s) | 53.0 | 334.9 | 501.1 | 72.0 | 140.8 |
| Tests in the suite | 15 | 21 | 23 | 12 | 10 |
| Result | [answer] | [answer] | [answer] | [answer] | [answer] |

The code is in each rig's `common/src/lib.rs`: `rigs/rig-b/day-02/common/src/lib.rs:56`, `rigs/rig-c/day-02/common/src/lib.rs:70`, `rigs/rig-d/day-02/common/src/lib.rs:87`, `rigs/rig-e/day-02/common/src/lib.rs:45` and `rigs/rig-f/day-02/common/src/lib.rs:24`. Lines of code, tokens and time are from the run records. The suites include Part 1's tests. Rig-d's token figure is 0 in its record and is shown as not recorded.

```mermaid
flowchart TD
  subgraph keep["Part 1 code, reused"]
    P1["step rule: d = ((t - c - 1) mod 6) + 1"]
  end
  subgraph new["New in Part 2"]
    N1["counts per color"]
    N2["backward walk, first count wins"]
  end
  P1 --> N2
  N1 --> N2
  N2 --> V["arrangement kept: rigs b, c, d"]
  N2 --> X["no arrangement: rigs e, f"]
  V --> W["score with Part 1's walker"]
  X --> Y["add the distance in the loop"]
```

**Rig-b** adds `rearrange` and `solve_part2`. The count array feeds a scan along `(cur + 6 - k) % 6`, and the output vector is scored by Part 1's `total_distance` (`rigs/rig-b/day-02/common/src/lib.rs:56`, `rigs/rig-b/day-02/common/src/lib.rs:77`). It wrote seven tests first against `todo!()` stubs and saw seven failures, then one implementation turned all of them green (`rigs/rig-b/day-02/TRANSCRIPT.md` `T17`, `T23`).

**Rig-c** reads the step as a size `d` and scans from 6 down to 1, so the picked color is `(colour + d) % 6`. It keeps Part 1's walker as the scorer on purpose, so the new answer comes from the already-verified code (`rigs/rig-c/day-02/common/src/lib.rs:91`, `rigs/rig-c/day-02/PLAN.md:269`). It wrote 12 tests for this part, and added a check that the rearrangement never loses distance against the written order (`rigs/rig-c/day-02/common/src/lib.rs:227`). Its optimality argument is in its self-test.

**Rig-d** names the pick `best_from`, returns an `Option`, and tests it alone, including from a color other than red (`rigs/rig-d/day-02/common/src/lib.rs:87`, `rigs/rig-d/day-02/common/tests/day02.rs:154`). Its plan gives the bijection argument in full (`rigs/rig-d/day-02/PLAN.md:156`). It checked the answer with a script that builds the strip and scans forward, and asserted that the best distance was unique at all 950 steps (`rigs/rig-d/day-02/PLAN.md:272`, `rigs/rig-d/day-02/TRANSCRIPT.md` `T77`).

**Rig-e** is the leanest in space: no arrangement, one loop, and the distance `6 - k` read off the probe index (`rigs/rig-e/day-02/common/src/lib.rs:56`). It builds no arrangement, so its tests check totals only, as rig-f's do (`rigs/rig-e/day-02/common/src/lib.rs:118`, `rigs/rig-f/day-02/common/tests/rearranged_travel_distance.rs:4`).

**Rig-f** is the smallest at 105 lines. It does not use the backward walk. It computes every candidate's step with the Part 1 rule and keeps the largest, relying on the distances being distinct (`rigs/rig-f/day-02/common/src/lib.rs:46`, `rigs/rig-f/day-02/PLAN.md:79`). Its red build was a compile error for a missing function (`rigs/rig-f/day-02/TRANSCRIPT.md` `T30`).

### How each rig changed its design

- **Rig-b** kept Part 1's modules whole and added one function that reuses `total_distance`. The one change from its plan is the count type, `usize` in place of `u32` (`rigs/rig-b/day-02/PLAN.md:84`, `rigs/rig-b/day-02/common/src/lib.rs:57`).
- **Rig-c** kept Part 1's `travel_distance` untouched and split the new work into `rearrange` and `rearranged_distance` (`rigs/rig-c/day-02/PLAN.md:120`).
- **Rig-d** moved from a plain fold to a fold over a chosen order, and gave the choice its own function. Its code scores the vector with `travel` and has no running total, which differs from its plan (`rigs/rig-d/day-02/PLAN.md:195`, `rigs/rig-d/day-02/common/src/lib.rs:115`).
- **Rig-e** added one function beside Part 1's `solve` and switched the binary to it (`rigs/rig-e/day-02/PLAN.md:131`, `rigs/rig-e/day-02/day02/src/main.rs:6`).
- **Rig-f** added one function and a second test file, and left Part 1's file alone (`rigs/rig-f/day-02/PLAN.md:83`, `rigs/rig-f/day-02/common/tests/rearranged_travel_distance.rs:4`).

### The plan checks side by side

Each record holds the Part 2 sections of the plan against the code, the tests and the self-test. The counts are for Part 2 only.

| | rig-b | rig-c | rig-d | rig-e | rig-f |
|---|---|---|---|---|---|
| Sections followed (of 5) | 4 | 5 | 3 | 5 | 5 |
| Sections departed | 1 (data structures) | 0 | 2 (data structures, algorithm) | 0 | 0 |
| Planned tests found | 7 of 7 | 12 of 12 | 16 of 16 | 6 of 6 | 5 of 5 |
| Tests added beyond the plan | 0 | 0 | 0 (extra assertions only) | 0 | 0 |
| Departures reported | 2 | 2 | 5 | 1 | 2 |
| Departures unreported | 1 | 2 | 2 | 1 | 1 |
| Gaps in the plan | 4 | 4 | 4 | 5 | 4 |

All planned tests were found and passed in every rig. Where the plan checks differ:

- **Departed sections.** Rig-b's count array is `usize` against a planned `u32`, and its self-test says the design did not change (`rigs/rig-b/day-02/PLAN.md:84`, `rigs/rig-b/day-02/PLAN.md:151`). Rig-d's plan has a running total and a `remaining` counter. Its code has neither and scores with `travel` (`rigs/rig-d/day-02/PLAN.md:195`, `rigs/rig-d/day-02/common/src/lib.rs:115`).
- **Reported departures.** Rig-d reported five, among them its own wrong test expectation for `best_from(GREEN, "vy")`, which it fixed in the test and not in the code (`rigs/rig-d/day-02/PLAN.md:282`, `rigs/rig-d/day-02/TRANSCRIPT.md` `T58`). Rig-c reported a second departure that its plan already contained (`rigs/rig-c/day-02/PLAN.md:269`, `rigs/rig-c/day-02/PLAN.md:158`).
- **Unreported departures** are findings of the check, not of the rigs. All five rigs had to copy `input.txt` again, because Part 1's self-test said it was already there. Rigs b and d noted it in their self-tests, and rigs c, e and f did not (`rigs/rig-b/day-02/PLAN.md:139`, `rigs/rig-d/day-02/PLAN.md:293`, `rigs/rig-e/day-02/TRANSCRIPT.md` `T21`, `rigs/rig-f/day-02/TRANSCRIPT.md` `T37`). Rig-d's plan names a check on random multisets that ran only after the plan was written (`rigs/rig-d/day-02/PLAN.md:172`, `rigs/rig-d/day-02/TRANSCRIPT.md` `T99`). Rig-c's Part 1 plan still carries an absolute position that the code never had (`rigs/rig-c/day-02/PLAN.md:39`).
- **Gaps** are choices the plans left open: how to make the red state, which integer type to use, what to do when `input.txt` is absent, and which independent check to write. Rig-e's plan also does not say what the new path does with a bad character (`rigs/rig-e/day-02/PLAN.md:54`).

### Where the rigs read the puzzle differently

- **The category.** Rigs c, d and e labelled Part 2 *sorting and selection*. Rigs b and f kept *simulation* (`rigs/rig-c/day-02/PLAN.md:5`, `rigs/rig-d/day-02/PLAN.md:5`, `rigs/rig-e/day-02/PLAN.md:5`, `rigs/rig-b/day-02/PLAN.md:5`, `rigs/rig-f/day-02/PLAN.md:5`). Rig-d and rig-e weighed the category list and chose selection because a maximum is picked at each step (`rigs/rig-d/day-02/TRANSCRIPT.md` `T25`, `rigs/rig-e/day-02/TRANSCRIPT.md` `T16`). Rig-b and rig-f give no reason.
- **How the winner is found.** Rigs b, c, d and e use the backward walk and the fixed order. Rig-f compares all six candidates, which costs the same and needs no proof about the order, only that the distances are distinct.
- **Whether to build the arrangement.** Rigs b, c and d keep it, to test the quoted orders and to score with Part 1's walker. Rigs e and f do not, and so use O(1) extra space.
- **The upper bound.** Rig-b checks [answer] against 6 × 951 = 5706, which counts the newline. Rig-c uses 6 × 950 = 5700 and finds the loss is 5 (`rigs/rig-b/day-02/PLAN.md:150`, `rigs/rig-c/day-02/PLAN.md:256`).
- **Optimality.** Rig-d and rig-c record evidence that the greedy result is also the best. The other rigs rely on the puzzle's rule alone (`rigs/rig-d/day-02/PLAN.md:170`, `rigs/rig-c/day-02/PLAN.md:261`).
- **Bad input.** Rig-b returns an `Err` and rig-c a typed error with an offset. Rigs d, e and f panic in the binary or the library (`rigs/rig-b/day-02/common/src/lib.rs:23`, `rigs/rig-c/day-02/common/src/lib.rs:79`, `rigs/rig-d/day-02/day02/src/main.rs:5`, `rigs/rig-e/day-02/common/src/lib.rs:14`, `rigs/rig-f/day-02/common/src/lib.rs:34`).
- **The red state.** Rig-b, rig-c and rig-d used stubs and saw 7, 11 and 12 failures. Rig-e saw its six new tests fail on a stub. Rig-f's red was a compile error (`rigs/rig-b/day-02/TRANSCRIPT.md` `T17`, `rigs/rig-c/day-02/TRANSCRIPT.md` `T32`, `rigs/rig-d/day-02/TRANSCRIPT.md` `T50`, `rigs/rig-e/day-02/TRANSCRIPT.md` `T34`, `rigs/rig-f/day-02/TRANSCRIPT.md` `T30`).

### What the principle costs at this size

For n = 950 the work is about 5,700 count probes at most. The bare release binary took 1 ms in rig-c's run and about 0.02 s through `cargo run` in the runs that timed it (`rigs/rig-c/day-02/PLAN.md:253`, `rigs/rig-d/day-02/PLAN.md:257`). The wall times in the table, from 53.0 s to 501.1 s, are the model's work and not the program's. The two O(1)-space designs and the three O(n)-space designs cost the same at this size. The extra pass of the three that score through Part 1's walker is 950 steps.

### Limits of this part

The token count for rig-d is 0 in its run record, so it is shown as not recorded. The record's `lines_of_code` is taken as given. The models are named `coder`, `claude-opus-5-5`, `kimi-k3` and `glm-5.4`, and the evidence shows nothing behind the names. The catalog version is not in the evidence, so each record marks it unrecorded. The check scripts for rig-d's DP and rig-c's awk runs are in the transcripts only, not in the crates. Reasons that a transcript withheld are listed under Limits in each decision record.

### Plan check, Part 2

| Rig | Sections followed | Sections departed | Planned tests found | Tests added | Unreported departures | Gaps |
|---|---:|---:|---:|---:|---:|---:|
| rig-b | 4 | 1 | 7 | 0 | 1 | 4 |
| rig-c | 5 | 0 | 12 | 0 | 2 | 4 |
| rig-d | 3 | 2 | 16 | 0 | 2 | 4 |
| rig-e | 5 | 0 | 6 | 0 | 1 | 5 |
| rig-f | 5 | 0 | 5 | 0 | 1 | 4 |
