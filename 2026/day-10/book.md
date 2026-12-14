# Day 10: Icy Expanse

## Part 1

### The design problem

The input is a list of mazes separated by blank lines. A maze is a rectangular grid of walls, open floor, robot start tiles and shelter tiles. A move takes one robot one tile up, down, left or right, through open floor only, and counts as one instruction. Two robots may not stand on the same tile. The task is to find, for each maze, the fewest instructions that leave every robot on its own shelter, and then to multiply the per-maze minima. Four rigs took the problem, and the figures below come from their decision records: [rig-a](../rigs/rig-a/day-10/DECISION.md), [rig-b](../rigs/rig-b/day-10/DECISION.md), [rig-e](../rigs/rig-e/day-10/DECISION.md) and [rig-f](../rigs/rig-f/day-10/DECISION.md). All four print [answer] on the real input ([rig-a](../records/day-10-part-1-i392-rig-a-r1.jsonl), [rig-b](../records/day-10-part-1-i392-rig-b-r1.jsonl), [rig-e](../records/day-10-part-1-i392-rig-e-r1.jsonl), [rig-f](../records/day-10-part-1-i392-rig-f-r1.jsonl)).

A designer faces these forces.

- **Size.** The real input has 5 mazes, the largest 49 rows by 97 columns, about 4.8 thousand cells, and 26 robots in all, at most 12 in one maze (`../rigs/rig-f/day-10/PLAN.md:38`, `../rigs/rig-e/day-10/TRANSCRIPT.md` T22). A search over the joint positions of 12 robots on thousands of cells is out of reach, so the number of robots rules out the obvious model.
- **Interchangeable robots.** Only the total count of moves matters, so which robot takes which shelter is free. That makes the choice of pairing the heart of the problem (`../rigs/rig-a/day-10/PLAN.md:13-15`).
- **The no-sharing rule.** If it adds moves, a distance sum is only a lower bound. If every robot walks in a region of its own, it adds none. Whether it adds any is a fact about the input, not about the rules (`../rigs/rig-b/day-10/PLAN.md:10`, `../rigs/rig-e/day-10/PLAN.md:24-29`).
- **The structure of the input.** In the real input every walled-off compartment holds exactly one robot and one shelter, and the ones checked are trees (`../rigs/rig-b/day-10/TRANSCRIPT.md` T12, `../rigs/rig-f/day-10/TRANSCRIPT.md` T45). The examples do not show that.
- **Width of the product.** The product is about 4.7 x 10^10, past 32 bits (`../rigs/rig-b/day-10/PLAN.md:38`).
- **Cases the examples leave out.** More shelters than robots, unreachable shelters, ragged rows, CRLF and blank-line runs, and a robot that cannot reach any shelter (`../rigs/rig-a/day-10/PLAN.md:40-46`, `../rigs/rig-b/day-10/PLAN.md:47-56`).

Four designs are realistic. Let R be the number of robots, S the number of shelters and C the number of open cells.

| Design | What it does | Cost | Weak point |
|---|---|---|---|
| Joint search | Search over the positions of all robots together, with the no-sharing rule built in | Exponential in R | Cannot run at R = 12 on thousands of cells |
| Greedy nearest shelter | Send each robot to its nearest shelter | R searches | Wrong when two robots share a nearest shelter |
| Distances, then matching | One BFS per robot, then a minimum-cost one-to-one matching | R x C for the searches, then S x 2^S for a subset DP or R^2 S for the Hungarian algorithm | Needs the argument that the matching sum can be attained without sharing |
| Components, then distances | Label the compartments, check that each holds one robot and one shelter, and add the BFS distance of each pair | O(C) | Rejects any input that breaks the one-and-one shape |

What decides between them is the input. If the compartments are disjoint, the last design is the cheapest and the matching is forced. If the input might put several robots in one space, only the matching is safe, and its cost at R = 12 is microseconds either way.

```mermaid
flowchart LR
  I["input: text, mazes split on blank lines"] --> P["parse: grid, robot cells, shelter cells"]
  P --> B["BFS from each robot: distance to every shelter"]
  B --> M["match robots to shelters at least total distance"]
  M --> S["maze minimum"]
  S --> X["product over mazes"]
  X --> O["print [answer]"]
```

### The principle: shortest paths, then a cheapest pairing

When several agents must each end on a distinct target and only the total effort matters, the problem splits into two parts that can be solved separately. The first is a table of **distances**: how far is each agent from each target. The second is an **assignment**: choose a one-to-one pairing of agents and targets that minimises the sum of the table's entries. The sum is a **lower bound** on the true cost, because each agent must at least walk its own distance. It is the true cost whenever the agents can walk their paths without getting in each other's way.

**Distances by breadth-first search.** On a grid where every move costs 1, a BFS from a start cell visits cells in order of distance. It keeps a queue, marks the start at distance 0, and for each cell taken from the queue gives every unvisited open neighbour the distance plus 1 and queues it. Each cell enters the queue once, so a search costs O(C), and R searches cost O(R x C). A Manhattan distance is wrong as soon as a wall is in the way.

Worked example. Take the grid below, with the robot at row 1, column 1 and the shelter at row 1, column 4.

```text
######
#@.#S#
#..#.#
#....#
######
```

The search reaches the cells in this order of distance.

| Distance | Cells reached (row, column) |
|---:|---|
| 0 | (1,1) |
| 1 | (1,2), (2,1) |
| 2 | (2,2), (3,1) |
| 3 | (3,2) |
| 4 | (3,3) |
| 5 | (3,4) |
| 6 | (2,4) |
| 7 | (1,4), the shelter |

The answer is 7, where the Manhattan distance is 3. The search touched 10 cells once each.

**Assignment.** Let `cost[i][j]` be the distance from robot i to shelter j. Two classic methods find the cheapest one-to-one pairing.

