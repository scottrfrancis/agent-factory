# Day 12: Unfathomable Workshop

## Part 1

### The design problem

A workshop is described by a small library of room types. Each type has two square grids of the same side n: a template of room names, and a floor plan of walls and floor. The map is built from one named top room by replacing every name in its template by that room's own template, a fixed number of times, and then replacing every name that remains by its floor plan. The designer is asked for the fewest steps from any floor cell in the map's first column to any floor cell in its last column. Three rigs took the problem. Every figure below comes from their decision records: [rig-a](../rigs/rig-a/day-12/DECISION.md), [rig-d](../rigs/rig-d/day-12/DECISION.md) and [rig-i](../rigs/rig-i/day-12/DECISION.md). All three printed [answer] and passed the harness check (`../rigs/rig-a/day-12/TRANSCRIPT.md` T35, `../rigs/rig-d/day-12/TRANSCRIPT.md` T270, `../rigs/rig-i/day-12/TRANSCRIPT.md` T73); rig-d's run ended on the wall-clock limit, but the answer was already printed.

The forces:

- **The map cannot be built.** The side grows by a factor n with each substitution, so after eight substitutions the map has side n^(E+2) cells (`../rigs/rig-d/day-12/PLAN.md:10-12`). The real input has n = 19 and 36 room types (`../rigs/rig-a/day-12/TRANSCRIPT.md` T5, T6).
- **The construction repeats.** There are only 36 types, so there are only 36 distinct blocks at each of nine levels, however many copies the map holds (`../rigs/rig-d/day-12/PLAN.md:29-30`).
- **Rooms touch only at doors.** Every floor plan in the input has one opening in the middle of each wall, so neighbouring rooms meet at aligned cells and a block is entered or left only through its boundary (`../rigs/rig-d/day-12/PLAN.md:16-21`, `../rigs/rig-a/day-12/PLAN.md:11-14`).
- **Doors are often cut off from each other.** Many floor plans connect only some pairs of doors, and a few connect none (`../rigs/rig-d/day-12/PLAN.md:135-139`, `../rigs/rig-i/day-12/PLAN.md:42`).
- **A path may leave a block and come back.** A summary of one block can only be finished in the block above it (`../rigs/rig-i/day-12/PLAN.md:43`).
- **The answer is large.** It is about 9.3 x 10^14, so 32 bits is not enough (`../rigs/rig-d/day-12/PLAN.md:160`, `../rigs/rig-a/day-12/TRANSCRIPT.md` T35).
- **The example leaves things out.** It has side 5 and four room types and a different substitution count from the real run, so the code must read n from the input and take the count as a parameter (`../rigs/rig-a/day-12/PLAN.md:86-87`, `../rigs/rig-a/day-12/PLAN.md:76`).

Three designs are realistic.

| Design | What it keeps | Cost | What the evidence shows |
|---|---|---|---|
| Build the map and run BFS | Every cell | Time and space proportional to n^(2(E+2)) cells | Set aside by every plan as far too big (`../rigs/rig-a/day-12/PLAN.md:11`, `../rigs/rig-i/day-12/PLAN.md:10`). Rig-d kept a room-level version only as a test oracle (`../rigs/rig-d/day-12/common/src/lib.rs:544-547`) |
| Summarise each block as a distance matrix over its live boundary doors | A few ports per type per level | One Dijkstra per boundary port per composition, over a graph of n^2 children times their ports | Rig-a and rig-i; at most 4 live ports per type (`../rigs/rig-a/day-12/TRANSCRIPT.md` T32) |
| Summarise each block as a matrix over all 4n boundary slots, pruning nothing | 76 by 76 entries per type per level | 76 Dijkstras over a 27,436-node graph per composition, 4.4 x 10^10 relaxations in the worst case (`../rigs/rig-d/day-12/PLAN.md:124-128`) | Rig-d; about 0.82 s in practice, with a deliberate lower-bound approximation |

What decides between them is whether a block's behaviour is describable with few numbers. Here it is, because the floor plans open once per wall and many doors are dead. The first design costs too much and the second and third differ only in how much of the boundary they keep.

```mermaid
flowchart LR
  I["input.txt: 36 room blocks, template and floor plan each"] --> P["parse and check door property"]
  P --> L0["level 0: BFS in each floor plan gives door-to-door distances"]
  L0 --> C["compose: join the n x n children's summaries with weight-1 seams, Dijkstra from each boundary port"]
  C -->|"repeat E+1 = 9 times"| C
  C --> T["summary of the top room T"]
  T --> A["minimum over west ports to east ports: [answer]"]
```

### The principle: contract a repeated graph to its boundary

A **boundary summary** of a subgraph is a table of the shortest distances between each pair of its boundary vertices, where the distance is measured inside the subgraph. Any path that crosses the subgraph is a sequence of boundary-to-boundary pieces inside it, so replacing the subgraph by its table preserves every shortest path that enters and leaves it. If the graph is built by repeating one block type many times, the table is computed once per type, and a larger block's table comes from the tables of its children by running Dijkstra on a small graph. That is **min-plus composition**: nodes are the children's boundary ports, arcs inside a child carry the child's table entries, arcs across a seam cost the step across, and the parent's table is read off Dijkstra runs from the parent's own boundary ports.

Two costs matter. With k live ports per child and n x n children, a composition has about n^2 k nodes and Dijkstra runs from at most 4nk sources, so it costs about 4nk times the arcs times a log factor. A designer repeats it once per type per level. A port that reaches no other boundary port cannot lie on any path between two boundary cells, so it can be dropped, which is why k stays small.

**Worked example.** Take a map of one row only, so every block has a west door and an east door and the table has a single entry. Two types: P with template `PQP` and Q with template `QQQ`. Leaf costs are 4 for P and 6 for Q, and each seam costs 1.

