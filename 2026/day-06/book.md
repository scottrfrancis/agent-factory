# Day 6: Obscured Airfield

## Part 1

**Category:** graph search (all four rigs). **Principle:** a square grid hides inside a graph whose labels are scrambled. The middle light is the node that is equally far from all four corners, or equivalently the node of least eccentricity, and the grid's own geometry (hop distance equals Manhattan distance) makes either test exact. The rigs' own labels were `graph center by minimum eccentricity (all-pairs BFS)` (rig-a), `graph center via BFS distances from grid corners` (rig-b), `grid-graph embedding by collinearity` (rig-c) and `BFS Manhattan distance fields recover grid coordinates` (rig-d).

This Part 1 section is rebuilt from the Part 1 text that each plan still carries, because the evidence holds Part 2 runs only. No Part 1 run record and no Part 1 transcript is in it, so there are no Part 1 token or time figures here. The figures come from the four decision records: [rig-a](../rigs/rig-a/day-06/DECISION.md), [rig-b](../rigs/rig-b/day-06/DECISION.md), [rig-c](../rigs/rig-c/day-06/DECISION.md) and [rig-d](../rigs/rig-d/day-06/DECISION.md).

Part 1 asks for the ID of the light in the middle of a 41 x 41 grid of 1681 lights, given only a list of wires (`../rigs/rig-d/day-06/PLAN.md:16-23`). The manual lists some lights only as someone else's neighbour, so the node set is every ID on either side of a dash (`../rigs/rig-c/day-06/PLAN.md:44-47`). Rigs b, c and d report the answer [answer] (`../rigs/rig-b/day-06/PLAN.md:160-161`, `../rigs/rig-c/day-06/PLAN.md:165-168`, `../rigs/rig-d/day-06/PLAN.md:279-280`).

| | rig-a | rig-b | rig-c | rig-d |
|---|---|---|---|---|
| Method | BFS from every node, least maximum distance | four BFS runs from the degree-2 corners | straight walks found by counting common neighbours | corner equidistance, checked against an embedding from union-find |
| Cost (from the plan) | N BFS runs, about 8M steps | four BFS runs, microseconds | O(V+E) layout | six BFS runs plus union-find, O(V+E) |
| Plan pointer | `../rigs/rig-a/day-06/PLAN.md:11-16`, `../rigs/rig-a/day-06/PLAN.md:33` | `../rigs/rig-b/day-06/PLAN.md:10-21`, `../rigs/rig-b/day-06/PLAN.md:62-65` | `../rigs/rig-c/day-06/PLAN.md:17-31`, `../rigs/rig-c/day-06/PLAN.md:97-99` | `../rigs/rig-d/day-06/PLAN.md:34-44`, `../rigs/rig-d/day-06/PLAN.md:90-91` |

```mermaid
flowchart LR
  I["input.txt: 1577 lines, 1681 lights"] --> P["parse: node set from both sides of each dash"]
  P --> G["undirected graph, 3280 wires"]
  G --> M["middle light: least eccentricity or equidistant from the corners"]
  M --> A["Part 1 answer: [answer]"]
```

## Part 2

**Category:** geometry (all four rigs). Part 1 used graph search for all four, so every rig changed its label. **Principle:** registration of a recovered layout. A graph that is a grid fixes each light's position only up to the 8 symmetries of the square. Given a few lights whose true coordinates are known, one finds the single symmetry and shift that carries the recovered layout onto them, and applies it to any other light. The rigs' own labels were `grid embedding via BFS distances from two corners, then matching one of 8 isometries` (rig-a), `grid embedding from BFS distances, then fitting a dihedral (D4) isometry` (rig-b), `rigid-registration of the layout to three anchor points (search over the 8 dihedral symmetries)` (rig-c) and `similarity fit from three anchors (rotation/reflection + uniform scale + translation)` (rig-d).

[Day 3](day-03.md) shares the category geometry, since its Part 2 also turned a few corner points into integer coordinates. [Day 5](day-05.md) shares the category graph search and the use of breadth-first levels, which here become distance fields. [Day 4](day-04.md) and [Day 3](day-03.md) share the habit of keeping a second method beside the main one, which rig-c and rig-d do again with a hop-count check and an orientation check. The figures come from the four decision records, now covering both parts: [rig-a](../rigs/rig-a/day-06/DECISION.md), [rig-b](../rigs/rig-b/day-06/DECISION.md), [rig-c](../rigs/rig-c/day-06/DECISION.md) and [rig-d](../rigs/rig-d/day-06/DECISION.md).

### The principle: embed, then register

Two steps turn a scrambled graph into coordinates.