- **Subset DP.** Let `dp[mask]` be the cheapest way to give the first popcount(mask) robots the shelters in `mask`. Process the robots in order. From each reachable mask, try each shelter not in it. The table has 2^S entries and each takes S steps, so the cost is S x 2^S. It is simple and fine up to S around 20.
- **The Hungarian algorithm.** It keeps a potential for each row and column and grows a matching along alternating paths. It runs in O(R^2 S) and does not depend on a small S.

Worked example. Two robots and two shelters, with distances: robot 1 is 1 from shelter A and 2 from shelter B, and robot 2 is 1 from A and 5 from B. Greedy sends both to A. The pairing is one of two.

| Pairing | Cost |
|---|---:|
| robot 1 to A, robot 2 to B | 1 + 5 = 6 |
| robot 1 to B, robot 2 to A | 2 + 1 = 3 |

The DP over masks arrives at 3: from mask `00` robot 1 takes A (cost 1, mask `01`) or B (cost 2, mask `10`), and robot 2 then takes the other shelter, so `dp[11]` is the lesser of 1 + 5 and 2 + 1. The table fills in four transitions.

```mermaid
stateDiagram-v2
  [*] --> NoneTaken
  NoneTaken --> AOnly: robot 1 takes A, cost 1
  NoneTaken --> BOnly: robot 1 takes B, cost 2
  AOnly --> Both: robot 2 takes B, total 6
  BOnly --> Both: robot 2 takes A, total 3
  Both --> [*]: keep the least, 3
```

**When the lower bound is attained.** If every agent has a region of its own, the paths never meet and the bound is exact. If agents share a region, a blocked agent can hand over the rest of its path to the one in its way, which keeps the total. Neither argument is a test; the rigs below rest on one or both.

### How the puzzle poses it

Each maze is the problem above. The robots are the agents, the shelters the targets, and the BFS distance through open floor is the cost. The product over mazes is the answer, and each factor is independent of the others. On the real input the per-maze minima are 56, 100, 96, 116 and 756, and their product is [answer] (`../rigs/rig-f/day-10/TRANSCRIPT.md` T45, `../rigs/rig-e/day-10/TRANSCRIPT.md` T87, T88). The worked example's three mazes give 28, 36 and 48, and a product of [puzzle example removed], which all four rigs test (`../rigs/rig-b/day-10/common/tests/regions.rs:74-91`, `../rigs/rig-f/day-10/common/tests/solution.rs:41-58`). What the puzzle does not say is that, on the real input, each compartment holds one robot and one shelter, so the matching is forced. Two rigs found that out and two did not look.

### Four variations on one reduction

```mermaid
flowchart TD
  T["maze text"] --> G["Region: grid, robots, shelters"]
  G --> A["rig-a: BFS per robot, cost matrix, bitmask DP"]
  G --> E["rig-e and rig-f: BFS per robot, cost matrix, Hungarian"]
  G --> L["rig-b: label compartments, check one and one"]
  L --> D["BFS from the robot to its shelter, sum per maze"]
  A --> P["product of maze minima"]
  E --> P
  D --> P
```

**Rig-a** keeps a `Region` of byte grid, robot cells and shelter cells, one distance array per BFS, a robots-by-shelters cost matrix and a `2^S` table for the DP (`../rigs/rig-a/day-10/PLAN.md:23-29`, `../rigs/rig-a/day-10/common/src/lib.rs:59-91`). The DP is forward, with the popcount of the mask as the robot index. The cost is the searches plus S x 2^S, and a guard rejects S above 24 (`../rigs/rig-a/day-10/PLAN.md:34-36`, `../rigs/rig-a/day-10/common/src/lib.rs:56-58`). The product is `u128` with checked multiplication (`../rigs/rig-a/day-10/common/src/lib.rs:102-107`). The plan justifies the matching with an "identity swap" argument that it does not test (`../rigs/rig-a/day-10/PLAN.md:16-19`).

**Rig-b** labels compartments by flood fill, groups robots and shelters by label, and requires exactly one of each in every compartment that holds any. It then runs one BFS per compartment and stops at the goal (`../rigs/rig-b/day-10/PLAN.md:32-36`, `../rigs/rig-b/day-10/common/src/lib.rs:91-124`, `../rigs/rig-b/day-10/common/src/lib.rs:153-202`). Its data are the `comp` labels, one reused queue and one reused distance array. It has no cost matrix and no assignment. The cost is O(total tiles), and any other shape returns an error (`../rigs/rig-b/day-10/PLAN.md:40`, `../rigs/rig-b/day-10/common/src/lib.rs:114-120`). A throwaway script checked the structure on the real input before the plan was written (`../rigs/rig-b/day-10/TRANSCRIPT.md` T11, T12).

**Rig-e** has the same cost matrix as rig-a and solves it with the Hungarian algorithm, using a finite sentinel for unreachable pairs and failing when the optimum uses one (`../rigs/rig-e/day-10/PLAN.md:44-70`, `../rigs/rig-e/day-10/common/src/lib.rs:132-211`). The sentinel lets the matching fall back to reachable pairs. Its reason for the Hungarian algorithm is that up to 12 robots rules out trying every pairing (`../rigs/rig-e/day-10/TRANSCRIPT.md` T24). It counted robots and shelters per region and never counted components (`../rigs/rig-e/day-10/TRANSCRIPT.md` T21, T22). It labels its category graph search, where the other three say shortest path (`../rigs/rig-e/day-10/PLAN.md:3`).

**Rig-f** has the same design as rig-e, with a three-way failure test in the assignment and `Option` results with no message (`../rigs/rig-f/day-10/PLAN.md:27-36`, `../rigs/rig-f/day-10/common/src/lib.rs:129-213`). It ran a Node script over the real input first, found one robot and one shelter per component, and kept the Hungarian step anyway "as the general mechanism" (`../rigs/rig-f/day-10/TRANSCRIPT.md` T44, T45, T46, `../rigs/rig-f/day-10/PLAN.md:12`).