| Level | P | Q | Rule |
|---:|---:|---:|---|
| 0 | 4 | 6 | BFS inside the leaf |
| 1 | 4+6+4+2 = 16 | 6+6+6+2 = 20 | children left to right, plus two seams |
| 2 | 16+20+16+2 = 54 | 20+20+20+2 = 62 | same rule on level-1 tables |
| 3 | 54+62+54+2 = 172 | 62+62+62+2 = 188 | same rule |

A level-3 block holds 27 leaves in this row, but the table needed only 2 types times 3 levels = 6 compositions. In the real puzzle the compositions are 36 types times 9 levels = 324, whatever the side of the map. With more than one row, a path can go up and down between children, so one entry is not enough and Dijkstra is needed on every composition.

```mermaid
stateDiagram-v2
  [*] --> Leaf
  Leaf: level 0, BFS between the four doors of a floor plan
  Compose: level j+1, join children summaries and run Dijkstra from each boundary port
  Prune: drop ports that reach no other boundary port
  Answer: read minimum west-port to east-port entry of T
  Leaf --> Compose
  Compose --> Prune
  Prune --> Compose: next level, up to E+1 compositions
  Prune --> Answer: last level
  Answer --> [*]
```

The same shape recurs in other chapters. [Day 10](day-10.md), also filed as shortest path, reduces a maze to pairwise distances and then solves a pairing over them; there the distance table is the input of a second problem, and here it is the thing that is composed. [Day 5](day-05.md) is filed under graph search and bounds reachability by a step count; here the step count is replaced by repeated structure. [Day 7](day-07.md) shares the graph-search category, with evaluation over a dependency graph.

### How the puzzle poses it

The puzzle gives a four-type schematic with side 5 and states two answers for it: 40 with no substitutions and [puzzle example removed] with eight. Every rig turned those into tests (`../rigs/rig-a/day-12/common/src/lib.rs:197-204`, `../rigs/rig-d/day-12/common/tests/solve.rs:24-31`, `../rigs/rig-i/day-12/common/src/lib.rs:47-60`). The real input has 36 types of side 19. Because the example's count and the real count differ, each rig put the count in a parameter of `solve` and fixed 8 in the binary (`../rigs/rig-a/day-12/day12/src/main.rs:6`, `../rigs/rig-d/day-12/day12/src/main.rs:15`, `../rigs/rig-i/day-12/day12/src/main.rs:8`).

```mermaid
classDiagram
  class Schematic {
    +n
    +rooms
  }
  class Room {
    +name
    +template n x n of names
    +floor plan n x n of walls
  }
  class Summary {
    +ports side and offset
    +dist matrix, infinity for cut-off
  }
  class Level {
    +one Summary per room type
  }
  Schematic --> Room
  Room --> Summary : summarised at each level
  Level --> Summary
```

### Three variations on one contraction

**Rig-a** keeps a `Reduced { ports, dist }` per type, with a port as a `(side index, offset)` tuple counted in leaf rooms, because each leaf opens only in the middle (`../rigs/rig-a/day-12/common/src/lib.rs:10-13`, `../rigs/rig-a/day-12/PLAN.md:44-47`). Level 0 is a BFS from the four middle cells (`../rigs/rig-a/day-12/common/src/lib.rs:49-76`). `compose` builds adjacency lists from the children's tables, finds the facing port of a neighbour through a hash lookup, and runs Dijkstra from each border port, then prunes (`../rigs/rig-a/day-12/common/src/lib.rs:79-151`). The plan fears that live ports might not stay few; the run found at most 4 at every level (`../rigs/rig-a/day-12/TRANSCRIPT.md` T32). The release run is 0.04 s (`../rigs/rig-a/day-12/PLAN.md:103`).

**Rig-d** keeps a `Summary` of `(4n)^2` entries per type, addressed by `(side, slot)` where the slot names the child along the side that owns the opening, and prunes nothing (`../rigs/rig-d/day-12/common/src/lib.rs:288-305`, `../rigs/rig-d/day-12/PLAN.md:23-30`). It generates the composition graph on the fly with node numbers `(child * 4n) + side * n + slot` and starts Dijkstra from all n openings of a parent slot at once (`../rigs/rig-d/day-12/common/src/lib.rs:337-360`). Because a slot's cost takes the cheapest opening, the result is a lower bound, which the plan states in its own text (`../rigs/rig-d/day-12/PLAN.md:42-49`). It was checked against an exact search and, outside the crate, against a reconstructed walk of the same cost at 8 expansions (`../rigs/rig-d/day-12/TRANSCRIPT.md` T286). The parser rejects any schematic whose walls do not each open once at the middle (`../rigs/rig-d/day-12/common/src/lib.rs:178-189`). It composes types in parallel threads (`../rigs/rig-d/day-12/common/src/lib.rs:456-494`).

**Rig-i** treats every border floor cell as a port, so its design does not assume one middle door, and counts offsets in final-level cells (`../rigs/rig-i/day-12/PLAN.md:18`, `../rigs/rig-i/day-12/PLAN.md:41`, `../rigs/rig-i/day-12/common/src/summary.rs:23-46`). `compose` builds the composite graph, runs Dijkstra from each outer port and prunes (`../rigs/rig-i/day-12/common/src/summary.rs:192-210`). It was built by three agents in turn: a planner who also wrote a Node prototype (`../rigs/rig-i/day-12/TRANSCRIPT.md` T18, T21), a builder and a reviewer who wrote an independent brute-force check (`../rigs/rig-i/day-12/TRANSCRIPT.md` T190).

