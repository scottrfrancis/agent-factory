# Day 9: Peaceful Parlor

## Part 1

### The design problem

The input is a rectangular board of cells, 140 by 140 in the real case. Each cell is an obstruction, a trace whose shape is given, or a damaged trace whose shape is unknown. A trace joins exactly two of its four sides, which gives six shapes. Two neighbouring cells are joined only when both point at each other, and nothing joins across an obstruction or off the board. The task is to fix every damaged trace whose shape these rules force, and then to total a price over all fixed traces. A shape has a base price, and the position factor is 1, plus the row, plus [puzzle example removed] times the column. Four rigs took the problem, and the figures below come from their decision records: [rig-a](../rigs/rig-a/day-09/DECISION.md), [rig-b](../rigs/rig-b/day-09/DECISION.md), [rig-e](../rigs/rig-e/day-09/DECISION.md) and [rig-f](../rigs/rig-f/day-09/DECISION.md). All four print [answer].

A designer faces these forces.

- **What "forced" means.** A cell can be forced locally, by what its neighbours already say. It can also be forced globally, by being the same in every valid completion of the whole board. The two readings give different totals. A trial-and-error check on the real board fixes 228 more cells than local propagation does, and on the large example it fixes 8 cells that the example's own deduced board leaves unknown (`../rigs/rig-b/day-09/DECISION.md`, `Alternatives`; `../rigs/rig-b/day-09/TRANSCRIPT.md` entries T44 and T48). A complete enumeration agrees: the large example has 96 completions and 8 cells forced across all of them, and the small example has 7 completions and none (`../rigs/rig-f/day-09/TRANSCRIPT.md` T88). So the examples, not the cost, decide the meaning.
- **Cascades.** Fixing one cell can fix the next, so one pass over the board is not enough (`../rigs/rig-b/day-09/PLAN.md:20`, `../rigs/rig-e/day-09/PLAN.md:87`).
- **Which neighbours count.** A rule can read only neighbours already decided, or the whole set of shapes a damaged neighbour still allows. The second is stronger on paper. On the real board and on both examples the two give the same total (`../rigs/rig-f/day-09/TRANSCRIPT.md` T84).
- **Size.** The board has 19,600 cells (`../rigs/rig-a/day-09/PLAN.md:31`). Of them 13,157 are damaged, and 1,881 stay unknown after propagation (`../rigs/rig-b/day-09/TRANSCRIPT.md` T44, T60). No method in the table below is slow on this.
- **The orientation of the factor.** The row adds 1 per step and the column adds [puzzle example removed], and one worked example is three cells wide, so a swap shows (`../rigs/rig-a/day-09/PLAN.md:68-70`). Totals pass 32 bits (`../rigs/rig-b/day-09/PLAN.md:72-74`).
- **Cases the examples leave out.** Given traces that contradict their neighbours, a board of one damaged cell, ragged rows, CRLF line endings and a blank line inside the board.

Four designs are realistic. Write C for the number of cells and S for the number of shapes, here 6.

| Design | What it does | Time | Weak point |
|---|---|---|---|
| Local rule on decided neighbours | Read the four sides of a damaged cell as linked, not linked or open. Fix the cell when two are linked or two are not. Repeat from a queue | O(C), each cell fixed once | Ignores what a damaged neighbour's shapes have in common |
| Candidate sets and arc consistency | Keep the set of live shapes per cell. A neighbour's set forbids a side if no live shape points back and requires it if every live shape does. Repeat from a queue | O(C x S x 4 x S) at worst, since a set shrinks at most S times | More state for the same result on this input |
| One-step lookahead | For each unknown cell and each shape, assume it, propagate, and drop the shape if a contradiction follows | One propagation per cell and shape; the throwaway test took 3.9 s in a debug build (`../rigs/rig-b/day-09/TRANSCRIPT.md` T44) | Answers a different question and gives a different total |
| Complete search | Enumerate or count completions, or reduce to a flow over the bipartite grid, and keep the cells that agree everywhere | Exponential in the worst case. The unknown cells fall into 226 components, the largest of 67 cells (`../rigs/rig-f/day-09/TRANSCRIPT.md` T82) | Also the wrong question here |

What decides between them is the examples. The deduced boards printed for two examples are produced by the first two designs and not by the last two. Cost does not separate any of them at this size.

```mermaid
flowchart LR
  I["input: board text, one line per row"] --> P["parse: obstruction, given shape or unknown"]
  P --> Q["queue of unknown cells"]
  Q --> R["propagate: fix a cell when its sides force one shape"]
  R --> F["fixpoint: no cell changes"]
  F --> S["sum base price x (1 + row + [puzzle example removed] x column) over fixed cells"]
  S --> O["print [answer]"]
```

### The principle: propagate constraints to a fixpoint

A **constraint satisfaction problem** has variables, a set of allowed values for each (its **domain**), and constraints between variables. **Arc consistency** removes a value from a variable's domain when some neighbouring variable has no value that goes with it. Removing a value can strip support from another variable, so the process repeats until nothing is removed. The state it stops in is the **fixpoint**. Three properties follow.

- **Sound.** A value is removed only if it cannot appear in any complete solution. A variable left with one value is therefore truly forced.
- **Order does not matter.** Domains only shrink, so every order of work reaches the same fixpoint.
- **Incomplete.** A variable left with several values may still be forced by an argument that looks at the whole board. The fixpoint is what the local rules deduce, not what a search would deduce.

The standard driver is a **worklist**, a queue of variables to revise. Seed it with every variable. Pop one, revise its domain against its neighbours, and if the domain shrank, queue its neighbours that are not already queued. Each domain has at most S values and so shrinks at most S times, and each shrink queues at most four neighbours, so the work is linear in the number of cells.

**Worked example.** Take a board two rows by three columns, every cell damaged. The shapes are `|`, `-`, `F`, `7`, `L` and `J`. The queue starts in reading order.

| Pop | Cell | Sides that are forbidden or required | Live shapes | Result |
|---:|---|---|---|---|
| 1 | row 0, col 0 | up and left are off the board | `F` | fixed as `F` |
| 2 | row 0, col 1 | up is off; left now required by `F`; right open | `-` or `7` | stays open |
| 3 | row 0, col 2 | up and right are off | `7` | fixed as `7`; row 0, col 1 is queued again |
| 4 | row 1, col 0 | down and left are off; up required by `F` | `L` | fixed as `L` |
| 5 | row 1, col 1 | down is off; left required by `L`; up open | `-` or `J` | stays open |
| 6 | row 1, col 2 | down and right are off; up required by `7` | `J` | fixed as `J`; row 1, col 1 is queued |
| 7 | row 0, col 1 | left required by `F`, right required by `7` | `-` | fixed as `-` |
| 8 | row 1, col 1 | left required by `L`, right required by `J`, up forbidden by `-` | `-` | fixed as `-` |

The board becomes `F-7` over `L-J`. The price is 5 x 1, plus 3 x 1001, plus 7 x 2001, plus 11 x 2, plus 3 x 1002, plus 13 x 2002, which is 46069. There are 8 pops for 6 cells. Running the same board through rig-b's library gives the same board and total.

```mermaid
stateDiagram-v2
  [*] --> AllSix: unknown cell
  AllSix --> Fewer: a side is forbidden or required
  Fewer --> Fewer: another neighbour decides
  Fewer --> One: exactly one shape left
  Fewer --> Empty: no shape left
  AllSix --> One: two sides force one shape
  One --> [*]: priced
  Empty --> [*]: contradiction
```

