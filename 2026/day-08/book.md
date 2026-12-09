# Day 8: Word Pass

## Part 1

### The design problem

The input is three lines: a short seed of letters, a start position and a length. A string grows from the seed in numbered steps. Step N takes the N letters that begin at letter N of the current string, reverses them, and appends them to the end. The answer is the window of the grown string that begins at the start position and has the given length. Five rigs took the problem, and the figures below come from their decision records: [rig-a](../rigs/rig-a/day-08/DECISION.md), [rig-b](../rigs/rig-b/day-08/DECISION.md), [rig-d](../rigs/rig-d/day-08/DECISION.md), [rig-e](../rigs/rig-e/day-08/DECISION.md) and [rig-f](../rigs/rig-f/day-08/DECISION.md).

A designer faces these forces.

- **Size.** The real seed has 8 letters, the start is 1673 and the length is 16, so the last letter needed is at position 1688 (`../rigs/rig-b/day-08/PLAN.md:17`). After k steps the string has the seed's length plus k(k+1)/2 letters, so 58 steps are enough and leave 1719 letters (`../rigs/rig-f/day-08/PLAN.md:40`). No method is slow at this size.
- **How many steps.** The input does not give a step count. It gives a position. The design needs a rule for when to stop, and a reason why stopping late does no harm.
- **Counting from one.** Positions in the input and in the step rule count from 1. Arrays count from 0. Every index in the solution crosses that line (`../rigs/rig-d/day-08/PLAN.md:78`).
- **Reading and writing one buffer.** Each step reads a block from the same string it appends to. The block has to be read as the string stood before the step (`../rigs/rig-d/day-08/PLAN.md:87`).
- **A window that may not exist.** Step N needs letters up to position 2N - 1. A seed of one letter cannot supply step 2. The examples never show this (`../rigs/rig-b/day-08/PLAN.md:82`).
- **Cases the example leaves out.** A window wholly inside the seed, a window that ends exactly where a step ends, a window that lies in the last block appended, a length of zero and a start of zero.

Three designs are realistic. Write L for the last position needed and S for the seed's length.

| Design | What it does | Time | Memory | Weak point |
|---|---|---|---|---|
| Simulate in one growing buffer | Append block after block until the buffer holds L letters, then slice | O(L), plus an overshoot of less than one block, about the square root of 2L | O(L) | Holds the whole string, so it fails when L is astronomically large |
| Simulate with a fresh string per step | Build a new string from the old one and the reversed block at every step | O(L x number of steps), about L to the power 1.5 | O(L) | Copies the whole string 58 times for nothing |
| Trace positions backward | For each wanted position, find the step that wrote it and jump to the position it was copied from, until the position lies in the seed | A few jumps per wanted letter | O(S) | More arithmetic to get right: block boundaries and the mirrored offset |

What decides between them is L. At 1688 the first design is a dozen lines and runs in a millisecond, and the third buys nothing. The third becomes the only choice when L is too large to store. Three rigs named a shortcut, a backward trace or a closed form, and set it aside on size; two named no alternative at all (see `Alternatives` in each record).

```mermaid
flowchart LR
  I["input: seed, start, length"] --> P["parse into a seed and two integers"]
  P --> N["needed length L = start + length - 1"]
  N --> G["grow the string: step 1, step 2, ... until it has L letters"]
  G --> W["slice positions start to L, counted from 1"]
  W --> O["print the window: [answer]"]
```

### The principle: an append-only sequence has a stable prefix

A process is **append-only** when each step adds elements to the end of a sequence and changes nothing that is already there. If each new element is computed only from elements already written, three things follow.

- **Every prefix is final.** Once position p is written, it holds the same element for ever. A question about positions up to L has one answer, and any run that reaches L gives it.
- **The stop rule is a length.** Run until the sequence has L elements. Running one step too many adds elements beyond L and changes none below it, so overshoot is harmless.
- **Each element has an ancestor.** An appended element is a copy of an earlier one. So position p can be answered without building the sequence, by walking from p to the position it was copied from, and from there again, until the walk reaches the seed.