| | rig-a | rig-d | rig-i |
|---|---|---|---|
| Harness and model | claude-code, claude-opus-5-5 | claude-code, "coder" | codex; opus plans, haiku builds, workhorse reviews |
| Summary per type | live ports only, at most 4 | all 4n = 76 slot states | live ports, in cells |
| Exactness | exact | lower bound, shown exact by a witness walk | exact |
| Pruning | yes | no | yes |
| Lines of code (record) | 237 | 980 | 501 |
| Tokens (record) | 332,950 | not recorded | 3,577,906 |
| Run time of the agent | 199.1 s | 2,700.3 s, wall-clock limit | 2,014.7 s (358 + 725 + 931) |
| Cost (record) | $0.60 | not recorded | $2.11 |
| Release run of the binary | 0.04 s | 0.82 s | 81 ms |
| Tests | 5 | 27 | 14 |
| Result | [answer] | [answer] | [answer] |

The figures come from the run records (`../records/day-12-part-1-i439-rig-a-r1.jsonl`, `../records/day-12-part-1-i439-rig-d-r1.jsonl`, `../records/day-12-part-1-i439-rig-i-r1.jsonl`) and the release times from `../rigs/rig-a/day-12/TRANSCRIPT.md` T37, `../rigs/rig-d/day-12/TRANSCRIPT.md` T270 and `../rigs/rig-i/day-12/TRANSCRIPT.md` T73.

### The plan checks side by side

| | rig-a | rig-d | rig-i |
|---|---|---|---|
| Sections followed (of 5) | 4 | 4 | 5 |
| Sections departed | 1 (Data structures) | 1 (Data structures) | 0 |
| Planned tests found | 5 of 5 | 8 of 8, one with counts 1 to 5 only | 7 of 7 |
| Tests added beyond the plan | 0 | 8 | 3 |
| Departures reported | 3 | 0 (the self-test is empty) | 5 |
| Departures unreported | 3 | 7 | 2 |
| Gaps in the plan | 4 | 5 | 5 |

See [rig-a](../rigs/rig-a/day-12/DECISION.md), [rig-d](../rigs/rig-d/day-12/DECISION.md) and [rig-i](../rigs/rig-i/day-12/DECISION.md) for each item. The most consequential unreported items: rig-a's plan estimate of 1e13 for the largest length is about ninety times too low (`../rigs/rig-a/day-12/PLAN.md:48-49`); rig-d's tests stop at count 5 and at count 2 on the real schematic although the plan promises every count (`../rigs/rig-d/day-12/PLAN.md:174-178`, `../rigs/rig-d/day-12/common/tests/solve.rs:56`); rig-i's binary swallows the error text the plan asked to report (`../rigs/rig-i/day-12/PLAN.md:46`, `../rigs/rig-i/day-12/day12/src/main.rs:13`).

### Limits of the evidence

`input.txt`, `TESTS.md`, `SELFTEST.md` and rig-i's `REVIEW.md` are in no crate, so no real-input test can be rerun and the answer rests on transcript output. The catalog version is unrecorded in all three records. Rig-a's thinking and rig-i's planner thinking are withheld, so why they chose pruning or generic ports is read from the plans only. Rig-d's record carries zero tokens and cost, so no token comparison includes it. Rig-d's witness walk is in no crate.

### How the rigs differ

**Where they read the puzzle differently.** All three saw a repeated structure and the four doors per room. They split at one decision: how much of a block's boundary a summary keeps.

- **Rig-a and rig-i keep live ports and prune.** Their cue is that many doors reach no other door. Rig-a saw this in a scan of every leaf (`../rigs/rig-a/day-12/TRANSCRIPT.md` T13, T14, `../rigs/rig-a/day-12/PLAN.md:26-30`). Rig-i saw it in the port counts of its prototype (`../rigs/rig-i/day-12/TRANSCRIPT.md` T19, `../rigs/rig-i/day-12/PLAN.md:34`). The summaries stay at 4 by 4, and the composition graph stays at about a thousand nodes.
- **Rig-d keeps all slot states.** Its plan describes a block as having n slots per side, each owned by one child, with one matrix shape for every level (`../rigs/rig-d/day-12/PLAN.md:23-30`); the evidence does not show why it did not prune. That costs 76 by 76 matrices and a lower-bound approximation, which it then had to verify by other means: an exact BFS on the example at small counts (`../rigs/rig-d/day-12/TRANSCRIPT.md` T54, T57), an exact room-level search kept in the library (`../rigs/rig-d/day-12/common/src/lib.rs:547-664`), and the witness walk (`../rigs/rig-d/day-12/TRANSCRIPT.md` T286).

**What the split cost and bought.**

- **Time of the binary.** 0.04 s for rig-a, 81 ms for rig-i and 0.82 s for rig-d, about twenty times slower than rig-a. The gap is consistent with the matrix sizes, 4 by 4 against 76 by 76; no rig profiled it.
- **Lines of code.** 237, 501 and 980. Rig-d's extra lines are the exact search, the parser's checks, the threads and 27 tests.
- **Correctness.** Same answer in all three. Rig-d's approach has a stated approximation, and it is the only one that proved the answer with a witness. Rig-a and rig-i are exact by argument and checked on the examples; rig-i's reviewer added a brute force at counts 0, 1 and 2 (`../rigs/rig-i/day-12/TRANSCRIPT.md` T190).
- **Door assumption.** Rig-a assumes one middle door and never checks (`../rigs/rig-a/day-12/common/src/lib.rs:53`); rig-d checks and rejects (`../rigs/rig-d/day-12/common/src/lib.rs:178-189`); rig-i makes the design independent of it (`../rigs/rig-i/day-12/PLAN.md:41`).

**What traces to the harness or the model.**