**Step 1, embed.** Pick two corners `A` and `B` that share a side, and put `A` at `(0,0)` and `B` at `(m,0)`, where `m = n-1` for an `n x n` grid. In a grid the hop distance is the Manhattan distance, so a light at `(x,y)` has `dA = x+y` and `dB = (m-x)+y`. Solving gives `x = (dA-dB+m)/2` and `y = (dA+dB-m)/2`. Two BFS runs give every coordinate. The result is right up to a symmetry of the square, since the choice of `A`, `B` and the axis was arbitrary.

**Step 2, register.** Look for a signed permutation matrix `M` (the 8 symmetries) and a shift `t` with `M·p_i + t = q_i` for each anchor, where `p_i` is the anchor's embedded position and `q_i` its required position. Take `t = q_1 - M·p_1` from the first anchor and keep `M` if the other anchors agree. If the anchors are not on one line, one matrix survives. The answer for any other light `L` is `M·p_L + t`.

**Worked example.** Take a 3 x 3 grid with `m = 2`. A light with `dA = 3` and `dB = 3` sits at `x = (3-3+2)/2 = 1`, `y = (3+3-2)/2 = 2`. In one orientation of the embedding, lights 1, 2, 3 and 7 land at `(0,1)`, `(2,0)`, `(0,2)` and `(2,2)` (`../rigs/rig-a/day-06/common/src/lib.rs:189-191`). Require 1, 2, 3 at `[puzzle example removed]`, `[puzzle example removed]`, `[puzzle example removed]` (`../rigs/rig-a/day-06/common/src/lib.rs:168`). Try the matrix that swaps the axes, `M = [[0,1],[1,0]]`: `M·(0,1) = (1,0)`, so `t = [puzzle example removed] - (1,0) = (10,20)`. Light 2 goes to `(0,2) + t = [puzzle example removed]` and light 3 to `(2,0) + t = [puzzle example removed]`, both as required. Light 7 goes to `(2,2) + t = [puzzle example removed]`. No rotation fits, so a reflection is needed.

**Cost.** Embedding is two BFS runs, O(N+E), with N = 1681 lights and E = 3280 wires. The registration is 8 candidate matrices times a few products, constant. Memory is O(N).

```mermaid
flowchart TD
  A["pick corner A, then an adjacent corner B at distance m"] --> B["BFS from A gives dA, BFS from B gives dB"]
  B --> C["x = (dA-dB+m)/2, y = (dA+dB-m)/2 for every light"]
  C --> D["for each of 8 matrices M: t = q1 - M p1"]
  D --> E{"M p2 + t = q2 and M p3 + t = q3?"}
  E -- "no" --> D
  E -- "yes" --> F["answer = M p_target + t"]
```

### How the puzzle poses it

Part 2 wants coordinates, not the middle. The grid has been flipped and rotated into place on a plane, and three lights have known positions [puzzle text removed]. The task is the position of another light [puzzle text removed]. A small example fixes the reading: with lights 1, 2 and 3 placed [puzzle example removed], light 7 lands [puzzle example removed], and the transform is a reflection. Lights 1 and 3 are adjacent and land 1 apart, which gives unit spacing (`../rigs/rig-b/day-06/PLAN.md:187-190`, `../rigs/rig-b/day-06/PLAN.md:248-249`). All four rigs print `[answer]` (`../rigs/rig-a/day-06/PLAN.md:85-86`, `../rigs/rig-b/day-06/PLAN.md:305-311`, `../rigs/rig-c/day-06/PLAN.md:321-324`, `../rigs/rig-d/day-06/PLAN.md:277-290`). Rig-c adds a check that does not use its matrix code: the hop counts from the target light [puzzle text removed] to lights 1, 2 and 3 are 29, 18 and 33, equal to the Manhattan distances from `[answer]` to the anchors (`../rigs/rig-c/day-06/PLAN.md:326-332`).

```mermaid
flowchart LR
  I["input.txt: 1681 lights"] --> P["parse into an adjacency graph"]
  P --> E["embed: two BFS runs give local coordinates"]
  E --> R["register: match lights 1, 2, 3 to their coordinates"]
  R --> T["apply the map to the target light"]
  T --> O["answer: [answer]"]
```

### How Part 2 extended Part 1

Part 1 needed one node and never needed a coordinate. Part 2 needs every light's position and then a map into the plane, so each rig added a layout step and a fitting step.

```mermaid
stateDiagram-v2
  [*] --> Part1: find the middle light
  Part1 --> Layout: need coordinates for every light
  Layout --> Fit: layout known up to 8 symmetries
  Fit --> Answer: three anchors pick one map
  Answer --> [*]
  Part1 --> Layout: rig-a adds a layout, rig-b reuses corner BFS, rig-c and rig-d reuse their Part 1 embedding
```

