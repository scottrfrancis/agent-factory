# Day 5: Rhythmic Factory

## Part 1

**Category:** simulation (rig-b, rig-c, rig-d, rig-e) and graph search (rig-f). **Principle:** bounded breadth-first enumeration of a deterministic state machine. When the next state depends only on the current one, the states reachable in at most `k` steps are the union of the BFS levels 0 to `k`. A set removes duplicates. The rigs differ in how they prune revisits and in what they take as the state, a number or its digit string.

[Day 2](day-02.md) shares the category simulation, since rigs b, c and d filed its fold under that label there. [Day 3](day-03.md) and [Day 4](day-04.md) share the habit of keeping a second, independent method beside the fast one, which rigs c, d and f do again here. No earlier chapter shares the principle or the label graph search. The figures come from the five decision records: [rig-b](../rigs/rig-b/day-05/DECISION.md), [rig-c](../rigs/rig-c/day-05/DECISION.md), [rig-d](../rigs/rig-d/day-05/DECISION.md), [rig-e](../rigs/rig-e/day-05/DECISION.md) and [rig-f](../rigs/rig-f/day-05/DECISION.md).

### The principle: reachable in at most k steps

A state machine has a start state and a set of transition functions. A function maps a state to one next state. The question is which states can be reached from the start in at most `k` applications.

1. Level 0 is `{start}`.
2. Level `i+1` is every result of every function applied to every state of level `i`.
3. The answer is the union of levels 0 to `k`.

Two facts make the work small.

- **The future depends only on the state.** A state seen before has all its successors already covered, so it need not be expanded again. This is the pruning rule.
- **Sets count each state once.** The same state reached by different press sequences counts once, which a plain list of sequences would not do.

**Worked example.** Take the start 0 and two functions: `+1` and `double`. Level 0 is `{0}`. Level 1 is `{1, 0}`, with `+1` giving 1 and `double` giving 0. Level 2 adds 2 from `+1` on 1, and 2 from `double` on 1. Pruned against the seen set `{0, 1}`, only 2 is new. The union for `k = 2` is `{0, 1, 2}`.

**Cost.** With `B` functions and depth `k` there are at most `1 + B + B^2 + ... + B^k` sequences, so O(B^k) transitions. A set cuts this to at most (number of distinct states) times `B`. Memory is the number of distinct states.

```mermaid
flowchart TD
  S["level 0: {0}"] --> E["apply every function to every state of the level"]
  E --> D{"new state?"}
  D -- "yes" --> N["add to seen and to the next level"]
  D -- "no" --> X["drop"]
  N --> L{"levels done?"}
  X --> L
  L -- "no" --> E
  L -- "yes" --> A["answer: sum of seen"]
```

### How the puzzle poses it

The screen of a microwave shows a number that starts at 0. The input is one line of nine bracketed buttons. A button appends digits, multiplies, divides with rounding down, replaces one digit string with another, shows the octal digits as a decimal number, or deletes the last digit. The task is to sum every distinct number reachable in at most three presses. A six-button example fixes the reading: its 22 reachable values sum to [puzzle example removed] (`../rigs/rig-b/day-05/PLAN.md:93-96`). The real input has nine buttons: `*8`, `oct`, `0->9`, `*7`, `/2`, `1->9`, `bksp`, `3` and `2` (`../rigs/rig-b/day-05/PLAN.md:22-23`). All five rigs reached [answer] (`../rigs/rig-b/day-05/PLAN.md:117-[puzzle example removed]`, `../rigs/rig-c/day-05/PLAN.md:152`, `../rigs/rig-d/day-05/PLAN.md:131-137`, `../rigs/rig-e/day-05/PLAN.md:114-117`, `../rigs/rig-f/day-05/PLAN.md:154-156`). The reachable set holds 94 values, with a largest of 933 (`../rigs/rig-c/day-05/PLAN.md:152`).

```mermaid
flowchart LR
  I["input.txt: one line of 9 buttons"] --> P["parse into a Button enum"]
  P --> B["BFS levels 0 to 3 from 0"]
  B --> U["set of 94 distinct values"]
  U --> O["sum: [answer]"]
```

### Five designs, one search

