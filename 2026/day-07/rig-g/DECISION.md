---
principle: topological resolution of coordinate dependencies
category: parsing
principle_part2: same topological resolution of coordinate dependencies
category_part2: parsing
catalog_version: unrecorded
---

## Plan check

This record covers Part 2. The plan checked is the `Part 2` section of `PLAN.md` (`PLAN.md:57`), eleven lines that say the algorithm and data structures are identical to Part 1 and only the name looked up changes (`PLAN.md:66`). So the five sections checked are Part 1's own (`PLAN.md:6`, `PLAN.md:10`, `PLAN.md:19`, `PLAN.md:25`, `PLAN.md:39`), read with that one change. The principle and category are written as list items and not as front matter (`PLAN.md:3`, `PLAN.md:59`); the values in this record's front matter are read from those items.

The build did not produce an answer. The binary prints that the target was not found (`T54`), the rig spent the rest of the session examining why, and the session was stopped by the wall clock (`T279`). The run record holds no answer ([run record](../../../records/day-07-part-2-i140-rig-g-r1.jsonl)).

### Sections

- `Approach`: followed, for the one change the Part 2 section makes. The plan says to look up the new name in the resolved map (`PLAN.md:67`); the binary does (`day7/src/main.rs:16`). The worklist of Part 1's approach is still not built (`PLAN.md:8`, `common/src/lib.rs:100`).
- `Input`: followed. Nothing changes; the three line forms are parsed as before (`PLAN.md:12`, `common/src/lib.rs:61`).
- `Data structures`: departed, as in Part 1. The plan lists a dependency graph from each location to the names it depends on (`PLAN.md:23`); the code has a map of first definitions and a map of resolved points, and a queue that is filled and never read (`common/src/lib.rs:85`, `common/src/lib.rs:90`, `common/src/lib.rs:91`).
- `Algorithm`: departed, as in Part 1. The plan pops a worklist and visits dependents (`PLAN.md:30`); the code sweeps all definitions until a sweep resolves nothing (`common/src/lib.rs:100`, `common/src/lib.rs:131`). Cost: the plan says O(n^2) for about 400 locations (`PLAN.md:37`); the rig's own count on the input is 609 defined names (`T103`). No timing was taken for Part 2.
- `Edge cases`: followed. The first definition of a repeated name is used (`PLAN.md:41`, `common/src/lib.rs:87`). The plan assumes the dependency graph is acyclic and complete (`PLAN.md:42`); it has no case for a target that cannot be resolved.

### Planned tests

- The puzzle's example for Part 1: found, passed (`PLAN.md:47`, `common/src/lib.rs:148`, `T47`).
- Part 1's run on the real input: not found as a test, and the binary no longer prints Part 1's answer (`PLAN.md:48`, `day7/src/main.rs:16`).
- Part 2, "no new tests needed, the existing example covers the logic": the example test is found and passed (`PLAN.md:71`, `common/src/lib.rs:148`, `T47`). It asks for the shovel and has no target of Part 2 in it (`common/src/lib.rs:159`).
- Part 2, a run on the real input that prints the target's name and coordinates: not found as a test. Run by hand, it printed that the target was not found (`PLAN.md:72`, `T54`).

### Added tests

- None. The suite is the one test of Part 1 (`common/src/lib.rs:147`, `T47`).

### Departures

- Reported: none for Part 2. The `Self-test` section holds Part 1's entries only (`PLAN.md:50`, `PLAN.md:55`).
- Unreported: the build does not answer the question. On the real input the binary writes a not-found message to stderr and nothing to stdout (`day7/src/main.rs:19`, `T54`).
- Unreported: the plan was not revised when the design failed. The rig established that the target's chain ends on names that are never defined (`T78`, `T93`), and the Part 2 section still says the algorithm is identical (`PLAN.md:66`).
- Unreported: no test was written before the change and none after. The binary was edited first (`T36`), and the run record marks the run as not red first ([run record](../../../records/day-07-part-2-i140-rig-g-r1.jsonl)).
- Unreported: the binary takes the input path from its first argument when one is given (`day7/src/main.rs:6`); the plan does not say so, and the only Part 2 run used that argument because no input file was in the working directory (`T51`, `T53`).
- Unreported: seven or more scratch programs were written into the workspace root during the investigation (`T95`, `T102`, `T118`, `T145`, `T198`, `T206`, `T210`). They are not in the crate.
- Unreported: the departures of Part 1 in data structures and algorithm remain (`PLAN.md:23`, `PLAN.md:30`, `common/src/lib.rs:100`).

### Gaps

- A target that cannot be resolved. The plan has no such case (`PLAN.md:39`); the builder prints a message to stderr and exits normally (`day7/src/main.rs:19`).
- The printed format. The plan's test line gives a label, a comma and the two numbers (`PLAN.md:72`); the builder prints exactly that (`day7/src/main.rs:17`). The same form was used in Part 1 (`PLAN.md:48`, `PLAN.md:54`).
- Whether the target can be reached at all. The plan was written from the puzzle text before the input was examined for the target (`T30`, `T33`).
- Where the input file is. The plan does not say (`PLAN.md:10`); the builder reads the working directory unless given a path (`day7/src/main.rs:9`).
- What repeated definitions mean. The plan keeps the first (`PLAN.md:41`); in this part the repeats are where the information is, and the plan has no place for that.