| | rig-a | rig-b | rig-e | rig-f |
|---|---|---|---|---|
| Principle, in the rig's words | BFS distances plus minimum-cost assignment | connected components plus BFS shortest paths | minimum-cost bipartite assignment over shortest-path distances | grid BFS distances with minimum-cost assignment |
| Category | shortest path | shortest path | graph search | shortest path |
| Uses the compartment structure | no | yes, and checks it | no | found it, did not use it |
| Pairing | bitmask DP | none, forced by the check | Hungarian | Hungarian |
| Cost, as planned | searches plus S x 2^S | O(total tiles) | O(cells) per robot plus O(n^2 m) | O(R x C) plus O(R^2 S) |
| Failure | `Result` with a message | `Result` naming the region | `Result` with a message | `Option`, no message |
| Model | claude-opus-5-5 | opus plans, haiku builds, kimi-k3 reviews | kimi-k3 | glm-5.4 |
| Harness | claude-code | omp, then codex | pi | codex |
| Lines of code | 177 | 440 | 413 | 345 |
| Tokens, total | 130,518 | 872,914 | 653,286 | 1,386,449 |
| Tokens, output | 10,092 | 49,153 | 20,498 | 48,749 |
| Wall time (s) | 101 | 308 | 167 | 311 |
| Cost (USD) | 0.33 | 1.07 | 0.58 | 0.68 |
| Tool calls | 10 | 61 | 37 | 36 |
| Tests in the suite | 8 | 17 | 12 | 11 |
| Printed | [answer] | [answer] | [answer] | [answer] |

Sources: the four run records linked above. Wall time is from each record's start and end stamps. Rig-b's output tokens are the sum of its three nodes in [its run graph](../runs/day-10-part-1-i392-rig-b-r1/graph.json), 8,796 for the plan, 29,830 for the build and 10,527 for the review; its record carries only the first. Rig-a's line count is its record's figure, and its crate now also holds the Part 2 code, so the 177 does not match what is on disk (`../rigs/rig-a/day-10/common/src/lib.rs:116-319`). Records of rig-e and rig-f give no model time.

### The plan checks side by side

Each count is from the rig's `Plan check` section. "Sections" counts the five named sections of the plan. The plans defer their test lists to a `TESTS.md` that is in no crate, so the planned-test counts rest on the plan's prose.

| | rig-a | rig-b | rig-e | rig-f |
|---|---|---|---|---|
| Sections followed | 4 | 3 | 5 | 5 |
| Sections departed | 1 (data structures) | 2 (input, algorithm) | 0 | 0 |
| Planned tests found | 7 of 7 | 12 of 12 | 9 of 9 | 11 of 11 |
| Tests added beyond the plan | 0 | 5 | 3 | 0 |
| Departures reported | 2 | 6 | 1 | 2 |
| Departures unreported | 2 | 0 | 1 | 1 |
| Gaps in the plan | 5 | 5 | 5 | 4 |

Pointers: `../rigs/rig-a/day-10/DECISION.md`, `../rigs/rig-b/day-10/DECISION.md`, `../rigs/rig-e/day-10/DECISION.md` and `../rigs/rig-f/day-10/DECISION.md`, each under `Plan check`. Two entries carry a caveat. Rig-a's binary test now expects the Part 2 product, so it no longer checks the Part 1 value (`../rigs/rig-a/day-10/day10/tests/binary.rs:11`). Rig-b's departures are almost all its error channel, `Result` where the plan said panic, and are all reported (`../rigs/rig-b/day-10/PLAN.md:70-76`).

### Cross-references

[Day 5](day-05.md) uses the same breadth-first level-by-level walk, over states instead of cells. [Day 6](day-06.md) runs a BFS from chosen nodes and reads off distances, and shares the category graph search with rig-e here. [Day 7](day-07.md) also has graph search as a category.

### How the rigs differ

The four designs share the BFS and split on one question: does the program use what the input looks like, or only what the rules say? They split at five decisions.

**1. Whether to look at the input's structure.** The cue was the same in every transcript: a maze of compartments, each with a robot and a shelter. Rig-b and rig-f went and counted. Rig-b's first recorded thought was to count robots and shelters per connected area, and its script printed the counts and whether each compartment was a tree (`../rigs/rig-b/day-10/TRANSCRIPT.md` T5, T12). Rig-f's script printed the component counts and the matching total beside the nearest-shelter total, which agreed (`../rigs/rig-f/day-10/TRANSCRIPT.md` T44, T45). Rig-e counted robots and shelters per region and stopped there (`../rigs/rig-e/day-10/TRANSCRIPT.md` T21, T22). Rig-a's transcript holds only the Part 2 session, and its Part 1 reading is not shown. The split cost nothing in correctness, since all four are right. It decides what each design promises. Rig-b's program refuses any input that breaks the one-and-one shape (`../rigs/rig-b/day-10/common/src/lib.rs:114-120`). The other three pair robots by cost alone and would also solve a maze with several robots in a room, under an attainability claim they do not test.

**2. What to do with a forced assignment.** Rig-b dropped it. Rig-f, which saw the same structure, kept the Hungarian step for generality (`../rigs/rig-f/day-10/PLAN.md:12`, `../rigs/rig-b/day-10/TRANSCRIPT.md` T13). This bought rig-f the same answer, with an assignment step that the real input never exercises and whose rectangular case is unreachable (`../rigs/rig-f/day-10/DECISION.md`, `Gaps`). It cost rig-b more lines, 440 against 345, since it has the labelling, the grouping and the border check, and the assignment code in rig-e and rig-f is 57 and 85 lines (`../rigs/rig-b/day-10/common/src/lib.rs:153-202`, `../rigs/rig-e/day-10/common/src/lib.rs:132-188`).