| | rig-b | rig-c | rig-d | rig-e | rig-f |
|---|---|---|---|---|---|
| Principle label | bounded BFS state enumeration | BFS over an explicit state graph | exhaustive branching over bounded depth | bounded-depth state-space enumeration | BFS reachability over a state machine |
| Category | simulation | simulation | simulation | simulation | graph search |
| State | `u128` number | `u64` number | `u64` number | `u64` number | `String` of digits |
| Data structures | `Vec<Button>`, `FxHashSet<u128>` seen, `Vec` frontier | `Vec<Button>`, `HashSet<u64>` seen, `Vec<u64>` frontier | `Vec<Button>`, `FxHashSet<u64>` per layer and seen | `Vec<Button>`, `FxHashSet<u64>` frontier and all | `Vec<Button>`, `HashSet<String>`, `Vec<String>`, `BTreeSet<u64>` |
| Pruning | against global seen | against global seen | none, layers re-derive values | none, layers re-derive values | against global visited |
| Cost (from the plan) | at most [puzzle example removed] presses | at most [puzzle example removed] presses, 730 values | at most [puzzle example removed] transitions | at most 820 applications | O(B^k * L), at most [puzzle example removed] sequences |
| Independent check | two mutation runs | brute force over all [puzzle example removed] sequences | sequence enumeration, depths 0 to 4 | none | Node brute force, outside the crate |
| Lines of code | 181 | 278 | 262 | 156 | 241 |
| Tokens | 201,354 | 842,488 | not recorded (0) | 158,065 | 632,394 |
| Wall time (s) | 126.4 | 525.5 | 548.7 | 67.8 | 198.7 |
| Binary time (self-test) | about 0.02 s | about 1 ms | 2 ms | sub-millisecond compute | 0.02 s |
| Tests in the suite | 5 | 9 | 12 | 9 | 12 |
| Result | [answer] | [answer] | [answer] | [answer] | [answer] |

Sources: the plans `../rigs/rig-b/day-05/PLAN.md:40-71`, `../rigs/rig-c/day-05/PLAN.md:52-86`, `../rigs/rig-d/day-05/PLAN.md:51-74`, `../rigs/rig-e/day-05/PLAN.md:34-69` and `../rigs/rig-f/day-05/PLAN.md:64-98`. The code is `../rigs/rig-b/day-05/common/src/lib.rs:88`, `../rigs/rig-c/day-05/common/src/lib.rs:69`, `../rigs/rig-d/day-05/common/src/lib.rs:116`, `../rigs/rig-e/day-05/common/src/lib.rs:63` and `../rigs/rig-f/day-05/common/src/reach.rs:25`. Lines of code, tokens and wall time are from the run records rig-b (Part 1 run record, not in the current evidence), rig-c (Part 1 run record, not in the current evidence), rig-d (Part 1 run record, not in the current evidence), rig-e (Part 1 run record, not in the current evidence) and rig-f (Part 1 run record, not in the current evidence). Binary times and suite sizes are from each plan's self-test (`../rigs/rig-b/day-05/PLAN.md:115-120`, `../rigs/rig-c/day-05/PLAN.md:139-147`, `../rigs/rig-d/day-05/PLAN.md:128-133`, `../rigs/rig-e/day-05/PLAN.md:111-117`, `../rigs/rig-f/day-05/PLAN.md:150-156`). Token counts come from different harnesses and are not comparable.

```mermaid
flowchart LR
  subgraph prune["rig-b, rig-c, rig-f: prune against seen"]
    a1["frontier"] --> a2["press every button"]
    a2 --> a3{"in seen?"}
    a3 -- "no" --> a4["insert, push to next frontier"]
  end
  subgraph layer["rig-d, rig-e: whole layers"]
    b1["frontier set"] --> b2["press every button"]
    b2 --> b3["next set, merged into all"]
  end
```

**Rig-b** keeps numbers in `u128` with checked multiplication, so an overflow panics instead of giving a wrong sum (`../rigs/rig-b/day-05/common/src/lib.rs:77-79`). It prunes against one `seen` set, and its transcript argues the pruning is sound (see the [decision record](../rigs/rig-b/day-05/DECISION.md), Design decisions). See its [decision record](../rigs/rig-b/day-05/DECISION.md).

**Rig-c** names the graph in the plan: values are nodes and presses are edges (`../rigs/rig-c/day-05/PLAN.md:10-14`). A press returns `None` on overflow (`../rigs/rig-c/day-05/common/src/lib.rs:42-66`). It is the only rig that scans `[...]` groups from the whole text (`../rigs/rig-c/day-05/common/src/lib.rs:98-114`), and it checks the search against all [puzzle example removed] sequences with `itertools` (`../rigs/rig-c/day-05/common/tests/microwave.rs:106`). See its [decision record](../rigs/rig-c/day-05/DECISION.md).

