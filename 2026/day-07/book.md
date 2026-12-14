# Day 7: Lava Flows

## Part 1

### The design problem

The input is a list of 811 definitions of named points in the plane. A definition takes one of three forms: an **anchor** gives a point its coordinates outright, an **offset** places a point at a fixed vector from another named point, and a **midpoint** places a point exactly halfway between two other named points. One name is the target, and the answer is its coordinates. Seven rigs took the problem, and the figures below come from their decision records: [rig-a](../rigs/rig-a/day-07/DECISION.md), [rig-b](../rigs/rig-b/day-07/DECISION.md), [rig-c](../rigs/rig-c/day-07/DECISION.md), [rig-d](../rigs/rig-d/day-07/DECISION.md), [rig-e](../rigs/rig-e/day-07/DECISION.md), [rig-f](../rigs/rig-f/day-07/DECISION.md) and [rig-g](../rigs/rig-g/day-07/DECISION.md).

A designer faces these forces.

- **Order.** The definitions are not listed in the order they can be evaluated. The target's line comes before the line of the point it is built from (`../rigs/rig-d/day-07/PLAN.md:88`).
- **Noise.** Most definitions have nothing to do with the target. Of 915 names mentioned, 233 can be given coordinates at all (`../rigs/rig-b/day-07/PLAN.md:149`), and the chain that feeds the target holds 150 of them (`../rigs/rig-c/day-07/PLAN.md:156`). Many definitions refer to names that are never defined.
- **Repeated names.** The text presents each name as unique. The data does not agree: 609 names are defined, and 196 of them are defined two or three times (`../rigs/rig-d/day-07/PLAN.md:73`, `../rigs/rig-a/day-07/PLAN.md:9`). Some of those definitions can never be evaluated.
- **Cycles.** A group of definitions may refer to each other in a ring. Nothing rules that out among the noise.
- **Halving.** A midpoint divides by two. If the two coordinates sum to an odd number, the result is not an integer point.
- **Size.** With 811 lines, no reasonable method is slow. Cost does not decide the design here; behaviour on awkward data does.

Three designs are realistic.

| Design | What it does | Cost for R definitions and E references | Weak point |
|---|---|---|---|
| Backward, on demand | Start at the target, recurse into what its definition mentions, remember each result | O(names reached) | Needs one definition per name, and a guard against cycles |
| Forward, by sweeps | Pass over all definitions again and again, firing each one whose inputs are known, until a pass fires nothing new | O(R x depth), at worst O(R^2) | Evaluates noise it does not need |
| Forward, by worklist | Count each definition's unknown inputs, queue a definition when its count reaches zero | O(R + E) | More bookkeeping: an index from each name to the definitions that read it |

What decides between them is the repeated names. If every name has one definition, backward evaluation is the least work and the easiest to state. If a name has several definitions and only some can be evaluated, a backward search must try each and must not remember a failure that was caused by a cycle still in progress. A forward method has no such trouble: a definition that cannot fire simply never fires, and a name becomes known as soon as any one of its definitions does. The second question is what to do when two definitions of one name both fire: accept the first, or compare them and treat a difference as an error.

```mermaid
flowchart LR
  I["input: 811 definitions"] --> P["parse: anchor, offset or midpoint, each with the name it defines"]
  P --> G["dependency graph: a name points to the names its definition reads"]
  G --> E["evaluate: backward from the target, or forward from the anchors"]
  E --> T["coordinates of the target"]
  T --> O["print x,y: [answer]"]
```

### The principle: evaluating a dependency graph to a fixed point

A **dependency graph** has a node for each name and, for each definition, edges from the defined name to the names it reads. A definition can be **fired** when every name it reads has a value. Firing gives the defined name a value, which may let other definitions fire. The set of names with values grows and never shrinks, and it is bounded by the number of names, so the process stops. The state it stops in is the **least fixed point**: the smallest set of valued names that contains the anchors and is closed under firing. It does not depend on the order in which definitions were tried.

Three properties follow.

- A definition that reads an undefined name never fires. A ring of definitions with no anchor inside never fires either, because each waits for another. Neither needs a special case.
- If each name has one definition and the graph has no cycle, the fixed point is what a topological order would compute, and a backward recursion with a memo computes exactly the part of it the target needs.
- If a name has several definitions, the fixed point still exists when "known" means "some definition fired". Whether the value is well defined is a separate question, answered by comparing every definition that fires.

**Worked example.** Six definitions, in this file order:

1. T is R shifted by (1, 1).
2. R is the midpoint of P and Q.
3. U is V shifted by (5, 0). No line defines V.
4. Q is P shifted by (6, -2).
5. P is at (4, 10).
6. R is P shifted by (3, -1).

```mermaid
flowchart TD
  T["T = R + (1,1)"] --> R["R: two definitions"]
  R -- "line 2: midpoint" --> P["P = (4,10)"]
  R -- "line 2: midpoint" --> Q["Q = P + (6,-2)"]
  R -- "line 6: offset" --> P
  Q --> P
  U["U = V + (5,0)"] --> V["V: never defined"]
```

*By sweeps.* Sweep 1 fires line 5, giving P = (4, 10), and then line 6, giving R = (7, 9). Sweep 2 fires line 1, giving T = (8, 10), and line 4, giving Q = (10, 8). Sweep 3 fires line 2, whose midpoint of (4, 10) and (10, 8) is (7, 9), the value R already has. Nothing new appears, so the process stops with T = (8, 10). U and V never get values. That was 18 visits to definitions.

*By worklist.* The counts of unknown inputs are 1, 2, 1, 1, 0 and 1. Line 5 starts in the queue. Firing it lowers the counts of lines 2, 4 and 6, and lines 4 and 6 reach zero. Firing line 4 brings line 2 to zero. Firing line 6 sets R and brings line 1 to zero. Line 2 fires and agrees. Line 1 fires. Five firings, and each edge was touched once. Line 3 never reaches zero.

*Backward.* Ask for T. It needs R. Take R's first definition, line 2, which needs P, an anchor, and Q, which needs P again, now remembered. Four names are evaluated, and U is never looked at. Line 6 is never looked at either.

Now change line 2 so that R is the midpoint of P and V. Both forward methods still give R = (7, 9) from line 6. The backward method, holding to the first definition, fails on V. That is the case the realistic designs divide on.

```mermaid
stateDiagram-v2
  [*] --> Waiting: definition parsed, some inputs unknown
  [*] --> Ready: anchor, no inputs
  Waiting --> Ready: last unknown input gets a value
  Waiting --> Waiting: never fires if an input is undefined or on a ring
  Ready --> Sets: the defined name has no value yet
  Ready --> Agrees: the name has this value already
  Ready --> Conflict: the name has a different value
  Sets --> [*]
  Agrees --> [*]
  Conflict --> [*]: error, warning or ignored, by design
```

**Cost.** Parsing is linear in the input. Sweeps cost one pass over R definitions for each level of the deepest dependency chain plus one to confirm, so O(R x depth) and at most O(R^2); for 811 definitions the worst case is about 658,000 evaluations (`../rigs/rig-f/day-07/PLAN.md:98`). A worklist touches each definition and each reference once, O(R + E). Backward evaluation with a memo touches only the names the target reaches, and uses a call stack as deep as the longest chain. All three need memory linear in the number of names.

[Day 5](day-05.md) taught the same idea for a different object: its Part 2 grows a set of reachable states until nothing new appears, and notes that the order of expansion does not change the result. Here the set is of names with known coordinates, and an element enters when all the inputs of one of its definitions are present, not when a single predecessor is. [Day 6](day-06.md) shares the category graph search, where breadth-first distance fields did the work that dependency order does here. No earlier chapter carries the labels constraint solving or parsing, which two rigs chose for this part.

### How the puzzle poses it

The puzzle gives the three forms of definition, a small worked list with its answer, in which a name is used before the line that defines it and one line refers to a name nobody defines. It says midpoints are exact, and it warns that the list holds many definitions that have nothing to do with the target. The answer is printed as the two coordinates joined by a comma.

Each of those statements is a cue for a part of the design. The undefined name in the example shows that some definitions must be left alone. The exactness of midpoints invites either trust or a parity check. The warning about unrelated definitions points to either never visiting them or letting them fail to fire. What the puzzle does not say is that names repeat. The rigs that counted first words in the input found it out before designing (see the records of rig-b, rig-c, rig-d and rig-f under `Cues`); rig-a found it out when its first build stopped on a repeated name; rig-e never looked.

