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

This page describes how the factory runs a puzzle part. It zooms in a level at a time, as a C4 model does: the factory in its context, the floor and its lines, one line, and the hosts the floor runs on. [`plan.md`](plan.md) specifies each component, and the ADRs in [`decisions/`](decisions/) record why it is built that way. The terms follow ISA-88, the batch control standard, as the last section maps them. The diagrams are Mermaid: edit their text in this file, and VS Code's Markdown preview and GitHub redraw them.

## The factory in its context

```mermaid
flowchart LR
  %% The factory in its context. Thick arrows carry the part; dotted arrows carry control and information.

  aoc(["Advent of Code<br/>customer"]):::external
  scott(["Scott<br/>operator"]):::control
  factory["Agent factory<br/>several lines solve each part,<br/>two must agree before it ships"]
  gh[("GitHub<br/>issue thread, data repo, public repo")]
  models("Model servers<br/>Anthropic, Ollama cloud,<br/>Studio, BladeRunner14")
  readers(["Readers<br/>public repo, blog"])

  aoc ==>|"puzzle, input"| factory
  factory ==>|"answer"| aoc
  aoc -.->|"verdict"| factory
  scott -.->|"go, HOLD, STOP, recipe changes"| factory
  factory -.->|"alarms, stuck parts"| scott
  factory <-.->|"job orders, results, records"| gh
  factory -.-|"model calls"| models
  gh ==>|"code, plans, scoreboard"| readers

  classDef control fill:#fff4d6,stroke:#a77b00,color:#111
  classDef external fill:#e8f3e8,stroke:#2e7d32,color:#111
```

Advent of Code is the customer: it releases each night's puzzle and input and judges each answer. Scott runs the floor, giving each night's go, setting the HOLD and STOP files, and approving every change to the recipe. GitHub carries job orders, results and records between the hosts and publishes the code. The model servers are shared services that the factory calls and does not own.

## The floor