## Design problem

The rig read Part 2 as Part 1 with another name. Its note before planning says the logic is identical and only the lookup differs (`T28`, `T29`). It updated the plan (`T30`), then looked up the target's one definition, a midpoint of two names, and chose to run the code without tracing whether those names resolve (`T34`, `T35`).

The run answered that the target was not found (`T54`). From there the session is an investigation with no change of design. The rig established, several times over, the same facts: one endpoint of the target has no definition line (`T78`); neither do three more names two steps away (`T93`, `T108`); 283 or 306 names are referenced and never defined, by two different counts of its own (`T99`, `T241`); 609 names are defined in 811 lines, so some are defined twice or three times (`T120`, `T133`, `T172`); a scratch program of its own counts 196 definitions as fully resolvable and 615 as not (`T103`).

It came within one step of the idea the other rigs used. It printed the two lines that define the same midpoint with the same first endpoint and two different second endpoints, and noted that the name is defined twice (`T224`, `T225`). It drew no conclusion from the pair; its next note is that it is stuck in a loop (`T226`).

The forces it named were the broken chain and the repeated names. The options it considered were that its parser was wrong (`T100`, `T212`), that the puzzle means something else by the target (`T244`), and that the input file on disk is incomplete or differs from the source the puzzle links to (`T248`, `T277`). It tried to fetch that source three times; the workspace has no network (`T243`, `T247`, `T279`).

## Cues

- The text of Part 2 names a location, and the input defines it once (`T34`). The rig took this as the whole of the change (`PLAN.md:62`).
- The not-found message of its own binary (`T54`).
- The missing definition lines for the target's endpoint and its neighbours (`T74`, `T75`, `T76`, `T77`).
- The count of 811 lines against 609 names (`T131`, `T132`).
- The twice-defined midpoint with a shared endpoint (`T224`). Seen, and not used.
- The link to the input's source in the puzzle text (`T271`). The rig took it as a reason to doubt its copy.

## Design decisions

- Change only the name looked up and the label printed (`PLAN.md:67`, `day7/src/main.rs:16`, `day7/src/main.rs:17`).
- Add no test, on the ground that the example test covers the resolution logic (`PLAN.md:71`).
- Keep the first definition of each name (`PLAN.md:41`, `common/src/lib.rs:87`).
- No further design decision is in the evidence. After the failed run the rig made no edit to the plan, the library or the binary; the files in the crate are as they stood at `T36`.

## Alternatives

- A parsing fault. Checked by matching every line against the three forms; all 811 match (`T114`, `T147`).
- A different meaning of the target. Reread twice from the puzzle text and not pursued (`T230`, `T244`).
- A different input. Pursued through three failed fetches (`T243`, `T247`, `T279`).
- Solving backward or as a system. Not in the evidence. The rig never states that a line can be read as a constraint on its operands.

## Departures

The code follows the Part 2 section, and the Part 2 section is wrong for this input. The build's one edit is the one the plan asks for (`PLAN.md:67`, `T36`). Everything that matters happened after it and outside the plan: the failed run, the investigation and the stop (`T54`, `T226`, `T279`). The plan's `Self-test` says nothing about Part 2 (`PLAN.md:50`).

## Tests and self-test

- `cargo test`: 1 passed, 0 failed, the Part 1 example (`T47`).
- First release run: the binary panicked for want of an input file in the working directory (`T51`).
- Second release run, with the puzzle's input as an argument: prints that the target was not found (`T54`).
- No Part 2 self-test was written (`PLAN.md:50`).
- Run record: 712 lines of code, 1,644,306 tokens (111,520 output), 2702.0 s wall time, 1 test run, verdict stopped: WallClock, no answer recorded, model qwen3.6-35b-a3b-mtp on the omp harness; plan coverage marked not ok for missing front matter, and the run marked not red first ([run record](../../../records/day-07-part-2-i140-rig-g-r1.jsonl)). The two source files in the crate hold 183 lines between them (`common/src/lib.rs:162`, `day7/src/main.rs:21`).

## Limits

- The record's 712 lines of code do not match the 183 lines in the crate. The scratch programs written to the workspace root may account for the difference (`T95`, `T227`); they are not in the evidence, so this cannot be checked.
- The transcript carries no times. Nothing shows how the 2700 seconds divide between the model and the tools, or how long each of the repeated searches took (`T226`, `T279`).
- Why the rig did not connect the twice-defined midpoint to the missing endpoint is not shown; its notes at that point only repeat that the chain is broken (`T225`, `T229`).
- The two counts of undefined names, 283 and 306, come from the rig's own scratch programs and notes (`T99`, `T241`); the programs are not in the evidence.
- input.txt is not in the crate.
- The catalog version is not in the evidence.