**Cost.** The loop pops a cell for the seed and once more for each time a neighbour's decision queues it. Each cell is decided at most once and each decision queues at most four cells, so the pops number at most the seed plus four per decided cell. On the real board that is under 100,000 pops, and every pop reads four sides and filters six shapes. All four binaries run in a few milliseconds (see the table below).

[Day 7](day-07.md) is the nearest earlier chapter. It shares the category constraint solving and the same loop: a set of known values grows until no rule can add to it, and the stopping state does not depend on the order of work. The difference is the direction. Day 7 adds facts; this part removes possibilities. [Day 5](day-05.md), Part 2, closes a finite set of states with a worklist, the same driver on a different object. [Day 3](day-03.md) is the other chapter on a board of cells, and there the cost came from enumerating corners, not from propagating.

### How the puzzle poses it

The puzzle describes the six shapes and the rule that links must agree, then walks one small board through its deductions. It prints three worked boards and, for two of them, the board after every forced cell is fixed. It gives the price rule with a one-cell example on a board 26 cells tall and 3 wide.

- The rule that links must agree is the constraint. It makes a cell's four sides depend on its neighbours' sides.
- The walkthrough's wording, a cell fixed because its neighbours leave no other choice, is the cue for local propagation. Rig-b took it from there (`../rigs/rig-b/day-09/PLAN.md:20-28`, `../rigs/rig-b/day-09/TRANSCRIPT.md` T4).
- The two printed deduced boards are the oracle for what "forced" means. Four rigs test against them. Rig-b and rig-f ran the stronger reading against them and dropped it, and rig-e reasoned about it and kept the local rule (`../rigs/rig-b/day-09/TRANSCRIPT.md` T49, `../rigs/rig-f/day-09/TRANSCRIPT.md` T90, `../rigs/rig-e/day-09/TRANSCRIPT.md` T6).
- The 26 by 3 example fixes the position factor's orientation and is tested as a unit (`../rigs/rig-b/day-09/common/tests/examples.rs:44`, `../rigs/rig-e/day-09/common/tests/examples.rs:96`).
- The real board is larger than every example, and the library functions take the board text, so tests reach the same code as the binary (`../rigs/rig-f/day-09/PLAN.md:40-42`).

What the puzzle does not say is what a contradictory board does, or what a blank line in the board means.

### Four designs, one fixpoint

All four rigs built a worklist propagation. They split on what a cell remembers and on how the code fails.

```mermaid
flowchart TD
  Q0["worklist propagation to a fixpoint"] --> Q1{"What does a damaged cell read from a neighbour?"}
  Q1 -- "its live shapes" --> Q2{"How is a cell stored?"}
  Q1 -- "only its decided shape" --> Q3{"How does a failure show?"}
  Q2 -- "six-bit mask per cell, a vector of vectors of options" --> A["rig-a: no value means failure"]
  Q2 -- "six-bit mask per cell, flat vector, wall sentinel" --> F["rig-f: typed error"]
  Q3 -- "an error value and a message" --> B["rig-b: contradictions are errors"]
  Q3 -- "nothing; a cell with no shape stays unknown" --> E["rig-e: contradictions pass silently"]
```

**Rig-a** keeps a six-bit mask of live shapes per cell, with `None` for a wall. A neighbour's constraint is the set of values its domain gives for the facing bit, "absent" or "present", and a shape survives only if the neighbour allows its value (`../rigs/rig-a/day-09/PLAN.md:36-50`, `../rigs/rig-a/day-09/common/src/lib.rs:49-58`). The queue carries an in-queue grid. The cost argument is that a domain has six shapes and shrinks at most six times (`../rigs/rig-a/day-09/PLAN.md:57-58`). Its tests compare the whole deduced board of two examples, not only the totals, to show that arc consistency alone yields what the puzzle shows (`../rigs/rig-a/day-09/PLAN.md:77-80`). Its plan names no alternative.

**Rig-b** stores each trace as a four-bit mask in an enum and reads the four sides of an unknown cell as on, off or open. Two on sides fix the cell to those two, and two off sides fix it to the other two (`../rigs/rig-b/day-09/PLAN.md:15-28`, `../rigs/rig-b/day-09/common/src/lib.rs:140-163`). Its plan argues that, with every shape made of two sides, domain arc consistency forces nothing more (`../rigs/rig-b/day-09/PLAN.md:22-26`). It is the only rig to build a lookahead, as a throwaway test, to learn which reading of "deduce" is meant. Errors are values, and the binary writes a message to stderr (`../rigs/rig-b/day-09/day09/src/main.rs:11-19`).

**Rig-e** uses the same decided-neighbour rule in a different form: a direction is required when a decided neighbour points back, forbidden when the neighbour is a wall, off the board, or a decided trace that does not point back, and the candidate shapes are those that fit (`../rigs/rig-e/day-09/PLAN.md:22-27`, `../rigs/rig-e/day-09/common/src/lib.rs:181-205`). It leaves a cell with no candidate undecided and never checks given traces against each other (`../rigs/rig-e/day-09/common/src/lib.rs:204`). It also has the largest suite, 20 tests, including rule tests for each kind of forcing (`../rigs/rig-e/day-09/common/tests/rules.rs:17-59`).

**Rig-f** stores a candidate mask per cell in a flat vector with `0xFF` for a wall, and reads a neighbour's union and intersection of live shapes. A direction is forbidden when the union lacks the back-connection and required when the intersection has it (`../rigs/rig-f/day-09/common/src/lib.rs:176-190`). A set that empties, or a neighbour already empty, is a contradiction with a typed error (`../rigs/rig-f/day-09/common/src/lib.rs:172-174`, `../rigs/rig-f/day-09/common/src/lib.rs:204-206`). After the first answer it ran a series of experiments on the real board and the examples, and deleted them.

| | rig-a | rig-b | rig-e | rig-f |
|---|---|---|---|---|
| Principle, in the rig's words | arc consistency (constraint propagation to a fixpoint) | constraint propagation to a fixpoint (arc consistency) | constraint propagation to a local fixpoint | constraint propagation (arc consistency) |
| Category | constraint solving | constraint solving | constraint solving | constraint solving |
| Cell state | six-bit mask, `Option` for a wall | four-bit shape in an enum | enum, shape as `Option` | six-bit mask, wall sentinel |
| Neighbour read | live shapes | decided shape | decided shape | live shapes, union and intersection |
| Queue | queue with in-queue grid | queue of unknown cells | queue with in-queue grid | queue with in-queue flags |
| Bad board | no value, exit 1 | error value, message, exit 1 | cell stays unknown, no check | typed error, exit 1 |
| Cost, from the plan | at most 6 shrinks per cell, linear | each cell fixed once, linear | linear in cells, O(1) each | O(rows x cols x 6 x 4 x 6) |
| Plan pointer | `../rigs/rig-a/day-09/PLAN.md:57` | `../rigs/rig-b/day-09/PLAN.md:69` | `../rigs/rig-e/day-09/PLAN.md:65` | `../rigs/rig-f/day-09/PLAN.md:77` |
| Alternative named | none for Part 1 | global flow, lookahead, domain arc consistency | domain arc consistency, global, full rescan | complete search, known-only rule |
| Lines of code | 160 | 327 | 455 | 370 |
| Tokens, total | 89,244 | 526,101 | 378,904 | 2,171,224 |
| Tokens, output | 7,907 | 31,425 | 23,770 | 76,212 |
| Wall time (s) | 75.8 | 296.9 | 247.9 | 457.8 |
| Tool calls | 9 | 20 | 23 | 36 |
| Binary time, self-test | about 0.02 s (`../rigs/rig-a/day-09/PLAN.md:84`) | about 2 ms bare, 54 ms through cargo | about 22 ms through cargo | about 5 ms bare, 0.28 s through cargo |
| Tests in the suite | 9 (Part 1) | 17 | 20 | 13 |
| Second implementation as a check | none | throwaway lookahead | none | throwaway enumeration, components, known-only rule |
| Printed | [answer] | [answer] | [answer] | [answer] |
| Result | consensus | consensus | consensus | consensus |
| Model, harness | claude-opus-5-5, claude-code | claude-opus-5-5, pi | kimi-k3, pi | glm-5.4, codex |