Rig-a had no layout in Part 1, because it ran eccentricity from every node, so it added the two-corner embedding as new code (`../rigs/rig-a/day-06/PLAN.md:55-59`, `../rigs/rig-a/day-06/common/src/lib.rs:67-95`). Rig-b already ran BFS from the corners, so it reused that and added checks (`../rigs/rig-b/day-06/PLAN.md:192-215`). Rig-c and rig-d already built a layout, so they added only the fit (`../rigs/rig-c/day-06/PLAN.md:206-230`, `../rigs/rig-d/day-06/PLAN.md:186-196`).

### Four designs, one registration

| | rig-a | rig-b | rig-c | rig-d |
|---|---|---|---|---|
| Layout | two-corner BFS formula | two-corner BFS formula, validated | maximal straight walks from adjacency | two BFS fields, wires split by union-find |
| Data structures | `Graph { ids, adj }`, `Vec<(i64,i64)>`, `[i64; 4]` matrix | `Graph`, `Vec<(i64,i64)>`, table of 8 `[[i64;2];2]` | `Graph`, `Embedding { n, grid }`, `Point = [i64;2]`, generated `Orientation` | `Graph`, `Parent` forest, `Anchors`, `Similarity { m: [i128;4], den, sq }` |
| Fit | first of 8 matrices that fits | every fitting matrix must agree on the target | matrices matched on anchor differences, exactly one required | rational matrix from Cramer's rule, tested for equal and perpendicular columns |
| Cost (from the plan) | two BFS runs, O(N+E) | two BFS runs plus an O(V+E) check | O(V+E) layout, 8 constant tests | O(V+E) fit, place and verify |
| Plan pointer | `../rigs/rig-a/day-06/PLAN.md:55-69` | `../rigs/rig-b/day-06/PLAN.md:192-244` | `../rigs/rig-c/day-06/PLAN.md:253-265` | `../rigs/rig-d/day-06/PLAN.md:198-243` |
| Lines of code | 180 | 457 | 620 | 1100 |
| Tokens | 74,693 | 461,568 | 1,413,467 | not recorded (0) |
| Wall time (s) | 60.3 | 225.4 | 738.3 | 1192.6 |
| Binary time (self-test) | about 1 ms | about 1 ms direct | 2 ms direct | about 6 ms |
| Tests in the suite | 8 | 18 | 14 | 25 |
| Result | [answer] | [answer] | [answer] | [answer] |

Lines of code, tokens and wall time come from the run records [rig-a](../records/day-06-part-2-i102-rig-a-r1.jsonl), [rig-b](../records/day-06-part-2-i102-rig-b-r1.jsonl), [rig-c](../records/day-06-part-2-i102-rig-c-r1.jsonl) and [rig-d](../records/day-06-part-2-i102-rig-d-r1.jsonl); wall time is the span from the record's start to its end. Binary times and suite sizes come from each plan's self-test (`../rigs/rig-a/day-06/PLAN.md:83-86`, `../rigs/rig-b/day-06/PLAN.md:297-311`, `../rigs/rig-c/day-06/PLAN.md:319-324`, `../rigs/rig-d/day-06/PLAN.md:268-282`). Token counts come from different harnesses and are not comparable. The records name the model `claude-opus-5-5` for rigs a and b and `coder` for rigs c and d.

```mermaid
flowchart TD
  subgraph a["rig-a: embed then first match"]
    a1["local_coords"] --> a2["orient: first of 8"] --> a3["locate"]
  end
  subgraph b["rig-b: embed, validate, all fits agree"]
    b1["grid_positions + checks"] --> b2["light_position: all fitting matrices"] --> b3["same image or Err"]
  end
  subgraph c["rig-c: walk, match differences"]
    c1["walk rows and columns"] --> c2["orientations_matching"] --> c3["exactly one or panic"]
  end
  subgraph d["rig-d: fit rational similarity, verify"]
    d1["embed via union-find"] --> d2["fit_similarity"] --> d3["place_all + verify_placement"]
  end
```

**Rig-a** is the shortest, 180 lines. It adds `local_coords`, `orient` and `locate` to the Part 1 code and shares the new `bfs` with `eccentricity` (`../rigs/rig-a/day-06/common/src/lib.rs:36-38`, `../rigs/rig-a/day-06/common/src/lib.rs:101-127`). It tests only the 3 x 3 example and its drawn placements (`../rigs/rig-a/day-06/PLAN.md:74-80`). See its [decision record](../rigs/rig-a/day-06/DECISION.md).

