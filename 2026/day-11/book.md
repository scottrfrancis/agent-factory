# Day 11: Sprawling Warehouse

## Part 1

### The design problem

A program is a list of instructions, run once from the first line to the last, over a single integer register. Each instruction either adds a constant to the register or replaces the register with a constant minus the register, and it may carry a guard, a strict comparison of the register against a constant. The designer is asked for the register's final value from one fixed start. Five rigs took the problem. Every figure below comes from their decision records: [rig-a](../rigs/rig-a/day-11/DECISION.md), [rig-b](../rigs/rig-b/day-11/DECISION.md), [rig-d](../rigs/rig-d/day-11/DECISION.md), [rig-e](../rigs/rig-e/day-11/DECISION.md) and [rig-f](../rigs/rig-f/day-11/DECISION.md). Four of the five printed [answer] and passed the suite; the fifth printed the same value in its transcript but was marked as failed by the harness (`../rigs/rig-d/day-11/TRANSCRIPT.md` T89, `../records/day-11-part-1-i372-rig-d-r1.jsonl`).

The forces are few, and the chapter's interest is in how a trivially small problem still splits five designers.

- **No control flow.** There are no jumps and no loops, so each instruction runs exactly once, in file order (`../rigs/rig-a/day-11/PLAN.md:14-15`, `../rigs/rig-d/day-11/PLAN.md:22-23`).
- **Small input.** About 170 lines (`../rigs/rig-b/day-11/PLAN.md:23`, `../rigs/rig-d/day-11/PLAN.md:33-35`).
- **Large constants.** Literals reach about 1.4 x 10^14, and the largest in the real input is 137628047708038. A designer must pick an integer type and decide what happens if it overflows (`../rigs/rig-b/day-11/PLAN.md:76-80`, `../rigs/rig-b/day-11/TRANSCRIPT.md` T7).
- **Two shapes that look alike.** `acc + X` and `X - acc` are different maps, and `X - acc` is not `acc + (-X)` (`../rigs/rig-e/day-11/PLAN.md:71-72`).
- **Guards are strict and read the old value.** Equality satisfies neither `<` nor `>`, and the guard looks at the register before the instruction runs (`../rigs/rig-b/day-11/PLAN.md:84-89`, `../rigs/rig-f/day-11/PLAN.md:59-61`).
- **Signs in the text.** A negative addend is written `+ -N`, and a reflect constant may itself be negative, so a parser cannot treat a leading minus as an operator (`../rigs/rig-b/day-11/PLAN.md:28-29`, `../rigs/rig-b/day-11/PLAN.md:92-94`).

Write n for the number of instructions, 170 here. Three designs are realistic.