**Rig-d** expands whole layers, each deduplicated, with no pruning against earlier layers (`../rigs/rig-d/day-05/common/src/lib.rs:116-131`). It parses with one regex (`../rigs/rig-d/day-05/common/src/lib.rs:73-95`). Its cross-check enumerates every press sequence and dedups at the end (`../rigs/rig-d/day-05/common/src/lib.rs:205-227`). See its [decision record](../rigs/rig-d/day-05/DECISION.md).

**Rig-e** is the shortest, 156 lines, and the same layered search as rig-d (`../rigs/rig-e/day-05/common/src/lib.rs:63-79`). It built no cross-check. Its red phase was staged after the code was written (see the [decision record](../rigs/rig-e/day-05/DECISION.md), Plan check). See its [decision record](../rigs/rig-e/day-05/DECISION.md).

**Rig-f** takes the string as the state and calls the work graph search (`../rigs/rig-f/day-05/PLAN.md:2-3`). `Backspace` works on the string length (`../rigs/rig-f/day-05/common/src/reach.rs:18-21`). The sum goes through a `BTreeSet<u64>` of parsed values (`../rigs/rig-f/day-05/PLAN.md:73-75`). See its [decision record](../rigs/rig-f/day-05/DECISION.md).

```mermaid
flowchart TD
  subgraph num["number as state: rigs b, c, d, e"]
    n1["u64 or u128 value"] --> n2["Append, Replace and Oct go through format and parse"]
  end
  subgraph str["string as state: rig-f"]
    s1["digit String"] --> s2["Append and Replace act on the text"]
    s1 --> s3["Multiply, Divide and Octal parse first"]
  end
```

### Where the rigs read the puzzle differently

- **The state.** Rigs b, c, d and e take the number as the state and rebuild its text when a button needs it. Rig-f takes the text as the state and parses it for arithmetic (`../rigs/rig-f/day-05/PLAN.md:8-12`, `../rigs/rig-c/day-05/PLAN.md:10-12`).
- **Pruning.** Rigs b, c and f drop a state already seen. Rigs d and e keep whole layers and re-derive old values (`../rigs/rig-b/day-05/common/src/lib.rs:99`, `../rigs/rig-d/day-05/PLAN.md:15-19`, `../rigs/rig-e/day-05/PLAN.md:16`).
- **Operand width.** Rig-d reads an appended digit as one digit (`../rigs/rig-d/day-05/common/src/lib.rs:13`). The others keep strings or wider numbers (`../rigs/rig-b/day-05/common/src/lib.rs:8-11`, `../rigs/rig-e/day-05/common/src/lib.rs:7`).
- **Bad input.** Rig-b and rig-f return an error (`../rigs/rig-b/day-05/common/src/lib.rs:58-60`, `../rigs/rig-f/day-05/common/src/buttons.rs:24-27`). Rig-c and rig-e panic (`../rigs/rig-c/day-05/common/src/lib.rs:136-145`, `../rigs/rig-e/day-05/common/src/lib.rs:22`). Rig-d ignores a token its regex does not match (`../rigs/rig-d/day-05/common/src/lib.rs:73-78`).
- **Overflow.** Rig-b panics with a message, rig-c drops the value, and rigs d, e and f do not check multiplication (`../rigs/rig-b/day-05/common/src/lib.rs:77-79`, `../rigs/rig-c/day-05/common/src/lib.rs:50`, `../rigs/rig-d/day-05/common/src/lib.rs:34`, `../rigs/rig-e/day-05/common/src/lib.rs:49`, `../rigs/rig-f/day-05/common/src/reach.rs:14`).
- **The category label.** Rig-f alone wrote graph search. The other four wrote simulation (`../rigs/rig-f/day-05/PLAN.md:3`, `../rigs/rig-b/day-05/PLAN.md:3`).

### Plan check, Part 1

| Rig | Sections followed (of 5) | Sections departed | Planned tests found | Tests added | Departures reported | Departures unreported | Gaps |
|---|---:|---:|---:|---:|---:|---:|---:|
| rig-b | 4 | 1 | 5 of 5 | 0 | 3 | 0 | 5 |
| rig-c | 5 | 0 | 9 of 9 | 0 | 4 | 2 | 4 |
| rig-d | 5 | 0 | 12 of 12 | 0 | 3 | 3 | 4 |
| rig-e | 5 | 0 | 9 of 9 | 0 | 0 | 3 | 4 |
| rig-f | 5 | 0 | 12 of 12 | 0 | 3 | 3 | 4 |

Rig-b's departed section is Data structures: the plan has a set for the frontier and the code uses a `Vec` (`../rigs/rig-b/day-05/PLAN.md:46`, `../rigs/rig-b/day-05/common/src/lib.rs:91`). The unreported items are:

- rig-c: the plan lists test 8 yet the self-test calls it an addition, and the token scanner does not nest although the plan says "balanced" (`../rigs/rig-c/day-05/PLAN.md:124`, `../rigs/rig-c/day-05/PLAN.md:161`, `../rigs/rig-c/day-05/common/src/lib.rs:102-107`);
- rig-d: the regex skips unmatched tokens, multiplication is unchecked, and `apply_append` has an extra assertion (`../rigs/rig-d/day-05/common/src/lib.rs:76-78`, `../rigs/rig-d/day-05/common/src/lib.rs:34`, `../rigs/rig-d/day-05/common/src/lib.rs:240`);
- rig-e: the red phase was staged after the code was written, the plan says 23 values for a 22-value set, and multiplication is unchecked although the plan says no overflow can occur (`../rigs/rig-e/day-05/PLAN.md:110`, `../rigs/rig-e/day-05/PLAN.md:94`, `../rigs/rig-e/day-05/common/src/lib.rs:49`);
- rig-f: a failed parse falls back to 0, multiplication is unchecked, and a leading zero would keep its own string key (`../rigs/rig-f/day-05/common/src/reach.rs:61-63`, `../rigs/rig-f/day-05/common/src/reach.rs:14`, `../rigs/rig-f/day-05/PLAN.md:115-117`).

Rig-b reports a loose red-then-green order, a built pruning step and an equivalence between two append rules, and finds nothing further (`../rigs/rig-b/day-05/PLAN.md:[puzzle example removed]-134`). The gaps are mostly the same few across the rigs: how a malformed token is treated, what happens on overflow, how operands wider than one digit behave, and whether a cross-check is required.

```mermaid
stateDiagram-v2
  [*] --> Planned
  Planned --> Red: write tests, stubs fail
  Red --> Green: implement the search
  Green --> Checked: self-test, run on input.txt
  Checked --> [*]
  Planned --> Green: rig-b, rig-e wrote code first
```

The last diagram shows the order each rig followed. Rig-b admits it in its self-test (`../rigs/rig-b/day-05/PLAN.md:122-124`). Rig-e's record says the same, but its self-test does not (`../rigs/rig-e/day-05/PLAN.md:110`).

### Limits of the evidence

The chapter draws only on the decision records and the files they cite. Reasoning that a transcript withheld is not shown, and each record lists those gaps under `Limits`. Rig-d's token count is 0 in its record and is shown as not recorded. `input.txt` is not in the evidence, so no result that reads it can be rerun. The run records name the models `claude-opus-5-5`, `coder`, `kimi-k3` and `glm-5.4`, and the evidence does not show what sits behind the last three. The catalog version is not in the evidence, so each record marks it unrecorded.

## Part 2

**Category:** graph search (all five rigs). Part 1 used simulation for rigs b, c, d and e and graph search for rig-f, so four rigs changed their label and rig-f kept it. **Principle:** reachability closure. The press budget is gone and the screen holds at most four digits, so the state space is finite. The answer is every state reachable from the start by any number of presses, found by growing a set until nothing new appears. The rigs' own labels were `reachability closure (BFS flood fill) over a bounded state space` (rig-b), `worklist transitive closure` (rig-c), `reachability closure over a bounded screen` (rig-d), `fixpoint reachability on a bounded finite state graph` (rig-e) and `finite-state saturation under a display cap` (rig-f).