Lines of code, tokens, wall time, tool calls, result, model and harness come from the run records [rig-a](../records/day-09-part-1-i214-rig-a-r1.jsonl), [rig-b](../records/day-09-part-1-i214-rig-b-r1.jsonl), [rig-e](../records/day-09-part-1-i214-rig-e-r1.jsonl) and [rig-f](../records/day-09-part-1-i214-rig-f-r1.jsonl), as each decision record restates them under `Tests and self-test`. Binary times and suite sizes come from the self-tests and transcripts cited there. Each harness counts tokens its own way, so totals are not comparable across harnesses. Rig-f's total holds 2,095,012 input tokens, of which the record puts 2,018,880 as cached.

### The plan checks side by side

Each decision record opens with a check of the build against the rig's own plan. A section counts as departed when the code has a type, structure or step that differs from what the section states, even if the behaviour is the same.

| Rig | Sections followed (of 5) | Sections departed | Planned tests found | Tests added | Departures reported | Departures unreported | Gaps |
|---|---:|---:|---:|---:|---:|---:|---:|
| rig-a | 3 | 2 | 7 of 9 | 0 | 0 | 4 | 6 |
| rig-b | 4 | 1 | 12 of 12 | 3 | 3 | 1 | 4 |
| rig-e | 5 | 0 | 9 of 9 | 7 | 0 | 0 | 5 |
| rig-f | 5 | 0 | 9 of 9 | 2 | 1 | 3 | 4 |

Rig-a's two departed sections are small: its cell is an `Option<u8>` where the plan named a `Wall` or `Trace` enum, and its directions are bit constants where the plan named indices with `(d + 2) % 4` (`../rigs/rig-a/day-09/PLAN.md:28-35`, `../rigs/rig-a/day-09/common/src/lib.rs:4-8`, `../rigs/rig-a/day-09/common/src/lib.rs:30`). Its two missing planned tests are binary tests for the first and third boards. Part 2 overwrote their expected totals, so the crate on disk no longer checks the Part 1 totals through the binary (`../rigs/rig-a/day-09/day09/tests/binary.rs:12`, `../rigs/rig-a/day-09/day09/tests/binary.rs:14`). Rig-b's one departed section is its table of direction offsets, replaced by index arithmetic (`../rigs/rig-b/day-09/PLAN.md:51-53`, `../rigs/rig-b/day-09/common/src/lib.rs:119-128`).

Every planned test that exists passes. Rig-f's plan asks for the repaired board of the second example and its test checks the total only (`../rigs/rig-f/day-09/common/src/lib.rs:270-275`). Rigs b, e and f added tests the plan did not name in its Tests section, and each plan defers its list to a `TESTS.md` that is not in the crate, so whether the extras were listed there cannot be checked. Rig-b's self-test names one extra test, the shape-table round trip (`../rigs/rig-b/day-09/PLAN.md:118-119`).

The unreported departures are small.

- rig-a: the cell type, the direction constants, a queue seeded with walls, and the overwritten binary tests.
- rig-b: the offsets table.
- rig-f: the malformed front matter key `+principle` (`../rigs/rig-f/day-09/PLAN.md:2`), diagnostics beyond the one the self-test reports, and the thin second-example test.

The gaps repeat. The plans of rig-e and rig-f leave open how line endings are read, rig-f's leaves open what a blank line does, and rig-a's leaves open what a ragged row does. Rig-b and rig-f settled by experiment whether "deduce" means local or global. Rig-e and rig-b leave given traces that contradict each other unchecked, while rig-f's propagation reports them. None of these gaps touched the result.

### Limits of the evidence

The chapter draws only on the decision records and the files they cite. The input file is in no crate, so no answer can be rerun. Rig-a's crate and transcript are the state after Part 2: its transcript is the Part 2 session, its plan carries a Part 2 section, its binary now prints the Part 2 total, and its thinking entries are all withheld by the harness. Its Part 1 figures come from its plan and the run record, and its Part 1 reasoning is not shown. The plans of rig-b, rig-e and rig-f survive only in their final form, since the transcripts show the writing calls and not the text. `TESTS.md` is in no crate. Rig-b's and rig-f's diagnostics were deleted, so their counts (228 and 8 extra cells, 226 components) rest on transcript output. Each rig ran once, so a difference between two rigs is one observation, not a rate. The catalog version is not in the evidence, and each record marks it unrecorded.

### How the rigs differ

**Where they read the puzzle differently.** On the rule itself, nowhere: all four read the same neighbour constraint and all four print the same total. Rig-b, rig-e and rig-f each doubted at the start whether "forced" meant local or global, and each came down on local (`../rigs/rig-b/day-09/TRANSCRIPT.md` T4, `../rigs/rig-e/day-09/TRANSCRIPT.md` T6, `../rigs/rig-f/day-09/TRANSCRIPT.md` T66). The differences are at the edges.

- *What a damaged cell reads.* Rigs a and f read the neighbour's whole set of live shapes. Rigs b and e read only its decided shape. Rig-b argued in its plan that the two coincide (`../rigs/rig-b/day-09/PLAN.md:22-26`). Rig-f measured it, and found 0 differences on the real board and both examples (`../rigs/rig-f/day-09/TRANSCRIPT.md` T84).
- *Whether bad boards are an error.* Rig-b and rig-f return an error for contradictions. Rig-a stops with no value. Rig-e leaves a cell with no shape unknown and never compares given traces with each other (`../rigs/rig-e/day-09/PLAN.md:84-86`).
- *How strict the input is.* Rigs a, b and e skip blank lines. Rig-f does not, so an extra blank line is a ragged board (`../rigs/rig-a/day-09/common/src/lib.rs:34-36`, `../rigs/rig-b/day-09/common/src/lib.rs:75`, `../rigs/rig-e/day-09/common/src/lib.rs:98`, `../rigs/rig-f/day-09/common/src/lib.rs:103-106`).
- *Whether a stronger method was tried.* Rig-b and rig-f built one as a throwaway and let the examples answer. Rig-e reasoned its way to the same choice and wrote it into the plan (`../rigs/rig-e/day-09/PLAN.md:108-111`). Rig-a's plan names none.

**Where the designs split, and on what cue.** There is no split on the algorithm. The cue that settled it for every rig was the printed deduced boards: a method that reproduces them cell by cell is the one the puzzle means. Below that, two decisions divide the rigs.

- *Domains or decided cells.* The cue for domains is the name of the principle: arc consistency is defined on domains, and rigs a and f built it that way. The cue for decided cells is that every shape has exactly two sides, which makes a side forced only when two sides agree (`../rigs/rig-b/day-09/PLAN.md:22-26`). Neither choice shows on this input.
- *What a failure is.* Rig-b's plan lists contradictions as a named edge case with an error and a test (`../rigs/rig-b/day-09/PLAN.md:88-89`). Rig-e's plan says to leave the cell and not guess (`../rigs/rig-e/day-09/PLAN.md:84-86`).