The chain that feeds the target turned out to be gentle. Rig-f traced it and found one definition for every name on it; rig-c counted 150 names on it, of which 50 are anchors, 51 offsets and 49 midpoints, none with more than one definition that can fire (see the two records under `Design problem` and `Tests and self-test`). No midpoint that can be evaluated has an odd sum. So on this input every policy for repeated names and every policy for odd midpoints gives the same coordinates.

### Seven designs, three evaluation orders

```mermaid
flowchart TD
  Q1{"Evaluate from which end?"}
  Q1 -- "backward from the target" --> B1{"Which definition of a repeated name?"}
  Q1 -- "forward from the anchors" --> F1{"How is the next definition found?"}
  B1 -- "first in the file, with a cycle guard" --> D["rig-d"]
  B1 -- "last in the file, no guard" --> E["rig-e"]
  F1 -- "worklist with unknown-input counts" --> Bq["rig-b: any definition, conflict is an error"]
  F1 -- "repeated sweeps" --> S1{"Which definitions may fire?"}
  S1 -- "all, and all must agree" --> A["rig-a: conflict is an error"]
  S1 -- "all, first to fire is kept" --> K{"Compare the other definitions afterwards?"}
  K -- "yes, warn if on the chain of the target" --> C["rig-c"]
  K -- "no" --> F["rig-f"]
  S1 -- "only the first in the file" --> Gg["rig-g"]
```

| | rig-a | rig-b | rig-c | rig-d | rig-e | rig-f | rig-g |
|---|---|---|---|---|---|---|---|
| Principle, in the rig's words | fixpoint constraint propagation over a dependency graph | dependency-driven propagation (topological evaluation of a definition graph) | dependency-graph resolution by fixed-point relaxation | memoized topological resolution of a dependency DAG | dependency-graph evaluation with memoized recursion | fixpoint constraint propagation | topological resolution of coordinate dependencies |
| Category | graph search | graph search | graph search | graph search | graph search | constraint solving | parsing |
| Evaluation order | forward, sweeps | forward, worklist | forward, sweeps | backward, memoized recursion | backward, memoized recursion | forward, sweeps | forward, sweeps |
| Data structures | list of definitions; one hash map of known points | names interned to integers; vectors of positions, dependents and unknown-input counts; a queue | interned names; rule list; vector of optional points; vector of the rule used per name | definition list; map name to first definition; memo map; set of names on the stack | map name to definition; memo map | list of definitions; one hash map of known points | map name to first definition; map of resolved points |
| Repeated names | any definition may fire | any definition may fire | any may fire, first to fire kept | first in the file | last in the file | anchors first, then first to fire | first in the file |
| Two definitions disagree | error | error | warning if on the target's chain | found by a helper that tests call | not considered | not checked | not checked |
| Odd midpoint sum | error | error | exact half kept as a fraction | error | truncated | that definition is unusable | truncated |
| Cycle | never fires | never fires | never fires | error from the stack set | unbounded recursion | never fires | never fires |
| Cost, from the plan | at most 811 passes of 811, under 10^6 steps | O(rules + names), about 800 | O(R) per sweep, a handful of sweeps | O(n), each definition once | O(n) | at most about 658,000 evaluations | O(n^2) for about 400 locations |
| Plan pointer | `../rigs/rig-a/day-07/PLAN.md:32` | `../rigs/rig-b/day-07/PLAN.md:57` | `../rigs/rig-c/day-07/PLAN.md:73` | `../rigs/rig-d/day-07/PLAN.md:65` | `../rigs/rig-e/day-07/PLAN.md:47` | `../rigs/rig-f/day-07/PLAN.md:78` | `../rigs/rig-g/day-07/PLAN.md:27` |
| Lines of code | 139 | 272 | 376 | 396 | 147 | 341 | 166 |
| Tokens, total | 170,209 | 335,856 | 1,295,663 | recorded as 0 | 133,423 | 1,597,779 | 866,848 |
| Tokens, output | 12,135 | 18,059 | 41,435 | 40,891 | 5,387 | 34,766 | 14,194 |
| Wall time (s) | 124.2 | 176.4 | 1147.6 | 1157.2 | 60.0 | 303.7 | 452.1 |
| Binary time, self-test | about 2 ms | about 1 ms | about 3 ms | 0.78 s for 500 runs | about 0.4 s through cargo | about 1 ms | not timed |
| Tests in the suite | 6 | 8 | 7 | 12 | 5 | 13 | 1 |
| Printed | [answer] | [answer] | [answer] | [answer] | [answer] | [answer] | the target's name, then [answer] |
| Result | suite passed | suite passed | suite passed | suite passed | suite passed | suite passed | failed the suite |
| Model, harness | claude-opus-5-5, claude-code | claude-opus-5-5, pi | coder, pi | coder, claude-code | kimi-k3, pi | glm-5.4, codex | qwen3.6-35b-a3b-mtp, omp |

Lines of code, tokens, wall time, result, model and harness come from the run records [rig-a](../records/day-07-part-1-i138-rig-a-r1.jsonl), [rig-b](../records/day-07-part-1-i138-rig-b-r1.jsonl), [rig-c](../records/day-07-part-1-i138-rig-c-r1.jsonl), [rig-d](../records/day-07-part-1-i138-rig-d-r1.jsonl), [rig-e](../records/day-07-part-1-i138-rig-e-r1.jsonl), [rig-f](../records/day-07-part-1-i138-rig-f-r1.jsonl) and [rig-g](../records/day-07-part-1-i138-rig-g-r1.jsonl), as each decision record restates them under `Tests and self-test`. Binary times and suite sizes come from the self-tests cited there. Token totals are counted differently by each harness and are not comparable across harnesses; rig-d's total is 0 in its record, which does hold 41,377 input and 1,695,382 cached tokens beside the output count.

**Rig-a** keeps the definitions in a list and one map of known points. Each pass tries every definition; a first value is stored and any later value for the same name must equal it (`../rigs/rig-a/day-07/common/src/lib.rs:45`, `../rigs/rig-a/day-07/common/src/lib.rs:64`, `../rigs/rig-a/day-07/common/src/lib.rs:68`). This is its second design. The first, a backward search that refused repeated names, passed its tests and stopped on the real input; a count then showed 190 names defined twice and 6 three times, and a diagnostic showed that the definitions which fire all agree (`../rigs/rig-a/day-07/PLAN.md:69`). It is the shortest solution that checks agreement, at 139 lines.

**Rig-b** is the only worklist. It interns names to integers, records for each name the rules that read it, and gives each rule a count of unknown inputs; a rule is queued when its count reaches zero (`../rigs/rig-b/day-07/common/src/lib.rs:113`, `../rigs/rig-b/day-07/common/src/lib.rs:164`). A rule that reads one name twice is listed twice so the count stays exact (`../rigs/rig-b/day-07/PLAN.md:50`). It measured the input first, so the plan already allows for repeated names, and it set the backward search aside because failures cannot be safely remembered when cycles and several definitions mix (see its record under `Alternatives`). Its tests passed too easily, so it broke each guarded behaviour by hand to see the matching test fail, and that exposed one test that failed for the wrong reason (`../rigs/rig-b/day-07/PLAN.md:153`, `../rigs/rig-b/day-07/PLAN.md:159`).

**Rig-c** sweeps like rig-a, with two differences. It keeps the first value to fire and afterwards compares the other rules, warning on stderr only if a disagreement lies on the target's chain (`../rigs/rig-c/day-07/crates/common/src/lib.rs:235`, `../rigs/rig-c/day-07/crates/sol/src/main.rs:14`). And it carries coordinates as exact fractions with a power-of-two denominator, so an odd midpoint gives a half and not an error (`../rigs/rig-c/day-07/crates/common/src/lib.rs:15`, `../rigs/rig-c/day-07/PLAN.md:27`). It checked its answer with a second solver in awk and with hand arithmetic on the top of the chain (`../rigs/rig-c/day-07/PLAN.md:150`). Its session began on a different puzzle that sat in the puzzle directory before the files changed (`../rigs/rig-c/day-07/PLAN.md:172`).

**Rig-d** evaluates backward from the target with a memo and a set of names on the stack, so a cycle is an error and not a hang (`../rigs/rig-d/day-07/common/src/lib.rs:169`, `../rigs/rig-d/day-07/common/src/lib.rs:173`). It keeps the first definition of each name and guards that choice outside the solver: a helper resolves every name it can and reports any later definition that disagrees, and tests assert the helper is empty on the real input and not empty on a contradiction built for the purpose (`../rigs/rig-d/day-07/common/src/lib.rs:222`, `../rigs/rig-d/day-07/day07/tests/real_input.rs:22`). It parses with one regular expression, having noticed that some offsets carry no plus sign (`../rigs/rig-d/day-07/PLAN.md:37`). It is the largest solution, 396 lines and 12 tests.