- Rig-i's three-agent chain is a harness feature: a planner, a builder and a reviewer ran in sequence for 358, 725 and 931 seconds. It is why rig-i used about ten times the tokens of rig-a and why its plan was written before any code (`../records/day-12-part-1-i439-rig-i-r1.jsonl`). The reviewer's independent brute force is also a product of that chain.
- Rig-d's run reached the wall-clock limit with no token or cost record. It spent its time on exploration, exact search and a witness walk, and the harness cut it off during a refactor that would have moved the witness into the library (`../rigs/rig-d/day-12/TRANSCRIPT.md` T288, T294). Whether the exploration came from the model, the harness or the problem cannot be told from the evidence.
- Rig-a finished in 27 turns and 199 s. Its short run is consistent with a model that read the input with one scratch program and wrote a compact design, but its reasoning is withheld, so the evidence does not say why it needed so little checking.

### Plan check, Part 1

| Rig | Sections followed | Sections departed | Planned tests found | Tests added | Unreported departures | Gaps |
|---|---:|---:|---:|---:|---:|---:|
| rig-a | 4 | 1 | 5 | 0 | 3 | 4 |
| rig-d | 4 | 1 | 8 | 6 | 7 | 5 |
| rig-i | 5 | 0 | 7 | 4 | 2 | 5 |

## Part 2

### The design problem

Part 1 asked for one number about a map too large to build. Part 2 poses a problem of another kind, and it is a problem any designer meets sooner or later: the last stage of a specification that names no quantity. The text of the second half tells a story about walking through the finished workshop and delivering supplies, and it defines nothing to count, adds no rule and gives no parameter (`../rigs/rig-a/day-12/PLAN.md:104-106`, `../rigs/rig-d/day-12/PLAN.md:208-213`, `../rigs/rig-i/day-12/PLAN.md:57`). Each rig still had to ship a binary that "prints the answer". Three rigs took the problem. Every figure below comes from their decision records: [rig-a](../rigs/rig-a/day-12/DECISION.md), [rig-d](../rigs/rig-d/day-12/DECISION.md) and [rig-i](../rigs/rig-i/day-12/DECISION.md). All three binaries print nothing and exit with a failing status, and the run records hold no answer for any of them ([rig-a](../records/day-12-part-2-i441-rig-a-r1.jsonl), [rig-d](../records/day-12-part-2-i441-rig-d-r1.jsonl), [rig-i](../records/day-12-part-2-i441-rig-i-r1.jsonl)).

The forces:

- **No quantity is defined.** A program cannot be told what to compute, so any number it prints is chosen by the designer and not read from the problem (`../rigs/rig-a/day-12/PLAN.md:104-106`, `../rigs/rig-i/day-12/PLAN.md:57`).
- **One number is in reach, and it is known to be wrong.** The Part 1 answer is the only figure the machinery produces without a new parameter, and the prompt for this part listed it as rejected. Every rig saw this: rig-a ran its binary and watched the rejected value print (`../rigs/rig-a/day-12/TRANSCRIPT.md` T9, T14); rig-d noticed it in the prompt and in its first read of the code (`../rigs/rig-d/day-12/TRANSCRIPT.md` T9, T58); rig-i checked that the value really is the Part 1 answer, with an independent search at 0 and 1 substitutions (`../rigs/rig-i/day-12/TRANSCRIPT.md` T32, T35).
- **Every other reading needs a parameter the text does not give.** The candidate parameters are the number of substitutions and the pair of sides to walk between. The cost of the walk grows by a factor of about 30 per extra substitution, so the choice of the count decides the value: [answer] at 8 and 28401607428199750 at 9 (`../rigs/rig-d/day-12/TRANSCRIPT.md` T60, T61, `../rigs/rig-d/day-12/PLAN.md:239-244`).
- **Most readings are degenerate.** In both schematics only the west-to-east pair can be crossed at any depth; walking back costs exactly the same; counts of cells reach about 5e23 at 8 substitutions, past 64 bits; and the shortest route at 0 to 2 substitutions is unique, so a count of routes is 1 (`../rigs/rig-d/day-12/TRANSCRIPT.md` T73, T87, T88, T105, T106, T107, `../rigs/rig-d/day-12/common/tests/part2.rs:73-92`).
- **The recipe forbids placeholders and another part's answer.** A fixed message or the Part 1 number would break the rule that the binary prints the answer and nothing else (`../rigs/rig-a/day-12/PLAN.md:106-108`, `../rigs/rig-i/day-12/TRANSCRIPT.md` T71, `../rigs/rig-i/day-12/PLAN.md:76`).
- **A missing answer must still be testable.** The failing path needs a test, and any line that is ever printed must be bare digits (`../rigs/rig-a/day-12/day12/tests/binary.rs:3-11`, `../rigs/rig-d/day-12/PLAN.md:248-250`, `../rigs/rig-i/day-12/day12/tests/binary.rs:12-26`).

Four designs are realistic.

| Design | What it keeps | Cost | What the evidence shows |
|---|---|---|---|
| Print the Part 1 result again | The existing solver | One Part 1 run, the same as before | Set aside by all three: it was the rejected value (`../rigs/rig-a/day-12/PLAN.md:106-108`, `../rigs/rig-d/day-12/day12/tests/binary.rs:66-74`, `../rigs/rig-i/day-12/PLAN.md:57`) |
| Print a fixed line with no digits | A constant | O(1) | Built and tested by rig-i's planner, then dropped by its builder as a placeholder (`../rigs/rig-i/day-12/TRANSCRIPT.md` T53 to T57, T71) |
| Pick one reading, price it and print it | A reading and a solver | One contraction per run | Weighed by rig-d with six candidates, none printed because each invents a parameter (`../rigs/rig-d/day-12/PLAN.md:239-244`) |
| Decline: return no value and exit non-zero | Nothing, or a list of readings | O(1) after the input is read | Chosen by all three, in three different amounts of preparation |

What decides between them is whether the question fixes a value. If it does not, the only design that cannot be wrong is the one that makes no claim; the others differ in what they leave behind as evidence. The choice among the declining designs is then how much to prove before declining: nothing (rig-a), a checked Part 1 and a minimal binary (rig-i), or a priced list of every reading the story could mean (rig-d).