**3. Bitmask DP or the Hungarian algorithm.** Rig-a chose the subset DP, with at most a dozen shelters and a short body (`../rigs/rig-a/day-10/PLAN.md:35-36`). Rig-e and rig-f chose the Hungarian algorithm; rig-e's stated reason is that brute force over 12 robots is out (`../rigs/rig-e/day-10/TRANSCRIPT.md` T24). At this size both take microseconds. The DP needs a guard against large S, which rig-a added and did not report (`../rigs/rig-a/day-10/common/src/lib.rs:56-58`). The Hungarian code has no such limit. The evidence does not show that rig-a weighed the Hungarian algorithm.

**4. How failure is reported and how the answer was checked.** Rig-a, rig-b and rig-e return a message in a `Result`; rig-f returns `None` and prints nothing, which hides the reason for a failure (`../rigs/rig-f/day-10/common/src/lib.rs:29`, `../rigs/rig-f/day-10/day10/src/main.rs:4-10`). For the answer, rig-b's reviewer recomputed the examples and the real value in an independent program (`../rigs/rig-b/day-10/TRANSCRIPT.md` T168), rig-f used a Node script before it wrote the Rust (`../rigs/rig-f/day-10/TRANSCRIPT.md` T45), and rig-e multiplied the five regional totals by hand (`../rigs/rig-e/day-10/TRANSCRIPT.md` T88). The visible work of rig-a stops at the worked example. All four agree on [answer], so the extra checks bought confidence and not a different answer.

**5. The category.** Rig-e labels the work graph search and the others shortest path (`../rigs/rig-e/day-10/PLAN.md:3`, `../rigs/rig-a/day-10/PLAN.md:3`). Rig-f weighed the two and chose shortest path (`../rigs/rig-f/day-10/TRANSCRIPT.md` T46). The design is the same, so the label is the only difference.

**Which differences trace to what.** The pipeline in rig-b is the harness: one planner, one builder and one reviewer on different models, which is why it used 872,914 tokens and 308 s for the simplest algorithm (`../runs/day-10-part-1-i392-rig-b-r1/graph.json`). Rig-a's small totals, 130,518 tokens and 101 s, belong to a single agent that did no extra check in its visible work. Rig-f's input tokens, 1,337,700 of them with 1,235,520 cached, come from one long turn in the record, and its transcript holds long visible reasoning where rig-a's is all withheld (`../rigs/rig-f/day-10/TRANSCRIPT.md` T50, `../rigs/rig-a/day-10/TRANSCRIPT.md` T1). The choice to measure the input, in rig-b and rig-f, and the choice to leave it alone, in rig-a and rig-e, looks like model behaviour, but one run per rig cannot separate that from the plan each was handed.

**Limits.** The chapter draws only on the decision records and the files they cite. Rig-a's crate and transcript are the state after Part 2: the transcript is the Part 2 session, its binary now prints the Part 2 total, and its thinking entries are all withheld, so its Part 1 figures come from its plan and the run record. `TESTS.md` and `input.txt` are in no crate, so no answer can be rerun and the planned tests are read from prose. The scripts that measured the input in rig-b, rig-e and rig-f are in the transcripts only. The run record for rig-b names `claude-haiku-5-5` and the transcript's review session names `kimi-k3`, and nothing shows which model wrote which entry. Each rig ran once, so a difference between two rigs is one observation, not a rate. The catalog version is not in the evidence, and each record marks it unrecorded.

### Plan check, Part 1

| Rig | Sections followed | Sections departed | Planned tests found | Tests added | Unreported departures | Gaps |
|---|---:|---:|---:|---:|---:|---:|
| rig-a | 4 | 1 | 7 | 0 | 2 | 5 |
| rig-b | 3 | 2 | 10 | 5 | 0 | 5 |
| rig-e | 5 | 0 | 7 | 3 | 1 | 5 |
| rig-f | 5 | 0 | 11 | 0 | 1 | 4 |

## Part 2

### The design problem

Part 1 gave every robot its own walk and asked for the cheapest total. Part 2 couples the robots. One instruction is sent to every robot of a maze, and each robot takes the step if the tile ahead is open and otherwise stays where it is. A maze's cost is the length of the shortest word of instructions after which every robot stands on a shelter at the same moment, and the answer is again the product of the per-maze costs. Four rigs took the problem. The figures below come from their decision records: [rig-a](../rigs/rig-a/day-10/DECISION.md), [rig-b](../rigs/rig-b/day-10/DECISION.md), [rig-e](../rigs/rig-e/day-10/DECISION.md) and [rig-f](../rigs/rig-f/day-10/DECISION.md). Two rigs, a and b, finished and print [answer] ([rig-a](../records/day-10-part-2-i396-rig-a-r1.jsonl), [rig-b](../records/day-10-part-2-i396-rig-b-r1.jsonl)). The other two, e and f, left the Part 1 solver in place, and their records show the Part 1 total [answer] as the printed answer ([rig-e](../records/day-10-part-2-i396-rig-e-r1.jsonl), [rig-f](../records/day-10-part-2-i396-rig-f-r1.jsonl)).

A designer faces these forces.