**Rig-b** validates the embedding before it fits: parity, range, distinct points and unit wires (`../rigs/rig-b/day-06/common/src/lib.rs:177-205`). It returns an error when the fitting matrices disagree on the target, a rule that a red test forced (`../rigs/rig-b/day-06/common/src/lib.rs:254-266`, see its [decision record](../rigs/rig-b/day-06/DECISION.md), Design decisions). A brute-force probe of every extra wire on a 5 x 5 grid showed that the duplicate-position check is needed (`../rigs/rig-b/day-06/PLAN.md:291-293`).

**Rig-c** finds rows and columns by walking straight on, using the fact that two opposite neighbours share exactly one common neighbour (`../rigs/rig-c/day-06/common/src/lib.rs:196-217`). It matches matrices on differences of anchors, so the unknown shift never enters (`../rigs/rig-c/day-06/common/src/lib.rs:350-371`). Its validation runs only in debug builds (`../rigs/rig-c/day-06/common/src/lib.rs:392`). See its [decision record](../rigs/rig-c/day-06/DECISION.md).

**Rig-d** solves for a rational matrix `L = m/den` by Cramer's rule, so it also finds a uniform scale, and then rejects anything that is not equal-length and perpendicular (`../rigs/rig-d/day-06/common/src/lib.rs:417-450`). It re-checks the placed points geometrically (`../rigs/rig-d/day-06/common/src/lib.rs:494-542`) and lists the symmetries that fit with integer dot and cross products (`../rigs/rig-d/day-06/common/src/lib.rs:603-629`). It is the largest, 1100 lines and 25 tests. See its [decision record](../rigs/rig-d/day-06/DECISION.md).

### Where the rigs read the puzzle differently

- **Spacing.** Rigs a, b and c fix unit spacing from the example and search only the 8 symmetries and a shift. Rig-d fits a uniform scale too and tests it on synthetic grids with scale 1, 2 and 3 (`../rigs/rig-a/day-06/PLAN.md:52-53`, `../rigs/rig-b/day-06/PLAN.md:187-190`, `../rigs/rig-c/day-06/PLAN.md:215-217`, `../rigs/rig-d/day-06/PLAN.md:160-166`, `../rigs/rig-d/day-06/PLAN.md:193-195`).
- **Several fits.** Rig-a returns the first matrix that fits. Rig-b errors if fits disagree. Rig-c asserts exactly one survives. Rig-d lists the fitting symmetries and requires exactly one (`../rigs/rig-a/day-06/common/src/lib.rs:109-117`, `../rigs/rig-b/day-06/common/src/lib.rs:254-266`, `../rigs/rig-c/day-06/common/src/lib.rs:415-421`, `../rigs/rig-d/day-06/PLAN.md:237-239`).
- **Bad input.** Rig-a and rig-c panic. Rig-b returns `Err`. Rig-d returns `None` and exits 1 (`../rigs/rig-a/day-06/common/src/lib.rs:124`, `../rigs/rig-c/day-06/common/src/lib.rs:416-421`, `../rigs/rig-b/day-06/common/src/lib.rs:267`, `../rigs/rig-d/day-06/day6/src/main.rs:67-77`).
- **How far the layout is trusted.** Rig-a never validates it. Rig-b validates in release builds. Rig-c validates only under `debug_assert!`. Rig-d verifies every placement (`../rigs/rig-a/day-06/common/src/lib.rs:67-95`, `../rigs/rig-b/day-06/common/src/lib.rs:177-205`, `../rigs/rig-c/day-06/common/src/lib.rs:392`, `../rigs/rig-d/day-06/common/src/lib.rs:564`).
- **Three anchors.** Rig-c notes that two anchors already fix the matrix for both inputs, so the third is a consistency check there, except when the offset between two anchors is diagonal (`../rigs/rig-c/day-06/PLAN.md:336-341`). The other rigs use all three without that remark.
- **The Part 1 label.** All four wrote graph search for Part 1 and geometry for Part 2 (`../rigs/rig-a/day-06/PLAN.md:3-5`, `../rigs/rig-d/day-06/PLAN.md:3-5`).

### Plan check

| Rig | Sections followed (of 5) | Sections departed | Planned tests found | Tests added | Departures reported | Departures unreported | Gaps |
|---|---:|---:|---:|---:|---:|---:|---:|
| rig-a | 4 | 1 | 8 of 8 | 0 | 3 | 3 | 5 |
| rig-b | 5 | 0 | 20 of 20 | 0 | 5 | 0 | 5 |
| rig-c | 3 | 2 | 14 of 14 | 0 | 8 | 4 | 5 |
| rig-d | 4 | 1 | 25 of 26 | 0 | 7 | 4 | 5 |