**What the split cost and bought.**

- *Correctness.* All four answers agree, and every record's verdict is consensus. No decision above could change the answer on this input.
- *Robustness not exercised.* On a board whose given traces conflict, rig-e returns a total as if it were fine, rig-f returns an error and rig-b returns an error only when an unknown cell is caught in the conflict. On a file with CRLF line endings, all four parse it, rigs a and b by trimming and rigs e and f through the standard line splitter. The suites tested only rig-b's CRLF case (`../rigs/rig-b/day-09/common/tests/examples.rs:84`).
- *Lines of code.* Rig-a has 160 lines, rig-b 327, rig-f 370 and rig-e 455. Rig-e's extra lines are its tests: 173 lines in two library test files (`../rigs/rig-e/day-09/common/tests/rules.rs:1-59`, `../rigs/rig-e/day-09/common/tests/examples.rs:1-114`). Rig-f's typed errors and three-case parser add to its count.
- *Time and tokens.* Rig-a finished in 76 seconds with 9 tool calls and 7,907 output tokens. Rig-e took 248 seconds, rig-b 297 seconds with the lookahead experiment, and rig-f 458 seconds. Rig-f's 36 tool calls include several to find a toolchain path and a patch tool, and a long run of experiments after it had the answer (`../rigs/rig-f/day-09/TRANSCRIPT.md` T16, T31, T39, T70 to T98). Its 76,212 output tokens are nearly ten times rig-a's.
- *Running time.* Every binary runs in milliseconds. The choice between domains and decided cells bought nothing visible.
- *Assurance.* Rig-b and rig-f checked the meaning of "deduce" against a stronger method and showed it differs from the puzzle's. Rigs a and e rest on the examples' tests alone.

**What traces to the harness or the model.** With one run per rig these are observations, not effects.

- Rig-a and rig-b share a model and differ in harness. Both name arc consistency as the principle. They differ in how much they built: 160 lines against 327, 9 tests against 17, 76 seconds against 297. Rig-a's harness withheld its reasoning, so the evidence cannot say why it stopped where it did, and that is a harness effect on the record, not on the code.
- Rig-b and rig-e share the pi harness and differ in model. Rig-b read decided neighbours after weighing domains and wrote errors as values. Rig-e read decided neighbours and left contradictions silent. Rig-e's suite is larger and its code longer. So the pi harness does not fix either choice.
- Rig-f's harness had no patch tool on the path and no toolchain on the path, and its first plan write failed (`../rigs/rig-f/day-09/TRANSCRIPT.md` T16, T31). The recovery took a few calls. Its token total is the largest by a factor of four and is counted by a different harness.
- Rig-a's crate is the Part 2 state. That is a property of the evidence, not of the model or the harness, and it touches what the Part 1 record can say about rig-a.

### Plan check, Part 1

| Rig | Sections followed | Sections departed | Planned tests found | Tests added | Unreported departures | Gaps |
|---|---:|---:|---:|---:|---:|---:|
| rig-a | 3 | 2 | 7 | 0 | 4 | 6 |
| rig-b | 4 | 1 | 12 | 4 | 1 | 4 |
| rig-e | 5 | 0 | 9 | 5 | 0 | 5 |
| rig-f | 5 | 0 | 9 | 3 | 3 | 4 |

## Part 2

### The design problem

Part 1 fixed only the damaged cells that the rules force. Part 2 asks for every damaged cell. The finished board must be one closed loop that passes through every cell that is not an obstruction, and it must keep every shape the board already shows. In graph terms the vertices are the non-obstruction cells, the edges join orthogonal neighbours, and the answer is a **Hamiltonian cycle** that agrees with the given shapes. The price is the same sum as before, now over every cell. Five rigs took the problem: [rig-a](../rigs/rig-a/day-09/DECISION.md), [rig-b](../rigs/rig-b/day-09/DECISION.md), [rig-c](../rigs/rig-c/day-09/DECISION.md), [rig-e](../rigs/rig-e/day-09/DECISION.md) and [rig-f](../rigs/rig-f/day-09/DECISION.md). All five print [answer]. Rig-c joins the chapter here: its workspace held no earlier code, so it built both parts at once (`../rigs/rig-c/day-09/DECISION.md`, opening paragraph; `../rigs/rig-c/day-09/TRANSCRIPT.md` T5).

A designer faces these forces.

- **A global condition on a local model.** Every rule of Part 1 looks at one cell and its four neighbours. "One loop" is not local. Two separate rings satisfy every cell's rule and are still wrong (`../rigs/rig-e/day-09/PLAN.md:156-158`, `../rigs/rig-f/day-09/PLAN.md:138-142`). Rig-a states the consequence: reasoning over cell domains cannot see loops (`../rigs/rig-a/day-09/PLAN.md:99-100`).
- **Hardness against the instance.** Hamiltonian cycle is hard in general. The real board has 19,000 non-obstruction cells of which 5,843 carry a shape and 13,157 are damaged (`../rigs/rig-c/day-09/TRANSCRIPT.md` T13). Part 1's rules leave 1,881 cells undecided (`../rigs/rig-c/day-09/TRANSCRIPT.md` T155). A dynamic program over a frontier 140 cells wide, and a reformulation through fully packed loops, were considered and set aside as overkill (`../rigs/rig-c/day-09/TRANSCRIPT.md` T13). Rig-c states the bet: a given shape fixes its own two edges and the cascade does most of the work (`../rigs/rig-c/day-09/TRANSCRIPT.md` T13).
- **Cost per search node.** A search needs two things at every node: to apply a decision with its consequences, and to undo them on failure. Cloning the whole state costs O(cells) per node, about 100 KB in rig-b (`../rigs/rig-b/day-09/PLAN.md:148-149`). A trail of changes costs only what changed (`../rigs/rig-a/day-09/PLAN.md:121-123`, `../rigs/rig-c/day-09/PLAN.md:112-114`).
- **Early loops.** A path that closes into a loop before covering every cell is a dead end. It should be spotted when it forms, in constant time, not by a scan (`../rigs/rig-a/day-09/PLAN.md:111-116`, `../rigs/rig-b/day-09/PLAN.md:141-145`, `../rigs/rig-c/day-09/PLAN.md:108-111`).
- **Uniqueness.** The price is well defined only if the repair is unique. A solver can stop at the first repair, or exhaust the tree and refuse to answer unless there is exactly one (`../rigs/rig-a/day-09/PLAN.md:123-125`, `../rigs/rig-b/day-09/PLAN.md:119-121`).
- **Cases the examples leave out.** A given shape that points at an obstruction or off the board, two closed rings among the given shapes, an odd count of cells (a loop on a grid alternates colours and so needs an even count; `../rigs/rig-b/day-09/PLAN.md:210-212`), a board with no trace cells, and a recursion deep enough to overflow a thread stack.

Four designs are realistic. Write C for the number of cells and E for the number of edges, about 2C.