**Rig-e** is the backward design at its barest: a map from name to definition, a memo, and a recursive function (`../rigs/rig-e/day-07/common/src/lib.rs:74`). Its parser inserts into the map, so the last definition of a repeated name replaces the others (`../rigs/rig-e/day-07/common/src/lib.rs:36`). It has no cycle guard and no parity check; its plan says truncation is the defined behaviour if a sum is odd (`../rigs/rig-e/day-07/PLAN.md:67`). It is the fastest run, 60 seconds, and the only one whose record shows no look at the input beyond its first lines.

**Rig-f** seeds every anchor, then sweeps (`../rigs/rig-f/day-07/common/src/lib.rs:130`, `../rigs/rig-f/day-07/common/src/lib.rs:137`). A known value is never overwritten and never compared. An odd midpoint makes that one definition unusable, leaving the name open to another definition (`../rigs/rig-f/day-07/common/src/lib.rs:113`). Before planning it ran three experiments on the input: forward propagation, a trace of the target's chain, and propagation in both directions, which resolved 296 names without a conflict (see its record under `Design problem`). It filed the problem as constraint solving. Its suite includes a test that runs the built binary and compares its output byte for byte (`../rigs/rig-f/day-07/day07/tests/cli.rs:18`).

**Rig-g** planned a worklist over a dependency graph and built sweeps over the first definition of each name (`../rigs/rig-g/day-07/PLAN.md:30`, `../rigs/rig-g/day-07/common/src/lib.rs:100`, `../rigs/rig-g/day-07/common/src/lib.rs:87`). Its coordinates are the same as the others'. Its binary prints the target's name in front of them (`../rigs/rig-g/day-07/day7/src/main.rs:17`), and the suite marked that wrong. It has one test, the worked example, which checks the pair of numbers and not the printed line (`../rigs/rig-g/day-07/common/src/lib.rs:160`).

### The plan checks side by side

Each decision record opens with a check of the build against the rig's own plan.

| Rig | Sections followed (of 5) | Sections departed | Planned tests found | Tests added | Departures reported | Departures unreported | Gaps |
|---|---:|---:|---:|---:|---:|---:|---:|
| rig-a | 5 | 0 | 6 of 6 | 0 | 1 | 2 | 4 |
| rig-b | 4 | 1 | 7 of 8 | 0 | 3 | 2 | 4 |
| rig-c | 5 | 0 | 7 of 7 | 0 | 4 | 4 | 4 |
| rig-d | 4 | 1 | 12 of 12 | 0 | 6 | 4 | 4 |
| rig-e | 5 | 0 | 5 of 5 | 0 | 1 | 3 | 4 |
| rig-f | 4 | 1 | 12 of 12 | 1 | 4 | 1 | 4 |
| rig-g | 2 | 3 | 1 of 2 | 0 | 1 | 6 | 5 |

The departed sections:

- rig-b, Data structures: two parallel vectors stand where the plan names a struct (`../rigs/rig-b/day-07/PLAN.md:46`, `../rigs/rig-b/day-07/common/src/lib.rs:97`).
- rig-d, Edge cases: the plan says repeated definitions are reported as errors, and the solver silently keeps the first (`../rigs/rig-d/day-07/PLAN.md:98`, `../rigs/rig-d/day-07/common/src/lib.rs:142`).
- rig-f, Edge cases: the plan says definitions that fire for one name must agree, and the code never compares them (`../rigs/rig-f/day-07/PLAN.md:110`, `../rigs/rig-f/day-07/common/src/lib.rs:140`).
- rig-g, Approach, Data structures and Algorithm: no worklist and no dependency graph (`../rigs/rig-g/day-07/PLAN.md:8`, `../rigs/rig-g/day-07/PLAN.md:23`, `../rigs/rig-g/day-07/common/src/lib.rs:100`).

The missing planned tests are both runs of the binary on the real input that were done by hand and not written as tests, in rig-b and rig-g. Rig-f wrote that test; rig-d pinned the answer in a test after its self-test had established it.

Most unreported departures concern the order of work, not the code. Rig-a's self-test says two tests went red first when one of them passed at once. Rig-d's tests on the real input were never seen failing. Rig-e wrote tests and implementation together and staged the red run afterwards with a stub. Rig-g wrote no test before its code. Rig-c first wrote a self-test with results it had not yet obtained, caught it, and replaced it. Two unreported departures concern results: rig-d's plan cites 204 as the number of names the target needs, a figure that is really how many names its cross-check script had resolved when it stopped; and rig-g's printed label.

The gaps repeat across the rigs. Four plans leave open what the binary does when it fails. Five leave open, wholly or partly, what happens when definitions of one name disagree or when the first one cannot be evaluated. Rig-g's plan never states the printed format, the one gap that changed a result.

### Limits of the evidence

The chapter draws only on the decision records and the files they cite. The input file is in no crate, so no count and no answer can be rerun. Rig-a's reasoning was withheld by its harness, and its first plan survives only as a truncated tool call. The transcripts of rig-c and rig-d begin mid-session; rig-c's shows it read a different puzzle from the same directory first, and rig-d's holds two long passages about yet another puzzle whose origin the evidence does not show. The cross-check scripts of rig-b, rig-c, rig-d and rig-f are not in the crates. Each rig ran once, so a difference between two rigs is one observation, not a rate. The run records name two models `coder` and nothing shows what stands behind the name. The catalog version is not in the evidence, and each record marks it unrecorded.

### How the rigs differ

**Where they read the puzzle differently.**

- *Unique names.* Rig-a took the text at its word and planned for one definition per name; the input contradicted it (`../rigs/rig-a/day-07/PLAN.md:8`). Rigs b, c, d and f counted the input's first words before planning and designed for repeats (`../rigs/rig-b/day-07/PLAN.md:88`, `../rigs/rig-c/day-07/PLAN.md:95`, `../rigs/rig-d/day-07/PLAN.md:53`, `../rigs/rig-f/day-07/PLAN.md:109`). Rig-g's plan has a line for repeats (`../rigs/rig-g/day-07/PLAN.md:41`). Rig-e's plan has none.
- *Exact midpoints.* Rigs a, b and d read exactness as a promise to verify and return an error on an odd sum. Rig-f reads it as a condition on each definition. Rig-c reads it as arithmetic to carry exactly. Rigs e and g read it as a guarantee and divide (`../rigs/rig-a/day-07/PLAN.md:35`, `../rigs/rig-b/day-07/PLAN.md:62`, `../rigs/rig-d/day-07/PLAN.md:25`, `../rigs/rig-f/day-07/PLAN.md:115`, `../rigs/rig-c/day-07/PLAN.md:98`, `../rigs/rig-e/day-07/PLAN.md:67`).
- *Unrelated definitions.* Rigs d and e read the warning as "do not visit them". The five forward rigs read it as "they will not fire" (`../rigs/rig-d/day-07/PLAN.md:20`, `../rigs/rig-e/day-07/PLAN.md:15`, `../rigs/rig-c/day-07/PLAN.md:24`).
- *What the instructions are.* Six rigs call them a dependency graph. Rig-f calls them linear constraints, tried solving in both directions, and kept the forward direction (`../rigs/rig-f/day-07/PLAN.md:10`).
- *The answer line.* Six rigs print the two numbers. Rig-g prints a label first and judged that harmless (`../rigs/rig-g/day-07/PLAN.md:48`).

**Where the designs split, and on what cue.** The first split is the direction of evaluation. The cue for backward evaluation is the warning about unrelated definitions: rig-d and rig-e start from the target so that nothing else is touched. The cue for forward evaluation is the repeated names: rig-a moved to it when its backward build stopped on one, and rig-b, rig-c and rig-f chose it after counting them. The second split, among the forward rigs, is sweeps against a worklist; rig-b alone built the worklist, and rig-f named it and declined it as needless at this size (`../rigs/rig-f/day-07/PLAN.md:70`). The third split is what a second definition is worth: evidence to check (rig-a, rig-b), a tie to break and report (rig-c), a risk to test for outside the solver (rig-d), or nothing (rig-e, rig-f, rig-g).

**What the split cost and bought.**