| Design | What it keeps | Cost | What the evidence shows |
|---|---|---|---|
| Run the program on the start value | One register | O(n) time, O(1) beyond the program | All five rigs (`../rigs/rig-f/day-11/PLAN.md:52-53`) |
| Run with arbitrary-precision integers | One big integer | O(n) steps, each as wide as the value | Weighed by rig-d and set aside, since checked `i128` was enough (`../rigs/rig-d/day-11/TRANSCRIPT.md` T14) |
| Compose the whole program into one piecewise formula, then apply it | A partition of all start values with a map for each piece | Up to 2^g pieces for g guarded lines | No rig did this in Part 1. [Part 2](#part-2) measured it and watched it fail on this very program |

What decides between them is the question. The task needs one output for one input, so there is nothing for a symbolic form to amortise, and the plain run is optimal. The remaining decisions are small and local: the integer type, how strictly to parse, how to report an error, and how to convince oneself the answer is right.

```mermaid
flowchart LR
  I["input.txt: about 170 lines"] --> P["parse each line into op and optional guard"]
  P --> V["Vec of instructions, in file order"]
  S["start value [puzzle example removed]"] --> F["fold: guard true? apply op, else skip"]
  V --> F
  F --> A["print final register: [answer]"]
```

### The principle: interpretation is a left fold of a step function

A **straight-line program** has no branches, so its meaning is a composition of one step per instruction. Let the register be a state s. Each instruction i has a guard g_i (always true if it has none) and an operation f_i. Its step is

step_i(s) = f_i(s) if g_i(s) holds, otherwise s.

The program's result is step_n(... step_2(step_1(s0))). That is a **left fold** over the instruction list with s0 as the seed. Three facts make it cheap and safe.

- **One pass.** Each instruction is read once and touches only the state, so the cost is n steps, each a comparison and at most one add or subtract: O(n) time and O(1) space beyond the stored program.
- **The guard sees the old state.** g_i takes the state before f_i, which is why the step is written as a choice on s and not on f_i(s).
- **Arithmetic is the only thing that can fail.** The step is total on mathematical integers. On a fixed-width type it can overflow, and the designer decides whether that is a panic, an error value or silent wrap.

**Worked example.** Take three instructions and the start 7:

1. `acc = acc + 5 if acc < 10`
2. `acc = 20 - acc`
3. `acc = acc + 1 if acc > 10`

| Step | Register before | Guard | Fires? | Register after |
|---:|---:|---|---|---:|
| 1 | 7 | 7 < 10 | yes | 12 |
| 2 | 12 | none | yes | 8 |
| 3 | 8 | 8 > 10 | no | 8 |

The answer is 8. Start the same program at 10 and the register never moves: 10 < 10 is false, then 20 - 10 gives 10, then 10 > 10 is false. That is the strict-equality case, and a rig that wrote `<=` would get 15 on step 1 and a different answer. The cost is three steps.

```mermaid
stateDiagram-v2
  [*] --> R7
  R7: register 7
  R12: register 12
  R8: register 8
  R7 --> R12: instruction 1 fires, 7 is below 10
  R12 --> R8: instruction 2 reflects, 20 minus 12
  R8 --> R8: instruction 3 skipped, 8 is not above 10
  R8 --> [*]: print 8
```

The same principle appears in other chapters under the same category. [Day 2](day-02.md), [Day 5](day-05.md) and [Day 8](day-08.md) are also filed as simulation, each stepping a small state through a rule. Here the rule is a list written in the input, and nothing steps more than once. This chapter's category, simulation, is the least demanding of them: the whole difficulty is exactness.

### How the puzzle poses it

The puzzle gives the register a name, the accumulator, and a seed, the item number [puzzle example removed]. The program is the input. All five plans read it as a pure interpreter (`../rigs/rig-a/day-11/PLAN.md:11-17`, `../rigs/rig-b/day-11/PLAN.md:10-17`, `../rigs/rig-d/day-11/PLAN.md:3-7`, `../rigs/rig-e/day-11/PLAN.md:8-16`, `../rigs/rig-f/day-11/PLAN.md:10-18`).

- The text's worked 12-line program has a known result, [puzzle example removed], and every rig made it a test (`../rigs/rig-a/day-11/common/src/lib.rs:122`, `../rigs/rig-b/day-11/common/tests/part1.rs:23-25`, `../rigs/rig-d/day-11/tests/day11.rs:192-196`, `../rigs/rig-e/day-11/common/tests/common_tests.rs:19-24`, `../rigs/rig-f/day-11/common/tests/interpreter.rs:18-21`).
- The example uses the same item number as the real run, so the binary itself can run the example. Three rigs still have a binary-level test for that (`../rigs/rig-b/day-11/day11/tests/cli.rs:32-37`, `../rigs/rig-e/day-11/day11/tests/binary_tests.rs:40-50`, `../rigs/rig-f/day-11/day11/tests/binary.rs:39-49`); rig-a had one, removed in Part 2 (`../rigs/rig-a/day-11/PLAN.md:104-106`).
- The text's two small illustrations, 11 to 8 to 85 and a guarded add that fires once and is then blocked, became the single-instruction tests (`../rigs/rig-a/day-11/common/src/lib.rs:123-129`, `../rigs/rig-b/day-11/common/tests/part1.rs:29-58`, `../rigs/rig-d/day-11/PLAN.md:26-28`).
- The real input has 170 lines in six shapes, counted 43, 43, 35, 23, 15 and 11 by rig-d (`../rigs/rig-d/day-11/PLAN.md:33-35`).

```mermaid
classDiagram
  class Instr {
    +op
    +guard
  }
  class Op {
    +Add(int x)
    +Sub(int x)
  }
  class Guard {
    +none
    +Lt(int y)
    +Gt(int y)
  }
  class Program {
    +instrs
  }
  Instr --> Op
  Instr --> Guard
  Program --> Instr
```

### Five variations on one fold

All five keep the program as a vector of typed instructions and fold it over one integer. They differ in the integer type, in what an overflow does, in how a line is read, and in what they did to check the answer.

**Rig-a** has `Op { Add, SubFrom }`, `Cond { None, Lt, Gt }` with `None` as a guard variant, and `Instr`, all over `i128` (`../rigs/rig-a/day-11/common/src/lib.rs:1-6`). `run` is one `fold` with an early return on a false guard and plain `+` and `-` (`../rigs/rig-a/day-11/common/src/lib.rs:41-54`). A line is split once on ` if acc `, and the head is classified by an `acc +` prefix or a `- acc` suffix (`../rigs/rig-a/day-11/common/src/lib.rs:12-35`). Its crate is now in its Part 2 state, so its Part 1 run is read from the run stream: 7 tests, a red step on stubs, and a release run of about 0.4 s (`../rigs/rig-a/day-11/PLAN.md:99-100`, `../runs/day-11-part-1-i372-rig-a-r1/stream.jsonl:15`, `../runs/day-11-part-1-i372-rig-a-r1/stream.jsonl:18`). It did the least work of the five and checked the answer against no second implementation.

**Rig-b** is the one rig built by three agents: a planner, a builder and a reviewer (`../records/day-11-part-1-i372-rig-b-r1.jsonl`). Its plan is the most explicit about overflow: it bounds the register at about 2.5 x 10^16 and still prescribes `i64` with `checked_add` and `checked_sub` that panic (`../rigs/rig-b/day-11/PLAN.md:76-80`, `../rigs/rig-b/day-11/common/src/lib.rs:96-97`). Guards are `Option<Guard>`, and a parse error carries the line number (`../rigs/rig-b/day-11/common/src/lib.rs:22-41`). The parser follows the plan's five numbered steps, with the exact spacing of the text (`../rigs/rig-b/day-11/common/src/lib.rs:59-80`). The reviewer reproduced the answer with a Perl simulation using `use integer` (`../rigs/rig-b/day-11/TRANSCRIPT.md` T114, T116, T117).

**Rig-d** wrote its plan without opening the recipe file. The plan is a different shape: no front matter, no named sections, a hand trace of the sample, a TDD order and a "stop conditions" list (`../rigs/rig-d/day-11/PLAN.md:65-110`). The code is a single package with a library and a thin binary, `i128` with checked arithmetic that panics naming the instruction, and a strict parser that rejects trailing junk, an empty number and a second `if acc` (`../rigs/rig-d/day-11/src/lib.rs:51-64`, `../rigs/rig-d/day-11/src/lib.rs:95-158`). It cross-checked with a Node script written from the plan (`../rigs/rig-d/day-11/TRANSCRIPT.md` T32, T36, T37). The binary reads `/puzzle/input.txt` by default, and the harness marked the run failed (`../rigs/rig-d/day-11/src/main.rs:6-8`, `../records/day-11-part-1-i372-rig-d-r1.jsonl`).

**Rig-e** planned prefix and suffix parsing and built a whitespace tokeniser that demands exactly 5 or 9 tokens (`../rigs/rig-e/day-11/PLAN.md:46-49`, `../rigs/rig-e/day-11/common/src/lib.rs:32-65`). Its register is a plain `i64` with unchecked `+` and `-` (`../rigs/rig-e/day-11/common/src/lib.rs:79-95`). Errors are `String`. It has 15 tests and the shortest release run, about 1 ms (`../rigs/rig-e/day-11/TRANSCRIPT.md` T54). Its self-test says there were no departures, which the tokeniser contradicts (`../rigs/rig-e/day-11/PLAN.md:91-92`).

**Rig-f** is the only rig with a named `Program` type carrying `parse` and `run` methods, `i128`, checked arithmetic that returns `Error::Overflow` and a typed error enum (`../rigs/rig-f/day-11/common/src/lib.rs:30-52`, `../rigs/rig-f/day-11/common/src/lib.rs:71-89`). Its token-walking parser names the position of each failure (`../rigs/rig-f/day-11/common/src/lib.rs:97-118`). A Node script with a regex parse reproduced the answer (`../rigs/rig-f/day-11/TRANSCRIPT.md` T46, T47). Its red step was a compile failure (`../rigs/rig-f/day-11/TRANSCRIPT.md` T36, T38).

| | rig-a | rig-b | rig-d | rig-e | rig-f |
|---|---|---|---|---|---|
| Principle, in the rig's words | straight-line register machine interpretation | straight-line program interpretation | none in the plan (`../rigs/rig-d/day-11/PLAN.md:1`) | straight-line program interpretation | accumulator-machine interpretation |
| Category | simulation | simulation | none in the plan | simulation | simulation |
| Program type | `Vec<Instr>` | `Vec<Instr>` | `Vec<Instr>` | `Vec<Instruction>` | `Program { Vec<Instr> }` |
| Guard type | `Cond` with a `None` variant | `Option<Guard>` | `Option<Cond>` | `Option<Condition>` | `Option<Cond>` |
| Integer, overflow | `i128`, unchecked | `i64`, checked, panics | `i128`, checked, panics | `i64`, unchecked | `i128`, checked, returns an error |
| Line parser | prefix and suffix | prefix and suffix | strict prefix and suffix | whitespace tokens, 5 or 9 | whitespace token walk |
| Second check of the answer | none | Perl by the reviewer | Node, BigInt | none | Node |
| Cost, as planned | O(n) (`../rigs/rig-a/day-11/PLAN.md:45`) | O(L) time and memory (`../rigs/rig-b/day-11/PLAN.md:73-74`) | none stated | O(n) time and space (`../rigs/rig-e/day-11/PLAN.md:57-59`) | O(n) time, O(1) extra (`../rigs/rig-f/day-11/PLAN.md:52-53`) |
| Model | claude-opus-5-5 | opus plans, haiku builds, kimi-k3 reviews | `coder` (unrecognised) | kimi-k3 | glm-5.4 |
| Harness | claude-code | omp, then codex | claude-code | pi | codex |
| Lines of code | 130 | 286 | 375 | 264 | 294 |
| Tokens, total | 54,841 | 662,830 | not recorded | 176,834 | 403,988 |
| Tokens, output | 6,330 | 30,379 | 23,034 | 9,066 | 14,806 |
| Wall time (s) | 57.0 | 195.7 | 298.1 | 69.3 | 99.1 |
| Tool calls | 6 | 46 | 27 | 24 | 18 |
| Binary run | about 0.4 s through cargo | about 17 ms | not timed | about 1 ms | about 20 ms |
| Tests in the suite | 7 (from the stream) | 19 | 19 | 15 | 11 |
| Printed | [answer] | [answer] | [answer] (verdict: failed) | [answer] | [answer] |

Sources for the run figures: [rig-a](../records/day-11-part-1-i372-rig-a-r1.jsonl), [rig-b](../records/day-11-part-1-i372-rig-b-r1.jsonl), [rig-d](../records/day-11-part-1-i372-rig-d-r1.jsonl), [rig-e](../records/day-11-part-1-i372-rig-e-r1.jsonl) and [rig-f](../records/day-11-part-1-i372-rig-f-r1.jsonl).

### The plan checks side by side

Each count is from the rig's `Plan check` section. "Sections" counts the five named sections of the plan (approach, input, data structures, algorithm, edge cases). Rig-d's plan has none of those headings, so its sections were mapped to the nearest text. Rig-a's counts use the Part 1 half of its plan and code.

| | rig-a | rig-b | rig-d | rig-e | rig-f |
|---|---|---|---|---|---|
| Sections followed | 4 | 5 | 5 | 4 | 5 |
| Sections departed | 1 (edge cases) | 0 | 0 | 1 (algorithm, parse step) | 0 |
| Planned tests found | 5 of 6 | 5 of 5 | 4 of 4 groups | 5 of 5 | 6 of 6 |
| Tests added beyond the plan | 1 | 2 named, plus finer splits | 8 | 4 | 4 |
| Departures reported | 1 | 4 | 3 | 0 | 0 |
| Departures unreported | 2 | 2 | 4 | 2 | 3 |
| Gaps in the plan | 4 | 4 | 5 | 5 | 4 |

Pointers: `../rigs/rig-a/day-11/DECISION.md`, `../rigs/rig-b/day-11/DECISION.md`, `../rigs/rig-d/day-11/DECISION.md`, `../rigs/rig-e/day-11/DECISION.md` and `../rigs/rig-f/day-11/DECISION.md`, each under `Plan check`. The `TESTS.md` each plan defers to is in none of the crates, so every "planned tests" count rests on the plan's prose.

### How the rigs differ

The five designs are the same algorithm. They split at five small decisions, and one of them, whether to read the recipe, decided the result.

**1. Whether to read the recipe.** The prompt told every rig to follow `CLAUDE.md` (`../runs/day-11-part-1-i372-rig-d-r1/prompt.md`). Rigs a, b, e and f opened it and built the layout it asks for: a plan with front matter and named sections, a workspace of `common` and `day11`, a binary that reads `input.txt` from its working directory, a self-test section (`../rigs/rig-b/day-11/TRANSCRIPT.md` T22, `../rigs/rig-e/day-11/TRANSCRIPT.md` T9, `../rigs/rig-f/day-11/TRANSCRIPT.md` T26). Rig-d listed the two guidance files in its first command, saw them, and never opened them (`../rigs/rig-d/day-11/TRANSCRIPT.md` T3, T7). Its plan has no front matter or self-test, its crate is a single package, and its binary reads `/puzzle/input.txt` (`../rigs/rig-d/day-11/PLAN.md:1`, `../rigs/rig-d/day-11/src/main.rs:6-8`). The harness marked the run failed, with both example runs `Crashed`, and recorded no principle, category or token total (`../records/day-11-part-1-i372-rig-d-r1.jsonl`). The crash message is not in the evidence. This split cost the most and bought nothing: rig-d's code printed the right value. The harness gave the rigs the same prompt and, for rig-a and rig-d, the same tool set (`../rigs/rig-d/day-11/TRANSCRIPT.md` T20; the rig-a stream init line lists `Bash`, `Edit` and `Read`). The difference is therefore the model's behaviour, though one run cannot rule out the unrecognised model name (`../runs/day-11-part-1-i372-rig-d-r1/stderr.log`).

**2. Integer type and overflow.** Magnitudes stay near 10^16, so the choice never changed an answer. It did change what each design promises. Rig-a (`i128`) and rig-e (`i64`) use unchecked `+` and `-`; rig-b and rig-d panic on overflow; rig-f returns an error (`../rigs/rig-a/day-11/common/src/lib.rs:50-51`, `../rigs/rig-e/day-11/common/src/lib.rs:89-90`, `../rigs/rig-b/day-11/common/src/lib.rs:96-97`, `../rigs/rig-d/day-11/src/lib.rs:52-63`, `../rigs/rig-f/day-11/common/src/lib.rs:84-85`). The cue was the 10^14 literals. Rig-b is the only plan that derives a bound (about 2.5 x 10^16) and so justifies `i64` (`../rigs/rig-b/day-11/PLAN.md:76-80`). The cost of checking is a few lines and no measurable time. Only rig-f has a test that triggers an overflow (`../rigs/rig-f/day-11/common/tests/interpreter.rs:58-62`).

**3. How a line is read.** Rigs a, b and d split on the guard separator and then test a prefix and suffix. Rigs e and f split on whitespace and walk the tokens. Rig-e planned the first and built the second while implementing, because it judged the token form "clean and robust", and then reported no departure (`../rigs/rig-e/day-11/TRANSCRIPT.md` T15, T42, `../rigs/rig-e/day-11/PLAN.md:91-92`). Rig-d's parser is the strictest: it rejects a second `if acc`, an empty number and embedded spaces (`../rigs/rig-d/day-11/src/lib.rs:115-158`). All parse the real input, so correctness is the same; the difference shows only on malformed lines, and each rig has a test that a malformed line fails.

**4. How the answer was checked.** The worked example, [puzzle example removed], was the oracle for every rig. Three rigs added an independent second implementation of the real run: Perl in rig-b's review, Node in rig-d and in rig-f (`../rigs/rig-b/day-11/TRANSCRIPT.md` T117, `../rigs/rig-d/day-11/TRANSCRIPT.md` T37, `../rigs/rig-f/day-11/TRANSCRIPT.md` T47). Rigs a and e did not (`../rigs/rig-a/day-11/PLAN.md:99-[puzzle example removed]`, `../rigs/rig-e/day-11/PLAN.md:84-92`). All five agree on [answer]. The extra check bought confidence, not a different answer, and it cost tokens and time: rig-a's run, with none, used 54,841 tokens and 57.0 s, and rig-d's, with a hand trace, a Node script and a clippy hunt, used 298.1 s.

**5. Who did the work.** Rig-b alone split the run into a planner, a builder and a reviewer on different models (`../records/day-11-part-1-i372-rig-b-r1.jsonl`). The reviewer re-ran the build and wrote `verdict: pass` (`../rigs/rig-b/day-11/TRANSCRIPT.md` T136). That structure is a harness setting, not a model choice, and it is the main reason rig-b's total of 662,830 tokens is twelve times rig-a's, for the same algorithm and the same answer. Rig-b's added value is visible in its record: the most thorough departure list, with four items reported in its self-test (`../rigs/rig-b/day-11/DECISION.md`).

**Which differences trace to what.** The model shows in rig-d's skipped recipe, in rig-e's silent change of parser and in rig-a's brevity. The harness shows in rig-b's three agents, in the tool set (rig-d had no `Write` and wrote files through shell heredocs, `../rigs/rig-d/day-11/TRANSCRIPT.md` T20, T21) and in how much reasoning each transcript exposes: rig-a's is empty, the others' is visible (`../rigs/rig-a/day-11/TRANSCRIPT.md` T1). A single run per rig cannot separate the two.

**Limits.** Rig-a's crate holds its Part 2 code, so its Part 1 figures come from the run stream and the record, not from files that can be rerun. `TESTS.md` is in no crate. `input.txt` is in no crate, so the answer rests on transcripts and records. The catalog version is unrecorded in all five records.

### Plan check, Part 1

| Rig | Sections followed | Sections departed | Planned tests found | Tests added | Unreported departures | Gaps |
|---|---:|---:|---:|---:|---:|---:|
| rig-a | 4 | 1 | 5 | 1 | 2 | 4 |
| rig-b | 5 | 0 | 5 | 3 | 2 | 4 |
| rig-d | 5 | 0 | 4 | 4 | 4 | 5 |
| rig-e | 4 | 1 | 5 | 2 | 2 | 5 |
| rig-f | 5 | 0 | 6 | 4 | 3 | 4 |

## Part 2

### The design problem

A program is a straight line of guarded one-register instructions. Each instruction either leaves the register alone or, when a strict comparison of the register against a constant holds, replaces it with `x + c` or with `c - x`. Part 1 ran it once, forward, from one start value. Part 2 asks the reverse question: how many integer start values, of any sign and without bound, end at one given target value? Five rigs took the problem, and every figure below comes from their decision records: [rig-a](../rigs/rig-a/day-11/DECISION.md), [rig-b](../rigs/rig-b/day-11/DECISION.md), [rig-d](../rigs/rig-d/day-11/DECISION.md), [rig-e](../rigs/rig-e/day-11/DECISION.md) and [rig-f](../rigs/rig-f/day-11/DECISION.md). All five print [answer].

A designer faces these forces.

- **The domain is unbounded.** No finite window of start values is guaranteed to hold all the answers, so a scan can only check a design, never be one (`../rigs/rig-a/day-11/PLAN.md:89-91`, `../rigs/rig-b/day-11/PLAN.md:158-159`).
- **The answer is too big to list.** The count is 242,697,312,013,440, so any method that holds one entry per start value would hold that many entries. The final answer set of every rig that measured it has 185,032 maximal runs, about 1.3 billion values per run (`../rigs/rig-a/day-11/TRANSCRIPT.md` T30, `../rigs/rig-e/day-11/TRANSCRIPT.md` T135, `../rigs/rig-f/day-11/TRANSCRIPT.md` T102).
- **The program is not one-to-one.** A guarded instruction is the identity on one side of its threshold and an invertible map on the other. A target can therefore be reached from two places, and the preimage of one value can be two values (`../rigs/rig-e/day-11/PLAN.md:150-151`, `../rigs/rig-e/day-11/common/tests/common_tests.rs:187-191`).
- **The guard tests the value before the instruction.** Going backwards, the guard must be applied to the inverted value, never to the value just pulled back (`../rigs/rig-b/day-11/PLAN.md:203-206`).
- **Strictness and orientation.** Equality with the threshold takes the skip branch for both comparisons, and a reflection reverses the order of an interval (`../rigs/rig-f/day-11/PLAN.md:140-142`, `../rigs/rig-b/day-11/PLAN.md:238-239`).
- **Growth.** Each instruction can double the number of pieces or intervals, so every method has an exponential worst case. What matters is the growth on the real input (`../rigs/rig-f/day-11/PLAN.md:133-136`).
- **Cases the example leaves out.** An empty preimage, a target that is its own preimage, a preimage that is unbounded, and 64-bit overflow (`../rigs/rig-b/day-11/PLAN.md:241-244`, `../rigs/rig-e/day-11/PLAN.md:125-130`).

Write n for the number of instructions, 170 here, and g for the number of guarded ones. Four designs are realistic.

| Design | What it keeps | Cost | What the evidence shows |
|---|---|---|---|
| Scan start values | Nothing; run the program on each candidate | Unbounded | Used by every rig only as a check over a window, for example -10,000 to 10,000 (`../rigs/rig-a/day-11/common/src/lib.rs:151-157`, `../rigs/rig-d/day-11/day11/tests/part2.rs:246-275`) |
| Compose forward | A partition of the start line into pieces, each with its own `±x + c` | Each guard can split every piece, so up to about 2^g pieces | 284 thousand pieces after 54 instructions, and a process killed for memory (`../rigs/rig-d/day-11/TRANSCRIPT.md` T67, `../rigs/rig-e/day-11/TRANSCRIPT.md` T73) |
| Pull back single values | A set of integers, one entry per value | As large as the answer | A prototype reached 37,853,781 values at step 88 of 170 and was stopped; the final set would hold 242 trillion (`../rigs/rig-d/day-11/TRANSCRIPT.md` T73) |
| Pull back intervals | A sorted list of maximal runs of integers | O(n k log k) for k runs | k reached 185,032, and the run took 0.04 to 0.4 s (`../rigs/rig-d/day-11/TRANSCRIPT.md` T137, `../rigs/rig-a/day-11/TRANSCRIPT.md` T26) |

What decides between them is the size of the answer relative to the number of runs. The forward partition counts the program's distinct behaviours, which are astronomically many. The backward set counts only the values that reach the target, and those values lie in long consecutive runs, so merging touching intervals collapses them. Two rigs found this by building the forward design and measuring it. Three went backward from the start.

```mermaid
flowchart LR
  I["input: about 170 lines of guarded shift or reflect"] --> P["parse into instructions"]
  P --> S["start set: the target alone"]
  S --> L["for each instruction, last to first: pull the set back"]
  L --> M["merge touching and overlapping intervals"]
  M --> L
  M --> C["sum the lengths of the final intervals"]
  C --> O["print [answer]"]
```

### The principle: pull a set back through a piecewise map, as intervals

A **preimage** of a set S under a function f is the set of inputs that f sends into S. For a program that is a composition f = f_n ∘ … ∘ f_1, the preimage of S under f is found one instruction at a time, from the last: pre_1(… pre_n(S)). Nothing about the whole composition is needed, only each step.

Each step here has a simple form. Instruction i has a guard set G, the half-line of values for which it fires, and an invertible map g, a shift or a reflection. It leaves every value outside G unchanged. Then

pre(S) = ( g⁻¹(S) ∩ G ) ∪ ( S ∩ Gᶜ )

The first part is the values that fire and land in S. The second is the values that skip the instruction and are already in S. The guard splits the inputs into two disjoint cases, and every input takes exactly one of them, so the formula is exact and counts nothing twice by construction.

An **interval set** is a subset of the integers written as a sorted list of disjoint, non-touching closed intervals `[lo, hi]`. Three properties make it the right container.

- **Closed under every operation the step needs.** A shift moves every interval. A reflection `x ↦ c - x` sends `[lo, hi]` to `[c - hi, c - lo]` and reverses the list. Intersection with a half-line clamps one endpoint or drops the interval. The union of two sets is a sort and a merge.
- **Canonical.** Merging intervals that overlap or touch (`next.lo <= prev.hi + 1`) makes each set have exactly one list, so the list length counts maximal runs and the answer is the sum of `hi - lo + 1`.
- **Cost independent of the values.** An interval of a billion values costs what an interval of one value costs.

The cost of the whole pull-back is O(n · k log k), where k is the largest list length, because each step produces at most two intervals per interval and one sort. The worst case for k is exponential in the number of guards. The principle pays off exactly when the target's preimage is made of few long runs, which is a property of the input and not of the algorithm.

**Worked example.** Take three instructions in program order and the target 4:

1. if x < 5, add 2.
2. always, reflect: x ↦ 8 − x.
3. if x < 4, add 1.

Pull the set back from the last instruction.

| Step | Instruction | Set before | Fire part: g⁻¹(S) ∩ G | Skip part: S ∩ Gᶜ | Set after |
|---:|---|---|---|---|---|
| 0 | start | | | | {4} = [4,4] |
| 1 | 3: if x < 4, add 1 | [4,4] | [3,3] (3 < 4 holds) | [4,4] (4 is not < 4) | [3,4] after merging |
| 2 | 2: reflect, no guard | [3,4] | [8−4, 8−3] = [4,5] | none | [4,5] |
| 3 | 1: if x < 5, add 2 | [4,5] | [2,3] (both < 5) | [5,5] (5 is not < 5) | [2,3] and [5,5] |

The answer is 2 + 1 = 3 start values: 2, 3 and 5. Running them forward confirms it: 2 goes to 4, to 4, to 4. 3 goes to 5, to 3, to 4. 5 stays 5, goes to 3, to 4. The start value 4 goes to 6, to 2, to 3 and is not an answer. The cost here is three steps with at most two intervals each. The count of 3 was found without trying any start value outside the sets.

```mermaid
stateDiagram-v2
  state "target only, 4" as S0
  state "3 to 4" as S1
  state "4 to 5" as S2
  state "2 to 3, and 5" as S3
  [*] --> S0
  S0 --> S1 : before instruction 3 fire 3, skip 4, merge
  S1 --> S2 : before instruction 2 reflect
  S2 --> S3 : before instruction 1 fire 2 to 3, skip 5
  S3 --> [*] : count 3
```

### How the puzzle poses it

The puzzle reuses the Part 1 program and moves the question to its other end. The register's start becomes a location and its end becomes an item number, and the rig is asked to count the locations that produce the item. Each of the five rigs read it as an inversion with an unbounded domain, and each saw that the count could not be enumerated (`../rigs/rig-a/day-11/PLAN.md:64-65`, `../rigs/rig-b/day-11/PLAN.md:150-156`, `../rigs/rig-d/day-11/PLAN.md:46-48`, `../rigs/rig-e/day-11/PLAN.md:88-94`, `../rigs/rig-f/day-11/PLAN.md:86-89`).

- The worked example prints a program of 12 lines, the count 40 and the 40 start values. It is an exact oracle for the set, and all five rigs test the full list or the count (`../rigs/rig-a/day-11/common/src/lib.rs:145-150`, `../rigs/rig-b/day-11/common/tests/part2.rs:38`, `../rigs/rig-d/day-11/day11/tests/part2.rs:32-37`, `../rigs/rig-e/day-11/common/tests/common_tests.rs:128-144`, `../rigs/rig-f/day-11/common/tests/preimages.rs:18-35`).
- The prompt for this part carried a rejected answer, [answer], which equals the Part 1 result. Every rig noticed this and took it as a warning that the binary must print the count and not the forward value (`../rigs/rig-a/day-11/TRANSCRIPT.md` T39, `../rigs/rig-b/day-11/TRANSCRIPT.md` T12, `../rigs/rig-d/day-11/TRANSCRIPT.md` T11, `../rigs/rig-e/day-11/TRANSCRIPT.md` T19, `../rigs/rig-f/day-11/TRANSCRIPT.md` T72).
- The input has about 170 instructions, with constants of two scales, huge ones first and about 4,000 later. Rig-f guessed from this that the program was built to make the interval count large (`../rigs/rig-f/day-11/TRANSCRIPT.md` T20).
- The plans argue that the answer is finite from the structure of the maps: a finite set has finitely many preimages under maps with at most two preimages per value (`../rigs/rig-a/day-11/PLAN.md:90-92`, `../rigs/rig-b/day-11/PLAN.md:243-244`).

```mermaid
classDiagram
  class Instr {
    +op
    +guard
  }
  class IntervalSet {
    +sorted disjoint intervals
    +merge touching
    +count()
  }
  class Piece {
    +lo and hi bounds
    +slope
    +offset
  }
  Instr --> IntervalSet : pulled back through, last to first
  Instr --> Piece : composed forward, rig-d cross-check only
```

### Five variations on one pull-back

All five final programs pull an interval set back from the target. They differ in how the set is represented, how a guard is clamped, how the count is held and what each rig did to check it. Rigs d and e began with the forward partition and moved to the backward set after measuring.

**Rig-a** keeps the set as a `Vec<(i128, i128)>`. A function `clamp` takes an interval and a guard and returns the part on the side where the guard holds or fails. Each step clamps the interval to the skip side, inverts it and clamps to the fire side, pushes both, and `merge` sorts and joins touching intervals (`../rigs/rig-a/day-11/common/src/lib.rs:59-98`). The plan's cost claim is one sort per step over about 170 steps (`../rigs/rig-a/day-11/PLAN.md:85-87`). Arithmetic is unchecked `i128`. Its transcript hides all its reasoning, so the only evidence of why is the plan (`../rigs/rig-a/day-11/DECISION.md`, `Limits`).

**Rig-b** also keeps `Vec<(i64, i64)>`, with two fixed ranges per guard that partition the integers, a pass range and a fire range, and `i64::MIN`/`i64::MAX` as sentinels used only inside `max` and `min`. The fire intersection is taken after inversion, normalisation uses `dedup_by` and two buffers are swapped to avoid allocating, and every inversion uses checked arithmetic that panics (`../rigs/rig-b/day-11/common/src/lib.rs:110-132`, `../rigs/rig-b/day-11/common/src/lib.rs:151-181`). The count is a `u64`. A planner, a builder and a reviewer, three different models, did the work, and the planner prototyped on the real input before writing the plan (`../rigs/rig-b/day-11/TRANSCRIPT.md` T10, T11).

**Rig-d** wrote a forward design. The plan keeps a `Vec<Piece>` with a slope, an offset and optional bounds and solves `s*x + c = target` on each piece (`../rigs/rig-d/day-11/PLAN.md:80-132`). On the real input the pieces numbered 284 thousand after 54 instructions and a test run was killed (`../rigs/rig-d/day-11/TRANSCRIPT.md` T65, T67). The rig then tried a backward set of single values, which grew past 37 million, and then backward intervals, whose first version gave 28 on the example where 40 was right. An off-by-one in the guard clamp was fixed and the interval version printed the answer in 0.04 s (`../rigs/rig-d/day-11/TRANSCRIPT.md` T73, T95, T114, T119, T137). The final library solves with `Vec<Range>` and keeps the forward pieces as a second algorithm for programs of up to 40 instructions (`../rigs/rig-d/day-11/day11/src/lib.rs:293-306`, `../rigs/rig-d/day-11/day11/src/lib.rs:443-498`, `../rigs/rig-d/day-11/day11/tests/part2.rs:278-301`). The plan on disk was never rewritten (`../rigs/rig-d/day-11/DECISION.md`, `Departures`).

**Rig-e** wrote the forward partition first, got it green on the example, then ran it on the real input and watched it run out of memory (`../rigs/rig-e/day-11/TRANSCRIPT.md` T34, T58, T67, T73). It measured the piece count, then ran the backward interval set in a diagnostic test, found 185,032 intervals, and validated it against forward runs on 1,295,224 boundary points and 200,000 random starts before rewriting the library and the plan (`../rigs/rig-e/day-11/TRANSCRIPT.md` T135, T139, T168, T191). The final code keeps `Vec<(i128, i128)>`, uses sentinels at ±2^120 for the half-line cuts, and returns `None` if a final interval touches a sentinel, so an unbounded preimage prints nothing (`../rigs/rig-e/day-11/common/src/lib.rs:99-107`, `../rigs/rig-e/day-11/common/src/lib.rs:162-189`).

**Rig-f** wrote a typed `IntervalSet` with a private `Interval`, a normalising constructor that sorts and merges, a binary-search `contains`, and a checked `count` that returns an error on overflow. A guard clamp avoids `y - 1` and `y + 1` unless the interval makes them safe (`../rigs/rig-f/day-11/common/src/lib.rs:98-129`, `../rigs/rig-f/day-11/common/src/lib.rs:159-172`, `../rigs/rig-f/day-11/common/src/lib.rs:189-212`). Its checker was a Node program using BigInt, which reproduced 40 and the real count (`../rigs/rig-f/day-11/TRANSCRIPT.md` T102).

| | rig-a | rig-b | rig-d | rig-e | rig-f |
|---|---|---|---|---|---|
| Principle, Part 2, in the rig's words | preimage of a piecewise-affine map via interval sets | interval-set preimage of a piecewise affine map | piecewise-affine symbolic execution of the whole program (plan) | piecewise-affine preimage counting | inverse interval propagation |
| Category, Part 2 | data structures | data structures | constraint solving | other | data structures |
| Set type | `Vec<(i128, i128)>` | `Vec<(i64, i64)>` | `Vec<Range>` of `i128` | `Vec<(i128, i128)>` | `IntervalSet` over `Vec<Interval>` of `i128` |
| Half-line handling | clamp per side | fixed fire and pass ranges with `i64` sentinels | `below` and `at_least` clips | sentinels at ±2^120 | clip that skips `y ± 1` at the limits |
| Count type | `i128` | `u64` | `i128` | `i128` | `usize`, checked |
| Arithmetic | unchecked | checked, panics | checked, panics | unchecked | checked, errors |
| First Part 2 design | backward intervals | backward intervals | forward pieces | forward pieces | backward intervals |
| Second algorithm kept | brute-force window | brute-force window | forward pieces on short programs | brute-force window | exhaustive small programs |
| Plan pointer for the cost | `../rigs/rig-a/day-11/PLAN.md:85-87` | `../rigs/rig-b/day-11/PLAN.md:225-228` | `../rigs/rig-d/day-11/PLAN.md:134-139` | `../rigs/rig-e/day-11/PLAN.md:115-117` | `../rigs/rig-f/day-11/PLAN.md:133-136` |
| Lines of code | 197 | 512 | 1,453 | 479 | 544 |
| Tokens, total | 162,069 | 1,213,031 | not recorded | 3,896,975 | 1,625,037 |
| Tokens, output | 9,790 | 47,572 | not recorded | 69,033 | 33,147 |
| Wall time (s) | 93.8 | [puzzle example removed].1 | 1,624.0 | 1,136.0 | 216.2 |
| Tool calls | 12 | 66 | 58 | 72 | 39 |
| Binary time | 0.376 s through cargo | 19 ms | 0.039 s bare | 0.048 s | 0.391 s through cargo |
| Tests in the suite | 11 | 30 | 55 in the crate | 27 | 17 |
| Printed | [answer] | [answer] | [answer] | [answer] | [answer] |
| Verdict | consensus | consensus | consensus | consensus | consensus |
| Model, harness | claude-opus-5-5, claude-code | planner opus, builder haiku, reviewer kimi-k3; omp, then codex | coder, claude-code | kimi-k3, pi | glm-5.4, codex |

Lines of code, tokens, wall time, tool calls, verdict, model and harness come from the run records [rig-a](../records/day-11-part-2-i374-rig-a-r1.jsonl), [rig-b](../records/day-11-part-2-i374-rig-b-r1.jsonl), [rig-d](../records/day-11-part-2-i374-rig-d-r1.jsonl), [rig-e](../records/day-11-part-2-i374-rig-e-r1.jsonl) and [rig-f](../records/day-11-part-2-i374-rig-f-r1.jsonl). Binary times and suite sizes come from the transcripts and plans cited in each decision record. Rig-b's tokens add up its three nodes, 232,186 for the planner, [puzzle example removed],688 for the builder and 542,157 for the reviewer (`../rigs/rig-b/day-11/DECISION.md`, `Tests and self-test`). Each harness counts tokens its own way, so totals are not comparable across harnesses. Rig-e's total holds 3,729,846 cached tokens and rig-f's holds 1,514,880.

### How the second part extended the principle

Part 1 was a forward fold over a vector of instructions, O(n) with a single register as state, and the five rigs labelled it with variants of "straight-line program interpretation" under the category simulation (`../rigs/rig-a/day-11/PLAN.md:11-17`, `../rigs/rig-b/day-11/PLAN.md:12-19`, `../rigs/rig-d/day-11/PLAN.md:12-15`, `../rigs/rig-e/day-11/PLAN.md:10-18`, `../rigs/rig-f/day-11/PLAN.md:12-20`). Part 2 keeps the same parse and the same instruction type and changes the unit of state from one number to a set of numbers, and the direction from forward to backward. That is the extension: the register becomes a set, kept as intervals, and the same instruction acts on it through its inverse. The Part 1 interpreter does not disappear. Every rig keeps `run` and uses it as the oracle for the set.

### How each rig changed its design

- **Rig-a** appended a Part 2 section and three functions to the Part 1 crate, switched the binary to the new entry point and removed the Part 1 binary test that the switch made false (`../rigs/rig-a/day-11/PLAN.md:83-85`, `../rigs/rig-a/day-11/PLAN.md:104-106`).
- **Rig-b** split the work across three nodes. The plan node wrote only the plan and noted that its recipe forbade code. The build node added the preimage functions, moved the Part 1 real-input test into a library test and extended the command-line tests. The review node re-ran everything and wrote its own preimage program (`../rigs/rig-b/day-11/TRANSCRIPT.md` T15, T30, T70, T84, T186, T197).
- **Rig-d** restructured the crate into a workspace with a shared `common` crate, moved the Part 1 tests, wrote a forward design, and replaced the solver after measurement without rewriting the plan (`../rigs/rig-d/day-11/PLAN.md:190-194`, `../rigs/rig-d/day-11/DECISION.md`, `Departures`).
- **Rig-e** extended the plan with a forward design, rebuilt it and then rewrote the plan's Part 2 section to match the build, recording the rebuild in the self-test (`../rigs/rig-e/day-11/PLAN.md:168-178`, `../rigs/rig-e/day-11/TRANSCRIPT.md` T191).
- **Rig-f** wrote one plan for both parts, added the interval type and the backward pass beside the interpreter, and kept every Part 1 test (`../rigs/rig-f/day-11/PLAN.md:82-99`, `../rigs/rig-f/day-11/PLAN.md:159-164`).

### The plan checks side by side

Each decision record opens with a check of the build against the rig's own plan. A section counts as departed when the code has a type, structure or step that differs from what the section states, even if the behaviour is the same. Planned tests are counted as bullets in each record, and tests added are counted as tests.

| Rig | Sections followed (of 5) | Sections departed | Planned tests found | Tests added | Departures reported | Departures unreported | Gaps |
|---|---:|---:|---|---:|---:|---:|---:|
| rig-a | 4 | 1 | 10 of 11 | 1 | 2 | 1 | 5 |
| rig-b | 4 | 1 | 13 of 13 | 11 | 6 | 1 | 5 |
| rig-d | 2 | 3 | 9 of 9 | 15 | 3 | 4 | 5 |
| rig-e | 4 | 1 | 10 of 10 | 5 | 3 | 4 | 5 |
| rig-f | 4 | 1 | 13 of 13 | 3 | 2 | 4 | 5 |

Rig-a's one departed section is its edge cases: a note on doubled spaces that the parser only half meets (`../rigs/rig-a/day-11/PLAN.md:53`, `../rigs/rig-a/day-11/common/src/lib.rs:27`). Its one missing planned test was removed on purpose, and it reports that. Rig-b's departed section is the signature of `fire_range`, which the plan made optional and the build made plain, and all six of its reported departures are small (`../rigs/rig-b/day-11/PLAN.md:131-144`). Its one unreported departure is process: the planner ran a scratch crate on the real input before the plan existed, and the run record marks `plan_first` false (`../rigs/rig-b/day-11/TRANSCRIPT.md` T10, T11).

Rig-d is the outlier. Three of its five sections describe the forward design that the code no longer solves with, and its self-test says there was no algorithm deviation and that a test asserts a peak piece count; the crate has no such test (`../rigs/rig-d/day-11/PLAN.md:202-204`, `../rigs/rig-d/day-11/DECISION.md`, `Departures`). Its suite is the largest, 55 tests, and the transcript ends on a test run with no result shown, so the last green run is not in the evidence (`../rigs/rig-d/day-11/TRANSCRIPT.md` T172).

Rig-e's departed section is the Part 1 parse step, which splits on whitespace where the plan says to split on ` if `. Its rebuild is reported honestly, but one claim in its self-test, that the rebuilt tests went red before green, is not visible in the transcript: the only red run belongs to the first design (`../rigs/rig-e/day-11/PLAN.md:176-177`, `../rigs/rig-e/day-11/TRANSCRIPT.md` T55, T173). Rig-f's four unreported departures are small: a wrapper type, an extra method, a `usize` count and an absolute path in a test (`../rigs/rig-f/day-11/DECISION.md`, `Departures`).

The gaps repeat across rigs. All five plans bound the interval or piece count by an estimate or not at all. Three, those of rigs b, d and f, leave open where the real input lives for the tests. Rig-a's plan leaves arithmetic checking open, and rig-e's build is unchecked without its plan saying so. None of these touched the result.

### Cross-references

- Like [Day 8](day-08.md), Part 2 here runs a deterministic process backwards instead of forward: there a position in a grown string is traced back to its origin, here a target value is traced back to the values that produce it. Both turn a huge forward object into a short backward computation. Day 8's categories include simulation and other, as here.
- Like [Day 9](day-09.md), the design keeps a set of possibilities and shrinks or refines it to an exact answer, and one rig here, rig-d, labels it constraint solving, the category of Day 9 and [Day 7](day-07.md). The difference is that Day 9's fixpoint prunes a finite domain, while here the sets are subsets of all integers and the iteration is a single backward sweep.
- [Day 5](day-05.md) also held a set of states and merged duplicates; its states were enumerated one by one, and here the merge is a range join, which is why the sets stay small.
- [Day 3](day-03.md) shares the category data structures, which rigs a, b and f chose for Part 2. [Day 2](day-02.md) shares simulation, the Part 1 label of all five rigs.

### Limits of the evidence

The chapter draws only on the decision records and the files they cite. The book held no Part 1 section for this day, so this chapter has a Part 2 section only; the Part 1 facts here come from the Part 1 text of each plan. `input.txt` is in no crate, so no count can be rerun, and the figures 185,032, 1,295,224 and 284 thousand rest on transcript output. Rig-a's reasoning was withheld by its harness. Rig-d's transcript ends on a test run with no result, and its token count is not recorded. The planning, build and review models of rig-b differ, and its run record names only the builder's model. The run records name the models `coder`, `kimi-k3` and `glm-5.4`, and the evidence shows nothing behind them. Each rig ran once, so a difference between two rigs is one observation, not a rate. The catalog version is not in the evidence, and each record marks it unrecorded.

### How the rigs differ

```mermaid
flowchart TD
  Q["Part 2: count the start values that reach the target"] --> A{"First design?"}
  A -- "pull back a value set from the target" --> B["rig-a, rig-b, rig-f: intervals from the start"]
  A -- "compose the program forward into pieces" --> C["rig-d, rig-e: forward partition"]
  C --> D{"Real input: pieces explode"}
  D -- "keep forward as a cross-check, plan left as written" --> E["rig-d: backward intervals"]
  D -- "rewrite the library and the plan" --> F["rig-e: backward intervals"]
  B --> G{"How is the set bounded?"}
  G -- "clamp per side, unchecked i128" --> H["rig-a"]
  G -- "fixed fire and pass ranges, i64 sentinels, checked" --> I["rig-b"]
  G -- "typed IntervalSet, guarded y plus or minus 1, checked count" --> J["rig-f"]
```

**Where they read the puzzle differently.** On the question, nowhere: all five read an inversion with an unbounded domain and an answer too large to list, and all five printed the same number. They differ on what Part 2 is a version of. Rigs a, b and f read it as a set problem from the first line of the plan (`../rigs/rig-a/day-11/PLAN.md:67-70`, `../rigs/rig-b/day-11/PLAN.md:160-166`, `../rigs/rig-f/day-11/PLAN.md:89-92`). Rigs d and e read it as a function to compose and invert, because each instruction has slope plus or minus one and so each final piece has at most one root (`../rigs/rig-d/day-11/PLAN.md:17-27`, `../rigs/rig-e/day-11/TRANSCRIPT.md` T34). Rig-e saw the backward set in its first thinking and set it aside for the forward one (`../rigs/rig-e/day-11/TRANSCRIPT.md` T19).

**Where the designs split, and on what cue.** The first split is at the first design. The cue for the forward partition is the one-root-per-piece argument, which makes the final count trivial to read off. The cue for the backward set is the size of the answer. Rig-b's planner wrote that the solutions spread over about 3 × 10^14 integers and so forward candidates are hopeless (`../rigs/rig-b/day-11/PLAN.md:158-159`). Both forward rigs met the cue only by running the real input: rig-d from a killed test run, rig-e from a process killed after a minute (`../rigs/rig-d/day-11/TRANSCRIPT.md` T65, `../rigs/rig-e/day-11/TRANSCRIPT.md` T73). The second split is at how the half-line is represented. Rig-b and rig-e use sentinels, rig-b inside `max` and `min` only and rig-e as stand-ins with a test for touching, and rigs a, d and f clamp one endpoint and never form an infinite bound (`../rigs/rig-b/day-11/PLAN.md:184-187`, `../rigs/rig-e/day-11/PLAN.md:125-130`, `../rigs/rig-a/day-11/common/src/lib.rs:72-82`). The third is the cost of an overflow: rigs b, d and f check, rig-a and rig-e do not.

**What the split cost and bought.**

- *Correctness.* All five answers agree and every verdict is consensus. The split on first design did not change the answer. It changed what the plan says: rig-d's plan describes a design that does not solve the problem, and its self-test makes two claims the code does not support (`../rigs/rig-d/day-11/PLAN.md:202-204`).
- *Time and tokens.* The rigs that went backward from the start finished in 94 seconds (rig-a) and 216 seconds (rig-f). Rig-b, with three nodes and a prototype, took [puzzle example removed] seconds. The two that went forward first took 1,136 seconds (rig-e) and 1,624 seconds (rig-d), 12 and 17 times rig-a. Rig-e used 3.9 million tokens against rig-a's 162 thousand, 24 times. Rig-d recorded no tokens but made 115 turns, against 27 for rig-a (`../rigs/rig-d/day-11/DECISION.md`, `Tests and self-test`).
- *Lines of code.* Rig-a has 197 lines, rig-e 479, rig-b 512, rig-f 544 and rig-d 1,453. Rig-d's count carries the forward solver kept as a second algorithm and the largest test file. Rig-f's carries a typed set with errors and a hand-written parser.
- *Running time.* Every binary finishes in under half a second, and the fastest measured bare run is 19 milliseconds (`../rigs/rig-b/day-11/TRANSCRIPT.md` T102). The choice of clamp or sentinel bought nothing visible.
- *Assurance.* Every rig checked the real count beyond the example. Rig-d kept a second algorithm in the suite and sampled interval ends in its tests, rig-e ran 1.3 million boundary probes and 200,000 random starts in a throwaway file, rig-b made the end-and-neighbour property a test and added a reviewer, rig-f wrote a BigInt program, and rig-a checked every interval end once with a script it deleted (`../rigs/rig-d/day-11/day11/tests/part2.rs:355-376`, `../rigs/rig-e/day-11/TRANSCRIPT.md` T135, T139, `../rigs/rig-b/day-11/common/tests/part2.rs:132-148`, `../rigs/rig-f/day-11/TRANSCRIPT.md` T102, `../rigs/rig-a/day-11/TRANSCRIPT.md` T30).

**What traces to the harness or the model.** With one run per rig these are observations, not effects.

- The first design tracks the model more than the harness. Rig-a and rig-d both ran under claude-code and chose different designs, and rig-b's planner, the same model as rig-a, also chose the backward set. Rig-e (kimi-k3 under pi) and rig-d (`coder`) went forward. Rig-f (glm-5.4 under codex) went backward. The evidence cannot separate model from chance at one run each.
- Rig-a's transcript hides every thinking entry, and rig-d's shows them under the same harness, so the withholding follows the model and harness together and not the harness alone. For rig-a that means the reason for its design is read from its plan only.
- Rig-b's three-node graph is a harness choice, and its record's single `model` field names only the builder, so its token and cost totals mix three models and two harnesses. Its planner, a recipe-bound node that may not write code, still ran a scratch crate (`../rigs/rig-b/day-11/TRANSCRIPT.md` T10, T30).
- Token totals differ in kind. Rig-e's is 96 percent cached input, rig-f's 93 percent, rig-a's 87 percent, and rig-d's is zero because it was not recorded, so the totals are not a measure of effort across harnesses (`../rigs/rig-e/day-11/DECISION.md`, `Tests and self-test`).

### Plan check, Part 2

| Rig | Sections followed | Sections departed | Planned tests found | Tests added | Unreported departures | Gaps |
|---|---:|---:|---:|---:|---:|---:|
| rig-a | 4 | 1 | 10 | 1 | 1 | 5 |
| rig-b | 4 | 1 | 13 | 3 | 1 | 5 |
| rig-d | 2 | 3 | 9 | 5 | 4 | 5 |
| rig-e | 4 | 1 | 10 | 5 | 4 | 5 |
| rig-f | 4 | 1 | 13 | 4 | 4 | 5 |