| Design | What it does | Cost per node | Weak point |
|---|---|---|---|
| Edge variables, trail, path-end data | One tri-state variable per adjacency. Degree rule and a subtour rule run in the propagation. Undo by popping a trail | Work proportional to the edges that changed | Needs a second model beside Part 1's cell model |
| Edge variables, clone, global pruning | The same variables, with a clone per branch and a connectivity or articulation test at each node | O(C) per node for the clone and the test | More work per node, fewer nodes |
| Cell domains, clone, loop pruning | Keep Part 1's shape sets. Propagate arc consistency, then reject a node whose decided cells already close a loop or whose components cannot join | O(C) per node, several scans | Propagation never sees the loop, so the search carries it |
| Frontier dynamic programming | Sweep the board keeping the connectivity pattern of the open path ends | Exponential in the board's width | Not attempted by any rig (`../rigs/rig-c/day-09/TRANSCRIPT.md` T13) |

What decides between them is how much of the loop condition the propagation can express. Edge variables state the degree constraint directly and let a subtour rule fire during propagation. Rig-c's search made zero guesses on the real board (`../rigs/rig-c/day-09/TRANSCRIPT.md` T155). Cell domains see only the shapes a neighbour can take, and rig-e measured that this fixpoint decides exactly the cells Part 1 decided on both worked boards (`../rigs/rig-e/day-09/PLAN.md:179-183`, `../rigs/rig-e/day-09/TRANSCRIPT.md` T65). The run times follow, 3 to 10 ms for the edge designs and 1.2 to 2.3 s for the cell designs (table below).

```mermaid
flowchart LR
  I["input: board text"] --> P["parse: obstruction, given shape, damaged"]
  P --> M["build the model: edge variables or shape sets"]
  M --> G["apply given shapes, seed the queue"]
  G --> R["propagate: degree rule, subtour rule"]
  R --> C{"contradiction?"}
  C -- yes --> U["undo or discard the branch"]
  C -- no --> D{"every cell decided?"}
  D -- no --> B["branch on the most constrained cell, try each choice"]
  B --> R
  U --> B
  D -- yes --> V["verify one cycle covers every cell"]
  V --> S["price: sum base price x (1 + row + [puzzle example removed] x column)"]
  S --> O["print [answer]"]
```

### The principle: propagate, then search, and state the global condition where propagation can use it

A **constraint satisfaction problem** with a **global constraint** adds one condition that no single variable can check. Here that condition is "the chosen edges form one cycle through every vertex". The standard solver combines three things.

1. **Propagation.** Apply the local rules to a fixpoint, as in Part 1. Each rule removes a possibility or fixes a variable, and the fixpoint does not depend on the order of work.
2. **A cheap necessary condition for the global constraint.** It need not be complete. It must reject some doomed partial assignments early and never reject a good one. For a Hamiltonian cycle the **subtour rule** is the classic one: the chosen edges are always disjoint paths, and an edge that joins the two ends of one path would close a loop, which is allowed only when the loop covers every vertex. Connectivity of the not-yet-excluded edges, and the absence of a bridge or articulation point in them, are further necessary conditions, since a Hamiltonian cycle is 2-connected.
3. **Backtracking.** When propagation stalls, pick the variable with the fewest remaining choices, try each, propagate, and undo on failure. This is **maintaining consistency during search**. The tree is complete, so exhausting it proves uniqueness; stopping at the first leaf does not.

The choice of **variables** matters as much as the algorithm. The loop condition is about edges: each vertex has degree two, and path ends are vertices of degree one. If the variables are edges, the degree rule is a counter per vertex, the subtour rule is a lookup of "the other end of this path", and both run inside propagation. If the variables are shapes per cell, the degree is built into the shapes but the paths are invisible until the cells are decided, so the loop test can only run as a scan at a search node.

**Worked example.** A board two rows by four columns, every cell damaged, no obstruction. There are 8 cells and 10 edges, 6 horizontal and 4 vertical. Name a cell by row and column. Each edge is unknown, on or off.

| Step | Rule | Edges decided |
|---:|---|---|
| 1 | A corner has two neighbours, so degree two forces both. Applied to all four corners | (0,0)-(0,1), (0,0)-(1,0), (0,3)-(0,2), (0,3)-(1,3), (1,0)-(1,1), (1,3)-(1,2) are on |
| 2 | Subtour rule. The path (0,1)-(0,0)-(1,0)-(1,1) has its ends adjacent through an unknown edge; joining them would close 4 cells of 8 | (0,1)-(1,1) is off |
| 3 | The same on the right: the path (0,2)-(0,3)-(1,3)-(1,2) | (0,2)-(1,2) is off |
| 4 | Degree rule: (0,1) has one edge on and one unknown left, so the unknown is forced. The same for (1,1) | (0,1)-(0,2) and (1,1)-(1,2) are on |
| 5 | The last edge joins the two paths into a loop that covers all 8 cells, which is allowed | 8 edges on, 2 off |

The board becomes `F--7` over `L--J`. The price is 5 x 1, 3 x 1001, 3 x 2001, 7 x 3001, 11 x 2, 3 x 1002, 3 x 2002 and 13 x 3002, which is 78078. There were no guesses. Without step 2, the cell (0,1) would still have two choices, and a design that cannot apply the subtour rule would have to branch there and find the 4-cell loop by trying it.

```mermaid
flowchart LR
  r0c0["0,0 F"] --- r0c1["0,1 -"]
  r0c1 --- r0c2["0,2 -"]
  r0c2 --- r0c3["0,3 7"]
  r1c0["1,0 L"] --- r1c1["1,1 -"]
  r1c1 --- r1c2["1,2 -"]
  r1c2 --- r1c3["1,3 J"]
  r0c0 --- r1c0
  r0c3 --- r1c3
  r0c1 -. off .- r1c1
  r0c2 -. off .- r1c2
```

**Cost.** Each of the E edges is decided at most once per branch, and each decision queues its two end cells, so one full propagation costs O(E) = O(C) work. Search multiplies this by the number of nodes, and the cost of one node is the cost of undoing it: the changed edges with a trail, the whole state with a clone. On the example above the work is 10 decisions and no node. On the real board it is 39,000 edges (`../rigs/rig-a/day-09/PLAN.md:129-130`) and, in rig-c's run, no node either.

```mermaid
stateDiagram-v2
  [*] --> Unknown: edge between two trace cells
  [*] --> Off: edge facing an obstruction or the border
  Unknown --> On: degree rule forces it, or a branch tries it
  Unknown --> Off: degree rule, subtour rule, or a branch tries it
  On --> Unknown: undo on backtrack
  Off --> Unknown: undo on backtrack
  On --> [*]: loop closed over every cell
  Unknown --> Contradiction: a cell cannot reach degree two
  On --> Contradiction: a third edge, or a short loop
```

[Day 7](day-07.md) is the nearest earlier chapter. It shares the category constraint solving, and its Part 2 asks when an unknown is determined by a set of equations; the common step is that a model is chosen so that the facts the puzzle gives become rules that can fire. [Day 11](day-11.md) files its Part 2 under the same category in the table of contents. The first part of this chapter is the other half of the same idea: a worklist runs local rules to a fixpoint, and Part 2 adds a global rule and a search above it. [Day 10](day-10.md), Part 2, is a search that prunes with an admissible bound; the shared point is that a complete search stays affordable only when a cheap necessary condition cuts the tree.

### How the puzzle poses it

The puzzle repeats the rule that a loop must run through every non-obstruction cell and asks for the shape of every damaged cell. It prints the repaired board for two of its three worked boards, and the third is already a closed ring.