The first two points give the forward design, simulation. The third gives the backward design, tracing.

**Worked example.** Take the seed `pqrs` and ask for the 3 letters that start at position 9. The last position needed is L = 9 + 3 - 1 = 11.

| Step N | Reads positions N to 2N - 1 | Block read | Appended, reversed | String after the step | Length |
|---:|---|---|---|---|---:|
| start | | | | `pqrs` | 4 |
| 1 | 1 | `p` | `p` | `pqrsp` | 5 |
| 2 | 2 to 3 | `qr` | `rq` | `pqrsprq` | 7 |
| 3 | 3 to 5 | `rsp` | `psr` | `pqrsprqpsr` | 10 |
| 4 | 4 to 7 | `sprq` | `qrps` | `pqrsprqpsrqrps` | 14 |

After step 3 the string has 10 letters, one short of 11, so step 4 runs. After step 4 it has 14, which is enough. Positions 9, 10 and 11 hold `s`, `r` and `q`, so the answer is `srq`. Letters 12 to 14 were built and not used.

```mermaid
flowchart LR
  S["seed, positions 1 to 4: p q r s"] --> B1["block 1, position 5: p"]
  B1 --> B2["block 2, positions 6 to 7: r q"]
  B2 --> B3["block 3, positions 8 to 10: p s r"]
  B3 --> B4["block 4, positions 11 to 14: q r p s"]
  B1 -. "reads position 1" .-> S
  B2 -. "reads positions 2 to 3" .-> S
  B3 -. "reads positions 3 to 5" .-> B1
  B4 -. "reads positions 4 to 7" .-> B2
```

*The same answer, traced backward.* Let the length after k steps be S + k(k+1)/2, here 4, 5, 7, 10, 14. Block N fills the positions just after the length for N - 1 steps. Its j-th letter is a copy of position 2N - j, because the block is positions N to 2N - 1 read from the far end. Position 11 is letter 1 of block 4, so it copies position 8 - 1 = 7. Position 7 is letter 2 of block 2, so it copies position 4 - 2 = 2. Position 2 is in the seed and holds `q`. Two jumps, and no string was built.

```mermaid
flowchart TD
  A["s = seed, N = 1"] --> B{"length of s at least L?"}
  B -- "no" --> C{"does s hold 2N - 1 letters?"}
  C -- "no" --> X["stop: the seed is too short for this step"]
  C -- "yes" --> D["read positions N to 2N - 1 of s"]
  D --> E["append them in reverse order"]
  E --> F["N = N + 1"]
  F --> B
  B -- "yes" --> G["answer = positions start to L of s"]
```

**Cost.** The forward design writes each letter once. The loop stops in the first step that reaches L, so the buffer ends with fewer than L plus one block of letters, and time and memory are both linear in L. The number of steps is about the square root of 2(L - S). The backward design does a few jumps for each wanted letter, because one jump carries a position p in block N back to a position below 2N, and N is about the square root of 2p. For an 8-letter seed, position 1688 lies in block 58 and reaches the seed in three jumps: 1688, 89, 23, 5. Its memory is the seed alone.

**When the window exists.** Before step N the string has S + N(N-1)/2 letters, and the step needs 2N - 1. With S = 1 the second step needs 3 letters and finds 2. With S of 2 or more the need is met at every step, since the length grows with the square of N and the need grows with N (`../rigs/rig-b/day-08/PLAN.md:84`, `../rigs/rig-e/day-08/PLAN.md:69`).