```mermaid
flowchart LR
  T["part 2 text: story, no quantity"] --> Q{"does it fix a value?"}
  Q -- "yes" --> S["price that reading and print it"]
  Q -- "no" --> R{"what to leave as evidence?"}
  R -- "nothing" --> A["rig-a: solve_part2 returns None"]
  R -- "a checked Part 1 and a failing binary" --> I["rig-i: ExitCode FAILURE, library unchanged"]
  R -- "a priced list of readings" --> D["rig-d: part2 module, asked is empty"]
  A --> X["stdout empty, status 1"]
  I --> X
  D --> X
```

### The principle: answer only what the question determines

An answer function that must never print a guess is a **partial function**: it returns a value where the question fixes one and no value where it does not. In a typed language that is an `Option`, and the program's last step turns `None` into an empty stdout and a failing status. The discipline has two parts.

1. **Name the readings.** A reading is a complete choice of every parameter the computation needs. If the question names the readings, they are a list `asked`.
2. **Print only when exactly one reading is asked.** With none, nothing is determined. With two or more, the question is ambiguous unless they price the same. Only a single asked reading is priced and printed.

Naming the readings turns an argument about what the text means into a computation. Each candidate can be priced by the same machinery, symmetric ones can be shown equal, walled-off ones can be shown to have no value, and a candidate that grows with a parameter nobody gave can be shown to depend on it. Rig-d calls the result a parametric boundary contraction: the Part 1 contraction is kept, and its read-out is made a function of three parameters, the top room type, the starting side and the ending side (`../rigs/rig-d/day-12/PLAN.md:215-224`).

**Worked example.** Use the one-row map of the Part 1 chapter: every block has a west door and an east door only, leaves cost 4 for type P and 6 for type Q, each seam costs 1, and P is the top type with template `PQP`. Pricing a reading means running the Part 1 composition up to the level it names.

| Reading (level, from, to) | Price | Why |
|---|---:|---|
| (1, west, east) | 16 | 4 + 6 + 4 plus two seams |
| (2, west, east) | 54 | 16 + 20 + 16 plus two seams |
| (1, east, west) | 16 | the walk back is the same walk |
| (1, north, south) | none | the row has no north or south door |

Now apply the rule to different lists. `asked = []` gives no value, and costs nothing beyond reading the input. `asked = [(1, west, east)]` gives 16. `asked = [(1, west, east), (2, west, east)]` gives no value, because two readings are asked and they price 16 and 54. The symmetric and walled-off rows show why listing every candidate does not create new answers: the third equals the first and the fourth has no price.

The cost of the rule is the cost of the pricing. An empty list costs O(1) after the input is read. Each reading costs one run of the contraction, which on the real input is 9 compositions at 4n = 76 states, a worst case of about 4.4 x 10^10 relaxations for all 36 types (`../rigs/rig-d/day-12/PLAN.md:129-135`). A designer who enumerates the 6 pairs of sides pays 6 such runs per case, and rig-d's part-two test file, which runs the pipeline once per side pair in four cases among its other checks, takes about 4 seconds (`../rigs/rig-d/day-12/PLAN.md:261-263`, `../rigs/rig-d/day-12/common/tests/part2.rs:73-92`, `../rigs/rig-d/day-12/TRANSCRIPT.md` T136, T145).

```mermaid
stateDiagram-v2
  [*] --> Count
  Count: count the readings in asked
  Count --> Silent: none
  Count --> Price: exactly one
  Count --> Silent: two or more
  Price: price that reading with the contraction
  Price --> Print: a value
  Price --> Silent: no route
  Print: print one bare line of digits
  Silent: print nothing and exit non-zero
  Print --> [*]
  Silent --> [*]
```

This is a different shape from [Day 10](day-10.md), the other shortest-path chapter, where the distance table was the input of a second problem, and from Part 1 above, where the table was composed. Here the table is only a way to price readings, and the main design effect is in the rule that decides whether to price anything.

### How the puzzle poses it

The second half poses the principle by omission. It restates the setting, lists the stations short of supplies and the receiving department, and ends on a delivery to make, but it gives no example, no expected figure and no instruction to compute (`../rigs/rig-d/day-12/PLAN.md:208-213`, `../rigs/rig-d/day-12/common/src/part2.rs:1-11`). The input is the same schematic as in Part 1: 36 room types of side 19 (`../rigs/rig-d/day-12/TRANSCRIPT.md` T51, T52).

- The prompt gave one rejected answer, equal to the Part 1 result. [Day 11](day-11.md) met the same cue in its Part 2, where every rig read it as a warning that the binary must not repeat the forward value; here the same cue leads to a stop.
- Rig-d first suspected the text was truncated, then looked for hidden characters in the plans and for extra structure in the input, and found a regular file of 1546 lines (`../rigs/rig-d/day-12/TRANSCRIPT.md` T19, T21, T101, T102, T103).
- Rig-i's planner treated it as the usual last-day finale and checked the input for unusual rooms (`../rigs/rig-i/day-12/TRANSCRIPT.md` T7, T12, T13, T15).
- Rig-a read the text with every line marked, saw no instruction to compute, and wrote one sentence in its plan saying so (`../rigs/rig-a/day-12/TRANSCRIPT.md` T5, T6, T14, `../rigs/rig-a/day-12/PLAN.md:104-106`).

```mermaid
classDiagram
  class Schematic {
    +size n
    +types 36 room types
    +entry T
  }
  class Summary {
    +4n boundary states
    +distance matrix
  }
  class Walk {
    +expansions
    +from side
    +to side
  }
  class Part2 {
    +crossable()
    +steps()
    +asked() empty
    +answer() None
  }
  Schematic --> Summary : contracted per level
  Part2 --> Walk : names a reading
  Walk --> Summary : priced by crossing
```