Rig-a departs in Data structures: the plan names a `HashMap` and a reused distance vector, and the code has `FxHashMap` and a fresh vector per BFS (`../rigs/rig-a/day-06/PLAN.md:25-27`, `../rigs/rig-a/day-06/common/src/lib.rs:11`, `../rigs/rig-a/day-06/common/src/lib.rs:50`). Rig-c departs in Data structures and Algorithm: the validation has no position table and runs only in debug builds (`../rigs/rig-c/day-06/PLAN.md:62-67`, `../rigs/rig-c/day-06/PLAN.md:90-94`, `../rigs/rig-c/day-06/common/src/lib.rs:285-313`, `../rigs/rig-c/day-06/common/src/lib.rs:392`). Rig-d departs in Algorithm, where it folded one helper in and added two `try_` variants, all reported (`../rigs/rig-d/day-06/PLAN.md:304-313`). Rig-d's missing test is the self-wire rejection (`../rigs/rig-d/day-06/PLAN.md:129`). The unreported items are:

- rig-a: `FxHashMap` and a fresh distance vector, a float square root, and a first-match fit with no collinearity check (`../rigs/rig-a/day-06/common/src/lib.rs:11`, `../rigs/rig-a/day-06/common/src/lib.rs:69-76`, `../rigs/rig-a/day-06/common/src/lib.rs:109-117`);
- rig-c: validation only under `debug_assert!`, `position_of` panics where the plan says `None`, a miscounted red run in the self-test, and the reported `walk` guard that the code does not have (`../rigs/rig-c/day-06/common/src/lib.rs:392`, `../rigs/rig-c/day-06/common/src/lib.rs:416-421`, `../rigs/rig-c/day-06/PLAN.md:315-317`, `../rigs/rig-c/day-06/common/src/lib.rs:208-217`);
- rig-d: the missing self-wire test, extra Part 1 work in the binary, an input line written with commas in the plan, and a sandbox reset that replaced the Part 1 plan (`../rigs/rig-d/day-06/PLAN.md:129`, `../rigs/rig-d/day-06/day6/src/main.rs:29-35`, `../rigs/rig-d/day-06/PLAN.md:51`, `../rigs/rig-d/day-06/TRANSCRIPT.md:85`).

Rig-b reports a loose red-then-green order, early validation checks, helper functions and the new binary output, and the check finds nothing further (`../rigs/rig-b/day-06/PLAN.md:313-333`). The gaps are mostly the same few across the rigs: what a failed fit does, how many anchors are allowed, what spacing is assumed, and how the real input reaches the tests.

```mermaid
stateDiagram-v2
  [*] --> Planned
  Planned --> Red: tests written, stubs or missing API fail
  Red --> Green: embed and fit implemented
  Green --> Checked: run on input.txt, [answer]
  Checked --> [*]
  Planned --> Green: rig-b, most tests passed on first run and were mutated to show red
```

The last diagram shows the order the rigs followed. Rig-a's four new tests failed against stubs (`../rigs/rig-a/day-06/TRANSCRIPT.md:98-108`), rig-c had 4 of 12 fail (`../rigs/rig-c/day-06/TRANSCRIPT.md:494-516`), and rig-d's Part 2 tests failed to compile until the API existed (`../rigs/rig-d/day-06/TRANSCRIPT.md:1191-1205`). Rig-b says most of its tests passed first time and were then shown red by mutation (`../rigs/rig-b/day-06/PLAN.md:313-323`).

### Limits of the evidence

The chapter draws only on the decision records and the files they cite. Reasoning that a transcript withheld is not shown, and each record lists those gaps under `Limits`; rig-a's thinking entries are all withheld. Rig-d's token count is 0 in its record and is shown as not recorded. `input.txt` is not in the evidence, so no result that reads it can be rerun. The transcripts cover Part 2 only, so Part 1 claims rest on the plans' own text. The run records name the models `claude-opus-5-5` and `coder`, and the evidence does not show what sits behind the second. The catalog version is not in the evidence, so each record marks it unrecorded.

### Plan check, Part 2

| Rig | Sections followed | Sections departed | Planned tests found | Tests added | Unreported departures | Gaps |
|---|---:|---:|---:|---:|---:|---:|
| rig-a | 4 | 1 | 8 | 0 | 3 | 5 |
| rig-b | 5 | 0 | 20 | 0 | 0 | 5 |
| rig-c | 3 | 2 | 14 | 0 | 4 | 5 |
| rig-d | 4 | 1 | 25 | 0 | 4 | 5 |