[Day 2](day-02.md) and [Day 5](day-05.md) share the category simulation. Day 2 is the nearest relative: there a repeating pattern makes a position a residue, and here an append-only rule makes a position a fixed letter, and in both a question about a far position reduces to arithmetic on the position. [Day 4](day-04.md) shares the category string processing, with a long string whose structure, a period there and a chain of copied blocks here, could replace a scan of the whole text. [Day 7](day-07.md) shows the same forward and backward pair in another setting: evaluate everything from the known values, or start from the one value wanted and visit only what it depends on.

### How the puzzle poses it

The puzzle states the step rule in words, gives a small example with a 5-letter seed, a start of 60 and a length of 8, draws the string after each of 11 steps, and tells the solver to keep extending until the string covers the password. The real parameters are larger: an 8-letter seed, start 1673 and length 16.

Each of those is a cue for a part of the design.

- The words of the step rule fix the block: N letters from letter N, which is positions N to 2N - 1 counted from 1.
- The instruction to stop once the string covers the password is the stop rule on length. In the example the needed length is 67. Ten steps give 60 letters and eleven give 71, so the string overshoots by 4 and the example ends there (`../rigs/rig-d/day-08/PLAN.md:79`, `../rigs/rig-f/day-08/PLAN.md:49`).
- The drawn steps are eleven ready-made test values for the step function.
- The example's parameters differ from the real ones, so the functions under test have to take the seed, the start and the length as arguments (`../rigs/rig-d/day-08/PLAN.md:98`, `../rigs/rig-f/day-08/PLAN.md:56`).
- The size of the real start says that simulation is enough.

What the puzzle does not say is what happens when a step's block runs past the end, or what a start of zero means. Each rig chose for itself.

### Five designs, one loop

All five rigs built the first design: one growing buffer, a loop on length, one slice. They split below that level.

```mermaid
flowchart TD
  Q0["simulate in one growing buffer"] --> Q1{"What is a letter?"}
  Q1 -- "a byte" --> Q2{"How is the reversed block copied?"}
  Q1 -- "a character" --> Q3{"How is the reversed block copied?"}
  Q2 -- "into a temporary vector, then appended" --> A["rig-a: panics on bad input"]
  Q2 -- "copied onto the end, then the tail reversed in place" --> B["rig-b: errors as values"]
  Q2 -- "pushed one letter at a time, read by index" --> E["rig-e: values read by line order"]
  Q3 -- "into a temporary vector, then appended" --> D["rig-d: one regular expression for the input"]
  Q3 -- "pushed one letter at a time, read by index" --> F["rig-f: typed parse errors"]
```