The diagram is rig-d's. Rig-a and rig-i add no type: rig-a has one function and rig-i has none.

### Three variations on one decision to decline

**Rig-a** adds `solve_part2(input) -> Option<u64>`, which always returns `None`, and points the binary at it (`../rigs/rig-a/day-12/common/src/lib.rs:192-195`, `../rigs/rig-a/day-12/day12/src/main.rs:6-8`). `solve` and its tests stay (`../rigs/rig-a/day-12/PLAN.md:110-112`). The binary test is rewritten to check empty stdout and a failing status (`../rigs/rig-a/day-12/day12/tests/binary.rs:3-11`). The Part 2 path has no cost beyond reading a file. Its record shows 21 turns and 11 tool calls; the order was plan, red tests that failed to compile, code, self-test (`../rigs/rig-a/day-12/TRANSCRIPT.md` T17, T18, T23, T25, T27, T28, T29).

**Rig-d** keeps the contraction and generalises its read-out to `crossings` and `crossing` over a top type and two sides (`../rigs/rig-d/day-12/common/src/lib.rs:540-577`). A `part2` module holds `Walk`, `crossable`, `steps`, `asked` and `answer`; `asked` is empty and `answer` returns nothing unless exactly one walk is asked (`../rigs/rig-d/day-12/common/src/part2.rs:23-104`). The reasons are in the plan: the walk back has the same price, the other side pairs are walled off at every depth, counts grow with the square of the side, and the substitution count is unnamed (`../rigs/rig-d/day-12/PLAN.md:231-244`). A new test file checks each claim (`../rigs/rig-d/day-12/common/tests/part2.rs:19-173`), and the binary tests are rewritten to check silence on the example, the real input, a blocked schematic, a schematic with no entry room and a missing file (`../rigs/rig-d/day-12/day12/tests/binary.rs:50-117`). The binary parses the input, asks `answer` and exits (`../rigs/rig-d/day-12/day12/src/main.rs:13-30`), taking 2 ms because it never builds a contraction (`../rigs/rig-d/day-12/TRANSCRIPT.md` T142, T143, T148). The priced readings are in a `PART2-READINGS.md` that is in no crate (`../rigs/rig-d/day-12/PLAN.md:281-284`).

**Rig-i** leaves the library as it is (`../rigs/rig-i/day-12/PLAN.md:64`). The planner first built an argument interface, with a fixed line for Part 2, and tested it (`../rigs/rig-i/day-12/TRANSCRIPT.md` T53 to T57). The builder started from the Part 1 crate, saw that the fixed line would be a placeholder under the repository's rules, and replaced the binary by `ExitCode::FAILURE` (`../rigs/rig-i/day-12/TRANSCRIPT.md` T71, T73, `../rigs/rig-i/day-12/day12/src/main.rs:3-5`). Two binary tests check empty stdout and failure on the example and the real input (`../rigs/rig-i/day-12/day12/tests/binary.rs:12-26`). The reviewer found that two Part 1 real-input checks listed in `TESTS.md` had no test, and the builder added them for 0 and 1 substitutions (`../rigs/rig-i/day-12/TRANSCRIPT.md` T106, T114, T131, `../rigs/rig-i/day-12/common/src/lib.rs:62-70`).

| | rig-a | rig-d | rig-i |
|---|---|---|---|
| Principle, Part 2, in the rig's words | no computation (closing narrative, no question posed) | parametric boundary contraction | none (completion star, no computation) |
| Category, Part 2 | other | shortest path | other |
| Library change | `solve_part2` returns `None` | generalised read-out, `part2` module, `asked` empty | none |
| Binary on the real input | reads the file, calls `solve_part2`, exits 1 | parses, calls `answer`, exits 1 | exits 1 without reading |
| Stdout and stderr | empty | empty, both | empty |
| Readings priced | none | six families, none printed | none |
| Part 1 solver checked on the real input | binary run once, printed the rejected value (`../rigs/rig-a/day-12/TRANSCRIPT.md` T9) | tests at 0 to 2 against the exact search | brute force at 0 and 1, tests at 0, 1 and 8 |
| Lines of code | 245 | 1,313 | 499 |
| Tokens, total counter | 147,552 | not recorded (counter 0) | 2,077,317 |
| Tokens, output | 4,649 | 112,274 | 82,728 |
| Wall time | 56.5 s | 1,779.7 s | 855.8 s (212.4 plan, 93.0 build, 509.0 review, 41.0 build) |
| Cost recorded | $0.21 | $0 (not recorded) | $3.54 |
| Tool calls | 11 | 75 | 61 |
| Tests in the suite | 6 | 38 | 16 |
| Time of the binary | 0.49 s for the shell step that ran tests and the binary | 2 ms | about 13 ms, the build's figure, not traced to a run |
| Result | nothing printed, status 1 | nothing printed, status 1 | nothing printed, status 1 |
| Model, harness | claude-opus-5-5, claude-code | "coder", claude-code | planner opus, builder haiku, reviewer "workhorse"; codex |

The figures come from the run records [rig-a](../records/day-12-part-2-i441-rig-a-r1.jsonl), [rig-d](../records/day-12-part-2-i441-rig-d-r1.jsonl) and [rig-i](../records/day-12-part-2-i441-rig-i-r1.jsonl). Each harness counts tokens its own way, so totals do not compare across harnesses. Rig-a's record holds 129,748 cached tokens and rig-d's holds 7,320,100. Rig-i's total adds four nodes, the planner with 762,973 input and 20,144 output tokens, the builder with 445,438 and 17,668, the reviewer with 512,923 and 38,267, and the builder again with 273,255 and 6,649. The binary times come from `../rigs/rig-a/day-12/TRANSCRIPT.md` T28, `../rigs/rig-d/day-12/TRANSCRIPT.md` T148 and `../rigs/rig-i/day-12/PLAN.md:69`. The results are the empty output the binaries produce (`../rigs/rig-a/day-12/TRANSCRIPT.md` T28, `../rigs/rig-d/day-12/TRANSCRIPT.md` T214, `../rigs/rig-i/day-12/TRANSCRIPT.md` T133).