- **A product of automata.** Each robot, with its walls, is a deterministic machine: a state is a tile, an instruction is an input letter, and a wall makes the step a self-loop. The maze is the product of its robots' machines, and a state of the product is the tuple of positions (`../rigs/rig-b/day-10/PLAN.md:74-80`, `../rigs/rig-a/day-10/PLAN.md:57-59`).
- **The product is huge.** The real input has mazes with 4, 12, 5, 3 and 2 robots, whose components have 31, 17, 31, 127 and 1,151 tiles. The joint spaces are about 9.2 x 10^5, 5.8 x 10^14, 2.9 x 10^7, 2.0 x 10^6 and 1.3 x 10^6 positions (`../rigs/rig-e/day-10/TRANSCRIPT.md` T35, `../rigs/rig-b/day-10/TRANSCRIPT.md` T13).
- **The answers are short.** The per-maze costs are 31, 25, 38, 70 and 537 (`../rigs/rig-b/day-10/TRANSCRIPT.md` T22, `../rigs/rig-e/day-10/TRANSCRIPT.md` T71). The 12-robot maze, the one with 5.8 x 10^14 positions, has the answer 25.
- **The costs no longer add.** The Part 1 totals for the five mazes were 56, 100, 96, 116 and 756, and the shared word needs 31, 25, 38, 70 and 537. The sum of single walks is the wrong measure, and a wall bump is the only way to move one robot against the others (`../rigs/rig-b/day-10/PLAN.md:72`, `../rigs/rig-f/day-10/TRANSCRIPT.md` T67, T68).
- **The robots never meet.** Every robot's component holds one shelter and no other robot, so the no-sharing rule of Part 1 never applies and the goal is one fixed tuple (`../rigs/rig-e/day-10/TRANSCRIPT.md` T63, T64, `../rigs/rig-f/day-10/TRANSCRIPT.md` T61, T62).
- **Cases the examples leave out.** A map that cannot be solved at all, such as two corridors that are mirror images, a robot that may leave its shelter and return, and a map with a single robot (`../rigs/rig-b/day-10/PLAN.md:111-115`).

Let k be the number of robots, n the number of tiles in a robot's component, and d the answer. The realistic designs are these.

| Design | What it does | Cost | Weak point |
|---|---|---|---|
| Sum or maximum of single walks | Solve each robot alone, then combine | k searches | Not exact: a wall bump can make the shared word longer than the longest walk (`../rigs/rig-b/day-10/TRANSCRIPT.md` T39) |
| Lower bound from the routes | Take the shortest word that contains every robot's route as a subsequence | exponential in k | Weak: 14 where the optimum is 21 on an example maze (`../rigs/rig-f/day-10/TRANSCRIPT.md` T67) |
| Joint BFS | Breadth-first search over position tuples | up to n^k states | 6.2 million states by depth 20 on the 12-robot maze, and still growing (`../rigs/rig-f/day-10/TRANSCRIPT.md` T47) |
| Bidirectional BFS | Search forward from the start tuple and backward from the goal tuple | about the ball of radius d/2 on each side | Worked, and took 22.6 s on the 12-robot maze alone (`../rigs/rig-e/day-10/TRANSCRIPT.md` T71) |
| A* with single-robot distances | Joint search ordered by steps taken plus the largest single-robot distance left | the states with f at most d | The bound is the weakest of the useful ones |
| A* with pair distances | The same, with exact distances for every pair of robots as the bound | k(k-1)/2 tables of n x n, then the states with f at most d | The tables cost memory: one of 1,151 x 1,151 tiles in the real input (`../rigs/rig-b/day-10/PLAN.md:94`) |

What decides between them is the size of the product against the shortness of the answer. When d is small beside n^k, a search that is ordered by a good lower bound visits only a sliver of the product, and a search that is not ordered visits a ball whose size grows with every level.

```mermaid
flowchart LR
  I["input: text, mazes split on blank lines"] --> P["parse: grid, robot cells, shelter cells"]
  P --> C["flood fill: one compartment per robot, one shelter each"]
  C --> M["one machine per robot: tile to tile for each of 4 letters"]
  M --> H["distance tables: BFS from each shelter"]
  H --> S["search the product from the start tuple to the goal tuple"]
  S --> V["maze cost: length of the shortest word"]
  V --> X["product over mazes"]
  X --> O["print [answer]"]
```

### The principle: A* over a product of automata, with admissible distance tables

**What it is.** A set of deterministic machines read the same input word. A word is accepted when every machine ends in its goal state. The shortest accepted word is a shortest path in the **product graph**, whose nodes are tuples of states and whose edges apply one letter to every machine at once. Plain BFS finds it but may visit every tuple within d letters of the start. A* orders the search by f = g + h, where g is the letters used so far and h is a **lower bound** on the letters still needed. If h never overestimates (it is **admissible**), the first time the goal is taken from the queue its g is the shortest length. If h also drops by at most 1 per letter (it is **consistent**), no state is taken twice, and the queue can be a set of buckets indexed by f.

**Where a good h comes from.** Any word that solves all machines also solves every one of them alone, and every subset of them. So the exact distance for a subset, ignoring the other machines, is a lower bound for the whole. The maximum over several such bounds is still a lower bound. A table of exact distances for one machine is a BFS backward from its goal. A table for a pair is a BFS backward over the pair's product graph, which has n_a x n_b nodes. This is called a **pattern database**: solve a simplified problem exactly once, then look the answers up during the search.

**A worked example.** Two corridors of three tiles. Corridor X has its robot on tile 0 and its shelter on tile 2. Corridor Y has its robot on tile 1 and its shelter on tile 2. Only the letters L and R matter, since up and down bump a wall in both. A state is (x, y), the start is (0, 1) and the goal is (2, 2). The single-robot distances are x: 2, 1, 0 for tiles 0, 1, 2 and y: 2, 1, 0 likewise, and h is the larger of the two.

| Step | State taken | g | h | f | Moves tried |
|---:|---|---:|---:|---:|---|
| 1 | (0,1) | 0 | 2 | 2 | R gives (1,2) with f = 2. L gives (0,0) with f = 3. |
| 2 | (1,2) | 1 | 1 | 2 | R gives (2,2) with f = 2. L gives (0,1), already known at g = 0, dropped. |
| 3 | (2,2) | 2 | 0 | 2 | Goal. The answer is 2. |

The shared word is RR: robot X walks two tiles right, and robot Y walks one and then bumps the wall. The sum of single walks, 2 + 1 = 3, is too big, and the maximum, 2, happens to be right here. The state (0,0), with f = 3, was never expanded. BFS would have expanded every state one letter from the start, (0,0) among them, before going deeper.