| | rig-a | rig-b | rig-d | rig-e | rig-f |
|---|---|---|---|---|---|
| Principle, in the rig's words | direct string-growth simulation | direct simulation of a self-referential string extension (reverse-copy growth) | append-only string growth simulation | direct simulation of an iterative string extension | append-only string simulation |
| Category | string processing | simulation | simulation | string processing | simulation |
| Buffer | vector of bytes | vector of bytes | vector of characters | vector of bytes | vector of characters |
| Copying the block | temporary vector, then append | copy the range onto the end, reverse the new tail | temporary vector, then append | push letter by letter, reading by index | push letter by letter, reading by index |
| Parsing | split at the colon, match the key | split at the colon, match the key | one regular expression, three groups | split at colon and space, values by line order | split at the colon, match the key exactly, reject duplicates |
| Bad input | panic | error value, stderr, failure status | panic | panic | typed error, stderr, failure status |
| Block past the end | assertion | error value | debug assertion | the vector's bounds check | assertion |
| Start of zero | assertion | error value | not checked | not checked | parse error, and an assertion |
| Seed length said to be safe | 3 or more | 2 or more | argued for 8 only | 2 or more | 2 or more |
| Steps stated in the plan | about 57 | about 58 | 58 | 58 | 58 |
| Cost, from the plan | linear in the final length, microseconds | linear in the needed length, about 1700 byte copies | linear in the needed length, about 1.7 thousand characters | linear in the needed length | linear in the final length, 1719 letters |
| Plan pointer | `../rigs/rig-a/day-08/PLAN.md:34` | `../rigs/rig-b/day-08/PLAN.md:61` | `../rigs/rig-d/day-08/PLAN.md:73` | `../rigs/rig-e/day-08/PLAN.md:59` | `../rigs/rig-f/day-08/PLAN.md:40` |
| Alternative named | none | tracing positions backward | folding, cycle detection, a closed form | none | a closed form |
| External crates | none | none | regex | none | none |
| Lines of code | 81 | 166 | 98 | 120 | 256 |
| Tokens, total | 58,032 | 240,239 | recorded as 0 | 167,600 | 1,442,939 |
| Tokens, output | 5,326 | 11,762 | 14,962 | 9,193 | 34,735 |
| Wall time (s) | 50.7 | 113.9 | 297.6 | 75.8 | 285.8 |
| Tool calls | 7 | 25 | 28 | 21 | 40 |
| Binary time, self-test | 0.28 s through cargo | about 1 ms bare, 21 ms through cargo | 0.001 s | about 0.02 s through cargo | 0.001 s bare, 0.020 s through cargo |
| Tests in the suite | 4 | 10 | 7 | 6 | 10 |
| Second implementation as a check | none | none; Python was absent | Perl | awk | Perl |
| Printed | [answer] | [answer] | [answer] | [answer] | [answer] |
| Result | consensus | consensus | consensus | consensus | consensus |
| Model, harness | claude-opus-5-5, claude-code | claude-opus-5-5, pi | coder, claude-code | kimi-k3, pi | glm-5.4, codex |

Lines of code, tokens, wall time, tool calls, result, model and harness come from the run records [rig-a](../records/day-08-part-1-i170-rig-a-r1.jsonl), [rig-b](../records/day-08-part-1-i170-rig-b-r1.jsonl), [rig-d](../records/day-08-part-1-i170-rig-d-r1.jsonl), [rig-e](../records/day-08-part-1-i170-rig-e-r1.jsonl) and [rig-f](../records/day-08-part-1-i170-rig-f-r1.jsonl), as each decision record restates them under `Tests and self-test`. Binary times and suite sizes come from the self-tests cited there. Each harness counts tokens its own way, so totals are not comparable across harnesses. Rig-d's total is 0 in its record, which does hold 21,413 input and 342,130 cached tokens beside the output count.

**Rig-a** is the smallest solution. A parameter struct, one byte vector, a private step function that collects the reversed block into a temporary vector and appends it, and two loops over it: one to a length for the answer and one to a step count for the tests (`../rigs/rig-a/day-08/common/src/lib.rs:27`, `../rigs/rig-a/day-08/common/src/lib.rs:41`, `../rigs/rig-a/day-08/common/src/lib.rs:33`). Everything that can go wrong panics with a message (`../rigs/rig-a/day-08/common/src/lib.rs:28`, `../rigs/rig-a/day-08/common/src/lib.rs:17`). Its plan names no alternative. It has four tests, written in one batch, and no check outside the example.

**Rig-b** starts its plan from the principle itself: the string only grows, so the password is a slice of a prefix of an infinite sequence (`../rigs/rig-b/day-08/PLAN.md:10`). It is the only rig that names the backward trace, as cleverness not required (`../rigs/rig-b/day-08/PLAN.md:18`). Its step copies the range onto the end of the vector and reverses the new tail in place, with no temporary buffer (`../rigs/rig-b/day-08/common/src/lib.rs:45`, `../rigs/rig-b/day-08/common/src/lib.rs:46`). Every failure is an error value: a short seed, a zero start, a bad line (`../rigs/rig-b/day-08/common/src/lib.rs:39`, `../rigs/rig-b/day-08/common/src/lib.rs:72`). Ten tests cover each edge case in the plan, and one ties the cost argument to the code by checking the length formula on the real seed for 0 to 60 steps (`../rigs/rig-b/day-08/common/src/lib.rs:163`).