- The one-loop requirement is the global constraint. Rig-b restates it as a Hamiltonian cycle that uses every edge the given shapes imply and no edge they rule out (`../rigs/rig-b/day-09/PLAN.md:114-117`), and rig-c checked on the large worked board that every damaged cell is filled (`../rigs/rig-c/day-09/TRANSCRIPT.md` T13).
- The statement that the answer is unique is the cue for the uniqueness policy. Rig-b writes "find a loop and also prove it is the only one" into its plan (`../rigs/rig-b/day-09/PLAN.md:119-121`) and rig-a requires exactly one (`../rigs/rig-a/day-09/PLAN.md:123-125`). Rigs c, e and f stop at the first repair in the binary.
- The two printed repaired boards are the oracle. Each rig tests its repair cell by cell and its total (`../rigs/rig-a/day-09/common/tests/part2.rs:7-12`, `../rigs/rig-b/day-09/common/tests/part2.rs:16-32`, `../rigs/rig-e/day-09/common/tests/part2.rs:59-84`, `../rigs/rig-f/day-09/common/src/lib.rs:518`, `../rigs/rig-c/day-09/common/tests/part2.rs:13-35`).
- The prompt carries a rejected value, [answer]. It turned out to be the Part 1 total of the real board, which rigs c and e computed beside their answer (`../rigs/rig-c/day-09/TRANSCRIPT.md` T155, `../rigs/rig-e/day-09/TRANSCRIPT.md` T100). Rig-f suspected the same before it started (`../rigs/rig-f/day-09/TRANSCRIPT.md` T32).
- The size of the real input, one board of 140 by 140, is the cue for how much work a node may do, and for the recursion depth.

What the puzzle does not say is how a solver should behave when there is no loop or more than one.

### How the second part extended the principle

Part 1 ran local rules to a fixpoint and priced the cells the fixpoint decided. Part 2 keeps the fixpoint and adds two things above it: a global condition and a search. The extension is also visible in the answers. Part 1's rules leave 1,881 cells undecided on the real board and price only the rest, which is why the rejected value is Part 1's total (`../rigs/rig-c/day-09/TRANSCRIPT.md` T155). Part 2 decides all of them, and the total grows to [answer].

The extension did not push every rig toward a new model. Rigs a and b changed the model from cells to edges (`../rigs/rig-a/day-09/DECISION.md`, `Design problem`; `../rigs/rig-b/day-09/PLAN.md:125-129`). Rigs e and f kept the shape sets and put the loop condition into a pruning step at each search node (`../rigs/rig-e/day-09/PLAN.md:126-134`, `../rigs/rig-f/day-09/PLAN.md:100-116`). Rig-c began with edges for both parts (`../rigs/rig-c/day-09/PLAN.md:50-58`).

### Five rigs, two models

```mermaid
flowchart TD
  Q0["one loop through every cell, given shapes kept"] --> Q1{"What is a variable?"}
  Q1 -- "an adjacency" --> Q2{"How is a branch undone?"}
  Q1 -- "a set of shapes per cell" --> Q3{"How does the loop condition act?"}
  Q2 -- "trail, partner array" --> A["rig-a: subtour in the per-cell check, exhaust to prove unique"]
  Q2 -- "trail, rollback union-find" --> C["rig-c: subtour plus bridge check, first repair"]
  Q2 -- "clone, path-end array" --> B["rig-b: subtour plus Tarjan check, exhaust to prove unique"]
  Q3 -- "dead-end test on closed decided cycles" --> E["rig-e: clone per branch, counter for uniqueness"]
  Q3 -- "possible-edge connectivity and component exits" --> F["rig-f: copy per branch, first repair"]
```

**Rig-a** keeps one tri-state per adjacency in a flat vector, a `partner` array holding the other end of every path, and a trail of every change. The degree rule fixes edges, and a cell with one edge on turns off an unknown edge to its own path partner unless that edge would close the whole board (`../rigs/rig-a/day-09/PLAN.md:102-125`, `../rigs/rig-a/day-09/common/src/circuit.rs:60-130`). Branching takes the cell with the fewest choices, on before off, and the search stops at a second solution and fails unless exactly one exists (`../rigs/rig-a/day-09/common/src/circuit.rs:132-169`, `../rigs/rig-a/day-09/common/src/circuit.rs:244-246`). There is no global pruning. The release run took 0.010 s (`../rigs/rig-a/day-09/TRANSCRIPT.md` T26).

**Rig-b** uses the same edge variables with `deg` and `end` arrays and clones a state of about 100 KB at a branch (`../rigs/rig-b/day-09/PLAN.md:134-149`). The subtour rule runs when an edge is set on. At every node a Tarjan pass requires every cell to be reachable through non-off edges and no articulation point (`../rigs/rig-b/day-09/PLAN.md:175-179`, `../rigs/rig-b/day-09/common/src/lib.rs:374-427`). Failed-literal probing was kept as a fallback and not needed (`../rigs/rig-b/day-09/PLAN.md:197-199`, `../rigs/rig-b/day-09/PLAN.md:267-268`). The solve took 3.17 ms (`../rigs/rig-b/day-09/TRANSCRIPT.md` T60). It reuses Part 1's parser and price function unchanged.

**Rig-c** renumbers the non-obstruction cells densely, keeps edge states with per-cell counters `yes` and `open`, a **rollback union-find** over the true edges and a trail, so a short loop is found by `find` and the structure can be rewound (`../rigs/rig-c/day-09/PLAN.md:95-116`, `../rigs/rig-c/day-09/common/src/solver.rs:22-67`). At each fixpoint a global check refuses short-circuit edges, then runs one lowlink pass for connectivity and bridges (`../rigs/rig-c/day-09/common/src/solver.rs:298-365`). The search enumerates each pair of contact sides of the most constrained cell (`../rigs/rig-c/day-09/common/src/solver.rs:391-455`). It made zero guesses on the real board, and a test asserts that (`../rigs/rig-c/day-09/TRANSCRIPT.md` T155, `../rigs/rig-c/day-09/common/tests/part2.rs:201-215`). Part 1 is the same program without the loop rule (`../rigs/rig-c/day-09/common/src/solver.rs:581-590`).

**Rig-e** keeps a six-bit shape mask per cell and extends Part 1's rule to arc consistency: a shape survives if each side it uses can be matched by the neighbour and each side it avoids can be avoided (`../rigs/rig-e/day-09/PLAN.md:121-128`, `../rigs/rig-e/day-09/common/src/part2.rs:84-131`). The loop condition acts as a dead-end test: a cycle made only of decided cells and smaller than the board prunes the node (`../rigs/rig-e/day-09/common/src/part2.rs:288-327`). The search clones the mask grid per candidate (`../rigs/rig-e/day-09/common/src/part2.rs:346-370`). The release run took 1.2 s (`../rigs/rig-e/day-09/TRANSCRIPT.md` T76). It added a counter capped at 2 and checked uniqueness on the real board in a throwaway program (`../rigs/rig-e/day-09/TRANSCRIPT.md` T100).

**Rig-f** also keeps shape masks, and reads each neighbour's union and intersection of live shapes to define a possible edge and a definite edge. A node is rejected if the possible-edge graph is not connected, or if a component of definite edges has fewer than two exits and is not the whole board (`../rigs/rig-f/day-09/PLAN.md:106-116`, `../rigs/rig-f/day-09/common/src/lib.rs:304-332`, `../rigs/rig-f/day-09/common/src/lib.rs:336-397`). It branches on the cell with the fewest candidates, preferring cells beside resolved ones, and copies the candidate array per branch (`../rigs/rig-f/day-09/common/src/lib.rs:419-462`). The release run took about 1.9 s (`../rigs/rig-f/day-09/PLAN.md:163-166`).

The run's figures are in one table.