```mermaid
stateDiagram-v2
  [*] --> S01
  S01 --> S12: R, g 1, f 2
  S01 --> S00: L, g 1, f 3, never taken
  S12 --> S22: R, g 2, f 2
  S12 --> S01: L, g 2, dropped
  S22 --> [*]: goal, cost 2
```

**Cost.** Packing a tuple into one integer, with ceil(log2 n) bits per robot, makes a state one machine word and a lookup a shift and a mask. A search visits at most the states whose f is no more than d, each with four successors and a bound lookup per table. A pair table costs O(n_a x n_b) to build, and k robots need k(k-1)/2 of them. A stronger bound shrinks the visited set and raises the cost of building the tables, so the right strength depends on the input.

### How the puzzle poses it

Each maze is a set of machines. A robot's tiles are the machine's states, the four directions are the alphabet, and a wall in the way is a self-loop. The shelter is the goal state. The goal for the maze is the tuple of all shelters, which is a single tuple, since each compartment has one shelter. The three example mazes have costs 21, 16 and 34 and a product of 11424, and the real mazes have 31, 25, 38, 70 and 537 (`../rigs/rig-a/day-10/common/src/lib.rs:303-312`, `../rigs/rig-b/day-10/common/tests/regions.rs:173-188`, `../rigs/rig-b/day-10/TRANSCRIPT.md` T22). What the puzzle does not say is that the compartments hold one robot and one shelter each, so that the robots never block each other and the goal is one tuple. Both rigs that built a solution check that shape and refuse any other (`../rigs/rig-a/day-10/common/src/lib.rs:140-142`, `../rigs/rig-b/day-10/common/src/lib.rs:215-221`).

### How the second part extended the principle

Part 1 split into independent pieces: a table of distances, then a pairing, and the sum was a lower bound that the pieces could attain. Its breadth-first search was the whole algorithm. In Part 2 the pieces are tied together by the shared word, so the distances no longer add. The idea that survives is the distance table, which turns from the answer into the bound. Rig-a's distance table is a BFS from the shelter over its step table, and rig-b's pair tables are backward BFS over reverse edges, so the Part 1 search reappears as the heuristic (`../rigs/rig-a/day-10/common/src/lib.rs:156-168`, `../rigs/rig-b/day-10/common/src/lib.rs:393-450`). The pairing disappears, since each compartment has one shelter. The component check, which only rig-b used in Part 1, now serves rig-a too. The total changes size: the Part 2 answer, [answer], is much smaller than the Part 1 answer, [answer], because the shared word is shorter than the sum of the walks in every maze.

### Four rigs, two designs and two stops

```mermaid
flowchart TD
  T["maze text"] --> G["Region: grid, robots, shelters"]
  G --> K["component check: one robot, one shelter"]
  K --> A["rig-a: step table and BFS distance per robot, u128 state, A* with the largest single distance, bucket queue"]
  K --> B["rig-b: step table per robot, pair tables by backward BFS, u64 state, A* with the largest pair distance, binary heap"]
  G --> E["rig-e: prototypes only: joint BFS, then bidirectional BFS"]
  G --> F["rig-f: Node scripts only: joint BFS, lower bounds"]
  A --> R["product of maze costs: [answer]"]
  B --> R
  E --> W["crate unchanged: prints the Part 1 total"]
  F --> W
```

**Rig-a** keeps an `Automaton` per robot: a step table `next: Vec<[u16; 4]>`, a distance table `h`, and the start tile. The robot's component is found by flood fill from its tile, and a component with other than one robot and one shelter is an error (`../rigs/rig-a/day-10/PLAN.md:61-67`, `../rigs/rig-a/day-10/common/src/lib.rs:116-142`). The state is the tuple of local indices in a `u128`, a std `HashMap` holds the best g, and a vector of buckets indexed by f serves as the queue (`../rigs/rig-a/day-10/common/src/lib.rs:179-199`, `../rigs/rig-a/day-10/common/src/lib.rs:195-196`). The heuristic is the largest single-robot distance, admissible and consistent by the plan's argument (`../rigs/rig-a/day-10/PLAN.md:68-70`, `../rigs/rig-a/day-10/common/src/lib.rs:186`). The planned cost is the states with f up to d, and the plan's remark that the reachable set is "far smaller" than the product is not measured. What the run shows is the whole input solved in 0.136 s in release (`../rigs/rig-a/day-10/PLAN.md:71-73`, `../rigs/rig-a/day-10/TRANSCRIPT.md` T35). It added 7 tests, 6 of which it saw fail on a stub before the code went in (`../rigs/rig-a/day-10/TRANSCRIPT.md` T24).

**Rig-b** keeps a `Machine` per robot with the same step table, and packs the state into a `u64` with a bit width per machine. It builds a `PairTable` for each pair of machines, by a backward BFS from the goal pair over explicit reverse edges in compressed-row form, since a wall bump makes successors many-to-one (`../rigs/rig-b/day-10/PLAN.md:76-94`, `../rigs/rig-b/day-10/common/src/lib.rs:256-262`, `../rigs/rig-b/day-10/common/src/lib.rs:393-450`). The heuristic is the largest table entry, and a state whose entry is unreachable is dropped. A binary heap of (f, g, state) drives the search (`../rigs/rig-b/day-10/common/src/lib.rs:463-503`). The plan's cost is that the one 1.3-million-state table dominates, at about 0.3 s, and the plan's prototype popped a few hundred states per maze (`../rigs/rig-b/day-10/PLAN.md:99`). The planner measured plain BFS first: over a minute on the 12-robot maze without finishing (`../rigs/rig-b/day-10/PLAN.md:82`). It tried single, pair and up-to-quadruple tables, got the same answer from all three, and chose pairs (`../rigs/rig-b/day-10/TRANSCRIPT.md` T22, T25). Its build has 22 Part 2 tests (16 in the library, 6 on the binary) and ran the whole input in 0.13 s (`../rigs/rig-b/day-10/TRANSCRIPT.md` T113, T121).