### How the second part extended the principle

Part 1 contracted a repeated block to a boundary summary and read one entry, west to east, from the top summary (`../rigs/rig-d/day-12/common/src/lib.rs:582-585`). Part 2 adds no new data structure to that. What changes is the status of the read-out. In rig-d it becomes a parameter, so a question can be held open as a list, and Part 1 is one point of that family; the tie back is a test that the generalised call agrees with Part 1 and with the exact search (`../rigs/rig-d/day-12/common/tests/part2.rs:35-69`). In rig-a and rig-i the read-out is dropped, and the Part 1 solver stays as a regression, with its tests intact (`../rigs/rig-a/day-12/common/src/lib.rs:202-209`, `../rigs/rig-i/day-12/common/src/lib.rs:47-75`). The principle that the second half adds is therefore not a computation but a rule on when a computation may be reported.

### How each rig changed its design

- **Rig-a** appended a Part 2 section, one function and a changed binary test to the Part 1 crate, and states that the build did not depart from that plan (`../rigs/rig-a/day-12/PLAN.md:102-114`, `../rigs/rig-a/day-12/PLAN.md:131-132`).
- **Rig-d** restructured the read-out, added a module and a test file, rewrote the binary tests, and wrote the plan section after the code it describes (`../rigs/rig-d/day-12/TRANSCRIPT.md` T92, T95, T114, T150, T165). Its self-test lists five departures and the plan check finds eight more (`../rigs/rig-d/day-12/PLAN.md:271-290`).
- **Rig-i** changed its binary twice, once in the planner and once in the builder, and left the plan's Part 2 text describing the first (`../rigs/rig-i/day-12/PLAN.md:59-64`, `../rigs/rig-i/day-12/PLAN.md:76`).

### The plan checks side by side

Each decision record opens by holding the code, the tests and the transcript against the rig's own `PLAN.md`, which now includes its Part 2 section and self-test. The rule is the one used in [Day 11](day-11.md): a section counts as departed when the code differs from what the section states, even if the behaviour is the same.

| | rig-a | rig-d | rig-i |
|---|---|---|---|
| Sections followed (of 5) | 4 | 4 | 4 |
| Sections departed | 1 (Data structures) | 1 (Data structures) | 1 (Input) |
| Planned tests found | 6 of 6 | 13 of 14, three of them partial | 8 of 10 |
| Tests added beyond the plan | 0 | 11 | 5 |
| Departures reported | 3, and a statement that Part 2 had none | 5 | 8, one no longer true |
| Departures unreported | 4 | 8 | 4 |
| Gaps in the plan | 5 | 6 | 6 |

Rig-a's one departed section is its data structures: a tuple for the port, no enum, and one level at a time instead of a table by level (`../rigs/rig-a/day-12/PLAN.md:46-53`, `../rigs/rig-a/day-12/common/src/lib.rs:11`, `../rigs/rig-a/day-12/common/src/lib.rs:158-173`). Its self-test keeps a Part 1 figure of 0.04 s that times a binary that no longer solves anything (`../rigs/rig-a/day-12/PLAN.md:118-119`). Rig-d's departed section is also data structures, and its eight unreported items are mostly Part 1 residue: an `Option` base case, a `jumps` list, an early exit, per-call allocation, and tests that stop at 5 and 2 where the plan promises more (`../rigs/rig-d/day-12/common/src/lib.rs:60`, `../rigs/rig-d/day-12/common/src/lib.rs:[puzzle example removed]-301`, `../rigs/rig-d/day-12/common/tests/solve.rs:55-58`). Its largest unreported item is process: the Part 2 plan was written after the code (`../rigs/rig-d/day-12/TRANSCRIPT.md` T92, T150). Rig-i's departed section is its parser, which finds a block's end at the next header and requires square mundane grids where the plan said otherwise (`../rigs/rig-i/day-12/PLAN.md:16`, `../rigs/rig-i/day-12/common/src/parse.rs:47-55`). Its two planned binary tests were not built, by decision, and its self-test line that the binary hard-codes 8 expansions is no longer true (`../rigs/rig-i/day-12/PLAN.md:64`, `../rigs/rig-i/day-12/PLAN.md:74`, `../rigs/rig-i/day-12/day12/src/main.rs:3-5`).

The gaps repeat. Each plan leaves open where the input is found, by the binary in rig-a and by the tests in rig-d and rig-i (`../rigs/rig-a/day-12/day12/src/main.rs:2-3`, `../rigs/rig-d/day-12/common/src/fixtures.rs:78-81`, `../rigs/rig-i/day-12/common/src/lib.rs:45`). Rig-d and rig-i also leave open how the binary should behave when no answer exists, beyond the recipe's rule (`../rigs/rig-d/day-12/PLAN.md:245-250`, `../rigs/rig-i/day-12/PLAN.md:61-63`). None of these touched the printed result, which is nothing in all three.

### Cross-references

- Part 1 of this chapter, above, is the machinery that rig-d keeps as an oracle and rig-a and rig-i keep as a regression. The summary and its composition are taught there.
- [Day 10](day-10.md) shares the shortest-path category and also reduces a maze to distance tables before the answer step; it is the chapter to read for how a table feeds a second problem.
- [Day 11](day-11.md) met the same cue, a rejected answer equal to the Part 1 result, and one of its rigs, rig-e, filed Part 2 under other, as rig-a and rig-i do here. There the cue pushed the rigs to invert the program; here it pushed them to stop.
- [Day 8](day-08.md) and [Day 2](day-02.md) also list other among their categories, the label rig-a and rig-i chose for a part with no computation.

