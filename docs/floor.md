---
id: DOC-factory-floor
type: overview
status: current
owner: author
updated: 2026-12-09
visibility: public
tags: [agent-factory, floor, lines, isa-88]
---

# The factory floor

This page describes how the factory runs a puzzle part: the hosts, the lines and their units, the path one part takes, and the rules that decide when an answer leaves the floor. [`plan.md`](plan.md) specifies each component, and the ADRs in [`decisions/`](decisions/) record why it is built that way. The terms follow ISA-88, the batch control standard, as the last section maps them.

## The floor

![The factory floor across five hosts. A part enters along the top, runs on the live units in dev's process cell, and leaves along the bottom through the vote, the gate and Advent of Code's answer check. A rejection comes back to the units as rework.](figures/floor.svg)

A part goes out along the top of the drawing and comes back along the bottom:

1. Advent of Code unlocks a puzzle at 21:00 Pacific. Intake on hasami fetches the page and the input once, caches them, and opens an issue for the part in the private data repo. That issue is the part's job order.
2. The controller on dev polls the issue thread and parses each issue (receiving inspection). It starts a seat for the validator unit and one for each line that the HOLD file does not hold.
3. Each seat runs its unit in a container of its own, under a control recipe. The validator writes the part's example suite from the puzzle's examples, and each line plans and builds a Rust crate. A unit reaches its model only through the LiteLLM proxy.
4. The controller builds each line's crate, runs the binary on the suite and the real input, and checks the answer against the bounds that earlier rejections set (in-process inspection).
5. When two lines print the same answer inside the bounds, the controller comments it on the issue. With an empty suite, the two lines must run on different models (B-70).
6. The gate on hasami rebuilds the crate in its own container, runs it, submits the answer and comments Advent of Code's verdict on the thread (final inspection). An accepted part 1 opens part 2.
7. A rejected answer becomes a new bound, and the lines rework the part with it.

Each night runs under Scott's go. A day driver on dev calls intake and the gate over ssh, and the controller's timer picks up the issues. After the floor, each held line reruns the day's parts on its own, so its results still reach the publish set. The explainer audits each line's plan against its code and writes the day's chapter. At 21:40 the next night, the publish job on hasami sends every line's code, its redacted design files, the run records without answers and the scoreboard through the publish filter, and opens a pull request in this repo, which is merged after an independent leak scan.

## Hosts

| Host | Role | What runs there |
| --- | --- | --- |
| hasami | DMZ, and the only host with the Advent of Code session cookie | Intake, the gate, the alarms, the publish job, the ledger and the puzzle cache. Each OpenClaw job runs one Rust helper ([ADR-0001](decisions/ADR-0001-hasami-openclaw-io-dev-work.md)). |
| GitHub | the conduit between hasami and dev | The private data repo's issues, crates and run records, and this public repo ([ADR-0008](decisions/ADR-0008-public-code-private-data.md)). |
| dev.local | the factory | The controller, the unit containers, the LiteLLM proxy, the explainer, and the HOLD and STOP files. |
| Studio | model back end and workshop | oMLX serving `coder` to lines C and D. Claude Code sessions here write the factory's own builds, which are tested on dev ([ADR-0013](decisions/ADR-0013-builds-on-studio-subagents.md)). |
| dev-ai | model back end | Ollama, which serves Kimi K3 and GLM-5.4 from Ollama's cloud, and vLLM serving `workhorse`. |
| BladeRunner14 | line G | Line G's unit and its local llama.cpp model, reached over ssh through `af-remote` ([ADR-0014](decisions/ADR-0014-line-g-on-bladerunner.md)). |
| Anthropic | model back end | Opus 5.5 for lines A and B, Sonnet 5.5 for the validator and Fable 5.2 for the explainer. |

## Lines

| Line | Agent: harness and model | Model server | On the floor |
| --- | --- | --- | --- |
| A | Claude Code, Opus 5.5 | Anthropic | every night |
| B | pi, Opus 5.5 | Anthropic | every night |
| C | pi, `coder` | Studio's oMLX | odd days, and makes up even days |
| D | Claude Code, `coder` | Studio's oMLX | even days, and makes up odd days |
| E | pi, Kimi K3 | Ollama's cloud through dev-ai | every night |
| F | Codex, GLM-5.4 | Ollama's cloud through dev-ai | every night |
| G | omp, Qwen3.6-35B-A3B | llama.cpp on BladeRunner14 | make-ups and evals only ([ADR-0017](decisions/ADR-0017-line-g-leaves-the-floor.md)) |
| Validator | Claude Code, Sonnet 5.5 | Anthropic | every part |

The lines are set up as comparisons. Two harnesses share each of two models: Claude Code and pi on Opus 5.5 (A and B), and on `coder` (D and C). One harness, pi, runs on three models (B, C and E). C and D share Studio's `coder`, which serves one line at a time, so they alternate nights and the resting line makes up the day after the floor ([ADR-0018](decisions/ADR-0018-lines-c-and-d-alternate-on-coder.md)). `config/rigs.toml` names each line's unit, and `config/publish.toml` names the lines that are published. A line that drops out of a part keeps its row as a dropout, and nothing backfills it.