[Part 1 of this chapter](#part-1) taught the bounded search that this part drops. [Day 4](day-04.md) is the chapter whose rigs kept a second, independent method beside the fast one, as rigs c, d and f do here. [Day 2](day-02.md) is the other chapter that filed a state-stepping design as simulation. No earlier chapter shares the label graph search or the principle. The figures come from the five decision records, now covering both parts: [rig-b](../rigs/rig-b/day-05/DECISION.md), [rig-c](../rigs/rig-c/day-05/DECISION.md), [rig-d](../rigs/rig-d/day-05/DECISION.md), [rig-e](../rigs/rig-e/day-05/DECISION.md) and [rig-f](../rigs/rig-f/day-05/DECISION.md).

### The principle: closure of a finite transition system

Part 1 counted states by depth. Part 2 drops the depth, and what makes that safe is that the number of states is finite.

1. Let `R` start as `{start}`.
2. Take any state in `R` that has not been expanded, apply every transition to it, and add each result to `R` if it is new.
3. Stop when every state in `R` has been expanded. `R` is then the least set that contains the start and is closed under every transition.

Two facts carry it.

- **Termination comes from the bound, not from a counter.** Each state enters `R` once, so there are at most `N` expansions for `N` states. A transition that does nothing leads back to a state already in `R`, so it needs no special case.
- **Order does not matter.** A stack, a queue or a sweep over the whole set all reach the same `R`. Only the order of discovery differs. A level count is needed only if the question asks about depth.

**Worked example.** Take a two-digit screen, start 0, and the buttons "append 2" and "double". A press whose result needs three digits does nothing.

- 0 gives 2 (append) and 0 (double, unchanged).
- 2 gives 22 and 4. 4 gives 42 and 8. 8 gives 82 and 16.
- 16 gives 32, and its append would be 162, blocked. 32 gives 64. 64 is a dead end, since both results are three digits.
- 22 gives 44, 42 gives 84, 44 gives 88. 82, 84 and 88 are dead ends.

The set is `{0, 2, 4, 8, 16, 22, 32, 42, 44, 64, 82, 84, 88}`, 13 values with sum 488 (`../rigs/rig-d/day-05/PLAN.md:163`).

**Cost.** With `N` states and `B` buttons there are at most `N · B` transition evaluations, and memory is `O(N)`. With four digits `N = 10 000`, so at most 90 000 evaluations for nine buttons. Without the bound, the depth-`k` search of Part 1 costs `O(B^k)` and has no answer for "any number".

```mermaid
flowchart TD
  S["R = {0}, worklist = [0]"] --> P["take a state v from the worklist"]
  P --> E["for each button: w = press(v), or v if the result needs more than 4 digits"]
  E --> D{"w already in R?"}
  D -- "no" --> A["add w to R, push w"]
  D -- "yes" --> X["drop"]
  A --> L{"worklist empty?"}
  X --> L
  L -- "no" --> P
  L -- "yes" --> O["answer: sum of R"]
```

### How the puzzle poses it

Part 2 changes two rules. The number of presses is unlimited, and the screen shows at most four digits, so a press whose result would show five does nothing and leaves the value as it was. The task is the sum of every distinct value that can ever be shown. The example's six buttons give [puzzle example removed], and its closure holds 8040 values (`../rigs/rig-c/day-05/PLAN.md:215-216`, `../rigs/rig-f/day-05/PLAN.md:225-226`). The real row of nine buttons gives [answer], and its closure holds 8814 of the 10 000 possible screens (`../rigs/rig-d/day-05/PLAN.md:230-232`). All five rigs reached [answer] (`../rigs/rig-b/day-05/PLAN.md:212`, `../rigs/rig-c/day-05/PLAN.md:283-285`, `../rigs/rig-d/day-05/PLAN.md:219-220`, `../rigs/rig-e/day-05/PLAN.md:200-203`, `../rigs/rig-f/day-05/PLAN.md:257-259`). The deepest value is 13 presses from `0` for the real row (`../rigs/rig-c/day-05/PLAN.md:293-295`).

```mermaid
flowchart LR
  I["input.txt: 9 buttons"] --> P["parse into a Button enum"]
  P --> C["press with a 4-digit cap: blocked press returns the same value"]
  C --> W["worklist closure from 0"]
  W --> U["set of 8814 values"]
  U --> O["sum: [answer]"]
```

```mermaid
stateDiagram-v2
  [*] --> Raw: press a button on value v
  Raw --> Fits: result has at most 4 digits
  Raw --> Blocked: result needs 5 or more digits
  Fits --> [*]: new value w
  Blocked --> [*]: value stays v, a self-loop
```

### Five designs, one closure

| | rig-b | rig-c | rig-d | rig-e | rig-f |
|---|---|---|---|---|---|
| Part 2 principle label | reachability closure (BFS flood fill) | worklist transitive closure | reachability closure over a bounded screen | fixpoint reachability | finite-state saturation |
| Category | graph search | graph search | graph search | graph search | graph search |
| State | `u128` number | `u64` number | `u64` number | `u64` number | `String` of digits |
| Data structures | `Vec<Button>`, `FxHashSet<u128>` seen, `Vec` stack | `Vec<Button>`, `HashSet<u64>` seen, `Vec<u64>` pending stack | `Vec<Button>`, `FxHashSet<u64>` seen, `Vec<u64>` worklist | `Vec<Button>`, `FxHashSet<u64>` visited, `Vec<u64>` stack | `Vec<Button>`, `HashSet<String>`, `VecDeque<String>`, `BTreeSet<u64>` |
| Order | stack | stack | stack | stack | queue |
| How a blocked press is found | result `None` or above `10^d - 1` | length of the produced string above `d` | result above the limit, saturating | result above the cap, checked | length of the canonical string above `d` |
| Cost (from the plan) | at most 9·10^4 presses | at most 9·10^4 presses | under 80 k capped applications | at most 90 000 applications | at most 90 000 presses |
| Independent check | none | two cross-checks and a closed-set test in the suite | Kleene iteration in the suite | none | Node flood fill, outside the crate |
| Lines of code | 247 | 460 | 428 | 231 | 385 |
| Tokens | 252,096 | 668,017 | not recorded (0) | 242,701 | 1,063,181 |
| Wall time (s) | 95.8 | 465.8 | 484.5 | 73.2 | 171.6 |
| Binary time (self-test) | 0.006 s | about 7 ms | 0.004 s | sub-millisecond | 0.04 s |
| Tests in the suite | 9 | 17 | 24 | 15 | 23 |
| Result | [answer] | [answer] | [answer] | [answer] | [answer] |

Sources: the plans `../rigs/rig-b/day-05/PLAN.md:114-142`, `../rigs/rig-c/day-05/PLAN.md:147-189`, `../rigs/rig-d/day-05/PLAN.md:120-156`, `../rigs/rig-e/day-05/PLAN.md:112-140` and `../rigs/rig-f/day-05/PLAN.md:126-167`. The code is `../rigs/rig-b/day-05/common/src/lib.rs:125-148`, `../rigs/rig-c/day-05/common/src/lib.rs:82-137`, `../rigs/rig-d/day-05/common/src/lib.rs:175-199`, `../rigs/rig-e/day-05/common/src/lib.rs:88-121` and `../rigs/rig-f/day-05/common/src/reach.rs:27-81`. Lines of code, tokens and wall time are from the run records [rig-b](../records/day-05-part-2-i86-rig-b-r1.jsonl), [rig-c](../records/day-05-part-2-i86-rig-c-r1.jsonl), [rig-d](../records/day-05-part-2-i86-rig-d-r1.jsonl), [rig-e](../records/day-05-part-2-i86-rig-e-r1.jsonl) and [rig-f](../records/day-05-part-2-i86-rig-f-r1.jsonl). Binary times and suite sizes are from the Part 2 self-tests (`../rigs/rig-b/day-05/PLAN.md:209-213`, `../rigs/rig-c/day-05/PLAN.md:275-285`, `../rigs/rig-d/day-05/PLAN.md:215-222`, `../rigs/rig-e/day-05/PLAN.md:193-203`, `../rigs/rig-f/day-05/PLAN.md:251-259`). The harnesses differ, so tokens and wall times are not comparable.

```mermaid
flowchart LR
  subgraph stack["rig-b, c, d, e: stack worklist over numbers"]
    a1["pop v"] --> a2["press every button, capped"]
    a2 --> a3{"new?"}
    a3 -- "yes" --> a4["insert, push"]
  end
  subgraph queue["rig-f: queue worklist over strings"]
    b1["pop_front display"] --> b2["press_capped returns Some or None"]
    b2 --> b3{"new?"}
    b3 -- "yes" --> b4["insert, push_back"]
  end
```

**Rig-b** adds `try_press`, which returns `None` when a result does not fit in `u128`, and `press_bounded`, which turns `None` or a result above `10^d - 1` into the unchanged value (`../rigs/rig-b/day-05/common/src/lib.rs:67-82`, `../rigs/rig-b/day-05/common/src/lib.rs:125-131`). Part 1's pruning step stays, and the level loop becomes a stack loop (`../rigs/rig-b/day-05/common/src/lib.rs:135-148`). It made `max_digits` a parameter so that a one-digit screen gives a closure small enough to check by hand, `{0, 1, 2, 4, 9}` (`../rigs/rig-b/day-05/PLAN.md:165-167`). See its [decision record](../rigs/rig-b/day-05/DECISION.md).

**Rig-c** is the one that builds the digit string first. `display_after` returns the text a button would show, `press` reads it back, and `press_capped` compares its length with the cap (`../rigs/rig-c/day-05/common/src/lib.rs:53-87`). That is the literal reading of the cap, and it differs from the numeric rigs only where a replacement leaves leading zeros (`../rigs/rig-c/day-05/PLAN.md:201-205`). It also built the largest suite. Three routes to the same set are tested: the worklist, a sweep fixpoint with the uncapped press and a filter, and a level BFS run until the frontier empties (`../rigs/rig-c/day-05/common/tests/microwave.rs:212`, `../rigs/rig-c/day-05/common/tests/microwave.rs:240`). It prototyped the answer in a scratch program before editing the plan (see its [decision record](../rigs/rig-c/day-05/DECISION.md), Departures).

**Rig-d** keeps Part 1's `apply` and adds one comparison. `apply_capped` runs the ordinary effect and keeps the old value if the result is above the limit (`../rigs/rig-d/day-05/common/src/lib.rs:175-178`). Multiplication and append saturate, so a huge factor still fails the test instead of wrapping (`../rigs/rig-d/day-05/common/src/lib.rs:34`, `../rigs/rig-d/day-05/common/src/lib.rs:38`). The limit is a parameter, which lets one test run the whole closure on a two-digit screen and another on screens of 1, 2, 3 and 4 digits (`../rigs/rig-d/day-05/PLAN.md:163`, `../rigs/rig-d/day-05/PLAN.md:172`). See its [decision record](../rigs/rig-d/day-05/DECISION.md).

**Rig-e** is the shortest build. `apply_bounded` repeats the arms of `apply` with `checked_mul` and fallible parses, and returns the old value when the result is above the cap (`../rigs/rig-e/day-05/common/src/lib.rs:88-104`). Its thinking weighed string-length checks and chose the numeric one (see its [decision record](../rigs/rig-e/day-05/DECISION.md), Alternatives). One hand-computed sum in its plan was wrong, 1222 against 1234, and the test caught it (`../rigs/rig-e/day-05/PLAN.md:196-199`).

**Rig-f** keeps the digit string as the state and searches with a queue. `press_capped` canonicalises the result, strips leading zeros, and returns `None` above `max_digits` (`../rigs/rig-f/day-05/common/src/reach.rs:27-35`). The flood fill returns `BTreeSet<u64>` values (`../rigs/rig-f/day-05/common/src/reach.rs:62-81`). Its expected sums came from a Node reference written before the plan, kept outside the crate (`../rigs/rig-f/day-05/PLAN.md:260-265`). See its [decision record](../rigs/rig-f/day-05/DECISION.md).

### How each rig changed its design

```mermaid
flowchart LR
  subgraph part1["Part 1: level search to depth 3"]
    b1["rig-b: seen set, Vec frontier"]
    c1["rig-c: seen set, Vec frontier"]
    d1["rig-d: set per layer, no pruning"]
    e1["rig-e: set per layer, no pruning"]
    f1["rig-f: visited strings, level frontier"]
  end
  subgraph part2["Part 2: closure under a 4-digit cap"]
    b2["stack, seen set, press_bounded"]
    c2["stack, seen set, display_after and press_capped"]
    d2["stack, seen set, apply_capped"]
    e2["stack, visited set, apply_bounded"]
    f2["queue, visited strings, press_capped"]
  end
  b1 --> b2
  c1 --> c2
  d1 --> d2
  e1 --> e2
  f1 --> f2
```

Rigs d and e did not prune in Part 1, since they re-derived old values layer by layer. In Part 2 they use a visited set, which is a new element for them (`../rigs/rig-d/day-05/common/src/lib.rs:187-199`, `../rigs/rig-e/day-05/common/src/lib.rs:108-121`). Rigs b, c and f already had a seen set, and for them the change is the loop: a level count becomes a worklist. No rig changed its state type from Part 1. Every rig kept its Part 1 functions and tests, and added a second set of functions beside them (`../rigs/rig-d/day-05/PLAN.md:148`, `../rigs/rig-e/day-05/PLAN.md:136`, `../rigs/rig-f/day-05/PLAN.md:159-161`).

### Where the rigs read the puzzle differently

- **What counts as five digits.** Rig-c counts the characters of the string the button produced (`../rigs/rig-c/day-05/common/src/lib.rs:84`). Rig-f counts the characters after stripping leading zeros (`../rigs/rig-f/day-05/common/src/reach.rs:27-35`). Rigs b, d and e compare the number with `10^d - 1` (`../rigs/rig-b/day-05/common/src/lib.rs:127-130`, `../rigs/rig-d/day-05/common/src/lib.rs:177`, `../rigs/rig-e/day-05/common/src/lib.rs:100-103`). The readings differ only if a replacement leaves leading zeros, and the real row has none, so all five agree on [answer].
- **Order of the search.** Four rigs use a stack and rig-f a queue (`../rigs/rig-b/day-05/PLAN.md:215-216`, `../rigs/rig-f/day-05/PLAN.md:154-155`). The closure is the same.
- **Overflow.** Rig-b returns `None`, rig-c reads it as too long, rig-d saturates, rig-e uses `checked_mul`, and rig-f multiplies without a check (`../rigs/rig-b/day-05/common/src/lib.rs:76`, `../rigs/rig-c/day-05/PLAN.md:170-171`, `../rigs/rig-d/day-05/common/src/lib.rs:38`, `../rigs/rig-e/day-05/common/src/lib.rs:94`, `../rigs/rig-f/day-05/common/src/reach.rs:16`).
- **How the answer was checked.** Rig-c and rig-d put a second method in the suite. Rig-f checked with a program outside the crate, and rigs b and e had only the example sum and the hand-checked small screens (`../rigs/rig-c/day-05/common/tests/microwave.rs:212`, `../rigs/rig-d/day-05/common/src/lib.rs:443`, `../rigs/rig-f/day-05/PLAN.md:260-265`, `../rigs/rig-b/day-05/common/src/lib.rs:246`, `../rigs/rig-e/day-05/common/src/lib.rs:246`).
- **The plan before the code.** Rig-c's run record marks the plan as written after a prototype, and rig-f computed its reference values before editing its plan (`../rigs/rig-c/day-05/TRANSCRIPT.md` `T14`, `../rigs/rig-f/day-05/TRANSCRIPT.md` `T42`). The other three wrote the plan first.

### Plan check, Part 2

The plans now cover both parts, so the counts below are for the whole plan.

| Rig | Sections followed (of 5) | Sections departed | Planned tests found | Tests added | Departures reported | Departures unreported | Gaps |
|---|---:|---:|---:|---:|---:|---:|---:|
| rig-b | 4 | 1 | 9 of 9 | 0 | 6 | 0 | 5 |
| rig-c | 5 | 0 | 17 of 18 | 0 | 5 | 5 | 5 |
| rig-d | 5 | 0 | 24 of 24 | 0 | 5 | 3 | 5 |
| rig-e | 5 | 0 | 15 of 15 | 0 | 2 | 3 | 5 |
| rig-f | 5 | 0 | 23 of 23 | 0 | 3 | 2 | 5 |

Rig-b's departed section is Data structures, where the plan has a frontier set and the code uses a `Vec` (`../rigs/rig-b/day-05/PLAN.md:48`, `../rigs/rig-b/day-05/common/src/lib.rs:94`). Rig-c's missing test is Part 2 test 9, whose assertions sit inside test 2 (`../rigs/rig-c/day-05/PLAN.md:236-237`, `../rigs/rig-c/day-05/common/tests/microwave.rs:162-169`). The unreported items are:

- rig-c: a scanner that does not nest although the plan says "balanced", a folded test, a scratch prototype before the plan, a plan that says 16 and 13 rounds where the test asserts at most 20, and an octal figure `23357` for 9999 where the digits are `23417` (`../rigs/rig-c/day-05/common/src/lib.rs:149-150`, `../rigs/rig-c/day-05/common/tests/microwave.rs:259`, `../rigs/rig-c/day-05/common/tests/microwave.rs:153`);
- rig-d: multi-digit replace operands pass the regex and then panic, a parse that falls back to 0, and three empty thinking entries in the transcript (`../rigs/rig-d/day-05/common/src/lib.rs:80`, `../rigs/rig-d/day-05/common/src/lib.rs:102-108`, `../rigs/rig-d/day-05/common/src/lib.rs:54`);
- rig-e: a planned sum assertion that the test lacks, arms of `apply` repeated in `apply_bounded`, and an unchecked multiply in Part 1 (`../rigs/rig-e/day-05/PLAN.md:97`, `../rigs/rig-e/day-05/common/src/lib.rs:90-99`, `../rigs/rig-e/day-05/common/src/lib.rs:49`);
- rig-f: an unchecked multiply and a parse that falls back to 0, and a reference program that is outside the crate and cannot be rerun from it (`../rigs/rig-f/day-05/common/src/reach.rs:16`, `../rigs/rig-f/day-05/common/src/reach.rs:115`, `../rigs/rig-f/day-05/PLAN.md:260-265`).

Rig-b finds nothing unreported. The gaps are mostly the same few across the rigs: what a malformed token does, how a very large multiplier behaves, where `input.txt` is read from, and whether a cross-check is required.

### Limits of the evidence

The chapter draws only on the decision records and the files they cite. The transcripts in the evidence cover Part 2 only, so Part 1 claims such as red-then-green order rest on the self-tests, and each record lists those under `Limits`. Rig-d's token count is 0 in its record and is shown as not recorded. `input.txt` is not in the evidence, so no result that reads it can be rerun. The run records name the models `claude-opus-5-5`, `coder`, `kimi-k3` and `glm-5.4`, and the evidence does not show what sits behind the last three. The catalog version is not in the evidence, so each record marks it unrecorded.