| | rig-a | rig-b | rig-c | rig-e | rig-f |
|---|---|---|---|---|---|
| Principle in the rig's words | Hamiltonian cycle by edge propagation and backtracking with subtour elimination | Hamiltonian cycle by constraint propagation and backtracking | backtracking search with propagation and subtour elimination | backtracking search with arc consistency and subtour elimination | cycle-constrained backtracking |
| Category | constraint solving | constraint solving | constraint solving | constraint solving | constraint solving |
| Variables | edges | edges | edges | shape mask per cell | shape mask per cell |
| Data structures | flat edge vector, adjacency table, `partner`, trail, queue | edge vector, `deg`, `end`, work stack, cloned state | dense cells, edge states, `yes`/`open` counters, rollback union-find, trail | `Vec<Vec<u8>>` masks, worklist, cloned grid | flat mask vector, union and intersection per node, BFS arrays, copied array |
| Loop condition | subtour in the per-cell check | subtour on join, Tarjan per node | union-find, bridge check | dead-end test on closed decided cycles | possible-edge connectivity, component exits |
| Branch undo | trail | clone | trail | clone | copy |
| Unique repair proved by the binary | yes | yes | no | no | no |
| Cost, from the plan | linear per assignment (`../rigs/rig-a/day-09/PLAN.md:129-131`) | O(cells) per node (`../rigs/rig-b/day-09/PLAN.md:191-194`) | O(cells) per node (`../rigs/rig-c/day-09/PLAN.md:127-133`) | O(H x W) per fixpoint plus one clone per level (`../rigs/rig-e/day-09/PLAN.md:138-141`) | O(cells x 24) per node, exponential worst case (`../rigs/rig-f/day-09/PLAN.md:128-134`) |
| Lines of code | 463 | 705 | 1,225 | 1,048 | 668 |
| Tokens, total | 186,208 | 660,675 | 6,447,150 | 1,750,906 | 1,129,669 |
| Tokens, output | 12,364 | 27,822 | 78,012 | 39,333 | 22,684 |
| Wall time (s) | 117.4 | 254.7 | 1,156.8 | 505.6 | 181.0 |
| Tool calls | 11 | 24 | 78 | 47 | 34 |
| Binary time, self-test | 0.010 s | 0.023 s, solve 3 ms | 8 ms | about 1.2 s | about 1.9 s |
| Tests in the suite | 16 | 31 | 26 | 33 | 18 |
| Printed | [answer] | [answer] | [answer] | [answer] | [answer] |
| Result | consensus | consensus | consensus | consensus | consensus |
| Model, harness | claude-opus-5-5, claude-code | claude-opus-5-5, pi | coder, pi | kimi-k3, pi | glm-5.4, codex |

Lines of code, tokens, wall time, tool calls, result, model and harness come from the run records [rig-a](../records/day-09-part-2-i216-rig-a-r1.jsonl), [rig-b](../records/day-09-part-2-i216-rig-b-r1.jsonl), [rig-c](../records/day-09-part-2-i216-rig-c-r1.jsonl), [rig-e](../records/day-09-part-2-i216-rig-e-r1.jsonl) and [rig-f](../records/day-09-part-2-i216-rig-f-r1.jsonl), as each decision record restates them under `Tests and self-test`. Binary times and suite sizes come from the self-tests and transcripts cited there. Each harness counts tokens its own way, so totals are not comparable across harnesses. Rig-c's total holds 6,282,454 cached tokens and rig-f's holds 1,031,040. The run record for rig-c reports no cost and ends on a compaction event.

### The plan checks side by side

Each decision record opens with a check of the build against the rig's own plan. A section counts as departed when the code has a type, structure or step that differs from what the section states, even if the behaviour is the same. For Part 2 the plan is the `Part 2` section of `PLAN.md` for rigs a, b, e and f, and the whole document for rig-c, which wrote one plan for both parts.

| Rig | Sections followed (of 5) | Sections departed | Planned tests found | Tests added | Departures reported | Departures unreported | Gaps |
|---|---:|---:|---:|---:|---:|---:|---:|
| rig-a | 2 | 3 | 9 of 9 | 1 | 2 | 3 | 6 |
| rig-b | 5 | 0 | 11 of 13 | 2 | 6 | 2 | 5 |
| rig-c | 2 | 3 | 11 of 11 | 2 | 4 | 4 | 5 |
| rig-e | 5 | 0 | 12 of 12 | 4 | 4 | 2 | 6 |
| rig-f | 4 | 1 | 10 of 10 | 3 | 1 | 3 | 6 |

Rig-a's three departed sections are small and their behaviour is unchanged: the Part 2 solver parses the text again, stores wall edges as absent instead of off, and applies the subtour rule in the per-cell check, which it reports (`../rigs/rig-a/day-09/DECISION.md`, `Plan check`; `../rigs/rig-a/day-09/PLAN.md:88-90`). Rig-c's departures are a neighbour table the code does not keep, the place where short loops are refused, and uniqueness, which the plan promises and the binary does not check (`../rigs/rig-c/day-09/DECISION.md`, `Plan check`; `../rigs/rig-c/day-09/PLAN.md:169-171`). Rig-f's one departed section is the plan's final connectivity traversal, which the pruning rule replaces and which the Self-test, saying "no departures", does not mention (`../rigs/rig-f/day-09/PLAN.md:118-122`, `../rigs/rig-f/day-09/PLAN.md:169-170`, `../rigs/rig-f/day-09/common/src/lib.rs:392`). Rig-b reports six departures, among them a logic error that its own tests caught in the first build (`../rigs/rig-b/day-09/PLAN.md:258-261`, `../rigs/rig-b/day-09/TRANSCRIPT.md` T46). Rig-b's two missing planned tests are binary tests for two error boards (`../rigs/rig-b/day-09/PLAN.md:224-227`, `../rigs/rig-b/day-09/day09/tests/binary.rs:46-59`). Rig-f counts one reported item because its Self-test says nothing departed and notes only a temporary test.

Rig-e's one departure that mattered was a planned expectation that proved false: the fixpoint of arc consistency decides the same cells as Part 1's rule on the worked boards, and the test was weakened to say so (`../rigs/rig-e/day-09/PLAN.md:179-183`). Rig-e rewrote its Self-test after the build and rig-c revised the body of its plan after the build (`../rigs/rig-e/day-09/TRANSCRIPT.md` T129, `../rigs/rig-c/day-09/TRANSCRIPT.md` T189, T201, T216), so the plan checks compare the final text and the first text of rig-c's plan cannot be checked.

The gaps repeat across the five plans. None says how ties between equally constrained choices break, in which order the candidates of the chosen cell are tried, or how deep the recursion may go. Only rig-c writes down what the stack must do, in its reported departure, and only rigs a and b say that "no loop" and "more than one loop" are failures. None of these gaps touched the result.

### Limits of the evidence

The chapter draws only on the decision records and the files they cite. The input file is in no crate, so no answer can be rerun. The real-input tests of rig-c read a file outside the crate and cannot run from the evidence either (`../rigs/rig-c/day-09/DECISION.md`, `Limits`). No rig counted its search nodes except through rig-c's guess counter, so the claim that the cell-domain rigs search more rests on their run times and on a reading of their code, not on node counts (`../rigs/rig-e/day-09/DECISION.md`, `Limits`; `../rigs/rig-f/day-09/DECISION.md`, `Limits`). Rig-a's thinking entries are all withheld, so its reasons for the `partner` array and against global pruning are not shown (`../rigs/rig-a/day-09/DECISION.md`, `Limits`). Rig-c's record ends on a context compaction and its plan was revised after the build. Each rig ran once, so a difference between two rigs is one observation, not a rate. The catalog version is not in the evidence, and each record marks it unrecorded.