## One run

![One run on one unit: the control recipe, a harness session with the plan and build operations, the suite and bounds, the vote, and the gate. Red paths are the exceptions: dropout, rework, stuck, and a rejection that comes back as rework.](figures/run.svg)

A run is one seat: one unit carrying out one control recipe for one part. The plan and build operations happen inside one harness session, and the controller sees only what that session leaves in the workspace. Each seat has a wall limit, 45 minutes a part by default (`AF_PART_SECONDS`), and a token budget. A seat stopped at its wall limit is still built and checked (B-74).

The red paths are the exception handling:

- A failed case sends the line back as rework with its failing cases in the prompt, up to three runs a seat.
- A session that never started, or whose host went away, is a dropout.
- With no runs left and no agreement, the part is commented stuck once, and Scott decides what happens next.
- A rejection by Advent of Code becomes a new bound, and the lines rework the part.

A `STOP` file on dev or hasami stops the line. Seven alarm rules on hasami watch spend against each key's budget, slow runs, waiting model back ends, a stopped line and a part with no answer.

## The approach

- A coded controller owns the control flow, and no model decides what happens next ([ADR-0005](decisions/ADR-0005-coded-controller-first.md)).
- The lines are N-version programming with an acceptance test: independently built versions vote, and the validator's example suite is the test ([ADR-0010](decisions/ADR-0010-factory-validates-before-hasami.md)).
- Answers climb an escalation ladder: the line's self-test, the suite, the bounds, a second line, the gate on another host, and Advent of Code as the outside oracle. A check with nothing to check sends the claim up a rung, which is why an empty suite needs two models.
- The runner is a Strategy: a Docker runner on dev and a remote runner for BladeRunner14 behind one interface.
- The issue-thread parsers on both hosts and the publish filter follow data-diode list control. The filter applies a black list, then redaction, then the same rules again as a gate ([ADR-0016](decisions/ADR-0016-publish-every-line-and-its-design.md)).
- Containment keeps units away from everything but their model. No unit holds an Advent of Code cookie or a GitHub token, every harness's web tools are off, and the proxy is the only host a unit can reach, except line G's, which reaches only the model server on its own network ([ADR-0006](decisions/ADR-0006-containment-docker-then-ax.md)).
- The `STOP` file is the andon cord, and a stuck part asks for a person, so a fault stops the line where it happens.
- Prompts change only by reviewed pull request, and each run record holds a hash of every prompt layer the unit received.
- Spend has caps per key ([ADR-0003](decisions/ADR-0003-api-keys-litellm-caps.md)), and smoke tests run on local models.

## Vocabulary

The factory's parts carry ISA-88 and ISA-95 names, with inspection terms from 21 CFR 820.80 (Scott, 2026-12-06 and 2026-12-09).

| Term | Source | On this floor |
| --- | --- | --- |
| Agent | Pocock, industry usage | A model in its harness, such as Claude Code on Opus 5.5. The environment is what the agent acts on: its boundary comes with the rig class, its contents with the run. |
| Rig class | equipment class (ISA-95) | An agent with its setup (harness adapter, model adapter and settings) and its container image. Rigs of one class are interchangeable. Today a rig's harness and model name its class, since the adapters are files keyed by those names. |
| Unit, work unit | ISA-88, ISA-95 | A rig: a rig class placed at a position on a line, with the model server, proxy key, limits and allocation it uses. |
| Process cell, line | ISA-88, ISA-95 | How the floor is organized: a graph of positions, each filled by a rig or a helper, which the line's routing traverses. Every line has one position today. |
| Position | function aspect (IEC 81346) | A place on a line, named by the line's letter and a number, such as C1. The number only identifies the position; the line's graph sets the order. The identifier `rig-c` is position C1. |
| Master recipe | ISA-88 | `prompts/recipe/`, the same bytes for every line on a part. |
| Control recipe | ISA-88 | The recipe bound to one unit's adapters and the part's user prompt. |
| Operation | ISA-88 | Plan and build. B-71 calls a remote seat's two sessions a plan unit and a build unit; in ISA-88 terms they are operations. |
| Batch, batch record | ISA-88, IEC 61512-4 | A run, and its run record row and run directory. |
| Job order | ISA-95 | A part's issue. |
| Allocation | ISA-88 | The HOLD file, which keeps a unit off the live floor. ISA-88's Hold pauses a running procedure, and the factory has no pause. |
| Common resource | ISA-88 | The proxy, Studio's `coder` and BladeRunner14's GPU. `coder` and the GPU also serve work off the floor, so each can be busy or down when a seat starts, and its condition is its own. |
| Exception handling | ISA-88 | Rework, dropout and stuck. |
| Receiving, in-process and final inspection | 21 CFR 820.80 | Dev's parser; the suite and the bounds; the gate. |
| Customer acceptance | plain usage | Advent of Code's answer check. |
| Process audit | quality auditing | The explainer. |
| Andon | lean | The `STOP` file. |

The factory's documents leave out "machine", which IT uses for a host. `plan.md`'s glossary still treats rig and line as one term and defines a machine as a harness and a model. Aligning it with this table is an open proposal.