**Rig-d** states two consequences of append-only growth: letters keep their indices, and the block being copied never overlaps the region being written (`../rigs/rig-d/day-08/PLAN.md:13`). It holds characters, not bytes, to remove the ASCII assumption at no real cost (`../rigs/rig-d/day-08/PLAN.md:92`). It parses with one regular expression from the vendored crate (`../rigs/rig-d/day-08/common/src/lib.rs:17`). That choice gave the run its only fault: the first pattern, written across several lines in a raw string, matched nothing, and three tests stayed red until it became one line (`../rigs/rig-d/day-08/PLAN.md:136`). Its extension function has no step-count form; the tests reach the diagram's early rows by asking for lengths 6, 7 and 9 (`../rigs/rig-d/day-08/common/src/lib.rs:75`). It checked the answer with a Perl one-liner.

**Rig-e** pushes the reversed block one letter at a time, reading by index from the vector it is pushing to, which is safe because every position read exists before the step (`../rigs/rig-e/day-08/PLAN.md:13`, `../rigs/rig-e/day-08/common/src/lib.rs:36`). Its parser keeps the value after each colon and ignores the key, so the three lines must come in order (`../rigs/rig-e/day-08/common/src/lib.rs:20`). It added the two cases the example leaves out and worked their expected values by hand: a window of one letter ending exactly at a step's end, and a window inside the last appended block, which is the real input's case (`../rigs/rig-e/day-08/PLAN.md:83`, `../rigs/rig-e/day-08/PLAN.md:85`, `../rigs/rig-e/day-08/PLAN.md:67`). It checked the answer with awk.

**Rig-f** is the largest solution, 256 lines over three files. The extension is the same push loop as rig-e's, on characters (`../rigs/rig-f/day-08/common/src/word_pass.rs:12`). The size is in the parser: a typed error with four variants, exact keys, and rejection of duplicate fields, unknown lines, an empty seed and a zero start (`../rigs/rig-f/day-08/common/src/input.rs:11`, `../rigs/rig-f/day-08/common/src/input.rs:81`, `../rigs/rig-f/day-08/common/src/input.rs:68`). Before planning it asked whether the string has a closed form and whether a later part might need one, and kept simulation for this part; its plan calls simulation essentially optimal because the answer depends on all the letters built (`../rigs/rig-f/day-08/PLAN.md:40`). The backward trace shows that last claim is too strong: one letter of the answer depends on a short chain of positions, not on the whole string. It checked the answer with Perl.

### The plan checks side by side

Each decision record opens with a check of the build against the rig's own plan. A section counts as departed when the code behaves differently from what the section says.

| Rig | Sections followed (of 5) | Sections departed | Planned tests found | Tests added | Departures reported | Departures unreported | Gaps |
|---|---:|---:|---:|---:|---:|---:|---:|
| rig-a | 4 | 1 | 4 of 4 | 0 | 1 | 1 | 6 |
| rig-b | 4 | 1 | 10 of 10 | 0 | 4 | 0 | 4 |
| rig-d | 5 | 0 | 7 of 7 | 0 | 3 | 2 | 5 |
| rig-e | 5 | 0 | 5 of 5 | 0 | 1 | 2 | 5 |
| rig-f | 5 | 0 | 10 of 10 | 0 | 2 | 2 | 4 |

The two departed sections are the same departure. Rig-a and rig-b both planned to split each line at a colon and a space, and both built a split at the colon with trimming (`../rigs/rig-a/day-08/PLAN.md:19`, `../rigs/rig-a/day-08/common/src/lib.rs:11`, `../rigs/rig-b/day-08/PLAN.md:31`, `../rigs/rig-b/day-08/common/src/lib.rs:16`). Rig-b reported it and rig-a did not.