- *Correctness.* All seven computed the same coordinates. Six passed; rig-g failed on its output format, not its algorithm. The policies for repeated names could not show a difference, because the target's chain has one usable definition per name.
- *Robustness not exercised.* On an input where a needed name's first definition cannot be evaluated and a later one can, rig-a, rig-b, rig-c and rig-f would still answer; rig-d would return an error, rig-g would leave the target unresolved, and rig-e would depend on which definition came last. On an input with a cycle under the target, rig-e would recurse without end. On an input where two usable definitions disagree, only rig-a and rig-b would refuse to answer. None of this was tested by the suite, so it bought nothing measurable here.
- *Running time.* Every binary that was timed alone finished in one to three milliseconds. The worklist's better bound bought nothing visible at 811 lines.
- *Lines of code.* The two smallest solutions are a forward sweep with agreement checks (rig-a, 139) and a bare backward recursion (rig-e, 147). The worklist costs about twice as much (rig-b, 272). The largest are rig-c with its exact fractions (376) and rig-d with its typed errors, regular expression and helper (396). Direction of evaluation does not predict size; the amount of checking does.
- *Time and tokens.* Rig-e was quickest at 60 seconds and 133,423 tokens, having inspected nothing. Rig-a took 124 seconds, including one full redesign. Rig-b took 176 seconds with the input study and the mutation run. Rig-f took 304 seconds, with three experiments before the plan. Rig-g took 452 seconds, much of it on compile errors and parser faults. Rig-c and rig-d each took about 1150 seconds; rig-c lost its opening to another puzzle, and both built cross-checks in a second language.

**What traces to the harness or the model.** With one run per rig these are observations, not effects.

- Rig-a and rig-b share a model and differ in harness. Both ended with forward propagation that treats a conflict as an error, which points to the model. They differ in the order of work: rig-b studied the input before planning and rig-a after its first build failed. Rig-a's harness withheld its reasoning, so the evidence cannot say why.
- Rig-c and rig-d share a model name and differ in harness. Both ran about 19 minutes, wrote close to 400 lines, verified with an outside script and wrote a long self-test, which points to the model. Their designs differ, forward against backward. Rig-d's harness had no file-writing tool, which delayed its plan until after the manifests, and its record holds no token total; rig-c's record marks the plan as not written first, a consequence of the files that changed under it.
- Rig-b, rig-c and rig-e share the pi harness. Two of them wrote proper front matter and rig-e put it in a fenced block, so that difference follows the model. Rig-g, on another harness and a local model, also missed the front matter.
- Rig-f's harness lost its patch tool between the plan and the build and warned that it had no metadata for the model; the run still followed its plan more closely than most.
- Rig-g's failure is a reading of the output rule by the model, made in its last step, with the plan already written to match.

### Plan check, Part 1

| Rig | Sections followed | Sections departed | Planned tests found | Tests added | Unreported departures | Gaps |
|---|---:|---:|---:|---:|---:|---:|
| rig-a | 5 | 0 | 6 | 0 | 2 | 4 |
| rig-b | 4 | 1 | 7 | 0 | 2 | 4 |
| rig-c | 5 | 0 | 7 | 0 | 4 | 4 |
| rig-d | 4 | 1 | 12 | 0 | 4 | 4 |
| rig-e | 5 | 0 | 5 | 0 | 3 | 4 |
| rig-f | 4 | 1 | 12 | 1 | 1 | 4 |
| rig-g | 2 | 3 | 1 | 0 | 6 | 5 |

## Part 2

### The design problem

The input is the same list of 811 definitions. The question changes by one word: the answer is now the coordinates of a second named point, the **target** of this part. Seven rigs took the problem. Four printed the same answer, two computed it and were stopped by the clock before they finished, and one never left Part 1's method. The figures below come from their decision records, rewritten for this part: [rig-a](../rigs/rig-a/day-07/DECISION.md), [rig-b](../rigs/rig-b/day-07/DECISION.md), [rig-c](../rigs/rig-c/day-07/DECISION.md), [rig-d](../rigs/rig-d/day-07/DECISION.md), [rig-e](../rigs/rig-e/day-07/DECISION.md), [rig-f](../rigs/rig-f/day-07/DECISION.md) and [rig-g](../rigs/rig-g/day-07/DECISION.md).

Nothing in the wording says that the method must change. The input says it. A designer who looks finds these forces.