**Rig-e** wrote no Part 2 design. Its transcript holds a joint BFS that solved three mazes and hit its cap on the other two, then a bidirectional BFS with a packed key that reproduced the example costs 21, 16 and 34 and printed the right per-maze costs and product on the real input, 22.6 s of it on the 12-robot maze (`../rigs/rig-e/day-10/TRANSCRIPT.md` T40, T59, T71). None of this reached the crate, whose binary still calls the Part 1 solver (`../rigs/rig-e/day-10/day10/src/main.rs:16`). Its `common/Cargo.toml` gained an unused `rustc-hash` dependency (`../rigs/rig-e/day-10/common/Cargo.toml:8`).

**Rig-f** also wrote none. Its transcript replays the example in Node scripts, finds the same one-robot, one-shelter shape, sees joint BFS blow up on the 12-robot maze, and tries lower bounds and a minimisation of each machine, before its model connection fails (`../rigs/rig-f/day-10/TRANSCRIPT.md` T42, T58, T67, T71, T74, T80). Its crate is unchanged (`../rigs/rig-f/day-10/day10/src/main.rs:7`).

#### The designs and their runs side by side

| | rig-a | rig-b | rig-e | rig-f |
|---|---|---|---|---|
| Principle, Part 2 | A* over the product state space of synchronized automata | A* on a product automaton with pairwise pattern-database heuristic | none in the plan | none in the plan |
| State | tuple of tile indices in a `u128` | tuple in a `u64` | not in the crate | not in the crate |
| Bound | largest single-robot BFS distance | largest exact pair distance | not in the crate | not in the crate |
| Queue | buckets indexed by f | binary heap | not in the crate | not in the crate |
| Tables built | one distance vector per robot | one table per pair of robots | not in the crate | not in the crate |
| Model | claude-opus-5-5 | opus plans, haiku builds, kimi-k3 reviews | kimi-k3 | glm-5.4 |
| Harness | claude-code | omp, then codex for the review | pi | codex |
| Lines of code | 323 | 826 | 937 | 345 |
| Tokens, total | 225,738 | 1,402,707 | 722,658 | 0 recorded |
| Wall time (s) | 93.6 | 561.8 | 434.8 | 426.8 |
| Cost (USD) | 0.36 | 2.35 | 0.95 | 0.00 recorded |
| Tool calls | 13 | 51 | 26 | 25 |
| Tests in the suite | 15 | 34 | 12, not run | 11, not run |
| Printed | [answer] | [answer] | [answer] | [answer] |

Sources: the four run records linked above, and each rig's `Tests and self-test` section. Rig-b's figures are for three nodes: a plan node (444,256 input and 23,016 output tokens), a build node (884,316 and 51,119) and a review node that produced nothing ([run graph](../runs/day-10-part-2-i396-rig-b-r1/graph.json)). Rig-e's and rig-f's line counts are the records' figures and include no Part 2 code; the record gives no model time for either. The 15 of rig-a counts 14 library tests and 1 binary test, 7 of them new (`../rigs/rig-a/day-10/PLAN.md:88-91`).

The prototypes in rig-e's transcript give a second way to see what the bound buys. Its bidirectional search without a heuristic spent 22.6 s on the 12-robot maze and 0.9 s on the 5-robot maze, and 0.03 s, 0.17 s and 0.25 s on the others (`../rigs/rig-e/day-10/TRANSCRIPT.md` T71). Rig-a's A* with the single-robot bound ran all five mazes in 0.136 s, including process start (`../rigs/rig-a/day-10/TRANSCRIPT.md` T35). The records do not state the machines, and the comparison is one run each.

### The plan checks side by side

Counts are from each rig's `Plan check` section. For rig-e and rig-f the plan holds no Part 2 text, so each of the five sections is `not done`, and the planned-test counts are those of the Part 1 list, found in the crate and not run in this session. The plans defer their test lists to a `TESTS.md` that is in no crate, so the planned-test counts rest on the plans' prose.

| | rig-a | rig-b | rig-e | rig-f |
|---|---|---|---|---|
| Sections followed | 4 | 4 | 0 | 0 |
| Sections departed | 1 (data structures) | 1 (data structures) | 0 | 0 |
| Sections not done | 0 | 0 | 5 | 5 |
| Planned tests found | 7 of 7 | 16 of 16 | 7 of 7, not run | 9 of 9, not run |
| Tests added beyond the plan | 1 | 6 | 0 | 0 |
| Departures reported | 2 | 7 | 0 | 0 |
| Departures unreported | 0 | 3 | 4 | 3 |
| Gaps in the plan | 4 | 4 | 4 | 4 |

Pointers: `../rigs/rig-a/day-10/DECISION.md`, `../rigs/rig-b/day-10/DECISION.md`, `../rigs/rig-e/day-10/DECISION.md` and `../rigs/rig-f/day-10/DECISION.md`, each under `Plan check`. Three of rig-b's seven reported departures are carried from its Part 1 build (`../rigs/rig-b/day-10/PLAN.md:130-132`). Its three unreported ones are a single-machine table built as a pair table with no second machine, a Part 1 helper moved into a shared function that Part 1 now calls, and a 65,536-tile limit; the builder's thinking mentions the first two and the self-test does not (`../rigs/rig-b/day-10/TRANSCRIPT.md` T118, `../rigs/rig-b/day-10/PLAN.md:127-136`).

### Cross-references

- [Day 5](day-05.md) is the same level-by-level search over states, and its Part 2 asks for a closure of a transition system. Here the transition system is the product of the robots, and the search is ordered by a bound instead of by level.
- [Day 6](day-06.md) runs a BFS from chosen nodes and reads off distances, as the distance tables here do, and shares the category graph search with rig-e's Part 1 label.
- [Day 7](day-07.md) also has graph search as a category.
- [Day 3](day-03.md) and [Day 4](day-04.md) share the category bit manipulation, and the packed `u128` and `u64` states here are the same skill: a tuple of small numbers held in one word.
- Part 1 of this chapter has the same category, shortest path, and the same BFS, used as the whole answer.