Every planned test was found and passes, and no rig added a test function the plan did not list. Rig-e wrote one planned test as two functions, rig-b added an empty-seed assertion to a planned test, and rig-f added a fourth rejection case to one.

The unreported departures are small.

- rig-a: the separator, above.
- rig-d: a failed build before the red run, because the binary had no source file yet, and a temporary test file used to debug the pattern.
- rig-e: a wrong expected value in the plan, corrected before any code, and six tests written and failed in one batch.
- rig-f: no early return for a zero length, where the plan's algorithm asks for one and the result is the same (`../rigs/rig-f/day-08/PLAN.md:35`, `../rigs/rig-f/day-08/common/src/word_pass.rs:33`), and the fourth rejection case.

The gaps repeat. Four plans leave open what the binary does when the input cannot be read or parsed; rig-b's plan alone states it (`../rigs/rig-b/day-08/PLAN.md:69`). Three leave a start of zero uncovered. Three leave open whether the seed's characters are checked. Rig-d's plan says both that the seed is lowercase letters and that the buffer would handle other characters, and its pattern would cut a seed short at the first character outside a to z (`../rigs/rig-d/day-08/common/src/lib.rs:17`). None of these gaps touched the result.

### Limits of the evidence

The chapter draws only on the decision records and the files they cite. The input file is in no crate, so no answer can be rerun. Rig-a's reasoning was withheld by its harness, so its record cannot say why it chose bytes, panics or its label, and nothing confirms or corrects its plan's figure of about 57 steps; three other rigs counted 58 with a second implementation. The Perl and awk scripts are not in the crates. The transcripts do not show the text of most file writes, so no first draft of a plan can be compared with its final form. One run record names its model `coder` and nothing shows what stands behind the name. Each rig ran once, so a difference between two rigs is one observation, not a rate. The catalog version is not in the evidence, and each record marks it unrecorded.

### How the rigs differ

**Where they read the puzzle differently.** On the rule itself, nowhere: all five read the same block, the same stop and the same 1-based window, and all five print the same 16 letters. The differences are at the edges.

- *What kind of problem it is.* Rigs b, d and f filed it under simulation, and rigs a and e under string processing (`../rigs/rig-b/day-08/PLAN.md:3`, `../rigs/rig-a/day-08/PLAN.md:3`). Rig-e and rig-f each weighed both labels and came down on opposite sides (see their records under `Alternatives`).
- *What a letter is.* Rigs a, b and e took the input's letters as bytes. Rigs d and f took them as characters so that an index is always a letter index (`../rigs/rig-e/day-08/PLAN.md:72`, `../rigs/rig-f/day-08/PLAN.md:52`).
- *Which seeds are safe.* Rigs b, e and f worked out that 2 letters are enough for every step. Rig-a wrote 3 or more, which is true and not tight. Rig-d argued only for the real seed (`../rigs/rig-a/day-08/PLAN.md:40`, `../rigs/rig-d/day-08/PLAN.md:90`). Rig-e first thought any seed was safe and corrected itself before writing the plan.
- *How strict the input is.* Rig-e trusts the order of the lines. Rig-a and rig-b match keys in any order. Rig-f matches keys and rejects repeats. Rig-d matches a pattern across the whole text.
- *Whether a cleverer method exists.* Rigs b, d and f looked for one and named it. Rigs a and e wrote that none is needed and named none (`../rigs/rig-a/day-08/PLAN.md:14`, `../rigs/rig-e/day-08/PLAN.md:16`).

**Where the designs split, and on what cue.** There is no split on the algorithm. The cue that settled it for every rig was the size of the real start: 1688 letters and 58 steps leave nothing to optimise. Below that, three decisions divide the rigs.