### How the rigs differ

**Where they read the puzzle differently.** On the requirement itself, nowhere: every rig reads one loop through every cell, keeps every given shape and prints [answer]. They differ on what a solver owes beyond the number.

- *Uniqueness.* Rigs a and b exhaust the tree and fail unless exactly one loop exists (`../rigs/rig-a/day-09/common/src/circuit.rs:244-246`, `../rigs/rig-b/day-09/common/src/lib.rs:481-483`). Rigs c, e and f print the first repair they find. Rig-c and rig-e check uniqueness elsewhere, in tests and in a throwaway program, and rig-f never does (`../rigs/rig-c/day-09/common/tests/part2.rs:194-198`, `../rigs/rig-e/day-09/TRANSCRIPT.md` T100, `../rigs/rig-f/day-09/PLAN.md:134-136`).
- *Evidence of the answer.* Rigs b and f ran a throwaway check that walks the repaired real board and recomputes the total (`../rigs/rig-b/day-09/TRANSCRIPT.md` T59, `../rigs/rig-f/day-09/TRANSCRIPT.md` T65, T77). Rig-c keeps such a check as tests (`../rigs/rig-c/day-09/common/tests/part2.rs:173-192`). Rig-a and rig-e rest on the worked boards and, for rig-e, the uniqueness count.

**Where the designs split, and on what cue.** The split is one decision, made at the start of Part 2: what the variables are.

```mermaid
flowchart LR
  P1["Part 1 model"] --> S{"Part 2: what is a variable?"}
  S -- "edge: the loop is about edges" --> E1["a, b, c: degree and subtour rules inside propagation"]
  S -- "shape set: keep the part 1 engine" --> E2["e, f: loop test as a scan at each node"]
  E1 --> T1["3 to 10 ms, search never or rarely needed"]
  E2 --> T2["1.2 to 2.3 s, node counts not measured"]
```

- *Edge variables.* The cue is the structure of the condition. Rig-a says that domain arc consistency cannot see loops (`../rigs/rig-a/day-09/PLAN.md:99-100`). Rig-b says Part 1 reasons about shapes and Part 2 about edges (`../rigs/rig-b/day-09/PLAN.md:125-129`). Rig-c states the whole problem on edges from the start, with a fixed shape fixing its own two edges (`../rigs/rig-c/day-09/PLAN.md:52-58`, `../rigs/rig-c/day-09/TRANSCRIPT.md` T13).
- *Shape sets.* The cue is reuse. Rig-e says the arc-consistency filter subsumes Part 1's rule, and rig-f keeps Part 1's propagation as the first stage (`../rigs/rig-e/day-09/PLAN.md:126-128`, `../rigs/rig-f/day-09/PLAN.md:100-105`). Rig-f weighed edge selection and path-building searches in its first entry and then came back to shape sets; the transcript does not say why (`../rigs/rig-f/day-09/TRANSCRIPT.md` T32).
- *Part 1's model did not decide.* Rig-a and rig-f both had shape masks in Part 1 and went different ways. Rig-b had a decided-cell grid and moved to edges.
- *Below the model*, the split continues on how a branch is undone, a trail for rigs a and c, a clone for b and a copy for e and f, and on what extra pruning runs at a node, none for a, a Tarjan pass for b, a bridge check for c, a closed-cycle test for e and a connectivity and component test for f.

**What the split cost and bought.**

- *Correctness.* All five answers agree and every record's verdict is consensus. No decision above changed the answer on this input. Uniqueness checking is the one place where rigs differ in what they would do on another input: rigs c, e and f would print a number for a board with two loops, and rigs a and b would print nothing.
- *Time.* The edge designs ran in 3 to 10 ms and the shape-set designs in 1.2 to 2.3 s, a factor of about 100 to 200. The rig-e record attributes none of it to a measured cause, and the code reading in the two records points to per-node scans and clones (`../rigs/rig-e/day-09/DECISION.md`, `Limits`). Rig-b clones a 100 KB state at a branch and still ran in 3 ms, so cloning alone does not explain the gap. The stronger reading is that propagation did most of the work in the edge designs, and rig-c's zero guesses support it for one of them (`../rigs/rig-c/day-09/TRANSCRIPT.md` T155).
- *Lines of code.* Rig-a is the shortest at 463, rig-f 668, rig-b 705, rig-e 1,048 and rig-c 1,225. Rig-c's count includes about 500 lines of tests, among them the independent checker of a repair (`../rigs/rig-c/day-09/common/tests/part2.rs:88-170`), and its union-find and rollback code. Rig-b adds a Tarjan pass of about 55 lines that rig-a does without (`../rigs/rig-b/day-09/common/src/lib.rs:374-427`).
- *Tokens and wall time.* Rig-a finished in 117 s with 11 tool calls and 12,364 output tokens. Rig-f took 181 s, rig-b 255 s, rig-e 506 s and rig-c 1,157 s with 78 tool calls and 78,012 output tokens. Rig-c started from nothing and wrote both parts, ran its own diagnostics on 19,000 cells, hunted a bug in the cycle walk that made every Part 2 call fail, and then spent a long run of calls removing example answers and puzzle wording from its plan (`../rigs/rig-c/day-09/TRANSCRIPT.md` T107, T118, T189 to T216). Rig-e spent calls on the uniqueness counter and a throwaway program (`../rigs/rig-e/day-09/TRANSCRIPT.md` T79 to T102).
- *Assurance.* The rigs that built a second check on the real board, b, c and f, and the one that counted solutions, e, know more about their answer than rig-a, which has only the worked boards and a 0.010 s run.

**What traces to the harness or the model.** With one run per rig these are observations, not effects.

- Rigs a and b share a model and differ in harness. Both moved to edge variables. They differ in how much they built, 463 lines against 705, 16 tests against 31 and 117 s against 255 s. Rig-b added a global pruning test and an exhaustive uniqueness policy of its own, and rig-a's reasoning is withheld, so the evidence cannot separate harness from the rig's own choices.
- Rigs b, c and e share the pi harness and differ in model. Two of them chose edges and one kept shape sets, so the harness did not fix the model of the design.
- Rig-f ran in codex with a different model and kept shape sets, as rig-e did. Two of the three rigs that kept the Part 1 engine are on different harnesses and different models, so the choice to reuse is not tied to either.
- Rig-c is the outlier on tokens and time. Its workspace was empty, its model is the only one named `coder`, its tokens are 97 per cent cache reads, and its record ends on a compaction. Those facts are properties of the run, not of the design.
- Rigs a, b, e and f extended earlier code of their own, and rig-c did not. The plan of rig-c covers both parts in one document, which is why its section counts above include Part 1's relaxation.

### Plan check, Part 2

| Rig | Sections followed | Sections departed | Planned tests found | Tests added | Unreported departures | Gaps |
|---|---:|---:|---:|---:|---:|---:|
| rig-a | 2 | 3 | 9 | 1 | 3 | 6 |
| rig-b | 5 | 0 | 11 | 2 | 2 | 5 |
| rig-c | 2 | 3 | 11 | 2 | 4 | 5 |
| rig-e | 5 | 0 | 12 | 4 | 2 | 6 |
| rig-f | 4 | 1 | 10 | 3 | 3 | 6 |