```mermaid
flowchart TB
  %% Level 2, the floor. Thick arrows carry the part; dotted arrows carry control and information;
  %% an undirected dotted line is use of a common resource. Hosts are named in the nodes.

  unlock(["Advent of Code<br/>puzzle unlocks 21:00 PT"]):::external
  intake[["Intake · hasami<br/>fetch once, cache"]]

    scott(["Scott · operator"]):::operator
    hold[/"HOLD file<br/>allocation"/]:::operator
    stop[/"STOP file<br/>andon"/]:::operator
    recipe[("Master recipe<br/>prompts/recipe")]
    parser{{"Parser<br/>receiving inspection"}}:::inspect
    ctl[["Controller · dev.local<br/>batch manager, binds control recipes"]]

    subgraph LV["Validator line"]
      v1["V1<br/>Claude Code · Sonnet 5.5"] ==> suite[("Example suite")]
    end

    subgraph LINES["Lines on the floor · containers on dev.local, line G on BladeRunner14"]
      subgraph LA["Line A · nightly"]
        a1["A1<br/>Claude Code · Opus 5.5"] ==> aq{{"suite, bounds"}}:::inspect
      end
      subgraph LB["Line B · plan, build, review · proposed"]
        b1["B1 · planner<br/>omp · Opus 5.5"]:::proposed ==>|"PLAN.md"| b2["B2 · builder<br/>omp · Haiku 5.5"]:::proposed ==> b3["B3 · reviewer<br/>Codex · Kimi K3"]:::proposed ==> bq{{"suite, bounds"}}:::inspect
        b3 -.->|"REVIEW.md: changes, once"| b2
      end
      subgraph LC["Line C · plan, build, review · proposed"]
        c1["C1 · planner<br/>pi · coder"]:::proposed ==>|"PLAN.md"| c2["C2 · builder<br/>pi · workhorse"]:::proposed ==> c3["C3 · reviewer<br/>Claude Code · GLM-5.4"]:::proposed ==> cq{{"suite, bounds"}}:::inspect
        c3 -.->|"REVIEW.md: changes, once"| c2
      end
      subgraph LD["Line D · even days"]
        d1["D1<br/>Claude Code · coder"] ==> dq{{"suite, bounds"}}:::inspect
      end
      subgraph LE["Line E · nightly"]
        e1["E1<br/>pi · Kimi K3"] ==> eq{{"suite, bounds"}}:::inspect
      end
      subgraph LF["Line F · nightly"]
        f1["F1<br/>Codex · GLM-5.4"] ==> fq{{"suite, bounds"}}:::inspect
      end
      subgraph LG["Line G · back on the floor, proposed"]
        g1["G1<br/>omp · Qwen3.6<br/>plan, then build"] ==> gq{{"suite, bounds"}}:::inspect
        llama("llama.cpp · BladeRunner14<br/>G1 only, no proxy")
      end
    end

    vote{"Vote<br/>two lines agree in bounds;<br/>two models if the suite is empty"}
    stuck(["Stuck · asks Scott"]):::exception
    explain["X1 · Explainer<br/>Claude Code · Fable 5.2"]

  gate{{"Gate · hasami<br/>rebuild, final inspection"}}:::inspect
  answer{{"Advent of Code<br/>customer acceptance"}}:::external
  data[("Data repo · GitHub<br/>crates, run records")]
  publish[["Publish · hasami 21:40<br/>black list, redaction"]]
  public[("Public repo · GitHub")]
  alarms[["Alarms · hasami<br/>7 rules, post to Scott"]]:::operator

  subgraph SRV["Common resources"]
    proxy("LiteLLM proxy · dev.local<br/>the only exit")
    anth("Anthropic<br/>A1, B1, B2, V1, X1")
    omlx("Studio oMLX · coder<br/>C1 or D1")
    oll("Ollama cloud via dev-ai<br/>E1, F1, B3, C3")
    vllm("vLLM · dev-ai · workhorse<br/>C2")
  end

  %% The part's path; GitHub issues carry it between hosts
  unlock ==> intake ==>|"part issue: job order"| parser ==> ctl
  ctl ==> v1
  ctl ==> a1 & b1 & c1 & d1 & e1 & f1 & g1
  aq & bq & cq & dq & eq & fq & gq ==> vote
  vote ==>|"result comment"| gate ==>|"submit"| answer
  answer ==>|"accepted: merge crates; part 1 opens part 2"| data
  data ==> publish ==> public

  %% Rework inside each line, up to three runs a seat
  aq -.->|"≤3 runs"| a1
  bq -.->|"rework from the build"| b2
  cq -.-> c2
  dq -.-> d1
  eq -.-> e1
  fq -.-> f1
  gq -.-> g1

  %% Control and information
  scott -.->|"go"| ctl
  scott -.-> hold & stop
  hold -.-> ctl
  stop -.-> ctl
  recipe -.-> ctl
  suite -.-> LINES
  answer -.->|"rejected: new bounds, rework round"| ctl
  vote -.->|"no agreement, no runs left"| stuck
  vote -.->|"every line ended: plans, crates"| explain
  explain ==> data
  ctl -.->|"metrics"| alarms

  %% Use of common resources
  LINES -.- proxy
  v1 -.- proxy
  explain -.- proxy
  proxy -.- anth & omlx & oll & vllm
  g1 -.- llama

  classDef inspect fill:#e3edf5,stroke:#33658a,color:#111
  classDef exception fill:#fdecea,stroke:#c41c11,color:#8a1208
  classDef operator fill:#fff4d6,stroke:#a77b00,color:#111
  classDef external fill:#e8f3e8,stroke:#2e7d32,color:#111
  classDef proposed fill:#f2f2f2,stroke:#777,stroke-dasharray:5 4,color:#444
  style LG fill:#f2f2f2,stroke:#777,stroke-dasharray:5 4,color:#444
  style SRV fill:none,stroke:#999,stroke-dasharray:2 3
```

How to read the diagrams:

- Thick arrows carry the part: its job order, the crates and the answer. Dotted arrows carry control and information: recipes, the suite, feedback, limits and metrics. A dotted line with no arrow is a rig's use of a common resource, and a dotted arrow back up a line is a loop, labelled with its bound.
- A plain rectangle is a rig at a position, named first by its position, such as C1. A rectangle with double sides is a step with no model in it.
- Hexagons check the product, trapezoids check the equipment's condition, and the diamond is the decision rule among lines. Parallelograms are orders and documents, cylinders are stores, and rounded boxes are common resources.
- Green marks outside parties, amber the operator and the operator's controls, and red the ends of exception paths. A solid box is a line, and each node names its host; the deployment view under Hosts draws the hosts as zones. Grey dashed elements are proposals: line G's return to the floor, lines B and C as plan, build and review lines (B-78, PR #249), and in the line diagram the steps B-75 (PR #237) proposes.

A part moves down the drawing:

1. Advent of Code unlocks a puzzle at 21:00 Pacific. Intake on hasami fetches the page and the input once, caches them, and opens an issue for the part in the private data repo. That issue is the part's job order.
2. The controller on dev polls the issue thread and parses each issue (receiving inspection). It starts a seat for the validator unit and one for each line that the HOLD file does not hold.
3. Each seat runs its unit in a container of its own, under a control recipe. The validator writes the part's example suite from the puzzle's examples, and each line plans and builds a Rust crate. A unit reaches its model only through the LiteLLM proxy.
4. The controller builds each line's crate, runs the binary on the suite and the real input, and checks the answer against the bounds that earlier rejections set (in-process inspection).
5. When two lines print the same answer inside the bounds, the controller comments it on the issue. With an empty suite, the two lines must run on different models (B-70).
6. The gate on hasami rebuilds the crate in its own container, runs it, submits the answer and comments Advent of Code's verdict on the thread (final inspection). An accepted part 1 opens part 2.
7. A rejected answer becomes a new bound, and the lines rework the part with it.

Each night runs under Scott's go. A day driver on dev calls intake and the gate over ssh, and the controller's timer picks up the issues. After the floor, each held line reruns the day's parts on its own, so its results still reach the publish set. The explainer audits each line's plan against its code and writes the day's chapter. At 21:40 the next night, the publish job on hasami sends every line's code, its redacted design files, the run records without answers and the scoreboard through the publish filter, and opens a pull request in this repo, which is merged after an independent leak scan.

## One line

```mermaid
flowchart TB
  %% Level 3, one line. Line D is the example; every one-position line on the floor has this form.
  %% Grey dashed elements are proposed in build B-75.

  job[/"Part issue<br/>job order"/]
  recipe[("Master recipe<br/>prompts/recipe")]
  klass[("Rig class claude-code-coder<br/>Claude Code, coder, adapters, image")]
  fb[/"Feedback<br/>failing cases, bounds"/]
  ctl[["Controller<br/>binds the control recipe"]]
  limits[/"Wall and token limits"/]:::operator
  srv("Studio oMLX · coder<br/>common resource")

  ready[/"Readiness check<br/>server and rig"\]:::proposed

  subgraph LD["Line D · even days"]
    subgraph D1["Position D1 · one session in a fresh container"]
      plan["Plan<br/>writes PLAN.md"] ==> build["Build<br/>tests first, then code"]
    end
  end

  plandoc[/"PLAN.md<br/>generated procedure"/]
  watch[/"Condition<br/>did the session send a tool call?"\]:::proposed
  run[["Controller builds and runs<br/>the binary on suite and input"]]
  suite[("Example suite<br/>from V1")]
  check{{"Suite and bounds<br/>in-process inspection"}}:::inspect
  vote{"Vote with<br/>the other lines"}
  gate{{"Gate, then<br/>Advent of Code"}}:::inspect
  fu["Follow-up session<br/>once, same workspace"]:::proposed
  drop(["Dropout"]):::exception
  stuck(["Stuck · asks Scott"]):::exception

  %% The part's path
  job ==> ctl ==>|"control recipe"| ready ==> plan
  plan ==> plandoc ==> build
  build ==> run ==> check ==>|"answer"| vote ==>|"agreed answer"| gate

  %% Control and information
  recipe -.-> ctl
  klass -.-> ctl
  fb -.-> ctl
  suite -.-> check
  limits -.-> D1
  D1 -.- srv
  D1 -.-> watch

  %% Exception handling; every loop states its bound
  ready -.->|"server unavailable or not ready"| drop
  watch -.->|"no tool call: repeat once"| plan
  watch -.->|"no tool call again: unit fault"| drop
  D1 -.->|"no result"| drop
  check -.->|"fails"| fu
  fu -.-> build
  check -.->|"fails, no follow-up left: rework, ≤3 runs a seat"| fb
  gate -.->|"rejected: new bounds"| fb
  vote -.->|"no agreement, no runs left"| stuck

  classDef inspect fill:#e3edf5,stroke:#33658a,color:#111
  classDef exception fill:#fdecea,stroke:#c41c11,color:#8a1208
  classDef operator fill:#fff4d6,stroke:#a77b00,color:#111
  classDef proposed fill:#f2f2f2,stroke:#777,stroke-dasharray:5 4,color:#444
```

Line D is the example, and every one-position line has this shape. Lines B and C, as B-78 proposes, would hand `PLAN.md` from a planner to a builder and the built crate to a reviewer, whose `REVIEW.md` can send the build back once, and get a line diagram of their own. A run is one seat: one rig at one position carrying out one control recipe for one part. The plan and build operations happen inside one harness session, and the controller sees only what that session leaves in the workspace. Each seat has a wall limit, 45 minutes a part by default (`AF_PART_SECONDS`), and a token budget. A seat stopped at its wall limit is still built and checked (B-74).

The exception handling on `main`:

- A failed case sends the line back as rework with its failing cases in the prompt, up to three runs a seat.
- A session that never started, or whose host went away, is a dropout.
- With no runs left and no agreement, the part is commented stuck once, and Scott decides what happens next.
- A rejection by Advent of Code becomes a new bound, and the lines rework the part.

B-75 (PR #237) proposes the three grey elements: a readiness check of the rig and its model server before a seat starts, a condition check that repeats a session once when it sent no tool call, and one follow-up session in the same workspace when the binary fails an example.

A `STOP` file on dev or hasami stops the line. Seven alarm rules on hasami watch spend against each key's budget, slow runs, waiting model back ends, a stopped line and a part with no answer.

## Hosts

![The deployment view: Advent of Code, hasami, GitHub, dev.local, the model back ends and BladeRunner14 drawn as zones, with the part's path across them.](figures/hosts.svg)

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