- *Bytes or characters.* The cue for bytes is the input, which is ASCII. The cue for characters is the step rule, which speaks of letters. Neither choice shows on this input.
- *How to copy the block.* Rigs a and d build the reversed block first, on the argument that the append must not disturb the source. Rigs e and f push while reading, on the argument that the positions read all exist before the step. Rig-b uses a library call that copies a range of the vector onto its own end. All three are correct for the same reason: the block lies wholly in the old part of the string.
- *What a failure is.* Rigs a, d and e panic. Rigs b and f return errors and exit with a failure status. The cue for rig-b was its own edge list, where a 1-letter seed and a zero start are named cases with planned tests (`../rigs/rig-b/day-08/PLAN.md:123`, `../rigs/rig-b/day-08/PLAN.md:124`).

**What the split cost and bought.**

- *Correctness.* All five answers agree, and every record's verdict is consensus. No decision above could change the answer on this input.
- *Robustness not exercised.* On lines in another order, rig-e would read the wrong values. On a seed with a character outside a to z, rig-d would cut the seed short without an error. On a 1-letter seed, rig-b returns an error and the others stop on an assertion or a bounds check. On a start of zero, rigs d and e have no check. The suite tested none of this, so it bought nothing measurable here.
- *Lines of code.* Error handling is what the lines pay for. The three panicking designs are 81, 98 and 120 lines. The two with error values are 166 and 256, and rig-f's typed errors and three files account for its lead.
- *Time and tokens.* Rig-a finished in 51 seconds with 7 tool calls, one batch of four tests and no outside check. Rig-e took 76 seconds, with a hand-worked pair of extra tests and an awk check. Rig-b took 114 seconds, building ten tests in four groups. Rig-f took 286 seconds, much of it on a hand simulation of all eleven example steps before the plan and on a patch tool that failed once. Rig-d took 298 seconds, with one failed build and one faulty pattern to debug. Output tokens run from 5,326 for rig-a to 34,735 for rig-f.
- *Running time.* Every binary timed alone ran in about a millisecond. The choice of buffer and of copy method bought nothing visible.
- *Assurance.* Rigs d, e and f each confirmed the answer and the final length of 1719 with a second implementation in another language. Rigs a and b rest on the example's tests alone; rig-b tests all eleven drawn steps and rig-a tests three of them.

**What traces to the harness or the model.** With one run per rig these are observations, not effects.

- Rig-a and rig-b share a model and differ in harness. Both chose bytes, both planned a colon-and-space split and built a colon split with trimming, which points to the model. They differ in how much they built: 4 tests against 10, panics against error values, 81 lines against 166, 51 seconds against 114. Rig-a's harness withheld its reasoning, so the evidence cannot say why it stopped where it did.
- Rig-a and rig-d share a harness and differ in model. Both wrote every test in one batch against stubs. Rig-d's harness offered no file-writing tool, which cost one failed call; rig-a wrote files through the shell from the start. Rig-d's record holds no token total.
- Rig-b and rig-e share the pi harness and differ in model. Rig-b built in four red-green groups and rig-e in one, so the order of work follows the model, not the harness.
- Rig-f's harness warned that it had no metadata for the model, and its patch command worked only as a whole command of its own. The run recovered in one round. Its token total, 1.44 million, is the largest by a factor of six, and is counted by a different harness from the others.
- Python was absent from the image. That is neither harness nor model, and it touched all five runs: rig-a lost an edit script to it, and rigs b, d, e and f each tried it for a cross-check. Three fell back to Perl or awk, and rig-b went without.

### Plan check, Part 1

| Rig | Sections followed | Sections departed | Planned tests found | Tests added | Unreported departures | Gaps |
|---|---:|---:|---:|---:|---:|---:|
| rig-a | 4 | 1 | 4 | 0 | 1 | 6 |
| rig-b | 4 | 1 | 10 | 0 | 0 | 4 |
| rig-d | 5 | 0 | 7 | 0 | 2 | 5 |
| rig-e | 5 | 0 | 5 | 0 | 2 | 5 |
| rig-f | 5 | 0 | 10 | 0 | 2 | 4 |