- **A missing operand.** The target has one definition, a midpoint of two names. One of the two is never defined anywhere (`../rigs/rig-a/day-07/PLAN.md:67`, `../rigs/rig-f/day-07/PLAN.md:177`). Within three steps of the target there are four such names (`../rigs/rig-d/day-07/PLAN.md:160`). In the whole input, 306 names are used and never defined (`../rigs/rig-f/day-07/PLAN.md:270`). Evaluation from the anchors, the method of [Part 1](#part-1), gives values to 233 names and the target is not one of them (`../rigs/rig-a/day-07/PLAN.md:69`).
- **Repeated definitions now carry information.** In Part 1 a second definition of a name was at best a check. Here it is a second equation. One name is defined twice as a midpoint, with the same first endpoint and two different second endpoints. The first endpoint is never determined, and yet the two lines together say that the two second endpoints are the same point (`../rigs/rig-b/day-07/PLAN.md:141`, `../rigs/rig-c/day-07/PLAN.md:145`). One of them is the target's missing operand.
- **Local reasoning stalls.** A definition can be read backward: from a midpoint and one endpoint, recover the other; from a shifted point, recover its source. Four rigs ran that propagation in both directions until nothing changed. It reaches 297 names by three counts and 296 by a fourth, and never the target (`../rigs/rig-a/day-07/PLAN.md:75`, `../rigs/rig-b/day-07/PLAN.md:144`, `../rigs/rig-f/day-07/PLAN.md:183`; rig-d's count is in its record under `Design problem`). The step above needs two equations combined while both still hold two unknowns.
- **An under-determined system.** There are 811 equations and 915 unknown points. The equations are independent, so 104 unknowns stay free (`../rigs/rig-f/day-07/PLAN.md:203`). The answer must come with a test that the target is not among the points that can still move.
- **Division.** Solving for a midpoint's endpoint doubles; solving a combined equation divides by whatever coefficient has built up. Fractions appear, and with them the question of how large their parts grow.
- **Noise that is fractional or free.** Two of the names the system does fix lie at half-integer coordinates, off the target's path (`../rigs/rig-b/day-07/PLAN.md:205`). A design that stops at the first non-integer point stops on noise.
- **Size.** As in Part 1, 811 lines make no reasonable method slow. Even a dense matrix pass is about 6 x 10^8 simple steps (`../rigs/rig-a/day-07/PLAN.md:86`). Cost does not decide the design; exactness and the meaning of "determined" do.

Four designs are realistic, in rising order of power.

| Design | What it does | Cost for R equations and V names | Result on this input |
|---|---|---|---|
| Forward evaluation with the new target | Part 1 unchanged, another name looked up | as Part 1 | no value: an operand is undefined |
| Propagation in both directions | fire any equation with exactly one unknown point, in any direction, to a fixed point | O(R x passes), 11 passes here | 296 or 297 names, not the target |
| Propagation plus equality classes | also merge two names when two equations force them equal, by a fixed list of patterns | as above plus a union-find | 316 valued classes, not the target |
| Elimination of the whole system | row-reduce all R equations over all V unknowns | dense O(rank x R x V); sparse, proportional to fill-in | 615 names fixed, the target among them |

The third row is rig-c's experiment, built after its solver as proof that the fourth is needed (`../rigs/rig-c/day-07/PLAN.md:340`). Rig-c's solver also reports how entangled the answer is: the target's value is a combination of 617 of the 811 instructions (`../rigs/rig-c/day-07/PLAN.md:347`).

What decides between the designs is therefore a fact about the input and not a matter of taste: the target is fixed only by the system as a whole. What remains open inside the fourth design is the arithmetic. Exact rationals are simple and may overflow. Integers kept free of fractions need a rule to stay small. Residues modulo a prime never grow and must be shown to stand for a true integer. The rigs split three ways on that choice.

```mermaid
flowchart LR
  I["input: 811 definitions"] --> P["parse, keeping every line, repeats included"]
  P --> Q["one linear equation per line, one unknown point per name"]
  Q --> E["eliminate: row-reduce the whole system"]
  E --> R["reduced rows: each pivot name equals a constant minus free names"]
  R --> D{"target's row holds only the target?"}
  D -- "no" --> U["not determined: refuse to answer"]
  D -- "yes" --> W{"both coordinates whole?"}
  W -- "no" --> F["not a lattice point: refuse, or print the fraction"]
  W -- "yes" --> O["print x,y: [answer]"]
```

### The principle: elimination, and when an unknown is determined

Each of the three forms of definition is a **linear equation** in the unknown points:

- an anchor says N = c;
- an offset says N - M = d;
- a midpoint says 2N - A - B = 0, once both sides are doubled so that no fraction appears in the input.

The x and y coordinates never mix, and the coefficients are the same for both. So the system is one matrix of small integers with two right-hand-side columns, and one elimination serves both coordinates.

**Gaussian elimination** rewrites a system without changing its set of solutions, using three moves: swap two equations, scale an equation by a non-zero number, add a multiple of one equation to another. Choose an equation and one unknown in it, the **pivot**. Scale the equation so the pivot's coefficient is 1, then subtract the right multiple of it from every other equation that mentions the pivot. That unknown now appears in one equation only. Repeat with the remaining equations and unknowns. The end state is the **reduced row echelon form**: each surviving equation has its own pivot unknown, which appears nowhere else. Unknowns that never became a pivot are **free**.

Read one reduced equation: pivot = constant - (a combination of free unknowns). Three cases follow, and they are the whole of the answer's logic.

- The combination is empty. The pivot has one value in every solution. It is **determined**.
- The combination is not empty. The pivot moves when a free unknown moves. It is not determined, though it is a pivot.
- An equation has lost all its unknowns. If its constant is zero it was redundant. If not, the equations contradict each other and there is no solution at all.

The elimination of Part 1 is the special case where every equation, at the moment it is used, has exactly one unknown left. Rig-c's plan says it in a phrase: the relaxation is a greedy special case of solving the system (`../rigs/rig-c/day-07/PLAN.md:152`).

**Worked example.** Five definitions, six names:

1. N is the midpoint of R and P.
2. N is the midpoint of R and J.
3. P is at (4, 6).
4. X is the midpoint of Q and J.
5. Q is at (0, 2).

```mermaid
flowchart TD
  X["X: wanted"] -- "line 4" --> Q["Q = (0,2)"]
  X -- "line 4" --> J["J: never defined"]
  N["N: defined twice"] -- "line 1" --> R["R: never defined"]
  N -- "line 1" --> P["P = (4,6)"]
  N -- "line 2" --> R
  N -- "line 2" --> J
```

*By evaluation.* Lines 3 and 5 fire. Line 4 waits for J, which no line defines. Lines 1 and 2 wait for R. Nothing more happens.

*By propagation in both directions.* After P and Q are known, line 1 has two unknowns (N, R), line 2 has three (N, R, J) and line 4 has two (X, J). No equation has exactly one unknown. Nothing more happens.

*By elimination.* Write the equations with the unknowns in the order N, R, P, J, X, Q.

| Step | Equations |
|---|---|
| start | 2N - R - P = 0; 2N - R - J = 0; P = (4,6); 2X - Q - J = 0; Q = (0,2) |
| pivot N in line 1 | N - R/2 - P/2 = 0; **P - J = 0**; P = (4,6); 2X - Q - J = 0; Q = (0,2) |
| R: no other line holds it | R is free |
| pivot P in line 2 | N - R/2 - J/2 = 0; P - J = 0; **J = (4,6)**; 2X - Q - J = 0; Q = (0,2) |
| pivot J in line 3 | N - R/2 = (2,3); P = (4,6); J = (4,6); 2X - Q = (4,6); Q = (0,2) |
| pivot X in line 4, then Q in line 5 | N - R/2 = (2,3); P = (4,6); J = (4,6); **X = (2,4)**; Q = (0,2) |

Subtracting line 1 from line 2 removed both N and R at once and left P = J. That is the move no local rule makes. The final rows show all three cases of the principle. X, J, P and Q are determined. N is a pivot and is not determined, because its row still holds the free unknown R: for any choice of R there is a matching N. Five equations, six unknowns, rank five, one free.

Now add a sixth line, "J is at (0, 0)". Reducing it against the row J = (4,6) leaves 0 = (-4,-6): a contradiction, found without looking for it.

```mermaid
stateDiagram-v2
  [*] --> Reducing: next equation
  Reducing --> Reducing: it mentions a pivot unknown, subtract the row of that pivot
  Reducing --> Redundant: no unknowns left, constant is zero
  Reducing --> Contradiction: no unknowns left, constant is not zero
  Reducing --> NewPivot: only non-pivot unknowns left, choose one
  NewPivot --> Stored: clear the new pivot from every stored row
  Stored --> [*]
  Redundant --> [*]
  Contradiction --> [*]: error, no answer, or drop and warn, by design
```

**Cost.** With R equations and V unknowns stored densely, each of at most R pivots touches R rows of V + 2 entries: O(R^2 x V), about 6 x 10^8 steps here. Stored sparsely, the cost follows the **fill-in**, the entries that elimination creates. This system is close to a forest, and the fill-in is tiny: one rig measured rows of at most 3 entries and about 10,400 coefficient updates in all with a plain column order (`../rigs/rig-f/day-07/PLAN.md:261`), another rows of at most 6 terms with a different order (`../rigs/rig-d/day-07/PLAN.md:213`). The other cost is the size of the numbers.

| Arithmetic | How a row operation is done | Risk | What was measured here |
|---|---|---|---|
| Exact rationals | divide by the pivot; reduce every fraction by its greatest common divisor | parts may outgrow the machine word | numerators within 22 bits, denominators within 10; largest part 547,840 in another prototype |
| Fraction-free integers | row becomes b x row - a x pivot row, then is divided by the greatest common divisor of all its numbers | entries may grow as products | no coefficient above 4 |
| Residues modulo a prime | every division is a multiplication by a modular inverse | the result is a residue, not yet an integer | two primes gave the same small value |

The measurements are in the records of rig-f, rig-d, rig-b and rig-a under `Design problem` and `Cues`.

Earlier chapters share parts of this. Part 1 of this chapter is the nearest: its fixed point is the special case named above, and its question about two definitions that disagree returns here as the contradiction row. [Day 5](day-05.md) taught the closure of a set under a rule, which is what propagation in both directions computes and why it stops short. [Day 2](day-02.md) and [Day 4](day-04.md) worked with residues, the number system that rig-a's solver and the cross-checks of rig-c and rig-d compute in. [Day 3](day-03.md), [Day 4](day-04.md) and [Day 5](day-05.md) share the habit of keeping a second, independent method beside the main one, which rigs b, c, d and f keep here. [Day 6](day-06.md) is the other chapter in which every rig changed its category between the parts. The category constraint solving has no earlier chapter; its one earlier use is rig-f's label for Part 1 of this day.

### How the puzzle poses it

The second part gives a new name to find and no new example (`../rigs/rig-b/day-07/PLAN.md:220`). Everything else the designer needs is in the input, and has to be looked for. The cue for the principle is a chain of three observations.

1. The target's definition has an operand that no line defines.
2. That operand is mentioned in exactly one other line, a definition of a midpoint.
3. That midpoint has a second definition, with the same first endpoint.

A rig that made all three observations had the worked example above in its hands. Rig-b, rig-c, rig-e and rig-f each turned the pattern into a test (`../rigs/rig-b/day-07/PLAN.md:231`, `../rigs/rig-c/day-07/PLAN.md:214`, `../rigs/rig-e/day-07/PLAN.md:171`, `../rigs/rig-f/day-07/PLAN.md:306`). Rig-g printed the two lines of the third observation side by side and did not connect them (see its record under `Design problem`).

The input also poses the principle's other half, the test for "determined", though less visibly. The system leaves 104 points free. Rig-f checked the target directly: it gave the free points random values, solved again, and the target did not move (`../rigs/rig-f/day-07/PLAN.md:207`). Rig-d made the role of the repeated definitions measurable: with only the first definition of each name, which was its Part 1 view of the input, the target is a free point; with all 811 lines it is fixed (`../rigs/rig-d/day-07/PLAN.md:175`). The 202 lines that a first-definition policy discards are what make this part solvable.

The input is consistent. Every elimination that ran found no contradiction, and those that report a rank report 811 (`../rigs/rig-a/day-07/PLAN.md:139`, `../rigs/rig-b/day-07/PLAN.md:212`, `../rigs/rig-c/day-07/PLAN.md:324`). So, as in Part 1, the policies for contradictions could not show a difference on this input.

### Seven rigs, six eliminations

```mermaid
flowchart TD
  Q0{"Does the method change?"}
  Q0 -- "no: look up the new name" --> G["rig-g: no answer"]
  Q0 -- "yes: every line is an equation" --> Q1{"Which arithmetic?"}
  Q1 -- "residues modulo a prime, checked with a second prime" --> A["rig-a: dense matrix"]
  Q1 -- "integers, rows divided by their gcd" --> B["rig-b: sparse rows, added one at a time"]
  Q1 -- "exact rationals" --> Q2{"Which equations?"}
  Q2 -- "only the target's connected component" --> E["rig-e: substitution, 64-bit parts"]
  Q2 -- "all of them" --> Q3{"A contradiction is"}
  Q3 -- "recorded and dropped" --> C["rig-c: 128-bit parts, pivot on highest name"]
  Q3 -- "an error" --> D["rig-d: 128-bit checked, one pass per axis"]
  Q3 -- "no answer" --> F["rig-f: 64-bit parts, column order"]
```

| | rig-a | rig-b | rig-c | rig-d | rig-e | rig-f | rig-g |
|---|---|---|---|---|---|---|---|
| Principle for Part 2, in the rig's words | solving a linear system by Gaussian elimination over a prime field | Gauss-Jordan elimination of a sparse integer linear system | Gaussian elimination on the exact rational equation system | exact-rational Gauss-Jordan elimination on a sparse linear system | exact rational linear-system solving by variable elimination | exact Gaussian elimination over a sparse linear system | same topological resolution of coordinate dependencies |
| Category for Part 2 | constraint solving | constraint solving | constraint solving | constraint solving | constraint solving | constraint solving | parsing |
| Category in Part 1 | graph search | graph search | graph search | graph search | graph search | constraint solving | parsing |
| Arithmetic | residues mod 2^61 - 1, then mod 2^31 - 1 | 128-bit integers, checked, gcd divided out | fractions on 128-bit integers, unchecked | fractions on 128-bit integers, checked | fractions on 64-bit integers, unchecked | fractions on 64-bit integers, 128-bit intermediates, checked | Part 1's integers |
| Equations used | all 811 | all 811 | all 811 | all 811 | the target's component, 661 | all 811 | first definition of each name |
| Row storage | dense vector per row | sorted list of terms | sorted list of terms, with the lines it came from | hash map per row | hash map per row | sorted list of terms | none |
| Order of elimination | columns in order of first mention | rows in file order; pivot of smallest coefficient | rows in file order; pivot on the highest-numbered name, then an ascending sweep | shortest rows first; pivot in the fewest other rows | first row with a coefficient; pivot in hash order | columns in order of first mention | sweeps, as Part 1 |
| Two coordinates | two extra columns | two right-hand sides per row | a point as right-hand side | one elimination per axis | two constant columns | two right-hand sides per row | pairs |
| "Determined" means | pivot column, no other entry in the row | pivot with a one-term row | pivot row with a single coefficient | singleton row, on both axes | remembered expression with no variable | pivot row with one entry | value present after sweeps |
| Contradiction | error | error | recorded, dropped, warned on stderr | error | panic | no answer | not considered |
| Target fixed but not whole | error | error | printed as a decimal | error | printed as a fraction | no answer | truncated |
| Target not determined | error | error | panic in the binary | error | panic | no answer | message on stderr |
| Cost, from the plan | about 6 x 10^8 steps, under a second | under 10^6 term operations, a few ms | none stated | measured fill-in only | at most 661 rows, far below a second | about 10^4 updates, under a millisecond | O(n^2) for about 400 locations |
| Plan pointer | `../rigs/rig-a/day-07/PLAN.md:84` | `../rigs/rig-b/day-07/PLAN.md:174` | `../rigs/rig-c/day-07/PLAN.md:165` | `../rigs/rig-d/day-07/PLAN.md:210` | `../rigs/rig-e/day-07/PLAN.md:133` | `../rigs/rig-f/day-07/PLAN.md:240` | `../rigs/rig-g/day-07/PLAN.md:66` |
| Lines of code | 267 | 524 | 930 | 1041 | [puzzle example removed] | 676 | 712 recorded, 183 in the crate |
| Tokens, total | 476,399 | 507,420 | 5,370,091 | recorded as 0 | 1,702,821 | 2,543,172 | 1,644,306 |
| Tokens, output | 20,322 | 21,163 | 85,374 | recorded as 0 | 44,781 | 62,558 | 111,520 |
| Wall time (s) | 193.2 | 201.1 | 2700.3, stopped | 2700.5, stopped | 338.2 | 654.3 | 2702.0, stopped |
| Binary time, from the session | about 45 ms | about 4 ms | about 23 ms | about 15 ms | about 0.03 s through cargo | about 7 ms | not timed |
| Tests in the suite | 13 | 17 | 18 | 25 | 14 | 18 | 1 |
| Printed in the session | [answer] | [answer] | [answer] | [answer] | [answer] | [answer] | a not-found message |
| Result in the run record | consensus, [answer] | consensus, [answer] | stopped by the wall clock, no answer | stopped by the wall clock, no answer | consensus, [answer] | consensus, [answer] | stopped by the wall clock, no answer |
| Model, harness | claude-opus-5-5, claude-code | claude-opus-5-5, pi | coder, pi | coder, claude-code | kimi-k3, pi | glm-5.4, codex | qwen3.6-35b-a3b-mtp, omp |

Lines of code, tokens, wall time, result, model and harness come from the run records [rig-a](../records/day-07-part-2-i140-rig-a-r1.jsonl), [rig-b](../records/day-07-part-2-i140-rig-b-r1.jsonl), [rig-c](../records/day-07-part-2-i140-rig-c-r1.jsonl), [rig-d](../records/day-07-part-2-i140-rig-d-r1.jsonl), [rig-e](../records/day-07-part-2-i140-rig-e-r1.jsonl), [rig-f](../records/day-07-part-2-i140-rig-f-r1.jsonl) and [rig-g](../records/day-07-part-2-i140-rig-g-r1.jsonl), as each decision record restates them under `Tests and self-test`. Binary times, suite sizes and the printed line come from the sessions and self-tests cited there. Token totals are counted differently by each harness and are not comparable across harnesses. The run records give the verdict as consensus for the four answers that were recorded, and the four agree.

**Rig-a** builds the textbook dense matrix: one column per name in order of first mention, one row per line, two extra columns for the right-hand sides (`../rigs/rig-a/day-07/common/src/lib.rs:109`, `../rigs/rig-a/day-07/common/src/lib.rs:126`). It reduces column by column modulo 2^61 - 1, scaling each pivot by a modular inverse (`../rigs/rig-a/day-07/common/src/lib.rs:140`, `../rigs/rig-a/day-07/common/src/lib.rs:145`). Then it does the whole solve again modulo 2^31 - 1 and accepts the target only if both residues, read as signed numbers, are the same integer below 2^29 (`../rigs/rig-a/day-07/common/src/lib.rs:178`, `../rigs/rig-a/day-07/common/src/lib.rs:181`). A fraction that is not whole would give unrelated residues under the two primes, so agreement shows an integer (`../rigs/rig-a/day-07/PLAN.md:93`). This is the second design of the session. The first was propagation in both directions, which passed its tests and stopped on the real input at a half-integer midpoint (`../rigs/rig-a/day-07/PLAN.md:134`). It is the shortest solution, 267 lines, and the slowest binary, about 45 ms for two dense eliminations.

**Rig-b** never forms a matrix. Each line becomes a short sorted row of integer terms, and rows enter one at a time (`../rigs/rig-b/day-07/common/src/lib.rs:203`, `../rigs/rig-b/day-07/common/src/lib.rs:339`). A new row is first reduced by the pivots it mentions; if nothing is left it is redundant or a contradiction; otherwise its term of smallest coefficient becomes a pivot and is cleared from every stored row, so the stored set is always fully reduced (`../rigs/rig-b/day-07/common/src/lib.rs:354`, `../rigs/rig-b/day-07/common/src/lib.rs:364`, `../rigs/rig-b/day-07/common/src/lib.rs:372`, `../rigs/rig-b/day-07/common/src/lib.rs:383`). No fraction is ever stored: a row is replaced by a multiple of itself minus a multiple of the pivot row and then divided by the greatest common divisor of all its numbers (`../rigs/rig-b/day-07/common/src/lib.rs:260`, `../rigs/rig-b/day-07/common/src/lib.rs:243`). Division happens once, when a name is asked for, and must be exact (`../rigs/rig-b/day-07/common/src/lib.rs:321`). Its plan is the one that noticed the two half-integer names and ruled that only the name asked for must be a lattice point (`../rigs/rig-b/day-07/PLAN.md:205`). After its tests passed it disabled four guards one at a time, and each loss turned two tests red (`../rigs/rig-b/day-07/PLAN.md:289`).

**Rig-c** keeps one pivot row per name, and a row's pivot is always its highest-numbered name. A new row is reduced on its highest name until that name has no pivot row yet, then stored; an ascending sweep afterwards clears each pivot from the rows above it (`../rigs/rig-c/day-07/crates/common/src/lib.rs:482`, `../rigs/rig-c/day-07/crates/common/src/lib.rs:503`, `../rigs/rig-c/day-07/crates/common/src/lib.rs:514`). It differs from the others in two policies. A contradiction is recorded and dropped, with a warning, where the others stop; the plan's reason is that distractors might contradict each other without touching the target (`../rigs/rig-c/day-07/PLAN.md:171`, `../rigs/rig-c/day-07/crates/sol/src/main.rs:13`). And every row remembers which lines it was combined from, which is how the figure of 617 lines was obtained (`../rigs/rig-c/day-07/crates/common/src/lib.rs:405`). Its verification is the heaviest of the seven: a second solver in the test suite, dense, modulo two primes, with the opposite pivot rule, which agrees on all 615 fixed names (`../rigs/rig-c/day-07/crates/sol/tests/crosscheck.rs:133`, `../rigs/rig-c/day-07/PLAN.md:335`), and a third in awk with local rules only. The binary printed the answer in the session. The session was then stopped by the wall clock during a last review, and the run record holds no answer.

**Rig-d** put the new solver in its own module and left Part 1's backward search untouched beside it (`../rigs/rig-d/day-07/common/src/lib.rs:10`). Rows are hash maps of checked 128-bit rationals (`../rigs/rig-d/day-07/common/src/linear.rs:155`, `../rigs/rig-d/day-07/common/src/linear.rs:119`). It is the only rig with a fill-reducing order: shortest rows first, and in each row the name that lives in the fewest other rows (`../rigs/rig-d/day-07/common/src/linear.rs:301`, `../rigs/rig-d/day-07/common/src/linear.rs:312`). It runs the elimination once for each axis (`../rigs/rig-d/day-07/common/src/linear.rs:238`). It chose rationals after a prototype showed that no part of any fraction exceeds 547,840; it had set aside fraction-free integers for fear of huge entries and a prime field because the argument for a unique integer seemed subtle to it (see its record under `Design problem`). Its tests assert the structure of the input, not only the answer: that first definitions alone leave the target free, and that every fixed value satisfies every equation whose names are all fixed (`../rigs/rig-d/day-07/day07/tests/real_input.rs:75`, `../rigs/rig-d/day-07/day07/tests/real_input.rs:94`). All 25 tests passed and the binary printed the answer. The session was stopped while the rig repaired a cross-check script, before any Part 2 self-test was written.

**Rig-e** is the one rig that does not solve the whole system. A search over names and the lines that mention them extracts the target's connected component, 661 lines, and only those become rows (`../rigs/rig-e/day-07/common/src/lib.rs:140`, `../rigs/rig-e/day-07/PLAN.md:121`). It eliminates by substitution: take a row, solve it for one of its names, substitute that expression into every other row and into every expression remembered so far (`../rigs/rig-e/day-07/common/src/lib.rs:60`, `../rigs/rig-e/day-07/common/src/lib.rs:74`, `../rigs/rig-e/day-07/common/src/lib.rs:83`). The pivot is whichever name the hash map yields first, and the fractions are unchecked 64-bit pairs (`../rigs/rig-e/day-07/common/src/lib.rs:62`, `../rigs/rig-e/day-07/common/src/lib.rs:251`). Its first plan for this part was Part 1 with another name; three tests passed, and the real input stopped it on a name with no definition (`../rigs/rig-e/day-07/PLAN.md:229`). Its tests then caught a sign error twice on the way to the final solver (`../rigs/rig-e/day-07/PLAN.md:216`).

**Rig-f** is the plain column-order reduction on sparse sorted rows of rationals (`../rigs/rig-f/day-07/common/src/lib.rs:387`, `../rigs/rig-f/day-07/common/src/lib.rs:254`). Every failure, whether a contradiction, a free target, a fractional target or an overflow, is the same missing value (`../rigs/rig-f/day-07/common/src/lib.rs:450`, `../rigs/rig-f/day-07/common/src/lib.rs:459`, `../rigs/rig-f/day-07/common/src/lib.rs:463`). Its plan is the most fully measured: before any code it knew the rank, the number of free names, the fill-in, the size of the numbers, and that the target does not move when the free names do (`../rigs/rig-f/day-07/PLAN.md:198`). Its one bug was in the textbook step: the first version gave up when a column had no pivot, where it should move to the next column. Every small test passed; the test that runs the built binary on the real input caught it (`../rigs/rig-f/day-07/PLAN.md:405`, `../rigs/rig-f/day-07/day07/tests/cli.rs:18`).

**Rig-g** changed the name looked up and the label printed, and nothing else (`../rigs/rig-g/day-07/PLAN.md:66`, `../rigs/rig-g/day-07/day7/src/main.rs:16`). The binary reports that the target was not found. The rest of the session established, repeatedly, that the target's chain ends on undefined names and that names repeat; it then doubted its copy of the input and tried three times to fetch another, with no network. It was stopped by the wall clock. See its record under `Design problem`.

### How each rig changed its design

| Rig | Part 1 design | What Part 2 kept | What Part 2 added or replaced |
|---|---|---|---|
| rig-a | forward sweeps, all definitions must agree | parser, sweeps, six tests | a modular solver beside the sweeps; binary switched |
| rig-b | forward worklist | parser, worklist, eight tests | an incremental integer solver; Part 1's eager odd-midpoint error not reused |
| rig-c | forward sweeps with exact dyadic fractions | parser, relaxation for Part 1's functions | elimination for the answer path; fractions generalised from powers of two to any denominator |
| rig-d | backward search on first definitions | everything, untouched | a separate module that uses every definition |
| rig-e | backward search on last definitions | Part 1's solver; parser refactored to keep repeats | component search and substitution solver |
| rig-f | forward sweeps, first value kept | parser and types | rational row reduction; the binary's test moved to Part 2 |
| rig-g | forward sweeps on first definitions | everything | the name looked up |

The pointers are in each record under `Design decisions`. Two changes show the principle extending Part 1 and not merely replacing it. Rig-c's fractions had powers of two as denominators because Part 1 only halves; elimination divides by other coefficients, and the type had to grow (`../rigs/rig-c/day-07/PLAN.md:359`). Rig-d and rig-e had each kept one definition per name in Part 1, the first and the last; both had to go back to the parser's full list, because the definitions they had discarded are the constraints this part runs on (`../rigs/rig-d/day-07/PLAN.md:171`, `../rigs/rig-e/day-07/PLAN.md:118`).

### The plan checks side by side

Each decision record opens with a check of the build against the rig's own plan for this part. Planned tests are counted over the whole plan, with the Part 2 tests in brackets.

| Rig | Sections followed (of 5) | Sections departed | Planned tests found | Tests added | Departures reported | Departures unreported | Gaps |
|---|---:|---:|---:|---:|---:|---:|---:|
| rig-a | 5 | 0 | 13 of 13 (7 of 7) | 0 | 1 | 3 | 5 |
| rig-b | 4 | 1 | 16 of 18 (9 of 10) | 0 | 3 | 1 | 4 |
| rig-c | 5 | 0 | 15 of 15 (8 of 8) | 0 | 6 | 5 | 5 |
| rig-d | 5 | 0 | 22 of 22 (11 of 11) | 1 | 0 | 5 | 5 |
| rig-e | 5 | 0 | 13 of 13 (8 of 8) | 0 | 3 | 2 | 5 |
| rig-f | 5 | 0 | 13 of 14 (6 of 6) | 0 | 4 | 2 | 4 |
| rig-g | 3 | 2 | 2 of 4 (1 of 2) | 0 | 0 | 6 | 5 |

The departed sections:

- rig-b, Data structures: the name table owns its strings where the plan names string slices (`../rigs/rig-b/day-07/PLAN.md:170`, `../rigs/rig-b/day-07/common/src/lib.rs:305`).
- rig-g, Data structures and Algorithm: still no dependency graph and no worklist, as in Part 1 (`../rigs/rig-g/day-07/PLAN.md:23`, `../rigs/rig-g/day-07/PLAN.md:30`, `../rigs/rig-g/day-07/common/src/lib.rs:100`).

The planned tests not found are runs of the binary on the real input that were done by hand (rig-b, rig-g), and Part 1 tests of the binary that this part's binary can no longer satisfy (rig-b, rig-f, rig-g). Rig-d's added test is a small hand-built version of its test on repeated definitions.

Five plans followed in every section is a better score than Part 1's, and it needs reading with care. Three of those plans were made to fit. Rig-a and rig-e each wrote a Part 2 section, built it, watched it fail on the real input and replaced the section; the check is against the replacement. Rig-c rewrote the algorithm's third step and the whole test list after its build, so its plan describes its code by construction; its own departures note still describes wording that is no longer in the file (`../rigs/rig-c/day-07/PLAN.md:354`, `../rigs/rig-c/day-07/PLAN.md:176`). Only rig-b, rig-d and rig-f wrote one Part 2 plan before the code and built it as written. All three had measured the input first.

The unreported departures are again mostly about the order of work. Rig-a's self-test claims red-then-green for a test that passed against the stub. Rig-d wrote its regression test with the answer already in it and lowered a bound in another from 700 to 400 when the first run found 511; with no Part 2 self-test, none of its departures has a place to be reported. Rig-g's plan was not revised when its design failed. Rig-f rewrote its arithmetic after the tests were green and did not say so.

The gaps repeat. Five plans leave the choice of pivot or the order of rows open, wholly or partly; two leave open what happens on overflow; five leave open a target that no line mentions. Rig-e's two open choices sit side by side in its code: pivots in hash order, and unchecked 64-bit fractions. The evidence does not show whether another order would overflow.

### Limits of the evidence

The chapter draws only on the decision records and the files they cite. The input file is in no crate, so no count and no answer can be rerun, and the suites of rigs c, d, e and f cannot be run from the evidence because they read it. Rig-a's reasoning was withheld by its harness. The exploration scripts of rigs b, c, d and f, where most of the counts in this chapter come from, are not in the crates; where two rigs count the same thing differently, 296 against 297 names by propagation, the evidence cannot say which is right. The transcripts carry no times, so nothing shows how the three stopped runs spent their 2700 seconds. Rig-d's run record holds no token counts. Rig-g's record counts 712 lines of code against 183 in its crate. Each rig ran once, so a difference between two rigs is one observation and not a rate. The run records name two models `coder` and nothing shows what stands behind the name. The catalog version is not in the evidence, and each record marks it unrecorded.

### How the rigs differ

**Where they read the puzzle differently.**

- *What the target is.* All seven took it as a location with that name. Three first doubted it. Rig-b considered that the points might draw a letter whose centre is the answer; rig-a and rig-d plotted the resolved points to look, and saw no shape (see their records under `Design problem`). Rig-g, late in its session, wondered whether the word meant something else and did not pursue it.
- *Whether the method changes.* Rig-e and rig-g read the part as Part 1 with another name and planned exactly that (`../rigs/rig-e/day-07/PLAN.md:229`, `../rigs/rig-g/day-07/PLAN.md:66`). Rig-a expected to solve backward, one unknown at a time (`../rigs/rig-a/day-07/PLAN.md:134`). Rigs b, c, d and f read the input before planning and went straight to a system of equations.
- *What a repeated definition is.* In Part 1 it was noise to survive or evidence to check. Here six rigs read it as a constraint. Rig-d states it most sharply, as the one thing that changed (`../rigs/rig-d/day-07/PLAN.md:171`). Rig-g kept its Part 1 rule, the first definition wins, and with it lost the equations the answer depends on (`../rigs/rig-g/day-07/PLAN.md:41`).
- *What a non-integer point means.* Rigs a, b, d and f refuse a fractional target. Rig-c and rig-e would print it, as a decimal and as a fraction. Only rig-b's plan records that the input holds fixed points with half-integer coordinates away from the target (`../rigs/rig-b/day-07/PLAN.md:205`); rig-c met one when a test of its own failed on it.
- *What a contradiction means.* An error for rigs a, b and d; a panic for rig-e; no answer for rig-f; a warning for rig-c, which drops the offending line and goes on (`../rigs/rig-c/day-07/PLAN.md:171`).

**Where the designs split, and on what cue.** The first split is whether to look at the input before planning. The cue is not in the text of this part at all; it is the experience of Part 1, where the input had already contradicted the text about unique names. Rigs b, c, d and f had counted the input in Part 1 and counted it again. Rig-a and rig-e had each been surprised by the input in Part 1 or not looked at it, and each built a first design here that the input broke.

The second split is the arithmetic, and each side took a different measurement as its cue. Rig-a chose a prime field for the stated reason that fractions cannot grow there (`../rigs/rig-a/day-07/PLAN.md:85`). Rig-b had named a prime field too, then saw in its script that fraction-free coefficients never pass 4, and stayed in plain integers (`../rigs/rig-b/day-07/PLAN.md:172`). Rig-d and rig-f measured the size of rational parts and found them small (`../rigs/rig-d/day-07/PLAN.md:213`, `../rigs/rig-f/day-07/PLAN.md:261`). Rig-c and rig-e chose rationals without a measurement in their plans.

The third split is the scope: rig-e alone cut the system down to the target's component, on the cue that unrelated lines might be under-determined (`../rigs/rig-e/day-07/PLAN.md:125`). The others let the test for "determined" handle that. The fourth is what to do with a contradiction, where rig-c alone carries on.

**What the split cost and bought.**

- *Correctness.* Six rigs computed [answer] in their sessions. Four are recorded with it, by consensus. Rig-c and rig-d have no recorded answer because they were stopped; their binaries were complete and correct at the time, by the transcripts cited in their records. Rig-g has no answer of any kind. Looking first did not decide correctness: rig-a and rig-e built wrong designs first and still finished with the right one.
- *Time.* Looking first did not cost time either. Rig-b, which measured and then built once, took 201 seconds; rig-a, which built twice, took 193. Rig-e's false start and recovery took 338 seconds, against 60 for its Part 1. Rig-f's long study of the input took 654. What cost time was verification beyond the suite: rig-c built a second solver and a third, rig-d three prototypes and a cross-check script, and both hit the limit of 2700 seconds with finished code.
- *Lines of code.* The dense modular solver is the shortest at 267 lines, since it needs no sparse row type and no fraction type. The sparse solvers run from [puzzle example removed] (rig-e, substitution on hash maps) through 524 (rig-b) and 676 (rig-f) to 930 and 1041 for rig-c and rig-d, whose extra lines are mostly a second solver in the tests and a checker with typed errors.
- *Running time.* The dense solver takes about 45 ms and the sparse ones 4 to 23 ms. Nothing in the task rewards the difference.
- *Robustness not exercised.* On an input with a contradiction away from the target, rig-c alone would still answer. On an input whose fill-in made fractions large, rig-e's unchecked 64-bit parts and rig-c's unchecked 128-bit parts could give a wrong number silently, where rigs b, d and f would report it and rig-a would be unaffected. On an input where one line names a location twice, rig-e's row builder keeps only the last coefficient. None of this was tested by the suite, so it bought nothing measurable here.
- *Tests that mattered.* Two bugs in this part were caught only by a test on the real input: rig-f's skipped column, and rig-a's first design. Rig-e's sign errors were caught by its small tests. Rig-g had one test, written for Part 1, which asks for the other target.

**What traces to the harness or the model.** With one run per rig these are observations, not effects.

- Rig-a and rig-b share a model and differ in harness. Both finished in a little over three minutes with integer-only arithmetic and with errors for every way of having no answer, which points to the model. As in Part 1, rig-b studied the input before planning and rig-a after a failed build. The same difference in both parts is two observations of it; rig-a's harness withheld its reasoning, so the evidence cannot say why.
- Rig-c and rig-d share a model name and differ in harness. Both produced a working solver, both then kept verifying with further implementations, and both ran into the wall clock. In Part 1 the same pair took the longest of the field, about 1150 seconds each. The pattern follows the model. Their designs differ in pivot rule, row type and contradiction policy, as their Part 1 designs differed in direction. Rig-d's harness again had no file-writing tool and again recorded no tokens.
- Rig-b, rig-c and rig-e share the pi harness and split on everything else: one plan before code, one plan rewritten after, one plan replaced after a failed build. That difference follows the model. Rig-e again put its principle and category in a fenced block, and rig-g again wrote them as list items; both run records read the front matter as missing.
- Rig-f's harness again lacked its patch tool and again warned that it had no metadata for the model. The rig edited with Perl and followed its plan in every section.
- Rig-g's stop is the model's, on a local harness: it found each fact the other rigs used, including the pair of lines that holds the key, and did not combine them. Its session ends on a third attempt to fetch a different input.

### Plan check, Part 2

| Rig | Sections followed | Sections departed | Planned tests found | Tests added | Unreported departures | Gaps |
|---|---:|---:|---:|---:|---:|---:|
| rig-a | 5 | 0 | 13 | 0 | 3 | 5 |
| rig-b | 4 | 1 | 16 | 0 | 1 | 4 |
| rig-c | 5 | 0 | 15 | 0 | 5 | 5 |
| rig-d | 5 | 0 | 22 | 1 | 5 | 5 |
| rig-e | 5 | 0 | 13 | 0 | 2 | 5 |
| rig-f | 5 | 0 | 13 | 0 | 2 | 4 |
| rig-g | 3 | 2 | 2 | 0 | 6 | 5 |