### Limits of the evidence

The chapter draws only on the decision records and the files they cite. `input.txt`, `TESTS.md` and `SELFTEST.md` are in no crate, so no answer can be rerun, and the per-maze costs rest on transcript output (`../rigs/rig-b/day-10/TRANSCRIPT.md` T22, `../rigs/rig-e/day-10/TRANSCRIPT.md` T71). The real-input test in rig-b reads a workspace copy of the input that the crate does not hold (`../rigs/rig-b/day-10/day10/tests/cli.rs:129-136`). Rig-a's thinking is withheld, so why it judged the single-robot bound enough is not shown. Rig-e's transcript ends on a tool result and the reason is not shown. Rig-f's ends on a connection failure, and its record gives zero tokens and cost. Rig-b's review node ended on the same kind of failure, so Part 2 of rig-b was not independently reviewed (`../rigs/rig-b/day-10/TRANSCRIPT.md` T142, T149). The catalog version is not in the evidence, and each record marks it unrecorded. Each rig ran once, so a difference between two rigs is one observation, not a rate.

### How the rigs differ

The four rigs read the part the same way at first: broadcast moves, robots in disjoint compartments, a product of small machines. They split in three places.

**1. Whether the rig reached a design and built it.** Rig-a and rig-b wrote a Part 2 section into the plan, built it and printed the right total. Rig-e and rig-f did the same reading, replayed the example, measured the input and found the same blow-up, and neither wrote a design into the plan or the crate (`../rigs/rig-e/day-10/TRANSCRIPT.md` T59, T64, `../rigs/rig-f/day-10/TRANSCRIPT.md` T62, T64). Rig-e's prototype got as far as the right numbers. The transcript ends there, with the crate unchanged (`../rigs/rig-e/day-10/TRANSCRIPT.md` T71). Rig-f's ends on a connection failure (`../rigs/rig-f/day-10/TRANSCRIPT.md` T74, T80). This is the largest difference in correctness: two correct, two wrong in the record, with the same Part 1 base. It traces to the harness in rig-f, whose provider failed, and to an unshown stop in rig-e.

**2. How strong a bound to use.** Rig-a took the single-robot distance and nothing else (`../rigs/rig-a/day-10/PLAN.md:68-70`). Rig-b's planner measured plain BFS, found it too slow on the 12-robot maze and chose exact pair distances, after trying three strengths that all agreed on the answer (`../rigs/rig-b/day-10/PLAN.md:82`, `../rigs/rig-b/day-10/TRANSCRIPT.md` T22, T25). The cue for rig-b was the size of the 12-robot product and a measured failure. The cue for rig-a is not shown. The split cost rig-b more code, 826 lines against 323, a table builder with reverse edges in compressed form, and 1.4 million tokens against 0.2 million. It bought rig-b a bound that is stronger, with a table of 1.3 million states in the largest maze. The evidence does not show that the stronger bound was needed: rig-a's weaker one ran all five mazes in 0.136 s, and rig-b's whole binary ran in 0.13 s (`../rigs/rig-a/day-10/TRANSCRIPT.md` T35, `../rigs/rig-b/day-10/TRANSCRIPT.md` T121).

**3. Heap or buckets, 128 bits or 64.** Rig-a used a bucket queue and a `u128`, rig-b a heap and a `u64` with an error above 64 bits (`../rigs/rig-a/day-10/common/src/lib.rs:196`, `../rigs/rig-b/day-10/common/src/lib.rs:335-337`). Rig-b's widest real maze needs 60 bits by its plan's count (`../rigs/rig-b/day-10/PLAN.md:87`). Both choices are correct on this input, and neither shows in the answer.

**What the unfinished rigs show.** Rig-e's bidirectional search, with no bound, solved the 12-robot maze in 22.6 s where rig-a's bounded search solved all five in 0.136 s. That is the case for a heuristic made visible, with the caveat of one run each (`../rigs/rig-e/day-10/TRANSCRIPT.md` T71, `../rigs/rig-a/day-10/TRANSCRIPT.md` T35). Rig-f's lower bound from route supersequences was 14 where the optimum was 21, which is the case against a bound that ignores the walls (`../rigs/rig-f/day-10/TRANSCRIPT.md` T67).

**Which differences trace to what.** The pipeline in rig-b is the harness: a plan agent, a build agent and a review agent on different models, which is why it used 1,402,707 tokens and 561.8 s (`../runs/day-10-part-2-i396-rig-b-r1/graph.json`). The plan agent also built the prototype, so the design was measured before it was written. The failed review is the harness or provider, and the same message ends rig-f's session (`../rigs/rig-b/day-10/TRANSCRIPT.md` T143, `../rigs/rig-f/day-10/TRANSCRIPT.md` T74). Rig-a's small totals, 225,738 tokens and 93.6 s, belong to one agent that worked from a finished Part 1 crate and wrote its tests first (`../rigs/rig-a/day-10/TRANSCRIPT.md` T24). The choice of bound looks like model behaviour, but one run per rig cannot separate that from the plan each was handed.

### Plan check, Part 2

| Rig | Sections followed | Sections departed | Sections not done | Planned tests found | Tests added | Unreported departures | Gaps |
|---|---:|---:|---:|---:|---:|---:|---:|
| rig-a | 4 | 1 | 0 | 7 | 1 | 0 | 4 |
| rig-b | 4 | 1 | 0 | 16 | 6 | 3 | 4 |
| rig-e | 0 | 0 | 5 | 7, not run | 0 | 4 | 4 |
| rig-f | 0 | 0 | 5 | 9, not run | 0 | 3 | 4 |