### Limits of the evidence

The chapter draws only on the decision records and the files they cite. Each rig ran once, so a difference between two rigs is one observation, not a rate. `input.txt`, `TESTS.md`, `SELFTEST.md`, rig-i's `REVIEW.md` and rig-d's `PART2-READINGS.md` are in no crate, so the real-input results, the values of the priced readings and the line count of the input rest on transcript output. The Part 1 transcripts are not in the evidence for this part: each rig's transcript holds the Part 2 run only, so Part 1 figures not restated in a Part 2 plan or transcript are not re-checked here. Rig-a's reasoning is withheld by its harness except one step, and the planner of rig-i left only short text steps, so why rig-a did not weigh a fixed line, and why rig-i's planner chose one first, are read from the plans and the visible steps. Rig-d's record carries a zero token counter and cost. Nothing in the evidence shows whether a value exists that the harness would accept for this part: the record's verdict field reports no answer inside the bounds, for all three. The catalog version is unrecorded in all three records.

### How the rigs differ

**Where they read the puzzle differently.** They did not. All three read the second half as a story with no question, and all three printed nothing (`../rigs/rig-a/day-12/TRANSCRIPT.md` T14, `../rigs/rig-d/day-12/TRANSCRIPT.md` T24, T103, `../rigs/rig-i/day-12/TRANSCRIPT.md` T7). The designs split at one decision: how much to do before declining.

```mermaid
flowchart TD
  Q["Part 2: no quantity defined"] --> A{"how much work before declining?"}
  A -- "none" --> B["rig-a: one function returning None"]
  A -- "check Part 1, then decline" --> C["rig-i: brute force at 0 and 1, silent binary"]
  A -- "price every candidate reading" --> D["rig-d: generalised read-out and part2 module"]
  C --> E{"what does the binary say?"}
  E -- "planner: fixed line, exit 0" --> F["dropped as a placeholder"]
  E -- "builder: nothing, exit 1" --> G["kept"]
  D --> H["asked is empty, 38 tests"]
```

- **Rig-a declines at once.** Its cue was the rejected value that its own binary printed, and its Part 2 plan is one paragraph (`../rigs/rig-a/day-12/TRANSCRIPT.md` T9, T14, `../rigs/rig-a/day-12/PLAN.md:102-114`). It cost 56.5 s, 147,552 tokens and 245 lines, and was done in 21 turns. It reran its Part 1 binary once and ignores the input (`../rigs/rig-a/day-12/TRANSCRIPT.md` T9, `../rigs/rig-a/day-12/common/src/lib.rs:193`).
- **Rig-i checks that the rejected value is right, then declines.** The planner's cue was the same rejection; it wrote a brute-force search to test whether Part 1 was wrong, found it was not, and said so in its plan (`../rigs/rig-i/day-12/TRANSCRIPT.md` T15, T32, T35, `../rigs/rig-i/day-12/PLAN.md:57`). That cost 855.8 s and about 2.1 million tokens across four nodes, for 499 lines. It bought a reviewer who found a real gap, two missing real-input tests (`../rigs/rig-i/day-12/TRANSCRIPT.md` T106, T114).
- **Rig-d prices every reading it can think of.** Its cue was the same, followed by a long search for a hidden question: the sandbox, the input, the sizes of the counts (`../rigs/rig-d/day-12/TRANSCRIPT.md` T38 to T49, T65, T72, T73). That cost 1,779.7 s, 112,274 output tokens, 1,313 lines and 38 tests. It bought a written account of why no reading is printable, with a test for each reason, and a one-line extension if the text is ever completed (`../rigs/rig-d/day-12/PLAN.md:231-254`). It did not buy a different output.

**Where the plan and the build part.** Rig-i's builder departed from its planner at the binary. The planner's fixed line was tested and working (`../rigs/rig-i/day-12/TRANSCRIPT.md` T57), and the builder rejected it on the repository's rule against placeholders, a rule the planner's plan did not mention (`../rigs/rig-i/day-12/TRANSCRIPT.md` T71). The plan's Part 2 text still describes the rejected design (`../rigs/rig-i/day-12/PLAN.md:59-64`). Rig-d's split is between order and content: its plan is the fullest, but it was written after the code (`../rigs/rig-d/day-12/TRANSCRIPT.md` T114, T150).

**Correctness.** The printed results are equal and the evidence shows no accepted answer to compare. What differs is the evidence behind the decision to print nothing. Rig-d's is the broadest, with six reading families priced or bounded in the transcript (`../rigs/rig-d/day-12/TRANSCRIPT.md` T60, T73, T88, T99, T100, T106). Rig-i's is a checked Part 1. Rig-a's is the rejected value and the recipe's rule.

**What traces to the harness or the model.** Rigs a and d ran on the same harness with the same prompt, so the factor-of-30 difference in wall time, 56.5 s against 1,779.7 s, points at the model, with the caveat that each ran once. The conflict that rig-i's builder resolved arises from the chain, in which a planner and a builder read the same workspace rules at different times, and its four nodes, its review and its token total come from the harness graph (`../rigs/rig-i/day-12/TRANSCRIPT.md` T65, T71). Rig-d's record has a zero token counter and cost, and the evidence does not say why. Which of the three sizes of effort is right for a part with no question cannot be told from the evidence.

### Plan check, Part 2

| Rig | Sections followed | Sections departed | Planned tests found | Tests added | Unreported departures | Gaps |
|---|---:|---:|---:|---:|---:|---:|
| rig-a | 4 | 1 | 6 | 0 | 4 | 5 |
| rig-d | 4 | 1 | 13 | 9 | 8 | 6 |
| rig-i | 4 | 1 | 8 | 6 | 4 | 6 |
