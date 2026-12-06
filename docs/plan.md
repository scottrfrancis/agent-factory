---
id: PLAN-aoc-factory-build
type: build-plan
status: active
owner: author
updated: 2026-12-04
visibility: public
tags: [agent-factory, advent-of-code, rust, openclaw, litellm, containment, bootstrap]
---

# Build plan: a small software factory for Advent of Code 2026

This repo builds and runs the factory. The research, the blog series and the guide it ends with live in the blogs repo:

- `/Volumes/workspace/blogs/agent-factory/plans/aoc-series.md` (series plan and the guide's structure)
- `/Volumes/workspace/blogs/agent-factory/research/` (notes 00 to 06)

The factory pulls each night's puzzle, sends it to several rigs (a harness plus a model), checks their answers, submits through Advent of Code's own answer check, and records the time, tokens and cost of every run. Its first job is building itself. A small hand-built seed runs build issues for the factory's own components through the same issue loop the puzzles use, and each component replaces its piece of the seed as it merges ([ADR-0011](decisions/ADR-0011-factory-builds-itself.md)). Solving starts with three rigs on December 1 and grows as the event runs. The decisions behind this plan are in [`docs/decisions/`](decisions/), and the open items are in [`ACTION_ITEMS.md`](../ACTION_ITEMS.md).

## Hosts and data flow

The factory spans four hosts. Only hasami talks to Advent of Code ([ADR-0001](decisions/ADR-0001-hasami-openclaw-io-dev-work.md)), and every exchange between hasami and dev.local goes through GitHub issues ([ADR-0009](decisions/ADR-0009-results-through-github-as-scott.md)).

| Host | Role | Holds |
| --- | --- | --- |
| hasami | The gateway and final validator: OpenClaw jobs for intake, the gate and publishing, each running one helper; the pollers; the run records | The session cookie for the factory's AoC account, the bot account's GitHub token, the puzzle cache |
| dev.local | Controller, solver and validator rigs, LiteLLM proxy | The Anthropic key, inside the proxy only; Scott's gh login, for the controller's polling, comments and pushes |
| studio.local | Rig C's local model, `coder` on oMLX | The oMLX API key |
| dev-ai.local | OpenClaw's model, and `workhorse` for the week-1 local rig | Nothing secret |

hasami and dev never connect to each other. Every exchange goes through issues ([ADR-0009](decisions/ADR-0009-results-through-github-as-scott.md)), where hasami acts as `hasami-scootersoft` and dev acts as Scott. dev holds no AoC credential. A puzzle night runs like this:

1. At 00:02 EST (21:02 Pacific, 05:02 UTC) hasami fetches the puzzle and input, commits the input to the data repo, and opens an issue for part 1 with the puzzle text and a link to the input at that commit.
2. dev polls the open issues and picks up the new one. It runs the solver rigs and the validator.
3. When an answer passes the validator's suite and every bound from earlier feedback ([ADR-0010](decisions/ADR-0010-factory-validates-before-hasami.md)), dev pushes that rig's crate to a branch and comments the branch, the commit and the answer on the issue.
4. hasami polls the issue's comments. It rebuilds the named commit in its own container with no network and runs it on its own copy of the input. If the binary prints the answer dev commented, hasami submits it and comments AoC's verdict.
5. On a rejection, the verdict carries AoC's feedback and dev reruns as ADR-0010 describes. On acceptance, hasami scores the other rigs against the answer, opens and merges a PR of the branch into the data repo's `main`, closes the issue, and opens part 2's issue, which goes back through step 2.
6. Once the day is over, hasami publishes the passing solutions and the scoreboard to the public repo.

The split follows the Purdue levels of ISA-95. hasami is the DMZ between Advent of Code and the work cell (dev): only hasami talks to AoC, and the issue thread is the only conduit between the two. The gate rebuilds every crate on a different host from the one that built it, which makes it an independent layer in the IEC 61511 sense. Data-diode lists control what crosses, and each host's parser enforces them:

- toward dev, puzzle issues and verdict comments from `hasami-scootersoft` in the fixed formats, build issues from Scott's account, and the committed input;
- toward hasami, result comments from Scott's account in the fixed format; for a puzzle, only `Cargo.toml`, `Cargo.lock`, `src/`, `tests/`, the JSONL record and the run directory from the named commit, and for a build issue, the named commit of the public repo;
- toward the public repo, each passing solution's `src/` and a scoreboard without answers, once the day is over.

### The issue thread

Two kinds of issue share one thread format. hasami opens a puzzle issue in `agent-factory-data`. Scott opens a build issue in `agent-factory` from the list under [Build issues](#build-issues), and its body starts with this block:

```
factory-build v1
id: B-05
spec: docs/plan.md#controller
depends-on: B-02, B-03
```

`depends-on` lists build ids, or `none`. A puzzle issue's body starts with this block, and the puzzle's text follows after one blank line. The parser reads the field block and keeps everything after it as the puzzle's text, which it never interprets:

```
factory-puzzle v1
day: 5
part: 1
input: 2026/day-05/input.txt
url: https://adventofcode.com/2026/day/5
```

A dry run adds one more field, `dry-run: yes`, and names an input under `dryrun/` ([Dry run](#dry-run)). A puzzle issue's block may carry that field and no other optional field.

dev's result comment names one candidate:

```
factory-result v1
kind: puzzle | build
part: <1 or 2, puzzle only>
rig: <rig name>
branch: <branch name>
base: <40-character hash of the main commit the work started from>
commit: <40-character hash>
answer: <answer, puzzle only>
tests: <paths of the acceptance tests, build only>
```

hasami's verdict comment answers one result:

```
factory-verdict v1
commit: <40-character hash>
answer: <answer, puzzle only>
result: accepted | too-high | too-low | wrong | wait | mismatch | build-failed | tests-failed | not-red | out-of-scope
wait-seconds: <seconds, with result: wait only>
```

Each side ignores every comment that is not in these formats. The gate maps AoC's response page to one word from the list and never pastes the page's text. `mismatch`, `build-failed` and `tests-failed` mean hasami's rebuild disagreed with dev's result, and nothing was submitted or merged. `not-red` means a build issue's acceptance tests passed on the base commit, so they test nothing new.

### OpenClaw runs the hasami side

Each hasami step is an OpenClaw job whose trigger message runs one helper, following `~/.claude/guidelines/ai-cron-tool-delegation.md`. Intake and publishing run on OpenClaw's own schedule. The gate's job runs when its poller sees a new result comment: the poller is a plain systemd timer that reads the issue with no model involved, so a quiet poll costs no model turn. The message carries the instruction, because `lightContext` keeps workspace files out of the model's prompt. The helpers are Rust binaries in this workspace (`aoc-intake`, `aoc-gate`, `aoc-publish`). The jobs are declared as code and applied with `openclaw-cron-apply`, like hasami's other jobs. The model writes the prose around the helpers' output: issue and PR text, the morning note, and alerts.

Four rules keep the model away from anything it could break, and from anything that could steer it:

- The model never handles an answer, a day number or a date. Each helper takes no free arguments, works out the day from the clock, and reads answers from files. AoC answers are long integers or short strings, which a local model copies wrongly. The guideline measured 15% correct numbers from a local model before helpers took over.
- The model never reads puzzle text or rig output. Helpers print only fields they have validated: rig names, verdicts, times, token counts, and answers that match a short pattern. OpenClaw holds the AoC cookie and the GitHub token and can reach the network, which are two legs of Simon Willison's [lethal trifecta](https://simonwillison.net/2025/Jun/16/the-lethal-trifecta/). Keeping untrusted content out removes the third.
- Helpers are idempotent. Intake does nothing if the part's issue already exists, and the gate never submits a part twice or after AoC has accepted it. A retried or duplicated job is harmless.
- A plain systemd timer outside OpenClaw checks at 00:20 EST that the night's issue exists, and alerts if it does not. Local-model cron skills sometimes skip a run outright, and a watchdog that shares the runtime it watches fails along with it.
- A second timer checks every five minutes that Studio's oMLX answers `/v1/models` (a 401 without a key counts as up), and alerts once when it stops answering and once when it recovers (AI-013). Rig C has no model while Studio is down. Until B-10 lands, `seed/studio-watch.sh` does this, posting through `openclaw message send`.

OpenClaw runs with `security: full` and `ask: off`, an unrestricted shell as `scott` (`okf-knowledge/infra/agent-workloads.md`), so it can read the cookie and the token by design. The AoC account is low-value on purpose, used only by the factory. gh on hasami acts as the bot account, whose OAuth token reaches every repository that account owns or collaborates on. OpenClaw's turns use dev-ai's GPU, which the `workhorse` rig shares once it joins, so the record counts them in that rig's queue. The record also logs every hasami job as ran, skipped or failed, with its duration.

### Two repos

The factory uses two GitHub repositories under Scott's personal account ([ADR-0008](decisions/ADR-0008-public-code-private-data.md)). This one, `agent-factory`, is public, and `agent-factory-data` is private and holds everything that quotes Advent of Code.

| Repo | Holds |
| --- | --- |
| Public: `agent-factory` | Factory code, images, configuration, the task contract, OpenClaw job declarations, docs and ADRs, the build issues, synthetic fixtures, each passing solution's `src/` once the day is over, and scoreboards without answers |
| Private: `agent-factory-data` | The puzzle issues, puzzle text and input; answers; full rig crates, whose tests are built from the puzzle's examples; the validator's suites; JSONL records with answers; recorded AoC pages for tests; transcripts, or pointers to where they are kept |

The AoC FAQ asks that puzzle text and inputs stay out of code repositories, which is about publishing them. The rigs need the puzzle text to solve the puzzle, so it lives in the private repo, with issues that carry the whole puzzle, and nothing AoC asks to keep back is published. Answers stay private because they belong to one account's input.

Both repos live on GitHub, which keeps the issue queue and a view from a phone. dev reads the puzzle issues and the committed input, and pushes candidate crates, with Scott's gh login.

### GitHub identity

The repos are `scottrfrancis/agent-factory` and `scottrfrancis/agent-factory-data`, created on 2026-11-29. hasami's bot account, `hasami-scootersoft`, opens puzzle issues and PRs. It is a collaborator with push access on both, and it authenticates with a `gho_` OAuth token from `gh auth login`, scoped `repo`, `workflow`, `read:org` and `gist`, which reaches every repository the account owns or collaborates on.

hasami acts on GitHub as `hasami-scootersoft` (Scott, 2026-11-29). dev.local holds Scott's gh login, an OAuth token that reaches every repository he can, which the controller uses to poll, comment and push ([ADR-0009](decisions/ADR-0009-results-through-github-as-scott.md)).

### Host facts

These come from the ops knowledge base (`okf-knowledge/infra/hosts.md`, `nodes/hasami.md`, `ai-stack.md`), with the date each was last checked.

- **hasami** (192.168.7.237): 31 GiB of RAM, about 340 GB free, no GPU, Docker in use (node scan, 2026-11-22). The knowledge base records that hasami cannot resolve `*.local` names, because its `nsswitch.conf` stops at mDNS, and that this once broke an OpenClaw MCP silently for weeks. The factory needs no `.local` lookup on hasami, since hasami reaches dev only through GitHub.
- **dev.local** (192.168.4.5, a reserved DHCP lease): Ubuntu 24.04.5 on x86_64, kernel 6.8.0, 12 CPUs, 62 GB of RAM with about 45 GB available while its 27 standing containers run, and 1.5 TB of free disk (probed 2026-12-04). Docker 29.1.3 runs rootful, and `scott` is in the `docker` group, which makes the Docker socket root-equivalent on this host. There is no Rust toolchain, pi or Claude Code on the host, since builds and rigs run in the images. gh 2.45 is signed in as `scottrfrancis` and reads both repos, the clock syncs over NTP, and oMLX on Studio and vLLM on dev-ai both list their models for dev.local with its copies of their keys. The standing containers are client dev stacks plus `node-exporter`. They can be stopped, with Scott's approval each time. The on-demand `prodlike` stack can take 28 GiB, so check free memory before arming a night, and give every rig container a memory limit. The client stacks bind LAN ports, and the rigs' internal network keeps them out of reach.
- **studio.local** (192.168.4.7): oMLX on port 8080 (`/v1`, OpenAI chat completions) serves the factory's primary local model, Qwen3.8-Flash-Next oQ4e with MTP, pinned resident (about 75 GiB), under the alias `coder`. Every request needs the API key, which lives in Studio's login Keychain. dev.local holds a copy for the proxy in `~/.config/agent-factory/env`. The knowledge base's role policy reserves `coder` for directed coding and sends unattended work to `workhorse`. The factory is a recorded exception (Scott, 2026-11-26, `okf-knowledge/infra/coding.md`). Studio never sleeps and restarts itself after a power loss (`pmset -a sleep 0 autorestart 1`, set by Scott on 2026-12-04, AI-013). hasami's watchdog alerts `#factory-talk` when oMLX stops answering and when it recovers. The model's Qwen Community Licence exempts internal use only while the model's outputs are not made available to third parties. Scott judged on 2026-12-04 that publishing rig C's solutions complies, since the project offers no one else access to the model (AI-014).
- **dev-ai.local** (192.168.7.235): vLLM on port 8000 serves `workhorse` (`nvidia/Qwen3.8-27B-NVFP4`, 131,072-token context), with the API key dev.local already holds (`okf-knowledge/infra/runbooks/vllm-api-key.md`). It serves OpenClaw's model, and it is the factory's second local model, added as a rig in week 1. Ollama on port 11434 is deprecated for now: it has run on the CPU only since 2026-10-20, serving embeddings. It could return as a gateway to Ollama's cloud models (AI-012).

Checks still open before the bootstrap:

- gh commenting on issues in both repos, as Scott on dev.local and as `hasami-scootersoft` on hasami; both accounts already read both repos;
- LiteLLM on dev.local reaching oMLX on Studio and vLLM on dev-ai, which dev.local itself already reaches with both keys;
- pi's provider setup for Anthropic and the local endpoints, in the build image.

The Rust toolchain lives in the build image and the gate image, and neither host has one. Binaries that run on a host, the controller on dev.local and the helpers on hasami, are built in those images and copied out. Both hosts run Ubuntu 24.04 with glibc 2.39, so the images must use a glibc no newer than that, or build static binaries against musl.

## Bootstrap: the factory builds itself

The factory's first instantiation builds the factory ([ADR-0011](decisions/ADR-0011-factory-builds-itself.md)). Only a seed is built by hand. Every other component arrives as a build issue in the public repo and goes through the same loop as a puzzle: dev's validator writes the acceptance tests from the spec, a solver rig writes the code, dev comments the result, and hasami rebuilds, checks and merges. This is compiler bootstrapping, with a hand-built stage 0 that the system replaces with its own output. The seed retires one piece at a time as the components that replace it merge, following Martin Fowler's Strangler Fig. B-00 to B-47 were built this way. From B-48 the components are built in a Studio session by Claude Code subagents on Scott's Claude subscription, and the factory runs them on dev and hasami ([ADR-0013](decisions/ADR-0013-builds-on-studio-subagents.md)).

### Stage 0, built by hand

Scott builds the seed with a Claude Code session on Studio. Later build issues delete it, so it is scaffolding, exempt from the test-first rule, and build issue B-00 is its smoke test.

- The LiteLLM proxy on dev.local, with a key and a budget per rig (`config/litellm.yaml`, `config/proxy-compose.yaml`). It runs v1.112.1 with a Postgres database for the keys, listens on `127.0.0.1:4400` on the host and on `litellm:4000` inside the rig network, and prices every Anthropic model explicitly so the budgets hold. The bootstrap's keys are `validator` (Sonnet 5.5, $40) and `rig-a` (Opus 5.5, $90).
- The build image (`images/build/`): Rust 1.100.0 on Debian bookworm, Claude Code 2.1.336 with its web tools denied, `cargo-mutants` 27.1.0, and the factory's dependency set vendored from a committed lockfile, run as a non-root user with uid 1000. Its `toolchain` target, without Claude Code, is the gate's image. pi joins the image before the puzzle rigs that use it.
- The rigs' internal network on dev.local, whose only other member is the proxy.
- `seed/factory.sh` on dev, after Greg Herlein's `factory.sh` (blogs note 03). It polls the public repo's open build issues every minute, runs one build issue at a time as described below, pushes the branch, and writes the result comment.
- `seed/gate.sh` on hasami, under a systemd timer that runs it every minute. It reads the build issues' result comments, repeats the checks in its own clean container, opens and merges a PR of the branch, closes the issue, and writes the verdict comment.
- `AGENTS.md` beside `CLAUDE.md` with the same text, and a `build` label in the public repo.
- `seed/studio-watch.sh` on hasami, under a systemd timer every five minutes: the Studio watchdog until B-10's units replace it.

### How a build issue runs

B-00 to B-47 ran through the loop below. From B-48 the same two roles run as Claude Code subagents in a Studio session on Scott's Claude subscription, so builds spend nothing from the proxy's keys ([ADR-0013](decisions/ADR-0013-builds-on-studio-subagents.md)). The validator subagent, on Sonnet, writes the acceptance tests in a worktree, and they must fail on the base commit. The solver subagent, on Opus, writes the code until the whole workspace passes. Both run the tests on dev in the controller's toolchain container. The session then makes the gate's checks itself (the out-of-scope paths, existing test files unchanged, the whole workspace passing), runs cargo-mutants on the diff, merges a PR and deploys. No build issue is opened, so the controller's build pass stays idle.

The workspace is a checkout of `agent-factory` at `main`, so the repo's own `CLAUDE.md` and `AGENTS.md` carry the contract, and the issue's `spec:` names the section of this plan to build. The rig reaches the LiteLLM proxy and nothing else, as for a puzzle.

1. The validator reads the spec section and writes the acceptance tests for it, as Rust integration tests in the component's crate.
2. The controller runs them on the base commit, where they must fail, since a test that passes before the work starts tests nothing new.
3. One solver rig writes the code until the whole workspace passes `cargo test --offline`. It is rig A unless the issue names another. The controller checks that the acceptance test files are unchanged.
4. The controller pushes the branch and writes the result comment, with `kind: build`, the base commit and the test paths.
5. hasami's gate rejects a branch that changes `seed/`, `images/`, `prompts/`, `docs/`, `CLAUDE.md`, `AGENTS.md`, `.github/`, `.gitignore` or the proxy's config, with `out-of-scope`, since those decide what runs on the hosts and what the rigs are told. Only B-11 may delete `seed/`. It then repeats both checks in its own clean container: the acceptance tests fail on the base commit, and the whole workspace passes on the named commit. If both hold, it opens and merges a PR of the branch and closes the issue. Otherwise it writes the verdict, and the controller reruns the solver with the verdict in its prompt, up to three times before it stops the line.

A build may add test files but may not change or delete a test file that exists on its base commit, so a later issue cannot weaken an earlier one's acceptance tests. The gate answers `out-of-scope` otherwise. B-15 is the one exception: it retires the acceptance crate's host runner and replaces the B-02 tests that use it. A test that holds a closed list from the plan, such as the B-14 Control Tower tests' lists of metrics and label keys, is updated by hand in the same PR as the spec change that extends the plan's list, since no build may edit it. A test that pins behaviour a later spec reverses is removed by hand in the same PR as that spec change, as B-29's PR does for B-27's tests of the validator's recheck.

Nothing else merges to `main` while a build issue is in flight, since the gate answers `mismatch` when `main` has moved past the result's base commit.

### Build issues

| Issue | Builds | Spec | Depends on | Retires |
| --- | --- | --- | --- | --- |
| B-00 | The cargo workspace and a `factory-core` crate with one passing test | none | none | nothing; it proves the seed loop end to end |
| B-01 | Core types: the issue and comment formats with their parsers, the rig config, the run record row | [Core types](#core-types) | B-00 | |
| B-02 | The acceptance suite, its runner and the feedback bounds | [Acceptance suite](#acceptance-suite) | B-01 | |
| B-03 | The pollers | [Pollers](#pollers) | B-01 | |
| B-04 | The AoC client | [AoC client](#aoc-client) | B-01 | |
| B-05 | The controller and its Docker runner, puzzle and build paths | [Controller](#controller) | B-02, B-03, B-12, B-13, B-15 | `seed/factory.sh` |
| B-06 | The gate, puzzle and build paths | [Gate](#gate) | B-02, B-03, B-04, B-12, B-13, B-15 | `seed/gate.sh` |
| B-07 | Intake, parts 1 and 2 | [Intake](#intake) | B-03, B-04, B-12 | |
| B-08 | The record and the scoreboard | [Record](#record) | B-01, B-12 | |
| B-09 | Publish and its data-diode filter | [Publish](#publish) | B-08 | |
| B-10 | OpenClaw job declarations, and systemd units for the pollers and the watchdog | [OpenClaw runs the hasami side](#openclaw-runs-the-hasami-side) | B-06, B-07, B-09 | |
| B-11 | Delete `seed/` | none | B-05, B-06 | the rest of the seed |
| B-12 | Harden core types: the puzzle issue format, a pattern for every value, and the near misses | [Core types](#core-types) | B-01 | |
| B-13 | Harden the acceptance suite: integers of any size, bounds checked by the runner, the runner's container command | [Acceptance suite](#acceptance-suite) | B-02, B-12 | |
| B-14 | The Control Tower: the metrics and status writers in the controller and the gate, the status servers, and the `AoC Factory` dashboard | [Control Tower](#control-tower) | B-05, B-06, B-08 | |
| B-15 | Retire the acceptance crate's host runner: remove it, and replace the B-02 tests that use it with tests of the container command | [Acceptance suite](#acceptance-suite) | B-13 | |
| B-16 | The controller records cargo's standard output, where a failing test's message goes, beside its errors in the run record | [Controller](#controller) | B-14 | |
| B-17 | The controller program's puzzle pass: puzzle issues, the suite, every rig in `rigs.toml`, results and bounds | [Controller](#controller) | B-16 | |
| B-18 | The dry run: the dry-run field, intake's `dryrun` mode, and the gate's verdict from known answers | [Dry run](#dry-run) | B-17 | |
| B-19 | The mutation report moves to the controller on dev: `cargo mutants --in-diff` within a 15-minute limit, and the gate stops running it | [Controller](#controller) | B-18 | |
| B-20 | The Control Tower's activity metrics: `af_activity` and `af_item_code` on every pass, live run counters, the backend probes and key spend, and `floor`, `items` and `nights` in `status.json` | [Control Tower](#control-tower) | B-19 | |
| B-21 | The Control Tower's floor, swimlanes, item journeys and where-the-time-went panels in `grafana/aoc-factory.json`, and the `vllm` job in `grafana/prometheus-scrape.yaml`, after the mock-up | [Control Tower](#control-tower) | B-20 | |
| B-22 | The controller's retries: a retry replaces its own earlier push under a lease, `gh`'s errors reach the log, and a failed comment is retried once | [Controller](#controller) | B-21 | |
| B-23 | The gate runs the one binary in a rig's workspace, as the controller does | [Gate](#gate) | B-22 | |
| B-24 | The puzzle pass reports to the Control Tower, every station has a label on idle passes, the gate's verdicts are events, and intake creates its labels | [Control Tower](#control-tower) | B-30 | |
| B-25 | First past the post: the controller comments each rig's result as soon as it passes, and the gate submits a part's oldest pending result | [Controller](#controller), [Gate](#gate) | B-24 | |
| B-26 | The run record counts pi's runs like Claude Code's, prices each run from the proxy config, and records wall time and dry runs | [Record](#record) | B-23 | |
| B-27 | When no answer passes the suite: rigs that agree send the failing cases back to the validator, and rigs that differ rerun with their own failing cases | [Controller](#controller) | B-26 | |
| B-28 | Intake's part 2 takes the day of the part 1 issue, `aoc-intake backfill DD` opens a day that unlocked earlier, and a backfill part's rows say so | [Intake](#intake), [Gate](#gate), [Record](#record) | B-27 | |
| B-29 | The suite holds only the puzzle's examples, rigs that agree go to the gate by consensus, the solvers' contract asks for red-green tests, and the record marks red-first runs and suite or consensus | [Controller](#controller), [Validator](#validator), [Task contract](#task-contract), [Record](#record) | B-28 | |
| B-30 | The gate builds and scores a puzzle crate in the puzzle toolchain image, as the controller does | [Gate](#gate) | B-29 | |
| B-31 | Every rig's crate reaches `main` once a part is accepted, a dry run's crates go under `dryrun/`, and part 2 starts from the rig's own part 1 branch | [Controller](#controller), [Dry run](#dry-run) | B-24 | |
| B-32 | The task contract asks for a design and plan in `PLAN.md` first, with the principle, its category and the cues, then red-green construction and a self-test; the record marks plan-first runs and keeps each rig's principle and category | [Task contract](#task-contract), [Record](#record) | B-31 | |
| B-33 | The controller renders each run's stream as a numbered `TRANSCRIPT.md` in the rig's crate | [Record](#record) | B-32 | |
| B-34 | The explainer: one seat reads every rig's line on a part, writes a decision record per rig with evidence pointers, and writes the day's textbook chapter with diagrams and the book's table of contents; the controller checks the pointers and the coverage | [Explainer](#explainer) | B-33 | |
| B-35 | The weekly mutation run: `cargo mutants` over every crate on Sundays at 03:00, waiting for a quiet line, with one hardening issue for the survivors | [Weekly mutation run](#weekly-mutation-run) | B-33 | |
| B-36 | The Codex harness: the runner starts Codex headless and reads its JSONL events, and rig F, Codex on GLM-5.4, joins `config/rigs.toml` and the floor; dev-ai's Ollama joins the floor as a fourth backend, `devai-ollama` | [Codex harness](#codex-harness) | B-35 | |
| B-37 | The puzzle pass writes each seat's row as a full, priced run record, with tokens by type, wall time and lines of code, for Claude Code, pi and Codex | [Record](#record) | B-36 | |
| B-38 | `PLAN.md` becomes each rig's running decision log; the controller checks its coverage, and the explainer takes the why from it | [Task contract](#task-contract) | B-25 | |
| B-39 | The program runs the explainer: one container per part once every line has ended, its files merged to the data repo's `main`, its checks in the record, and a dry run's explanation under `dryrun/` | [Explainer](#explainer) | B-38 | |
| B-40 | Reruns: `aoc-intake rerun DD P` opens a fresh issue for an accepted part, the gate answers it from its ledger without contacting AoC, and the record says `rerun` | [Intake](#intake), [Gate](#gate) | B-39 | |
| B-41 | Keep solving when a key runs out: a seat whose key is spent is skipped as `budget-out`, never rerun or counted as a failure, builds wait while puzzles go on, and a spent budget never sets `STOP` | [Controller](#controller) | B-40 | |
| B-42 | Reruns, the gate's and the controller's side: the gate answers a rerun from its ledger without contacting AoC and opens part 2's rerun; the record gains the `rerun` mode; a rerun's part 2 starts from the part 1 rerun's branch | [Gate](#gate) | B-41 | |
| B-43 | One plain contract for every rig: `PLAN.md` is a design document with no reasoning section, decision log or cues; its coverage check asks for the front matter and the self-test; the explainer reconstructs the why from the evidence | [Task contract](#task-contract) | B-42 | |
| B-44 | Prompt layers: the recipe, harness adapter, model adapter and user template from `prompts/`, each through its harness's channel; four hashes per row and one recipe per part; the gate keeps builds out of `prompts/` | [Prompt layers](#prompt-layers) | B-43 | |
| B-45 | The explainer checks each rig's work against its plan: section by section, planned tests, reported and unreported departures, and gaps, with the counts in each row and a plan-check table in the chapter | [Explainer](#explainer) | B-44 | |
| B-46 | Six corrections to the record: plan-first counts a `PLAN.md` written by a shell command under every harness; red-first on part 2 ignores a passing baseline; the plan check's counts leave out a bullet that names nothing; pi and Codex rows name their harness's version, and model time is empty when a harness reports none; Claude Code's tokens come from its `result` event; the explainer's row is priced | [Record](#record) | B-45 | |
| B-47 | Three corrections to the pushed crates: a rig's branch keeps the explainer's `DECISION.md` and `README.md`; a part 2 branch descends from its part 1 branch; the crate leaves out `vendor/` and `target/`; a failed merge is logged and retried without ending the pass | [Controller](#controller) | B-46 | |
| B-48 | Three corrections to the record: pi's version is read from standard error when standard output has none; `model_seconds` is `null` in a row whose harness reports no model time; a pushed pi stream leaves out `message_update` events, and a run file still over 50 MB is pushed gzipped | [Record](#record) | B-47 | |
| B-49 | The submitted rig, whose branch the gate merged and deleted: the explainer takes its crate from `main`, and its part 2 starts from `main`, never from an older issue's branch; a failed push in the consensus step no longer stops the others | [Controller](#controller) | B-48 | |
| B-50 | The gate finishes an accepted part whose steps after the verdict did not all run; a failed merge no longer holds back closing the issue or opening part 2, and is retried | [Gate](#gate) | B-49 | |
| B-51 | The explainer runs alongside the next puzzle: the pass starts its container detached, goes on to the next issue, and a later pass collects what it wrote | [Explainer](#explainer) | B-49 | the explainer's wait inside the pass |
| B-52 | The explainer runs on Claude Fable 5.2, and its prompt and coverage check add the design problem and how the rigs differ | [Explainer](#explainer) | B-51 | |
| B-53 | Alarms on spend and run time: a helper on hasami evaluates rules in `config/alarms.toml` over Prometheus and posts each raise and clear to `#factory-talk` | [Control Tower](#control-tower) | B-51 | |
| B-54 | The `omp` harness: the runner's argv with web tools off and an overlay config, pi's parser for its stream, its version and adapters, and rig G in `config/rigs.toml` | [Line G](#line-g-on-bladerunner14) | B-53 | |
| B-55 | The remote runner: rig G's seats run on BladeRunner14 through the forced command `af-remote`, with its rig and model containers on an internal network | [Line G](#line-g-on-bladerunner14) | B-54 | |
| B-56 | A rerun limited to named rigs: `rig:` labels, the earlier suite, no validator and no explainer | [Line G](#line-g-on-bladerunner14) | B-55 | |
| B-57 | The floor's model lines fall to 0 when their runs end, and the controller's label shows when the floor was written | [Control Tower](#control-tower) | B-53 | |
| B-58 | An equivalent cost for the local lines: each row on a local model priced at the lowest hosted price of the same model, from `config/equivalent-prices.toml` | [Record](#record) | B-57 | |
| B-59 | Every shipped answer needs two lines that agree, and a rejection holds the part, writes a feedback entry on the traveler and restarts every idle line with it | [Controller](#controller) | B-56 | |
| B-60 | Publishing from the records the factory keeps: passing lines from the run records and the ledger, every `src/` from the data repo, `aoc-publish backfill DD`, the binary installed and the job armed | [Publish](#publish) | B-59 | |

B-10 is configuration, so its tests are smoke checks on hasami.

Since 2026-12-04, dev runs the built controller under `systemd/af-controller.timer` and hasami runs the gate under `systemd/af-gate.timer`; the seed's timers are disabled and stay installed until B-11. When B-05 merges, dev stops `seed/factory.sh` and starts the built controller. When B-06 merges, hasami does the same with the gate. From then on the factory builds its remaining components with its own code. Each switch happens between issues, and the seed stays runnable until B-11 merges, so restarting the seed rolls back a bad controller or gate.

### The dependency set

The rigs build offline, so the factory's own crates are fixed before B-00 and vendored into the build image and the gate's image. The set, approved on 2026-12-04 (AI-006), is `serde`, `serde_json`, `toml`, `jiff` with its `tzdb-bundle-always` feature so Pacific time works in an image without tzdata, `regex`, `sha2`, `anyhow`, `thiserror`, and `tempfile` for tests. With their dependencies that is about 50 crates on Linux, none of which compiles C. The rig config is TOML (`config/rigs.toml`). The AoC client calls `curl`, and GitHub calls go through the `gh` CLI with the right account's token in `GH_TOKEN`, so no HTTP or GitHub client crate is needed. B-00 commits `Cargo.lock`, which pins the versions the images vendor. `jiff` is not in `Cargo.lock`, since no build used it before B-57, which converts to Pacific time without it. A build rig that needs a crate outside the set stops and says so in its record, and Scott adds it before the issue reruns.

### Budget and fallback

Each build issue runs the validator and one solver. The plan estimated $5 to $10 an issue on Opus 5.5, or $60 to $120 for the bootstrap; B-00 to B-02 cost $0.13 to $0.80 each. B-00 to B-47 ran on the Anthropic credit, through the proxy with an API key from the `agent-factory` workspace (AI-018). Later builds run on Scott's Claude subscription and spend nothing from the keys (ADR-0013). B-00 is the bootstrap's metering check: once it merges, the workspace's spend in the Console is compared with the proxy's figure. If the built controller and gate have not merged by 18:00 Pacific on Monday 11/30, night one is not armed, and day 1 runs later as a backfill, which the Rigs section counts as clean as a live run.

## Components

### Core types

`factory-core`, used on both hosts. It parses and renders the issue body and the comment formats in [The issue thread](#the-issue-thread), the rig config, and the run record row. A parser accepts a comment only from the expected account, with the exact header line and version, every required field once and no unknown field, hashes of 40 lowercase hex characters, and an answer of at most 64 characters drawn from letters, digits, `-` and `,`. Every other value has a fixed pattern too, because the controller and the gate pass these values to `git` and `gh`:

- a rig name matches `^[a-z][a-z0-9-]{0,31}$`;
- a branch matches `^(build|solve)/[A-Za-z0-9][A-Za-z0-9-]{0,62}$`;
- an acceptance test path matches `^crates/[a-z0-9-]+/tests/[A-Za-z0-9_-]+\.rs$`;
- a build id matches `^B-[0-9]{2}$`, a day is 1 to 25, a part is 1 or 2, and an input path is `2026/day-NN/input.txt`, or `dryrun/YYYY/day-NN/input.txt` only on an issue with `dry-run: yes`;
- no value starts with `-`, so none can be read as an option.

A near miss fails each rule: an account that only starts with the expected one, a header with a longer version such as `v10`, prose before the header or between fields, a line without `: `, an empty value, a hash of 39 or 41 characters or with an uppercase letter, and a branch or rig name with a space, a `..`, a `$` or a leading `-`. The run record writes only rows it can read back: an answer that fails its pattern is recorded as absent, with the verdict `invalid-answer`. Tests cover a round trip of every format, one rejection for each rule, and each near miss named here.

### Acceptance suite

`acceptance`, on dev for puzzles and builds, and on hasami for builds. A puzzle suite is a directory per part with one pair of files per test (`NN.input` and `NN.expected`) and a `bounds.toml`. The validator writes the pairs: the puzzle's examples first, then the cases it can infer from the text. The controller writes the bounds from each verdict: every answer AoC called too high, too low or wrong. The runner runs a binary on each pair with a time limit, compares its trimmed output, and checks the real answer against the bounds. A non-numeric answer gets only the check that it differs from every rejected answer. Numeric answers are decimal integers of any size, an optional `-` and up to 64 digits, compared by sign, length and digits and never through a fixed-width integer, so an answer above 2^63 is still checked against the bounds. A bound that is not such an integer makes `bounds.toml` invalid. The runner itself checks the real answer against the bounds, and a real answer that is out of range or already rejected fails the suite. The runner never executes a binary on the host. It builds a container command from the toolchain image with no network, an empty environment, a 4 GiB memory limit and an output cap of 1 MiB, and at the time limit it stops the whole container. It reads suite files without following symlinks. Tests cover:

- a too-high, too-low, too-low, too-high sequence narrowing the range, with the bounds arriving out of order so the narrowing must use the extreme ones;
- a rejected answer excluded, and a non-numeric answer;
- an answer above 2^63 checked against a too-high bound, and a malformed bound rejected;
- the runner failing a real answer outside the bounds;
- the container command the runner builds: no network, no environment, the limits set. Tests inspect the command and never start Docker.

### Pollers

On both hosts, in `poller`. A poller reads issues or comments on a cadence and starts work only when something new arrives. dev's polls puzzle issues every minute from 21:00 to 00:00 Pacific and every ten minutes after, and polls build issues every minute while any is open. hasami's polls a puzzle issue's comments every minute for two hours after the issue opens and every fifteen minutes after, and a build issue's comments every minute. Both send conditional requests, which cost nothing against GitHub's limit of 5,000 requests an hour when the issue is unchanged, and both exit at once while a `STOP` file exists. Tests cover the schedules at their boundaries, including 00:00 Pacific and the two-hour mark, and a comment from an unexpected account being ignored.

### AoC client

`aoc-client`, on hasami only. It fetches the puzzle page and the input, and submits an answer, with the session cookie and a User-Agent that names the tool and a contact the author chooses. It sends each request through hasami's `curl`, with the cookie passed on stdin so it never appears in a command line, behind a fetch trait that the tests replace with the synthetic pages. It classifies each response page as one verdict word, and any page it cannot classify stops the line. Tests run on the synthetic pages of [ADR-0007](decisions/ADR-0007-aoc-fixtures-real-local-synthetic-committed.md) for every case under [AoC protocol](#aoc-protocol-to-confirm-on-the-first-live-night) and for the logged-out page.

### Intake

`aoc-intake`, on hasami. An OpenClaw job fires at 00:02 EST and runs the helper. In December that is 21:02 Pacific and 05:02 UTC, with no daylight-saving change during the event, so the job is scheduled in UTC if the scheduler allows it and otherwise at 21:02 `America/Los_Angeles`. The watchdog timer fires at 05:20 UTC. The helper fetches the puzzle page and the input once through the AoC client and stores both in a cache outside every repo. It commits the input to the private data repo and opens the part's issue there, with the day, the part, the URL, the puzzle text, a link to the input at that commit, and labels. Issue bodies are capped at 65,536 characters, so the input stays a file. The gate runs the same helper's part 2 path once AoC accepts part 1, as `aoc-intake part2 DD` with the day of the part 1 issue it answered, so a part 1 accepted after the next unlock still opens its own day's part 2. The helper accepts a `DD` from 1 to the current unlock day and refuses any other. `aoc-intake backfill DD` opens part 1 of a day that unlocked before the factory was armed, such as days 1 to 4 of 2026, through the same fetch and cache. Scott or the operator runs it by hand, one day at a time, and OpenClaw never does. It accepts a `DD` from 1 to the day before the current unlock day, and it opens the issue with the `backfill` label as well as the usual ones. The gate runs part 2 of a backfill day the same way, and the part 2 issue carries the label too. `aoc-intake rerun DD P` opens a rerun of a part AoC has already accepted (B-40, Scott, 2026-12-05): a fresh issue for that day and part, built from the cached page and input, with the `rerun` label as well as the usual ones, so every rig solves the part again under the current contract and the record keeps both runs. It refuses a part with no `accepted` line in the gate's ledger, sends no request to AoC, and is run by hand, one part at a time. Tests cover a rerun opened with its labels from the cache, with no request sent; a part with no accepted answer refused; and a second rerun of the same part opening a second issue. If AoC returns the logged-out page, the helper stops and the job raises an alert, because the session cookie has expired. Before it opens an issue it creates any of its labels (`puzzle`, `day-NN`, `part-N`, `backfill`) that the data repo lacks. Tests cover an existing issue, a run before the unlock, a cache hit that sends no request, and the logged-out page, and a label the repo lacks, created before the issue is opened. They also cover part 2 for the day the gate names, opened after the next day has unlocked; a part 2 day after the current unlock day, refused; a backfill of an earlier day, opened with the `backfill` label; a backfill of the current or a later day, refused; and a backfill of a day whose issue exists, which opens nothing.

### Controller

On dev. A Rust program that owns the control flow, so no model decides what happens next ([ADR-0005](decisions/ADR-0005-coded-controller-first.md)). It runs natively on dev.local as `scott`, and it is the only process there that holds Scott's gh login or talks to Docker; every rig runs in a container it starts. Its poller reads the issues with Scott's gh login, and the controller builds each run's workspace from the issue and the committed input. The `controller` program runs two passes each tick: the build pass over the factory repo's `build` issues, then the puzzle pass over the data repo's open `puzzle` issues. B-05 built the puzzle pieces into the library; the program has to call them. For a puzzle it starts the validator and one run per solver rig from `config/rigs.toml`, each rig with its own key `LITELLM_KEY_<NAME>`, each a fresh one-shot container running the harness headless on the task contract. It runs each harness with streaming output (Claude Code with `--output-format stream-json --verbose`, pi with `--mode json`), writes each stream to the run directory, and keeps counters from it for the record and the [Control Tower](control-tower.md): turns, tool calls, test runs, failed builds and the last event. It enforces a wall-clock limit per part and a token budget per run through the proxy, and caps retries. A retry after a local failure owns its build branch: when `origin` already holds an earlier try's commit on `build/B-NN-A`, the controller replaces it with `git push --force-with-lease`, the lease naming the head it read from `origin` just before, and a lease that fails counts as a local failure. A retry never starts for an attempt whose result comment is already on the issue; the controller waits for that verdict. When `gh` fails, the controller writes its standard error to the log and the run record, as it does for cargo's output, and it retries a failed comment once, 30 seconds later, before counting a local failure. It runs each solver's binary against the validator's suite, only through the acceptance runner's container and never on the host, and it passes nothing from its own environment into any container except a rig's proxy key and base URL. It checks and comments each rig's result as soon as that rig finishes and the validator's suite is in place, without waiting for the other seats, so a rig that finishes before the validator is checked once the suite arrives, and the result comments arrive in the order the rigs passed. It pushes every finished rig's crate and its record to that rig's branch of `agent-factory-data`, whether or not its answer passed, and writes the result comment only for an answer that reaches the gate. Once the gate has accepted a part and every seat's run on it has ended, the controller opens and merges a PR of each rig's last branch for the part that is not on `main` yet, so `main` holds every rig's crate for the day side by side for comparison (Scott, 2026-12-05). A rig whose answer was wrong, or that never passed, is merged too, and the record and the gate's scores say which crates were right. A rerun part's rows say `rerun` in the record's mode, and a rerun's part 2 starts from the rig's crate on its branch from the part 1 rerun, the newest part 1 branch for that rig and day (B-40). Tests cover a rerun part's rows marked `rerun`, and a rerun's part 2 workspace starting from the part 1 rerun's branch, not the first run's. A live or backfill part's crates live under `2026/rigs/<rig>/day-NN`, and a dry-run part's under `dryrun/YYYY/rigs/<rig>/day-NN`, so dry-run code never mixes with the event's; the gate builds each crate from the same path. A part 1 workspace starts empty. A part 2 workspace starts from the rig's own crate on its last part 1 branch, merged or not, so every rig starts part 2 from its own code and never from another year's or a dry run's. It reads hasami's verdict comments and turns each rejection into bounds and reruns. An answer reaches the gate in one of two ways (Scott's rule, 2026-12-05). It passes the suite, which holds only the puzzle's own examples, the one source of truth outside the rigs, as [Validator](#validator) describes. Or two or more rigs print it on the input: consensus, which needs no suite and outranks a failed example. Either way the answer must lie within the bounds. The controller comments each agreeing rig's result once a second rig has printed the answer, starts no validator run for it, and records for every result whether it went by the suite or by consensus, with the examples it failed. When every seat of a pass has finished and no answer has been commented, the controller acts on the suite's own results. The part's state file keeps each rig's last answer and the cases its binary failed, each with the expected and the printed output. Each rig whose answer failed reruns with its own failing cases in its prompt: the case's input, the expected output and what its binary printed. Every rerun counts toward its seat's three runs. When no seat has a run left, or the suite is empty and no two rigs agree, the controller comments once on the issue that the part is stuck, with each rig's last answer and failing cases, and starts nothing more on it. The controller writes both puzzle contracts into the workspaces: the validator's asks for the examples only, as [Validator](#validator) describes, and the solvers' asks for red-green tests, as [Task contract](#task-contract) describes. It marks a run red-first when the run's stream shows a `cargo test` that reports a failure or a compile error before the first that reports `test result: ok`. For a build issue it follows [How a build issue runs](#how-a-build-issue-runs). After a build's acceptance tests pass, it posts the result comment first, so the gate starts at once, and then runs the mutation report on dev, since a passing suite proves only that the tests pass. It runs `cargo mutants` (27.1.0, in the toolchain image) in a container with no network and the vendored dependency set: with `--in-diff` and the diff from the base commit to the solver's commit, so only the lines the build changed are mutated; with `--jobs 3`; with the workspace's `mutants` profile, which turns debug information off; and with `crates/*/src/main.rs` excluded in `.cargo/mutants.toml`, since tests never run that wiring code. It stops the run after 15 minutes and keeps the partial report. The report goes into the build's run record, and a survivor in a parser, a bound or the runner gets a hardening issue for Scott to review, by the rule and in the format the gate used, shared through `factory-core`. A full run over every crate, weekly, is a separate job and no build's work; see [Weekly mutation run](#weekly-mutation-run). It follows Greg Herlein's `factory.sh` pattern (blogs note 03). Starting a run is a Strategy behind one Rust trait, so a Docker runner and an AX runner are interchangeable.

When a seat's proxy key has spent its budget, the factory keeps solving with the other seats (B-41, Scott, 2026-12-05): the rigs on local models and on the Ollama subscription carry on when the premium models' credit is spent. Before it starts a seat, the controller reads that key's spend and budget from the proxy, as it already does for the Control Tower, and skips a seat with less than $0.50 left, recording `budget-out` for it on the part. A run that the proxy refuses partway for its budget ends as `budget-out` too, read from the harness's error. A `budget-out` seat is never rerun on that part, never counts as a local failure, and never makes a part stuck while another seat can still answer. With the validator out, answers reach the gate by consensus alone. With the explainer out, the part's explanation is recorded as missing and runs once the key has budget again. A build whose solver or validator key is out waits without counting a local failure, and only build issues wait: the puzzle pass goes on. A spent budget never sets `STOP`; a spent key and a budget projection past a cap raise alarms instead (B-53). The Control Tower shows a `budget-out` seat as stopped, labelled `budget-out`.

Tests cover a seat whose key has less than $0.50 left skipped and recorded `budget-out`, with the other seats started; a run the proxy refuses for its budget ended as `budget-out`, not rerun and not counted as a local failure; a part with the validator out commenting an answer by consensus; a part with the explainer out recording the explanation as missing and running it on a later pass once the key has budget; a build with its solver key out waiting with no local failure counted, while the puzzle pass still runs; no `STOP` written for a spent budget; and the floor's label for a `budget-out` seat.

B-47 corrects three faults in the crates the controller pushes, which the second rehearsal of day 1 found (data issues #21 and #23, 2026-12-05). First, a rig's branch keeps the explainer's files at its crate's path. `DECISION.md` and `README.md` in `2026/rigs/<rig>/day-NN` belong to the explainer and never to the rig, so when the controller commits a rig's crate to its branch it carries both files unchanged from the branch's base, whether or not the workspace held them. A rerun's part 1 workspace starts empty, and without this its branch deleted both files, so the merge to `main` failed on `DECISION.md`, which the explainer had rewritten on `main`, and would have dropped `README.md` without a conflict. Second, a part 2 branch descends from the part 1 branch its crate came from. The controller commits a rig's part 2 crate on top of that branch's head, not on `main` as the pass found it, so its merge to `main` carries only part 2's changes. The controller starts open issues before it merges closed ones, so every part 2 branch so far was cut from a `main` without the rig's part 1 crate, and each merge failed on `PLAN.md`, `TRANSCRIPT.md` and the code, which both sides had added. Third, the pushed crate leaves out `vendor/` and `target/`. A rig that copies the vendored dependency set into its workspace builds against the image's own set, so the copy adds nothing to the crate; one Codex run pushed 323 vendored files. The controller excludes both directories from the crate it commits and from the line count in the record. A merge to `main` that still fails is logged with the branch and the PR, and it does not end the pass: the controller goes on to the other branches, parts and issues, and retries the failed merge on its next pass.

Tests for B-47 cover a rerun's part 1 crate committed onto a base whose rig path holds `DECISION.md` and `README.md`, with both files unchanged on the branch and the branch merging into a `main` that has since rewritten `DECISION.md`; a workspace holding its own `DECISION.md`, whose copy is not pushed; a part 2 crate committed as a child of its rig's part 1 branch head, merging into a `main` that already holds the part 1 crate and its explainer files without conflict; a workspace with `vendor/` and `target/` directories, pushed without them and counted without them; and a merge that fails for one rig's branch, logged, with the other rigs' branches still merged in the same pass and the failed one retried on the next.

B-49 handles the rig whose answer the gate submitted, whose branch the gate merges into `main` and deletes (data issues #37, #39 and #70, 2026-12-05). Two parts of the controller looked for that rig's crate only on the `solve/` branches still on the data repo. First, the explainer left the submitted rig out of each part's explanation, so the crate whose answer AoC accepted got no `DECISION.md`, no `README.md` and no plan-check counts: day 2 left out rig-e on part 1 and rig-a on part 2. Second, a part 2 seat whose rig had been submitted on part 1 fell back to the newest part 1 branch of any issue for that day and rig. On day 4 that was a dry run's branch from issue #6, so rig-a's part 2 branch carried a stale part 1 crate, and its merge into `main` failed against the part 1 crate the gate had merged. When a rig has no branch for the part's issue and `main` holds its run record for that issue, `2026/records/day-DD-part-P-iN-<rig>-rR.jsonl`, the explainer takes the rig's crate, run directory and record from `main`, from the highest run when there are several, and explains it with the others. A part 2 seat starts from its rig's branch for the newest part 1 issue of the same day, and from `main` when that branch is gone. It never starts from an older issue's branch. A push that fails while the consensus step sends its answers is logged for that rig, and the step goes on to the other rigs: on day 6 part 2 (data issue #102) rig-e's push failed, the step ended there, rig-f's crate was never pushed and the pass wrote no record rows for the part. Every seat's row is written whatever any push did.

Tests for B-49 cover a part whose submitted rig's branch is gone and whose crate, run directory and record are on `main`, explained with the other rigs, with its `DECISION.md`, `README.md` and plan-check counts written; a rig with records for runs 1 and 2 on `main`, taken from run 2; a rig with both a branch and a record on `main`, taken from the branch; a rig with neither, left out; a part 2 seat whose rig's branch for the newest part 1 issue is gone while an older issue's part 1 branch remains, started from `main`, with its branch merging into a `main` that holds the gate's merge of its part 1 crate; a part 2 seat whose part 1 branch is present, started from it; and a consensus of four rigs whose second push fails, with the failure logged for that rig, the other three pushed and all four rows written.

B-59 makes every shipped answer a vote of two lines and holds a part after a rejection (Scott, 2026-12-06). An answer reaches the gate only when two different lines print it on the input and it lies within the bounds. Any two lines count, whatever they share: a different harness is variation enough, and lines may come to differ only in their setup (Scott, 2026-12-06). Consensus still outranks a failed example (Scott, 2026-12-05), so the suite no longer decides what ships: a single line that passes the suite no longer reaches the gate, and the suite's result still decides which lines rerun with their failing cases. On the first night a single suite-passing line shipped on two parts, day 3 part 2 and day 5 part 2, while the series described the factory as shipping when two lines agree. The controller writes one result comment for the agreed answer, naming both lines, and the gate submits it once. A rerun is the exception: the gate answers a rerun from its ledger and sends nothing to AoC, so each line's answer that passes the suite and lies within the bounds goes to the gate on its own and is scored for that line, and a rerun limited to one rig (B-56) can finish.

When AoC rejects an answer, the part is held while its lines keep running. The gate submits no result comment posted before the rejection. The controller writes one feedback comment on the issue, `factory-feedback v1`, with its round number, the rejected answer, AoC's word for it (`too-high`, `too-low` or `wrong`), the bounds after it, the lines that printed it and the time; this is the traveler's record of the nonconformance, and every later seat's `{feedback}` is rendered from the newest one, so every line in a round reads the same words. The validator rechecks its examples, as B-29 describes, and every line that is not running on the part starts a run with that feedback at once, whether or not the rejection rules its own answer out, within its run limit. A line still running finishes its run without the feedback, so its answer stays a blind one, and when it ends, with the part not yet accepted, it starts a run with the feedback. Each line runs at most once per feedback round, and each row records its round, 0 before any rejection. The hold ends when the validator's recheck has ended and two lines agree on an answer inside the new bounds, whichever round their runs belong to; the controller then comments it and the gate submits it. A hold never sets `STOP`: five wrong answers on a part, or a response the gate does not know, still stops the line as before.

Tests for B-59 cover two lines agreeing inside the bounds, rigs A and B on the same model among them, commented once with both named and submitted once; a single line passing the suite, not commented on a live or backfill part and commented on a rerun; two lines agreeing while failing an example, commented; and an agreed answer outside the bounds, not commented. On a rejection they cover the gate leaving a result comment posted before it unsubmitted; one `factory-feedback v1` comment with every field; the validator's recheck started; every idle line started at once with the feedback in its prompt, a line whose answer the rejection does not rule out included; a running line finishing blind and then starting with the feedback; no line running twice in a round; each row's round; a blind answer that finishes after the rejection and agrees with a round-1 answer from another line inside the bounds, shipped; a second rejection opening round 2 with its own feedback; and no `STOP` written by a hold.

Tests cover a rig container spec that carries no `GH_TOKEN`, no gh config mount and no Docker socket mount, a solver binary's container with no network and an empty environment, counters read from a recorded event stream, a failing test's message kept in the run record, the program's puzzle pass end to end with a fake runner and a fake `gh` (an open puzzle issue in, every rig in `rigs.toml` started, only a suite-passing answer commented, the result comment in its exact format), a run stopped at its wall-clock limit and at its token budget, a rejection turned into bounds, an answer that fails the suite never being commented, a build issue whose acceptance tests pass on the base commit, a restart that does not comment the same result twice, a fast rig's result commented while a slower rig still runs, a rig that finishes before the validator checked once the suite is in place, a retry whose build branch holds an earlier try's commit replacing it under a lease, a lease that fails because the branch moved counting a local failure, a retry of an attempt whose result comment is already posted waiting for the verdict, a `gh` failure whose standard error reaches the log, a comment that fails once and succeeds on its retry with no local failure counted, the result comment posted before the mutation run starts, the mutation command built with `--in-diff`, the base-to-commit diff, `--jobs 3` and the `mutants` profile, a mutation run stopped at its 15-minute limit that still records its partial report, a survivor in a parser or a bound that opens one hardening issue, and a survivor in `main.rs` or a clean run that opens none. They also cover two rigs that print the same answer, which fails an example, each commented by consensus with no validator run; a consensus answer outside the bounds, not commented; a lone answer that fails an example, not commented; rigs whose failing answers differ each rerunning with its own failing cases in its prompt, and the validator not rerunning; a part where an answer was commented rerunning nothing; each rig's last answer and failing cases kept across a restart; a part with no runs left and nothing commented, commented stuck once; an empty suite with differing answers, commented stuck once; each result's record saying suite or consensus; the validator's contract asking for the examples whose stated answer is the part's answer, and for nothing it infers; the solvers' contract asking for a failing test before the code that passes it; a recorded stream with a failing `cargo test` before a passing one marked red-first, and one whose first `cargo test` passes not marked; every finished rig's crate pushed to its branch, a failing one included; once the part is accepted and every seat has ended, a PR of each rig's unmerged branch for the part merged, and none merged before the part is accepted or while a seat still runs; a rig's last branch merged after a rerun, not an earlier one; a dry-run part's crate written under `dryrun/YYYY/rigs/<rig>/day-NN`, with the gate building a dry-run crate from that path; a part 1 workspace that starts empty when `main` already holds a crate at the rig's path; and a part 2 workspace that starts from the rig's own last part 1 branch, for a rig whose crate is not on `main`.

### Weekly mutation run

On dev. The per-build mutation report mutates only the lines a build changed and stops at 15 minutes, so a large build, such as B-20 or B-24, keeps a partial report, and code that no build has touched since is never mutated again. Once a week the controller's `mutants-weekly` pass runs `cargo mutants` over every crate in the workspace at the head of `main` (Scott, 2026-12-05). It runs in the toolchain container with no network and the vendored dependency set, with `--jobs 3`, the workspace's `mutants` profile and `crates/*/src/main.rs` excluded, as the per-build report does, but with no `--in-diff` and a six-hour limit. `systemd/af-mutants-weekly.timer` starts it on Sundays at 03:00 Pacific, away from the 21:00 unlock. A pass that finds `STOP`, a build issue in flight or a puzzle part with a seat still running waits and tries again 30 minutes later, until 09:00. It writes the report to `records/mutants-weekly-YYYY-MM-DD/` and opens one hardening issue, listing the survivors in parsers, bounds and the runner by the rule and format the per-build report uses, with the run's counts of mutants, survivors and time. A clean run opens none.

Tests cover the command: every crate, no `--in-diff`, `--jobs 3`, the profile, the exclusion and the six-hour limit; a pass that waits while `STOP` exists, while a build issue is in flight, and while a puzzle seat runs, and gives up after 09:00; one hardening issue for the survivors, and none for a clean run; a run stopped at its limit that keeps its partial report; the report directory; and the timer's unit, scheduled for Sundays at 03:00 `America/Los_Angeles`.

### Rigs

On dev. Each run gets a container on an internal network whose only other member is the LiteLLM proxy, so the model endpoints are the only reachable hosts. The puzzle text and input are mounted read-only and the workspace read-write. The rig gets no AoC cookie and no GitHub token, and every harness's web tools are off. No rig touches a git remote, and no rig container mounts or inherits Scott's gh login, which only the controller uses.

### Codex harness

On dev. Rig F runs Codex, OpenAI's open-source agent CLI (`@openai/codex` 0.174.0, pinned in the puzzle image), on GLM-5.4 (Scott, 2026-12-05). The runner starts it headless as `codex exec --json --model <model> --skip-git-repo-check -`, with the prompt on stdin, in the rig's workspace, and with the rig's proxy key in `LITELLM_API_KEY` and nothing else from the controller's environment. `images/puzzle/codex-config.toml` makes the proxy its only provider, through OpenAI's Responses API at `http://litellm:4000/v1`, turns off its approval prompts and its own sandbox, since the container is the sandbox, and turns off web search. Codex reads the task contract from the workspace's `AGENTS.md`.

The controller reads Codex's JSONL events as it reads the other harnesses' streams. A turn starts at each `turn.started`. A tool call is each `item.started` whose item is a `command_execution`, a `file_change` or another tool, and it ends at that item's `item.completed`. A `command_execution` item carries `command`, `aggregated_output` and `exit_code`. The rig's text is each `agent_message` item, and its thinking each `reasoning` item. Each `turn.completed` carries `usage`, whose `input_tokens`, `cached_input_tokens`, `output_tokens` and `reasoning_output_tokens` give the record's tokens by type. An `error` item, such as Codex's warning that it has no metadata for `glm-5.4` and uses fallback values, is kept in the transcript as a warning and does not end the run. A run's activity is `model` until an item starts and `tools` until it completes. Red-first reads each `cargo test` from a `command_execution` item's command, output and exit code; plan-first reads the files a `file_change` item or a command writes; and `TRANSCRIPT.md` renders the items in order, numbered as for the other harnesses. GLM-5.4's thinking does not reach the stream through the Responses API, so rig F's transcripts hold its messages and commands only, and its decision records say so under their limits.

With the runner in place, rig F joins `config/rigs.toml` as `rig-f = { harness = "codex", model = "glm-5.4", provider = "litellm" }`, and the floor gains its box. The mock-up already holds that box, with the six rig boxes restacked between the controller and the check, so `grafana/aoc-factory.json` matches it box for box and line for line, with rig F's state, label and tokens-per-minute columns in dev's floor query. Until this build lands, B-21's floor test fails on `main`, since the mock-up has a box the dashboard lacks, so B-36 is the next build after its spec merges.

Rigs E and F reach Ollama's cloud through dev-ai's Ollama, which the floor shows as a fourth model backend, `devai-ollama` (Scott, 2026-12-05). It joins `BACKENDS` in `factory-core`, and `backend_for_model` maps `kimi-k3` and `glm-5.4` to it, so its waiting count and its tokens per minute come from the runs on those models, as for the other backends. On every pass the controller probes it with `GET /api/version` at the Ollama address in `OLLAMA_BASE_URL`, without the `/v1`, with a three-second timeout, and its floor label reads `devai-ollama · up · N waiting` or `devai-ollama · down`. The floor gains its box at the foot of the backend column, with the four backend boxes restacked, and the proxy's line to it, as wide as its tokens per minute. The mock-up already holds both.

Tests cover the runner's argv and environment for a `codex` rig: the command above, the proxy key in `LITELLM_API_KEY`, and no other secret; a recorded Codex stream counted for turns, tool calls and tokens by type; an `error` item kept as a warning while the run goes on; its messages and commands rendered in order and numbered in `TRANSCRIPT.md`; red-first and plan-first read from its `command_execution` and `file_change` items; activity switching between `model` and `tools` at each item; rig F in `config/rigs.toml`; the floor's rig F box, line and columns matching the mock-up; `kimi-k3` and `glm-5.4` mapped to `devai-ollama`; an Ollama probe that answers, labelled up with its waiting count, and one that times out, labelled down, without delaying the pass beyond its timeout; and the floor's Ollama box, its proxy line and its columns matching the mock-up.

### Line G on BladeRunner14

Line G runs oh-my-pi (`omp` 19.1.1, a fork of pi) on BladeRunner14's local model, Qwen3.6-35B-A3B with multi-token prediction on llama.cpp, for its time and accuracy against the other lines (Scott, 2026-12-06). The whole rig runs on the laptop and the controller on dev drives it over SSH ([ADR-0014](decisions/ADR-0014-line-g-on-bladerunner.md)). It joins on day 8, after a rehearsal on days 1 to 7 as reruns limited to rig G.

B-54 adds the `omp` harness. The runner starts it as `omp -p --mode json --no-session --no-title --no-lsp --offline --no-extensions --no-skills --no-rules --tools read,edit,write,bash,grep,glob,todo --model <provider>/<model> --thinking <setting> --max-time <wall>`, with the prompt on standard input and the harness and model adapters through `--append-system-prompt`. The tool list leaves out `web_search`, `eval`, whose browser reaches the web, and `task`, so the line is a single agent like the others. A config overlay passed with `--config` sets `edit.mode: replace`, since Qwen models fail omp's default hashline edits (11 of 20 in the laptop's runbook), and auto-approves tool calls, since the container is the sandbox. It also declares the provider the rig names, at the model server's address on the rig's network. omp's JSON stream has pi's events (`message_start`, `message_update`, `message_end`, `turn_end`, `agent_end`) and pi's `usage` fields, so the controller reads it with pi's parser, thins `message_update` from the pushed stream as B-48 does for pi, and reads each message's `duration` and `ttft` into the row's model time and time to first token. The version comes from `omp --version`, which prints `omp/19.1.1`. The prompt layers are `prompts/harness/omp.md`, `prompts/user/omp.md`, `prompts/model/qwen3.6-35b-a3b-mtp.md` and its `.toml`, added by hand, as for any harness. The rig config accepts an optional `host` key, read through `RigConfig::host`, and until B-55 the puzzle pass skips a rig that has one, logging `<rig> needs the remote runner (B-55)`.

Tests for B-54 cover the runner's argv for an `omp` rig, with the tool list, the overlay and no web tool; a recorded omp stream counted for turns, tool calls, tokens by type, model time and time to first token, and rendered in `TRANSCRIPT.md`; its `message_update` events left out of the pushed stream; the version read from `omp/19.1.1`; the adapters passed through `--append-system-prompt`; and a `host` key accepted and an empty one refused.

B-55 adds the remote runner, a second Strategy beside the Docker runner, for a rig whose `host` is `bladerunner`. The controller reaches the laptop as `ssh -T` with the key in `AF_REMOTE_KEY` and the address in `AF_REMOTE_HOST`, both from dev's env file. On the laptop that key is restricted to the forced command `af-remote` (`no-pty`, `no-port-forwarding`, `from=` dev's address), a helper built in this repo that takes no free arguments. Each request is one word in `SSH_ORIGINAL_COMMAND`:

- `run`: reads the seat's bundle as a tar on standard input (the workspace, the puzzle directory, the prompt layers, the prompt and a `seat.json` naming the run, the model, the thinking setting and the wall limit, each checked against its pattern), starts the model container if it is not running, runs the rig's container and streams the harness's events on standard output. If the SSH session ends, the helper kills the rig's container, so the controller's wall and token limits hold as for a local run;
- `collect NAME`: writes the run's workspace and its `times.json`, the container's own start and end, as a tar on standard output, then deletes the run's directory;
- `stop`: stops the model container, which frees the GPU and 23 GB of RAM;
- `versions`: prints the omp version, the llama.cpp image's digest and the model file's SHA-256, for the record.

On the laptop the rig's container and the model container share the internal Docker network `af-g` and nothing else. The model container runs llama.cpp's CUDA server image, pinned by digest, with the GPU, the model file mounted read-only and the runbook's settings with one slot (`--n-cpu-moe 41 --flash-attn on --spec-type draft-mtp --spec-draft-n-max 3 --ctx-size 131072 --parallel 1 --jinja --alias qwen3.6-35b-a3b-mtp`). The rig's image is `af-puzzle:omp` (`images/puzzle-omp`), the puzzle image with omp added, built on dev and loaded on the laptop by hand. The laptop's Docker uses the containerd image store, which gives the loaded image another ID, so the helper compares its layers with dev's. The model image is `ghcr.io/ggml-org/llama.cpp@sha256:7f8c400f41fee1d7599f54a3a1a81d5b52043de14b4809ae6c10dac1e75ffd41`, llama.cpp build 13024. omp writes a native addon under `~/.omp` when it starts, so each run mounts a writable directory at `/home/rig/.omp` that holds `agent/models.yml`, which declares the provider. The puzzle image has no `curl`, so the helper checks the model's health from the model image. When the laptop's own `llama-qwen36` service holds the GPU, the helper records G's seat as a dropout, `gpu busy`. The helper wraps each run and the model's life in `systemd-inhibit`, so the laptop stays awake, and stops the model when no seat of rig G is pending. A failure on line G's path never halts another line (Scott, 2026-12-06). The laptop not answering within 10 seconds, the SSH session dropping, which `ServerAliveInterval` detects within 30 seconds, `af-remote` refusing or failing, the model container not starting, the GPU being busy, or the collect failing each ends G's seat as a dropout with that reason (`host unavailable`, `session lost`, `remote refused`, `model failed`, `gpu busy`, `collect failed`) and a row without measures. A dropout never sets `STOP`, never counts toward a line stop, never fails the pass, and holds up no other seat beyond G's own wall limit, so the other lines' results, the gate and the explainer go on as if G had not run. The row records `host` as `bladerunner` and keeps the container's own wall time beside dev's. B-55 adds `rig-g = { harness = "omp", model = "qwen3.6-35b-a3b-mtp", provider = "llama", host = "bladerunner" }` to `config/rigs.toml`. The existing tests that start every configured rig on dev (B-17, B-29, B-32, B-36 and B-44) leave out a rig with a `host`, by hand in B-55's PR. The floor gains rig G's box below rig F, with the seven rig boxes restacked, and a `BladeRunner14` box at the foot of the backend column. Rig G's model line runs to that box, since its model calls never reach the proxy. The controller writes rig G's state, label and tokens per minute as for any rig, and the `bladerunner` station as `BladeRunner14 · up`, `BladeRunner14 · down` when it does not answer, or `BladeRunner14 · gpu busy`, with rig G's tokens per minute. The mock-up gains both boxes by hand in B-55's PR, and the dashboard matches it box for box.

Tests for B-55 run the controller against a fake `ssh` that runs `af-remote` locally with a fake `docker`. They cover a G seat sent as a bundle and its stream read as the run goes; the workspace collected and the run's directory deleted; the SSH session ended at the wall limit and the rig's container killed; each failure on G's path (no answer, a dropped session, a refusal, a model that does not start, a busy GPU, a failed collect) recorded as a dropout with its reason while the other seats finish, the pass succeeds and no `STOP` is written; `af-remote` refusing an unknown request word, a `seat.json` field that fails its pattern and a bundle path outside the run's directory; the model container started once for several seats and stopped when none remain; the containers' network, mounts and GPU flags; the versions read into the row; and both wall times in the row.

B-56 limits a rerun to named rigs, so a late line runs the earlier days without rerunning the others or the explainer. `aoc-intake rerun DD P RIG...` adds a `rig:<name>` label for each rig it names, each checked against `config/rigs.toml`. On a rerun with `rig:` labels the controller seats only those rigs, takes the part's suite from the part's newest earlier run instead of starting the validator, and starts no explainer. When the gate accepts part 1 of such a rerun, it opens part 2's rerun with the same rigs. Tests for B-56 cover the labels from the intake's arguments and an unknown rig refused; only the named rigs seated; the earlier suite used and no validator started; no explainer; and part 2's rerun opened with the same labels.

### Validator

On dev. A rig role, separate from the solvers ([ADR-0010](decisions/ADR-0010-factory-validates-before-hasami.md)). For a puzzle it reads `puzzle.md` and copies the part's examples into the suite: each example whose text states the answer to the part's question, with its input and that answer. It adds nothing it infers, since the examples are the only source of truth outside the rigs (Scott, 2026-12-05). It leaves out an example that uses a different parameter from the real puzzle, such as a smaller grid or fewer steps, and a value the text shows as an intermediate step, so a part's suite may be empty. For a build issue it reads the spec section and writes the acceptance tests. Rejections from AoC narrow the range through the bounds, and after one the validator re-reads the puzzle and checks its examples again, and the solvers whose answers the suite now rules out rerun with the feedback in their prompt. Agreement between solvers is recorded beside the verdict, and two solvers that agree send their answer to the gate by consensus, without the suite, as [Controller](#controller) describes; from B-59 a single solver passing the suite no longer does. The validator runs Claude Code on Sonnet 5.5 (`claude-sonnet-5-5`, AI-017): a model that no solver uses, at half Opus 5.5's price per token, in the same harness and image as rig A.

### Explainer

On dev. One seat that reads every rig's line on a part and writes the text (Scott, 2026-12-05). It follows Scott's explainability design (blog post of 2026-09-16, *Building explainability into an AI project*): an explanation is rendered from decision records whose every reason points at evidence, never taken from a model's account of itself, and the explainer is never a seat that solved the part. Once every rig's run on a part has ended, passing or not, the controller starts the explainer for the part. It runs beside the gate and never delays a submission. It runs Claude Code on Claude Fable 5.2 (B-52; Sonnet 5.5, the validator's model, wrote the chapters for days 1 to 6), on its own proxy key, `LITELLM_KEY_EXPLAINER`, so its spend shows apart.

It reads each rig's `PLAN.md`, its design document, and the evidence of what it did: `TRANSCRIPT.md`, code and tests, the suite's result and the self-test, and writes:

- one `DECISION.md` per rig, in that rig's crate: the decision record. Its front matter holds `principle` and `category`, from the category list in [Task contract](#task-contract), which serves as the reason catalog, and the catalog's version. Its body gives the cues the rig took from the puzzle, its design decisions, the alternatives it weighed and why it set them aside, where its work departed from its `PLAN.md`, and its tests and self-test with their results. Every claim carries a pointer to its evidence: an entry of that rig's transcript such as `T42`, or a `file:line` in its crate. A section of limits lists what the evidence does not show, such as reasoning a transcript withheld.
- the part's section of the day's chapter, `2026/book/day-NN.md`, rendered from the decision records alone and written like a computer-science textbook. It teaches the principle first, in general: what it is, a small worked example and its cost. Then it shows how the puzzle poses the principle and presents each rig's design as a worked variation: the data structures, the algorithm and its cost, and the run's lines of code, tokens, time and result, side by side in a table. It says where the rigs read the puzzle differently, and refers back to earlier chapters that share the principle or the category. Part 2's section shows how the second part extended the principle and how each rig changed its design. Diagrams carry as much of the explanation as they can, as Mermaid blocks that GitHub draws: the algorithm's steps or states, the data structures, and the path from input to answer.
- `2026/book/README.md`, the table of contents, listing the chapters by day and indexing them by category, so the chapters read as a computer-science textbook built from the event's puzzles.

Each rig's crate also gets a short `README.md` linking to its `DECISION.md` and to its place in the chapter, so GitHub shows the way to the text under the crate's file list. The chapters and the crates' `README.md` never quote a puzzle, so [Publish](#publish) can carry them through its data-diode filter, while `DECISION.md`, `TRANSCRIPT.md` and `PLAN.md` stay in the private data repo.

The controller then runs the two deterministic checks of the explainability design: the pointer check, that every transcript entry, `file:line` and link cited in the decision records and the chapter exists; and the coverage check, that every required section and field is present and that each part's section holds at least two Mermaid diagrams. It records both, and each rig's `principle` and `category` from its decision record beside the rig's own from `PLAN.md`, and pushes the files to the data repo's `main`.

Tests cover an explainer started once every rig's line has ended on a part, passing or failing, never while one runs, and once per part; one started after the result comments, which it does not delay; the prompt naming every rig's evidence files and asking for the decision records, the general principle with a worked example, the variations side by side, the cross-references and the diagrams; a decision record whose pointers resolve passing the pointer check, and one citing a missing transcript entry or line failing it; a chapter with a broken link failing it; a record missing a required section, and a part's section with fewer than two Mermaid diagrams, failing the coverage check; both results and both principles in each rig's record row; the table of contents gaining the day under its category; and the decision records, the crates' `README.md`, the chapter and the table of contents pushed to the data repo's `main`.

The controller program runs the explainer as part of its puzzle pass (B-39). B-34 built the explainer's pieces into the `controller` library, and the program does not call them yet. On a pass where every rig's line on a part has ended and the explainer has not started on it, the program starts one container for it: Claude Code on Sonnet 5.5 with the key `LITELLM_KEY_EXPLAINER`, the rigs' crates, `PLAN.md` files and run files from their last branches for the part, read-only, an output directory, and the prompt the library builds. When the container ends, the program writes each rig's `DECISION.md` and short `README.md` into its crate, and the part's section of the chapter and the table of contents into the book. It runs the pointer and coverage checks and writes their results into each rig's record row, and it opens and merges a PR of the files into the data repo's `main`, as it does for the crates. The explainer starts once per part, and a restart never starts it twice. The program also runs B-38's coverage check on each finished rig's `PLAN.md` and writes its result into the rig's row, if B-38 left that unwired. A dry-run part's explanation stays beside its crates: decision records under `dryrun/YYYY/rigs/<rig>/day-NN`, and the chapter and table of contents under `dryrun/YYYY/book/`, so the 2026 book holds only the event's puzzles.

Tests run the controller program against a fake runner and a fake `gh`, as B-17's do, so they cover the program's wiring and not only the library. They cover a part whose every line has ended starting one explainer container, with the explainer's key and Sonnet 5.5, and a part with a line still running starting none; a second pass starting no second explainer; the decision records, the chapter, the table of contents and the crates' `README.md` reaching the data repo's `main` through a merged PR; each rig's row holding the pointer and coverage results and its `PLAN.md` coverage; and a dry-run part's files landing under `dryrun/YYYY/`, with nothing written under `2026/book/`.

The explainer checks each rig's work against its plan (B-45, Scott, 2026-12-05). The decision record opens with a `Plan check`, which reads `PLAN.md` first and holds the code, the tests, the self-test and the transcript against it:

- each section of the plan (`Approach`, `Input`, `Data structures`, `Algorithm` and its cost, `Edge cases`), marked `followed`, `departed` or `not done`, each with pointers to the plan and to the code, such as `PLAN.md:12` and `day01/src/main.rs:30`;
- each test the plan lists, marked found or not found, with its result, and each test the build added that the plan did not list;
- each departure the build's `Self-test` section reports, beside each departure the check finds, with any departure the build left unreported marked as such;
- each gap in the plan, a choice the builder had to make that the plan left open, which measures whether a separate builder cell could have built from the plan alone.

The controller reads the plan check's counts into each rig's row: sections followed, sections departed, planned tests found, tests added beyond the plan, unreported departures and gaps. The comparison report then ranks how closely each rig followed its own plan, and later how well each planner's plans served their builders. The chapter draws each rig's design from its plan and sets the rigs' plan checks side by side in one table. The coverage check requires the `Plan check` section in each decision record.

Tests for B-45 cover the explainer's prompt asking for the plan check, section by section, against `PLAN.md`, with pointers to the plan and to the code; a decision record whose plan check holds each part, passing the coverage check, and one without a `Plan check` section, failing it; the plan check's counts read into each rig's row; an unreported departure counted; a planned test that the build never wrote counted as not found; and the chapter's plan-check table naming every rig.

B-51 runs the explainer alongside the next puzzle (Scott, 2026-12-06). The pass waited for each part's explainer, about five minutes a part on days 2 to 6, before it started the next open issue's seats. The pass starts the explainer's container detached, with `docker run -d`, a name and no `--rm`. It records the container's name and start time in the part's explainer marker and goes on to the next issue. On each later pass the controller looks at the container with `docker inspect`. While the container runs, the pass stops it once it has run past its wall limit, or once the tokens in its log (`docker logs`) pass its budget, and records `WallClock` or `TokenBudget` as for a run the controller waits for. Once the container has ended, the pass saves its log as the run's `stream.jsonl` and writes the explainer's row from it, with the container's own start and finish times. It then publishes what the explainer wrote, marks the marker published and removes the container. A container that is gone with no log is recorded as failed with its explanation missing, and its part is marked published, so no pass waits on it. At most one explainer container runs at a time, since a day's two parts share its chapter: a part whose lines end while another explainer runs starts its own on a later pass. The closed pass advances a part whose explainer started before the gate closed its issue, and starts none. A pass that may not start runs, with `STOP` set, still advances a running explainer and starts none. A detached container takes no standard input, so the run's `prompt.md` is mounted read-only at `/prompt.md` and the container runs `sh -c 'exec claude -p … < /prompt.md'`. A `docker run -d` that fails leaves the marker, and the next pass records the explainer as gone. The explainer's token budget is `AF_VALIDATOR_TOKENS`, the validator's.

Tests for B-51 run the controller program against a fake `docker` and a fake `gh`, as B-39's do. They cover a pass in which one part's lines have ended and another part is open, which starts the explainer with `docker run -d` and no `--rm` and then starts the second part's seats while the fake container still runs, with no explainer row written; a later pass while the container runs, which writes no row, publishes nothing and leaves the marker unpublished; a later pass after the container exits, which saves its log as `stream.jsonl`, writes one row with the counters and cost read from it and the container's start and finish times, publishes the decision records and the chapter, marks the part published and removes the container, and a pass after that which does nothing for the part; a container past its wall limit and one whose log passes its token budget, each stopped by a later pass and recorded `WallClock` or `TokenBudget`; a container gone with no log, recorded as failed with the explanation missing, after which no pass waits on it; a second part whose lines end while the first part's explainer runs, started only on the pass after the first ends; a part whose issue the gate closes while its explainer runs, finished by the closed pass, and a closed part whose explainer never started, which the closed pass leaves alone; a pass with `STOP` set, which advances a running explainer and starts none; and a controller restarted between passes, whose next pass finds the container by the name in the marker.

B-52 runs the explainer on Claude Fable 5.2 and asks it for the design problem and for the differences between the rigs (Scott, 2026-12-06). Scott wants more depth on how the rigs differ, and more weight on the design problem, than the chapters for days 1 to 6 gave. No other seat uses Fable, so the explainer reads every line from a model none of them shares. `explainer::MODEL` is `claude-fable-5-2`. The proxy lists it at Anthropic's list prices, $8 and $40 per million input and output tokens, $0.20 per million for a cache read and $10 for a cache write, and the explainer's key may call it. The row names the model and is priced from `config/litellm.yaml`, as for any seat. The prompt asks for two more things. Each decision record gains a `Design problem` heading after the plan check: the problem as that rig framed it, from its plan and transcript, with the forces it named, such as the input's size, the cost that rules out the obvious approach and the cases the examples leave out, and the options it saw. Each part's section of the chapter opens with `The design problem`, before the principle: the problem the part poses to any designer, its forces, the realistic designs with their costs, and what decides between them. The section's own text closes with `How the rigs differ`, before the plan-check table the controller appends: where the rigs' designs split and at which decision, the cue in the puzzle or the plan each rig took, what the split cost or bought in time, tokens, lines of code and correctness, and which differences trace to the harness or the model. The coverage check requires both chapter headings in each part's section and the `Design problem` heading in each decision record. The chapters for days 1 to 6 stay as Sonnet 5.5 wrote them and are not rerun on Fable (Scott, 2026-12-06), and each explainer row names the model that wrote it. The explainer's key keeps its $40 budget, so on Fable, at about $3.90 a part, it covers about six more parts before B-41 records explanations as missing. B-39's test that pins `--model claude-sonnet-5-5` for the explainer changes by hand in B-52's PR.

Tests for B-52 cover the explainer's container started with `--model claude-fable-5-2` and the explainer's key; its row naming `claude-fable-5-2`, priced from a `litellm.yaml` that lists Fable's prices; the prompt asking for the `Design problem` heading in each decision record, and for `The design problem` before the principle and `How the rigs differ` at the end of each part's section, on Part 1 and on Part 2; and the coverage check failing a decision record without `Design problem` and a part's section without either chapter heading, and passing one that has all three.

### Task contract

For a puzzle, the same text goes into the workspace's `CLAUDE.md` and `AGENTS.md`, so the static context matches across harnesses. The text is the recipe in `prompts/recipe/plan.md` followed by `prompts/recipe/build.md` ([Prompt layers](#prompt-layers)); in summary:

- read `puzzle.md`;
- design first, before any code: write `PLAN.md` at the workspace root as a design document. It opens with YAML front matter: `principle`, the core computer-science, algorithm or mathematical idea the puzzle turns on, named in a few words (for example `bottom-k selection`); and `category`, one of `parsing`, `simulation`, `grid`, `graph search`, `shortest path`, `dynamic programming`, `combinatorics`, `number theory`, `geometry`, `sorting and selection`, `data structures`, `string processing`, `bit manipulation`, `cycle detection`, `constraint solving` or `other`. Then it gives the approach, how the input is parsed, the data structures, the algorithm and its cost at the input's size, the edge cases the text implies, and the tests to write, the examples first. For part 2, add `principle_part2` and `category_part2` to the front matter and a `Part 2` section on what changes in the design, before touching the code;
- then build test-first, red then green: for each test in the plan, write it, run `cargo test` and see it fail, then write the code that makes it pass;
- when an example uses a different parameter from the real puzzle, such as a smaller grid or fewer steps, test it through a function that takes the parameter, and have the binary use the real puzzle's value;
- write the solution in Rust, as a binary that reads `input.txt` and prints the answer;
- then self-test: run the whole `cargo test`, run `cargo run --release` on the input and check that it prints the answer alone, and add a `Self-test` section to `PLAN.md` with what ran, how long the run took and where the work departed from the design;
- stay inside the workspace, using the pinned toolchain offline and only the crates already vendored in the image;
- stop when the self-test passes.

The phases are Scott's (2026-12-05): design, then construction with red-green tests inside it, then a self-test. `PLAN.md` is an ordinary design document, the same for every rig (Scott, 2026-12-05). Anthropic's API refused the Opus rigs, as reasoning extraction, under a contract that asked each rig to write out its reasoning, its cues and a running decision log, so no rig is asked for any of them. The [Explainer](#explainer) reconstructs why each rig chose its design, and what in the puzzle it keyed on, from the evidence: the design in `PLAN.md`, the transcript and the code. The front matter feeds the principles survey in [Measures](#measures). `PLAN.md` is pushed with the crate and reaches the private data repo's `main` beside the code. The controller marks a run plan-first when the run's stream shows `PLAN.md` written before any `.rs` file. It runs a coverage check on `PLAN.md` for every run, for the front matter with `principle` and `category` and the `Self-test` section, and records which parts are present. It copies `principle` and `category` from the front matter into the run's record row, and `principle_part2` and `category_part2` for part 2, and records a category outside the list as `other` beside the rig's own word. Tests cover the contract asking for `PLAN.md` as a design document before any code, with the front matter and its category list, then red-green construction and a final self-test, in that order; the contract asking for no reasoning section, no decision log and no cues; recorded Claude Code and pi streams that write `PLAN.md` first, marked plan-first, and ones that write a `.rs` file first, not marked; a crate without `PLAN.md` or without its `Self-test` section, recorded as such; a `PLAN.md` coverage check that passes a plan with the front matter and the `Self-test` section and names each missing part of an incomplete one, and never names a missing reasoning section, decision log or cues; a `PLAN.md` whose front matter is copied into the record row, one with a category outside the list recorded as `other`, and one without front matter recorded as missing; the explainer's prompt taking the why from the evidence, the design in `PLAN.md`, the transcript and the code; and `PLAN.md` pushed with the crate.

The internal network blocks crates.io, so the puzzle image vendors a short crate allowlist and cargo runs offline ([ADR-0002](decisions/ADR-0002-rust-first.md)). A dependency outside the list fails the build. The allowlist, approved on 2026-12-04 (AI-006), is `itertools`, `regex` and `rustc-hash`, eight crates with their dependencies. Algorithm crates such as `pathfinding` stay out, so every rig writes its own searches. Each rig's work lives in a cargo workspace, and the shared library is its `common` crate.

For a build issue, the contract is this repo's own `CLAUDE.md` and `AGENTS.md`, plus the spec section the issue names, and the vendored set is the factory's [dependency set](#the-dependency-set).

### Prompt layers

On dev. Every seat's prompt is built from four layers kept in `prompts/`, so each rig can be tuned to its harness and model while every solver receives the same recipe (Scott, 2026-12-05). This is Strategy at the prompt level: the recipe is the fixed contract, and the harness and model adapters are interchangeable strategies around it.

- The recipe says what to produce. For a solver it is `prompts/recipe/plan.md` followed by `prompts/recipe/build.md`, identical bytes for every rig, which the controller writes into the workspace as both `AGENTS.md` and `CLAUDE.md`, the context files the harnesses read. The two halves keep the plan and the build apart, so a planner cell can later receive the first half alone and a builder cell the second, with the planner's `PLAN.md` as the hand-off between them. The validator's recipe is `prompts/recipe/validator.md`.
- The harness adapter says how to work in the harness: `prompts/harness/<harness>.md`.
- The model adapter says how the model works best: `prompts/model/<model>.md`, with its settings in `prompts/model/<model>.toml`, one table per harness: `effort` for Claude Code, `thinking` for pi, and `model_reasoning_effort` and `model_context_window` for Codex. An absent key keeps the harness's default.
- The user prompt is the job: `prompts/user/<harness>.md` for a solver and `prompts/user/validator.md` for the validator, templates in which the controller fills `{year}`, `{day}`, `{part}` and `{feedback}`. `{feedback}` holds a rerun's failing cases or a rejection's bounds, and is empty otherwise.

The controller appends the harness adapter, then the model adapter, to the harness's own system prompt: Claude Code through `--append-system-prompt-file`, pi through `--append-system-prompt`, and Codex through `-c developer_instructions=`. It passes the model's settings as Claude Code's `--effort`, pi's `--thinking` and Codex's `-c` overrides, and passes the rendered user prompt as before. An empty adapter appends nothing, and an absent setting passes nothing.

Only the recipe says what the product is: an adapter may change how a rig works, never what it delivers. `prompts/` is edited by hand only, and the gate answers `out-of-scope` to a build that changes it, as for `docs/` and `images/`, since the prompts are the experiment's conditions and each change is a reviewed PR. Every record row holds the SHA-256 of the recipe, the harness adapter, the model adapter with its settings, and the user template it ran with. The controller checks that every solver seat on a part ran with the same recipe, and records a mismatch on the part. The comparison report groups runs by recipe and marks any change of adapter between runs it compares. The explainer's prompt stays in the controller's code for now.

Tests cover a seat of each harness started with its two adapters through that harness's channel, and with its model's settings as its flags or overrides; an empty adapter appending nothing and an absent setting passing nothing; every solver seat on a part receiving byte-identical `AGENTS.md` and `CLAUDE.md` that hold `recipe/plan.md` then `recipe/build.md`; the validator's seat receiving `recipe/validator.md`; a user template rendered with the year, day, part and feedback, and with a dry run's year; the four hashes in each row; two seats on one part with different recipes recorded as a mismatch; and the gate answering `out-of-scope` to a build that changes a file under `prompts/`.

### Gate

`aoc-gate`, on hasami: the final validator. Its poller triggers the gate's OpenClaw job when a new result comment from Scott's account arrives in the fixed format. For a puzzle, the gate fetches the named commit, builds that rig's crate with `cargo build --release --offline` in its own clean container from the puzzle toolchain image, `AF_PUZZLE_TOOLCHAIN_IMAGE` (default `af-puzzle-toolchain:stage0`), whose vendored crates are the rigs' allowlist, as the controller does; the factory's toolchain image, `AF_TOOLCHAIN_IMAGE`, builds only build issues. and runs the binary with no network and a runtime limit on its own copy of the input, since an answer in a comment proves nothing. A rig's crate is a cargo workspace, the shared `common` crate and the day's binary, or a single package. The gate runs the one binary target among the workspace's packages, the same executable the controller ran from `target/release`, and answers `build-failed` with the reason when there is none or more than one. Build time is recorded apart from run time. It takes a part's oldest result comment that no verdict answers yet, first past the post (Scott's rule, 2026-12-04): the first rig to pass the validator's suite is the first submitted. A build issue still takes its newest result, since a retry replaces the earlier one. It submits unattended only when the binary prints the answer dev commented, and writes the verdict comment. After AoC accepts, it scores every other rig against the answer locally, opens and merges a PR of the branch, closes the issue, and runs intake's part 2 path with the issue's day. Each wrong submission goes in the record as a factory cost. The gate stops the line after five wrong submissions on one part in a night, or on any AoC response it does not recognize. For a build issue it runs the two checks in [How a build issue runs](#how-a-build-issue-runs) and merges in place of submitting. The mutation report runs on dev, in the controller, since it decides nothing and hasami's one disk is a laptop hard drive that held B-14's report for over an hour. The gate's `BuildChecks::mutants` wiring in `main.rs` returns an empty report, so the gate's build path and B-06's tests keep their shape, and a merge never waits for `cargo mutants`.

For an issue labelled `rerun`, the gate never contacts AoC (B-40). It rebuilds and runs the named commit as usual, compares the printed answer with the answer its ledger records as accepted for that day and part, and answers `accepted`, `too-high`, `too-low` or `wrong` as it does for a dry run. A rerun never counts toward the line stop's wrong submissions. Once a rerun of part 1 is accepted, the gate scores the other rigs, closes the issue and runs `aoc-intake rerun DD 2`, so part 2 is rerun as well. A result for a part the ledger records as accepted that reaches the gate without the label is answered from the ledger in the same way, so no issue waits for a verdict that never comes. Tests cover a rerun accepted from the ledger with no request to AoC; a wrong rerun answered `too-high`, `too-low` or `wrong` without counting toward the line stop; part 2's rerun opened after part 1's is accepted; and an unlabelled result for an accepted part answered from the ledger. 

B-42 builds the gate's and the controller's side of a rerun, which `aoc-intake rerun DD P` (B-40) opens. On the gate's side, for an issue labelled `rerun`, the gate rebuilds and runs the named commit as usual and never contacts AoC. It compares the printed answer with the answer its ledger records as accepted for that day and part, and posts `accepted`, `too-high`, `too-low` or `wrong`, as it does for a dry run. A rerun never counts toward the line stop. Once a rerun of part 1 is accepted, the gate scores the other rigs, closes the issue and runs `aoc-intake rerun DD 2`. A result on a part the ledger records as accepted that arrives without the label is answered from the ledger in the same way, never silently dropped, so no issue waits for a verdict that never comes. On the controller's side, `rerun` joins the record's modes in `factory-core`, and a part whose issue carries the `rerun` label writes its rows with mode `rerun`. A rerun's part 2 workspace starts from the rig's newest part 1 branch for that day, which is the part 1 rerun's branch.

Tests for B-42 cover, on the gate's side: a rerun accepted from the ledger, with no request to AoC; a wrong rerun answered `too-high`, `too-low` or `wrong` and not counted toward the line stop; part 2's rerun opened through `aoc-intake rerun DD 2` after part 1's is accepted; and an unlabelled result for an accepted part answered from the ledger. On the controller's side, they cover `rerun` accepted as a record mode; a rerun part's rows marked `rerun`; and a rerun's part 2 workspace starting from the newest part 1 branch, not the first run's.

Tests cover a part with three pending results whose oldest is rebuilt and submitted, a build issue whose newest result is taken, a rebuilt binary that prints a different answer, a crate that is a single package, a workspace of a `common` library and one binary, a workspace with two binaries answered `build-failed`, a part already accepted, the fifth wrong submission, an unknown response, a build result whose acceptance tests pass on the base commit, the mutation report recorded for a build, a build that changes an earlier issue's acceptance test answered `out-of-scope`, a part 1 accepted after the next unlock that runs `aoc-intake part2` with its own day, a puzzle crate that uses `rustc-hash` built and scored in the puzzle toolchain image, and a build issue built in the factory's toolchain image.

B-50 finishes an accepted part whose steps after the verdict did not all run (data issue #70, 2026-12-05). On day 4 part 2 the gate posted the accepted verdict, then the merge of the submitted branch failed on a conflict and the pass printed `failed`. The gate runs the steps after acceptance only for the result it submitted, so the issue was never closed and the part's explainer never ran. Each puzzle pass first finishes any accepted part whose steps after acceptance the ledger does not all mark done, before it handles a pending result, with no request to AoC. A failed merge no longer holds back the steps after it: the gate logs the branch and the PR, closes the issue and, on part 1, opens part 2, and it retries the merge on later passes until the merge succeeds or the PR is closed. A pass whose only failure was a merge prints `merge-failed`.

Tests for B-50 cover an accepted part whose ledger marks `verdict` done and not `merged`, `closed` or `part2`, finished on the next pass with a fake `gh` and a fake AoC client that records no request; a merge that fails on part 1, after which the issue is closed, part 2 is opened, the ledger leaves `merged` undone and the pass prints `merge-failed`; a later pass whose merge succeeds and marks `merged` done; and a part with every step done, which the pass leaves alone.

### Publish

`aoc-publish`, on hasami. It writes each night's records, answers and scoreboard to the private data repo. Once the day is over, at the next unlock, it opens one PR in the public repo from hasami's GitHub account, with each passing solution's `src/` and a scoreboard without answers. Its filter copies only `src/` and the scoreboard, and fails the PR if any accepted answer appears in what it would publish. Rig C's solutions wait on AI-014. Tests cover a crate whose `tests/` must not be copied and a scoreboard that leaks an answer.

B-60 makes publishing work with the records the factory keeps (Scott, 2026-12-06). Through day 6 `af-publish` published nothing. `aoc-publish` was never installed on hasami, no `af-*` job was armed in OpenClaw, and it read `~/af/records/day-DD.jsonl`, which nothing writes, from a public checkout `AF_PUBLIC_DIR` that was never set. It could also publish only the day that had just ended, so a day it missed was never published.

`aoc-publish` now reads a day from what the factory keeps. A line's answer on a part is right when its newest run record for that day and part on the data repo's `main`, `2026/records/day-DD-part-P-iN-<rig>-rR.jsonl` with the highest issue and then the highest run, holds the answer hasami's ledger records as accepted for that day and part. A rerun counts like a live run, since the gate answers it from the same ledger, and dry runs keep their records under `dryrun/`. `gate.jsonl` decides nothing here: it holds an accepted row only for the line the gate submitted, because the gate closes the issue on acceptance and checks no later result. A line's day is passing when it is right on both parts. The public PR copies, for each passing line that `config/publish.toml` names, every `src/` directory under its crate on the data repo's `main`, `2026/rigs/<rig>/day-DD/`, at its path below the crate, such as `common/src/` and `day04/src/`, and nothing under `vendor/` or `target/`; the crates are Cargo workspaces, and day 1's still hold vendored copies of third-party crates. Scott chose rigs A to F on 2026-12-06, and line G waits on its own decision. The scoreboard lists, for each line, its newest run on each part with its mode, wall time, tokens, cost and whether it was right, and it holds no answer. The private side writes the scoreboard with answers to the data repo, as before.

`aoc-publish backfill DD` publishes a past day that is over and not yet published, with the same output as the nightly run. It takes only a day from 1 to 25 and refuses one that is not over. The nightly run, with no arguments, publishes the day that has just ended, as before. Both answer `already-exists` when the day's PR is open or merged. The public checkout is `~/af/public`, a clone of the public repo kept apart from the checkout the gate runs from, and `AF_PUBLIC_DIR` names it in hasami's env file. The gate's deploy installs `aoc-publish` with `aoc-gate` and `aoc-intake`. The filter is unchanged: it copies only `src/` and the scoreboard, and fails the PR if any accepted answer appears in what it would publish. The `af-publish` job is armed in OpenClaw once Scott gives the go.

Tests for B-60 use a fixture data repo, a fixture ledger and a fake `gh`. They cover:

- a line right on both parts, published, and a line right on part 1 only, not;
- a line whose newest run on a part is a rerun with the accepted answer, counted right, and a line whose older run was right and whose newest run is wrong, not;
- a crate laid out as a workspace, with every `src/` copied at its path and nothing under `vendor/`, `target/` or `tests/`, and no `Cargo.toml` or `PLAN.md`;
- a line not named in `config/publish.toml` left out of the code but shown on the scoreboard;
- the scoreboard showing each line's newest run per part, with its mode and whether it was right, and no answer;
- `backfill DD` publishing a past day, refusing a day not over and a day outside 1 to 25, and answering `already-exists` for a day whose PR exists;
- the nightly run publishing only the day just ended;
- an accepted answer planted in a solution's `src/`, failing as `leak` with nothing published;
- a missing ledger or data checkout, failing with nothing published.

### Dry run

A dry run sends a past puzzle with a known answer through the whole loop without contacting AoC: intake, the validator's suite, every rig, the controller's result, the gate's rebuild, and a verdict. Its material sits in the data repo under `dryrun/YYYY/day-NN/`: `part1.md` and `puzzle.md` (the text of part 1, and of both parts), `input.txt`, and `answers.json` with the known answers, which no rig reads.

- `aoc-intake dryrun YYYY DD` opens the part 1 issue from that material, with `dry-run: yes`, the input path under `dryrun/` and `part1.md` as the puzzle text. It sends no request to AoC.
- The controller treats a dry-run issue like any other puzzle issue, except that the rigs' crates go under `dryrun/YYYY/rigs/<rig>/day-NN`. The rigs see only the puzzle text and the input.
- The gate rebuilds and runs the named commit as for any puzzle. For a dry-run issue it compares the answer with `answers.json` in place of submitting, and answers `accepted`, or `too-high`, `too-low` or `wrong` when the answer is numeric and differs. After part 1 is accepted, it opens the part 2 dry-run issue from `puzzle.md` in place of fetching the page.
- A dry-run issue never counts toward the line stop's wrong submissions, the scoreboard or the stars.

Tests cover a dry-run issue that sends no request to AoC (the fake client records none), each verdict from the known answer, the part 2 issue opened from the committed text, and a dry-run field on an issue whose input path is under `2026/`, which is rejected.

### Record

Each run writes a directory holding the prompt, the transcript, the diff, the gate output and the proxy's usage rows, plus one JSONL row with:

- rig, harness and version, model ID, provider, effort, controller and version, language;
- the issue's kind and id, and the run's role (solver or validator);
- start and end times, wall time, model time, and queue wait for local rigs;
- tokens by type (input, cached, output, reasoning) and cost at list price;
- tool calls, test runs, failed builds, failed attempts, whether the run wrote `PLAN.md` before any code (plan-first), whether the crate's `PLAN.md` has a `Self-test` section and passed its coverage check, the `principle` and `category` from its `PLAN.md` and from the explainer's `DECISION.md`, whether the decision record passed its pointer and coverage checks, whether the run saw a test fail before one passed (red-first), the answer, whether the result went to the gate by the suite or by consensus, the gate's verdict, build time, solution runtime and lines of code;
- live, backfill, rerun or dry run.

The controller fills each row from the run's own event stream, in the format of the run's harness. Claude Code's `stream-json` gives `assistant` events with `usage`, `tool_use` blocks and a final `result`. pi's `json` mode gives `turn_start` and `turn_end` for each turn, `tool_execution_start` and `tool_execution_end` for each tool call, and a `message_end` for each message, whose assistant messages carry `usage` with `input`, `output`, `cacheRead`, `cacheWrite` and `totalTokens`. The controller sums the usage into tokens by type and prices it with the per-token prices in `config/litellm.yaml` for the run's model, and ignores each harness's own cost figure, since pi prices Opus 5.5 at Opus 5's rates. A local model's cost is zero. A run's cost therefore never depends on which other runs shared its proxy key. Each row records the run's start and end and its wall time. A dry-run part's rows say `dry run`, and a part whose issue has the `backfill` label says `backfill`, so the comparison report keeps them apart.

Tests cover a recorded pi stream and a recorded Claude Code stream, each counted for turns, tool calls and tokens by type; a run priced from the config's prices for its model, and a local model's run at zero; pi's own cost figure ignored; a dry-run part's rows marked; a backfill part's rows marked; and wall time from the run's start and end.

The controller renders each run's stream as `TRANSCRIPT.md` in the rig's crate (Scott, 2026-12-05): the rig's text and any thinking its harness recorded, in order, each tool call on one line with its tool and a short argument, and each tool result cut to its first 20 lines, every entry numbered `T1`, `T2` and on so a decision record can point at it. pi records the model's thinking in its `json` stream. Claude Code leaves each thinking block's text empty, and its settings are left as they are (Scott, 2026-12-05), so a Claude Code rig's transcript holds its messages and tool calls, and its thinking blocks appear as withheld. `TRANSCRIPT.md` is pushed with the crate and stays in the private data repo, since it quotes the puzzle and the input. Tests cover recorded Claude Code and pi streams rendered with their text, thinking and tool calls in order and numbered; an empty thinking block rendered as withheld; a long tool result cut to 20 lines; and `TRANSCRIPT.md` pushed with the crate.

The puzzle pass writes each seat's row as a full run record, as the build pass does (B-37, Scott, 2026-12-05). The row holds every field of `RunRecord`, filled from the run's own event stream in its harness's format, Claude Code's, pi's or Codex's, and keeps the puzzle's own fields beside them: the path to the gate, the examples failed, red-first, plan-first, and the principle and category. Tokens come by type: input, cache reads, cache writes, output and reasoning. The cost is priced from `config/litellm.yaml` for the run's model, with cache writes at their own price, a local model at zero, and an Ollama model at its alias's prices. Start, end and wall time come from the run, model time from the harness's own figure where it reports one, solution runtime from the binary's run on the input, and lines of code from the crate's non-blank lines of Rust. The row goes to `records/puzzle.jsonl` and, with the crate, to the data repo, so the comparison report, the principles survey and the explainer read every rig's cost, tokens and time from the record. Tests cover a puzzle row from a recorded Claude Code stream, a pi stream and a Codex stream, each with every `RunRecord` field and tokens by type; a cost from the config's prices that counts cache writes, zero for `coder`, and the alias's prices for `kimi-k3`; wall time from the run's start and end; lines of code from a fixture crate; and the puzzle's own fields kept beside the record's.

B-46 corrects six of the record's measures, which the second rehearsal of day 1 found wrong (data issues #21 and #23, 2026-12-05). First, plan-first counts a file written by a shell command under every harness. Claude Code's `Bash` commands and pi's `bash` commands go through the same reading of redirections, `tee` and heredocs as Codex's commands, so a run that writes `PLAN.md` with `cat > PLAN.md <<'EOF'` before it writes any `.rs` file is plan-first. Second, red-first on part 2 ignores a passing baseline. A part 2 workspace starts from the rig's passing part 1 crate, so on part 2 a `cargo test` that passes before any has failed is a baseline and settles nothing: the run is red-first when a `cargo test` reports a failure or a compile error and a later one reports `test result: ok`. Part 1 keeps the rule as it stands. Third, the plan check's counts leave out a bullet that names nothing. A bullet whose text, after any `Reported:` or `Unreported:` prefix, begins with `None` or `none` counts as no item under every sub-heading of `Plan check`, so `- None.` under `Added tests` is no added test and `- Unreported: none found.` under `Departures` is no unreported departure. The row's counts and the chapter's plan-check table then match the bullets that name a test, a departure or a gap. Fourth, every row names its harness's version. Where the stream carries none, as pi's and Codex's do not, the controller runs `<harness> --version` in the rig's image once per pass, records the version it prints in each such row, and logs a failure to read it without failing the run. A row's model time is empty when its harness reports none, and zero only when the harness reports zero. Fifth, a Claude Code run's tokens and cost come from its stream's final `result` event. Each `assistant` event repeats the usage from the start of its message, when only the first few output tokens exist, so summing those events undercounted output: one Opus run recorded 219 output tokens and $0.06, where its `result` event and the proxy both say 4,489 tokens and $0.146. The controller takes input, cache reads, cache writes and output from the `result` event's `usage`, and thinking tokens from `output_tokens_details`, prices them from `config/litellm.yaml` as before, and falls back to the last usage seen for each distinct message id only when the stream has no `result` event. Sixth, the explainer's row is a full run record, priced the same way from its own stream with the explainer's model, so the cost of each chapter is in the record; the two explainer runs of the rehearsal cost $2.56 at the proxy and none of it was recorded.

Tests for B-46 cover a recorded Claude Code stream whose `Bash` call writes `PLAN.md` by heredoc before an `Edit` of a `.rs` file, marked plan-first; a recorded pi stream whose `bash` call does the same, marked plan-first; a stream whose first shell write is a `.rs` file, not marked; a part 2 stream whose first `cargo test` passes, then one fails, then one passes, marked red-first; a part 2 stream whose every `cargo test` passes, not marked; a part 1 stream whose first `cargo test` passes and a later one fails then passes, not marked; a decision record with `- None.` under `Added tests`, `- Unreported: none found.` under `Departures` and `- None.` under `Gaps`, counted as no added tests, no unreported departures and no gaps; one with two named bullets under each, counted as two; the chapter's plan-check table built from those counts; a pi row and a Codex row carrying the version a fake `--version` printed, read once for a pass with several such seats; a failed version read logged with the row's version left empty and the run unaffected; a pi row with no model time from its stream recorded empty, not zero; a recorded Claude Code stream whose `assistant` events repeat a message's starting usage, counted from its `result` event, with output and cost equal to the `result` event's; a Claude Code stream with no `result` event, counted from the last usage of each distinct message id; and an explainer run's row priced from its stream at the explainer model's prices.

B-48 makes three corrections to the record, which the first nightly run found (data issues #37 and #55, 2026-12-05). First, a pi row names pi's version. pi prints its version on standard error and nothing on standard output, so the pass's `pi --version` read returned an empty string with exit status 0: the row recorded no version and the controller logged no failure. The version read takes the first non-blank line of standard output, or of standard error when standard output has none. A read that finds a version in neither is logged as a failure, with the row's version left empty and the run unaffected. Second, a row's `model_seconds` is empty when its harness reports no model time. B-46 added a reading that returns none for pi and Codex, but the record's field is a number, so the written row still held `0.0`. The record's `model_seconds` becomes optional: the JSONL row holds `null` when the harness reports none and the number when it reports one, zero included, and a row written earlier with `0.0` still reads back. Four existing tests build a `RunRecord` by struct literal with `model_seconds: 400.0` (B-08, B-09, B-26 and B-42), and B-48's PR changes each to `Some(400.0)` by hand, since no solver may edit a test that exists. Third, a run directory fits in the data repo. pi's stream repeats the whole message so far in every `message_update` event, so it grows with the square of a message's length. Rig-e's stream on day 3 part 2 held 8,545 such events in 158.8 MB, over GitHub's limit of 100 MB for a file, so the push of its branch failed and its result never reached the issue. The pushed copy of a pi stream leaves out the `message_update` events, whose final text the `message_end` event repeats, and keeps every other event in order. A file in a pushed run directory that is still over 50 MB is pushed gzipped as `<name>.gz`. The controller takes its measures from the full stream before either step, so the row is the same.

Tests for B-48 read the row the controller writes. They cover a fake `pi --version` that prints `0.73.1` on standard error and nothing on standard output, giving a pi row whose `harness_version` is `0.73.1`; a fake `codex --version` that prints `codex-cli 0.174.0` on standard output, recorded as printed; a fake that prints nothing on either stream, logged as a failure, with the row's version empty and the row still written; the rows of a pi run and of a Codex run, each holding `"model_seconds": null`; the row of a Claude Code run whose `result` event reports `duration_api_ms` of 41810, holding `41.81`; one whose `result` event reports 0, holding `0.0`; an earlier row holding `"model_seconds": 0.0` that reads back; a recorded pi stream pushed without its `message_update` events and with every other event in the same order; a 60 MB file in a run directory pushed as `.gz`, which decompresses to the original; and a pi run's row whose measures are the same whether or not its pushed stream was thinned.

B-58 gives the local lines an equivalent cost (Scott, 2026-12-06). Rigs C, D and G run on local models, so their rows cost $0 and the comparison has no figure to set beside the API lines' cost per part. `config/equivalent-prices.toml` holds, for each local model, the lowest price at which a hosted version of the same model is sold, per million input, output and cache-read tokens, with the hosted model, the provider and the date read: Scott chose the lowest price because the local copies are quantized and partly offloaded. A provider that lists no cache-read price is charged its input price for cached tokens. Each row whose model has an entry gains `equivalent_cost_usd`, its tokens by type at those prices; any other row holds `null`, and `cost_usd` keeps the proxy's figure. The table is edited by hand when a price changes, and a row keeps the figure it was written with.

Tests for B-58 cover a row of a `coder` run and of a `qwen3.6-35b-a3b-mtp` run, each holding `equivalent_cost_usd` from its tokens by type at the table's prices; a provider without a cache-read price charging cached tokens at its input price; a row of an API model holding `null`; `cost_usd` left as the proxy's figure; and a missing or unreadable table leaving every `equivalent_cost_usd` null with the failure logged and the row still written.

Run directories and JSONL records go to the private data repo, because transcripts quote the puzzle text and records hold answers. If transcripts make that repo too large, they stay on hasami with a nightly copy to vault, and the data repo keeps pointers. The public repo gets published solutions and scoreboards only. The scoreboard is rendered twice: with answers for the private repo, and without them for the public one.

### Control Tower

The factory's single pane of glass: one Grafana dashboard on mini, `AoC Factory`, fed by metrics and status files that dev and hasami write ([design notes](control-tower.md), blogs note 07). It shows only; it runs nothing. Its layout follows the mock-up in [`control-tower-mockup.json`](control-tower-mockup.json), which Scott approved on 2026-12-04 and whose every value is simulated.

The controller on dev and the gate on hasami each keep two files in `~/af/status/`. Each program rewrites both on every pass, an idle pass included, and after every change of state, by writing a temporary file and renaming it. While a run is in progress the controller also rewrites them as the run's events arrive, at most once every five seconds.

- `metrics`, in Prometheus's text format. The metrics are:
  - `af_line_stopped{host}`, and `af_last_change_seconds{host}` (the Unix time of the last state change);
  - `af_item_state{kind, item, state}`, where `kind` is `build` or `part`, an item is `B-07` or `day-05-part-1`, and a state is one of `waiting`, `fetched`, `suite`, `solving`, `checking`, `gate`, `submitted`, `accepted` or `rejected`;
  - `af_item_code{kind, item}`, the same state as its position in that list, counting from 0, so a panel can draw an item's states over time;
  - `af_stage_seconds{item, stage}`, for `intake`, `suite`, `solve`, `check`, `gate` and `submit`;
  - `af_activity{component}`, what a component is doing now, as a code from the activity table below. The controller writes it for `controller`, `validator` and each rig by name, and the gate writes it for `gate`;
  - `af_run_active{item, rig, harness, model}`, with `af_run_turns`, `af_run_tool_calls` and `af_run_tokens{type}` for the run that last ended;
  - `af_live_turns{rig}`, `af_live_tool_calls{rig}`, `af_live_tokens{rig}` and `af_live_seconds{rig}` for each run in progress, counted from its event stream as the events arrive;
  - `af_backend_up{backend}` and `af_backend_waiting{backend}`, described below;
  - `af_rig_parts{rig, result}` (`accepted`, `rejected` or `unsolved`), `af_rig_cost_usd{rig, item}` and `af_rig_wrong_submissions{rig}`;
  - `af_key_spend_usd{key}`, `af_key_budget_usd{key}`, `af_month_spend_usd` and `af_month_cap_usd`;
  - `af_stars` and, from hasami, `af_job_last_run{job, outcome}`.
- `status.json`, for what is not a number:
  - the queue, each item with its state, dependencies, attempt and last verdict word;
  - the last 50 events, each built from a fixed template such as `B-07 attempt 1: green` or `day 5 part 1: rig-a passed the suite`;
  - `floor`, one flat object for the floor panel: each station's state code and label, and the tokens per minute on each rig's and each backend's line;
  - `items`, from the controller: the last 30 finished items, each with its seconds in each stage, `waiting` for the rest of its lead time, and its number of wrong answers, rebuilt from the run record on every pass;
  - `nights`, from the gate: parts accepted and wrong answers for each night, counted from the verdicts in the issue thread.

The activity table lives in `factory-core`. A code is never reused or renumbered, and a component counts as busy in codes 1 to 9.

| Code | Activity | Component |
| --- | --- | --- |
| 0 | `idle` | all |
| 1 | `working`: choosing the next item, starting runs, posting comments | controller |
| 2 | `writing suite` | validator |
| 3 | `revising suite`, after a wrong answer | validator |
| 4 | `model`: waiting for or reading a model's reply | rigs |
| 5 | `tools`: running a tool call | rigs |
| 6 | `checking`: running the suite or the tests | controller, gate |
| 7 | `rebuilding` | gate |
| 8 | `mutating`: the mutation report | controller |
| 9 | `submitting` | gate |
| 10 | `cooling down`: honouring a wait AoC asked for | gate |
| 11 | `failed` | all |
| 12 | `stopped`: `STOP` exists | all |

A rig's activity is `model` from the start of its run, `tools` from each tool call's start until its result, and `model` again after that, read from the run's event stream in the format of each harness in `rigs.toml`.

On every pass the controller probes the two local model servers, each with a three-second timeout. It sends `GET /v1/models` to `studio-omlx` at `OMLX_BASE_URL`, with the key in a header read from stdin, never on a command line. From `devai-vllm` it reads vLLM's own metrics page, `/metrics` at the address in `VLLM_BASE_URL`, which needs no key, and takes `vllm:num_requests_running`, `vllm:num_requests_waiting` and `vllm:kv_cache_usage_perc` for the `workhorse` model into the floor label. `af_backend_up` is 1 when the server answers 200. Nothing probes the Anthropic API, since every call to it is billed. `af_backend_waiting{backend}` counts the runs in progress whose activity is `model` on that backend. A rig's backend comes from its model in `rigs.toml`: `claude-*` models are `anthropic`, `coder` is `studio-omlx` and `workhorse` is `devai-vllm`, and the validator counts as `anthropic`. The controller also reads each rig key's spend and budget from the proxy's `/key/info` on every pass, with the key in a header from stdin, and writes `af_key_spend_usd` and `af_key_budget_usd`.

The puzzle pass reports as the build pass does. While a part runs, the controller writes `af_activity` for the validator and each rig from its run's event stream, `af_live_*` and `af_run_active` for each run, `af_item_state` and `af_item_code` for the part as it moves through `suite`, `solving`, `checking` and `gate`, `af_stage_seconds` for each stage, and an event for each seat's outcome, such as `day 1 part 1: rig-a passed the suite`. The gate writes each verdict as an event and as the part's item state. A dry-run part's item is `dryrun-YYYY-day-NN-part-N`, so it never collides with this year's part, and it stays out of `nights` and the stars. On every pass, idle included, each program writes the state and label of every station it owns in `floor`: the controller the thread, controller, validator, each rig, check, result, proxy and backends, and the gate the AoC unlock, intake, gate, submit and AoC verdict stations.

Each station on the floor has a state code (0 idle, 1 working, 2 waiting, 3 failed, 4 stopped) and a label built from a fixed template:

| Station | Written by | Label |
| --- | --- | --- |
| `aoc_in` | gate | `AoC 2026 · day {day} unlocked {time}` |
| `intake` | gate | `Intake · hasami · last run {time}, {outcome}` |
| `thread` | controller | `Issue thread · {count} open` |
| `controller` | controller | `Controller · dev · {item}`, with `, rerun {n}` after a wrong answer, or `Controller · dev · idle` |
| `validator` | controller | `Validator · {activity}`, with ` · {count} tests` once a suite exists |
| each rig | controller | `{Rig} · {harness} · {model} · {activity}`, with ` · {turns} turns · {tokens}k tok · {minutes} min` during a run |
| `check` | controller | `Suite check · last: {rig} passed {n} of {m}`, or `failed` |
| `result` | controller | `Result comment · {count} pending` |
| `proxy` | controller | `LiteLLM proxy · {count} runs · ${spend} of ${cap}` |
| each backend | controller | `{backend} · {up or down} · {count} waiting`, without `up or down` for `anthropic`, and for `devai-vllm` with ` · {running} running · {queued} queued · cache {percent}%` |
| `gate` | gate | `Gate · hasami · {activity}`, with ` · {item}` |
| `submit` | gate | `Submit · last: {verdict word}, {time}` |
| `aoc_out` | gate | `AoC verdicts · {stars} stars` |

Every label value and status field comes from `factory-core`'s types and patterns: build ids, day and part, rig names, harness and model ids, verdict, state and activity words, counts, times and money. A floor label whose value fails its pattern shows the station's name alone. No file holds an answer, a bound, puzzle text, a title, a comment body, a prompt, model output or a log line.

A static server on each host publishes `~/af/status/` read-only on port 9466, from a static file server image pinned by digest that runs as a non-root user, mounts nothing else and holds no credentials; its compose file never sets `privileged: true` and adds no capabilities (`config/status-compose.yaml`). mini's Prometheus scrapes `/metrics` on both hosts by IP address every 15 seconds, since its containers cannot resolve `.local` names, and keeps 30 days. It also scrapes vLLM's `/metrics` on dev-ai as job `vllm`, and `grafana/prometheus-scrape.yaml` records both jobs. The three vLLM metrics above are the only ones the dashboard reads that no factory program writes. Grafana reads `status.json` through the Infinity plugin. The dashboard is provisioned JSON in this repo (`grafana/aoc-factory.json`), with the mock-up's panels, positions and colours. From the top:

- a strip of key numbers: the line, stars, items in progress, median lead time and flow efficiency over the last ten finished items, wrong answers, and spend against the cap. Flow efficiency is the share of lead time outside `waiting`;
- the floor, a Canvas panel joining both hosts' `floor` objects: a box per station coloured by its state, and a line per path, with each model line as wide as its tokens per minute and the rejection line from the gate back to the controller in red;
- swimlanes, a state timeline of `af_activity` per component across the time range, beside a bar per component and backend showing the share of the last hour it was busy, from `af_activity` and `af_backend_waiting`, and for `devai-vllm` from `vllm:num_requests_running`;
- item journeys, a state timeline of `af_item_code` per item;
- where the time went, the minutes each finished item in `items` spent in each stage, beside parts accepted and wrong answers per night from `nights`.

Collapsed rows below hold the advent calendar, a grid of days by part coloured by state; the rig scoreboard; spend; the bootstrap's build issues; and capacity, meaning dev.local's memory and CPU and `af_backend_up`. A panel shows "stale" when its host's last change is older than two minutes while a run is active. No panel reads a log stream.

The changes on mini are Scott's to approve before they are made: the Infinity plugin, the `af-status` and `vllm` scrape jobs, the provisioned data source and dashboard, and a folder that the anonymous Viewer role cannot open, since mini's Grafana is viewable without signing in.

Tests cover:

- a metrics file and a status file that hold only allowlisted labels and fields, never an `answer` or any line of a `puzzle.md` from the fixtures;
- a label value that fails its pattern, which is dropped rather than written;
- the metrics file parsing as Prometheus text format;
- an atomic rewrite, so a reader never sees half a file;
- an event built only from its template;
- an idle pass that writes `af_activity` as `idle` for every component the program owns, and a `floor` object;
- a run's live counters and activity rewritten from a recorded event stream as its events arrive, no more often than every five seconds, switching between `model` and `tools` at each tool call and its result, for each harness in `rigs.toml`;
- the activity table's codes, which are unique and match the dashboard's value mappings;
- a floor label built only from its template, and a station whose value fails its pattern showing its name alone;
- a backend probe that answers, one that times out and one that refuses, and a key never appearing in a process's arguments;
- a vLLM metrics page parsed for its three gauges, and one without them, which leaves them out of the label;
- `items` and `nights` built from the run record and the issue thread, holding no answer or bound;
- a puzzle pass that writes each seat's activity and live counters and the part's item states, from recorded Claude Code and pi streams, and a dry-run part under its own item name;
- an idle pass that writes the state and label of every station each program owns, and a verdict event from the gate;
- the dashboard JSON querying only metrics and status fields the writers define and the three vLLM metrics, with the mock-up's panels, positions and colours, and `grafana/prometheus-scrape.yaml` holding a job for every metric it reads.

## AoC protocol, to confirm on the first live night

The client follows what earlier years' tooling used. Nothing here has been checked against the 2026 site, so the client fails closed on anything unexpected.

- The puzzle page is `GET https://adventofcode.com/2026/day/{d}`, and the input is `GET .../day/{d}/input`. Both send the `session` cookie and the User-Agent.
- An answer is `POST .../day/{d}/answer`, with form fields `level` (1 or 2) and `answer`.
- The response page says the answer is right, says it is wrong (sometimes with "too high" or "too low"), asks the client to wait because it answered too recently, or says the client is not on that level, for example because the part is already solved. The gate records the full response, honors any wait it states, and treats any other text as a line stop.
- Part 2's text appears on the same day page once part 1 is accepted, and both parts use the same input.
- Requests before the unlock fail. Intake runs after 05:00 UTC and never polls AoC.

B-53 raises alarms on spend and on run time (Scott, 2026-12-06). The plan promised an alert for a spent budget or a budget projection past a cap, and the controller sent none: a key that ran out showed only in the controller's log and on the dashboard. On 4 December construction spent most of rig A's key with no warning. The alarms follow IEC 62682 and EEMUA 191, as blogs note 19 applies them. Each alarm has a condition, a threshold, a priority and the response it asks of Scott. It posts once when it raises and once when it clears, and a condition without a response goes to the log only. A helper on hasami, `alarms`, runs every five minutes under a systemd timer (`systemd/af-alarms.service` and `systemd/af-alarms.timer`). It queries mini's Prometheus over its HTTP API with `curl`, at `PROMETHEUS_URL` from hasami's env file, and evaluates the rules in `config/alarms.toml`. It keeps each alarm's state in `~/af/state/alarms.json`, posts each raise and clear to `#factory-talk` with `openclaw message send` as the watchdogs do, and writes `af_alarm_active{alarm, subject, priority}` to hasami's metrics for the dashboard. Two priorities allow for Scott being asleep: `high` asks for action at his next sitting and posts again every 12 hours while it holds, and `low` asks for review and posts once. The rules, with their thresholds in `config/alarms.toml`:

- budget: a key's spend reaches 50% of its budget (`low`) or 80% (`high`), or the key is spent (`high`). The response is to top up the key or accept that its seats sit out while the other lines carry on;
- projection: a key whose spend over the last 24 hours, carried forward to 25 December, passes its budget (`low`);
- spend outside its purpose: a key whose spend rises by more than $0.50 within 15 minutes while none of its seats runs (`high`). The response is to find what is using the key;
- a slow run: a seat running longer than twice the 90th percentile of its rig's wall time over this event's solver rows, once the rig has five rows (`low`). The controller exports `af_rig_wall_seconds{rig, quantile}` for 0.5 and 0.9 from `records/puzzle.jsonl`;
- a waiting backend: `af_backend_waiting` above zero for 15 minutes (`low`);
- a stopped line: `STOP` on dev or on hasami for 10 minutes (`high`). The controller writes `af_line_stopped` as 1 while `STOP` exists on dev, before it returns, and the helper reads hasami's `STOP` itself. The response is to read the reason and clear the file or leave it;
- no answer: a part with no result at the gate two hours after its issue opened (`high`).

A seat of a key is the rig that holds it, the validator or the explainer, and the controller exports `af_run_active` for the explainer while its container runs. A query that fails raises nothing and is logged, and three failed runs in a row raise `alarms blind` (`high`).

Tests for B-53 run the helper against a fake `curl` that answers Prometheus queries from files and a fake `openclaw` that logs each message. They cover each rule raising at its threshold and not below it, with its priority and its response in the message; an alarm that holds over later runs posting nothing more until it clears and then posting its clear, and a `high` one posting again after 12 hours; a key at 80% raising the `high` budget alarm without posting the 50% one again; spend outside its purpose raising only while no seat of that key runs; a slow-run alarm only for a rig with five rows, from the exported quantiles; a failed query raising nothing, and three failed runs in a row raising `alarms blind`; the state file surviving a restart, so that nothing posts twice; thresholds read from `config/alarms.toml`; and the controller exporting `af_rig_wall_seconds` for 0.5 and 0.9 from a fixture `puzzle.jsonl`, `af_line_stopped` while `STOP` exists, and `af_run_active` for a running explainer.

B-57 keeps the floor's model lines current and shows when the floor was written (Scott, 2026-12-06). A backend's tokens per minute was set only while one of its runs was live, and kept its last value after the run ended. Twelve hours after day 6's last run, dev's floor still held 113,086 tokens a minute on `anthropic` and 304,796 on `devai-ollama`, so those lines stayed drawn at their peak width, and a browser tab showed line A's path busy while nothing ran. On every write the controller sets each backend in `BACKENDS` to the sum over its live runs, which is 0 when it has none. On each live write and each idle pass the controller's label ends with the time of the write in Pacific time, as in `Controller · dev · idle · as of 12:58`; a part's state change writes the label without it until the next live write. The conversion uses the US daylight-saving rule in a small function, since `jiff` is not in the vendored set, and `factory-core`'s label pattern accepts that ending, so a panel that has stopped refreshing shows how old it is.

Tests for B-57 cover a backend whose last run ended, written as 0 on the next pass; two live runs on one backend summed, then one of them ending; a rig's line at 0 after its run ends; the controller's label ending with `as of HH:MM` in Pacific time on an idle pass and on a working one; and the label pattern accepting that ending and rejecting a malformed time.

## Stopping the line and alerts

A `STOP` file stops the line, following jidoka and the andon cord. While `STOP` exists on dev, the controller starts no new runs. While it exists on hasami, every helper exits without doing anything. Several things create it: the gate on five wrong submissions on one part or an unknown response, the controller after three failed reruns of a build issue, and the author by hand. A spent budget or a budget projection past a cap raises an alarm and never stops the line, since the other rigs keep solving ([Controller](#controller), B-41). The alarms, their thresholds, priorities and responses are in [Control Tower](#control-tower) (B-53). Deleting the file restarts the line, and the next poll picks up where the night stopped.

Alerts and the morning note go to `#factory-talk` in the ScooterSoft Slack (AI-010), posted by hasami's OpenClaw Slack bot, which must be a member of the channel. The channel ID is `FACTORY_SLACK_CHANNEL` in hasami's env file. The morning note covers:

- the scoreboard;
- spend to date against each cap, and the month's projection;
- failed or skipped jobs;
- any `STOP` and what created it.

## Repo layout

The public repo:

```
crates/
  factory-core/   issue and comment formats, rig config, run record
  acceptance/     acceptance suites, their runner and the feedback bounds
  poller/         polling schedules and conditional requests
  aoc-client/     hasami: fetch, submit, classify responses
  controller/     dev: the Runner trait, the Docker runner, later the AX runner
  aoc-intake/     hasami
  aoc-gate/       hasami
  aoc-publish/    hasami
  control-tower/  the metrics and status.json writers for the AoC Factory dashboard
seed/             stage 0: factory.sh and gate.sh, deleted by B-11
images/           Dockerfiles: the build image, the puzzle rig images, the gate image
config/           rigs.toml, litellm.yaml, the proxy's and the status servers' compose files
grafana/          the AoC Factory dashboard and its provisioning files for mini
contract/         the puzzle task contract given to every rig
openclaw/         job declarations for openclaw-cron-apply
systemd/          units for the pollers and the watchdog
2026/             this year's published solutions and scoreboards, by day (AI-008)
docs/             this plan and the ADRs
```

The private data repo:

```
2026/                 everything from this year's event (AI-008)
  day-NN/             puzzle.md, input.txt, answers.json
  suites/day-NN/      the validator's acceptance suite and the bounds, per part
  rigs/<rig>/day-NN/  each rig's full crate, tests included
  records/            JSONL run records, answers included
  runs/               run directories, or pointers to them on hasami and vault
fixtures/real/        AoC pages recorded for the client's tests
```

## Rigs

The factory is built as a production floor (Scott, 2026-12-05). Each rig is a production line, and the lines compete to build the same product from the same recipe. Each line runs on different machines, a harness and a model, so each needs its own setup: its adapters and settings in [Prompt layers](#prompt-layers). Every line has one cell today, doing the plan and the build, and a line can grow into several cells. The [Glossary](#glossary) maps the terms.

| Manufacturing | The factory |
| --- | --- |
| Product recipe | `prompts/recipe/`, the same bytes for every line |
| Production line | a rig, A to F |
| Cell | a seat on a line |
| Machine | a harness and a model |
| Setup sheet | a line's harness and model adapters and settings |
| Routing | the recipe's operations in order: plan, then build |
| Work in progress | `PLAN.md`, handed from the plan to the build |
| Incoming inspection | the [Validator](#validator)'s suite of the puzzle's examples |
| Final inspection | the [Gate](#gate): the rebuild, then AoC's verdict |
| Process audit | the [Explainer](#explainer)'s plan check |
| Yield, cycle time, cost per unit | first-attempt acceptance, wall time and cost per part, in the [Record](#record) |

Four solver rigs form a two-by-two of harness and model, each premium or open (Scott, 2026-12-05): Claude Code or pi, on Opus 5.5 or on Studio's Qwen. The validator seat, Claude Code on Sonnet 5.5 (AI-017), runs beside them. Rigs A to C ran from night one, and rig D joined on 2026-12-05. Rigs E and F (Scott, 2026-12-05) bring open-weight frontier models from Ollama's cloud, which Scott's subscription serves through dev-ai's Ollama: E runs pi on Moonshot's Kimi K3, so it compares with B and C on the model alone, and F runs Codex, OpenAI's open-source agent CLI, on Z.ai's GLM-5.4, a third vendor's harness.

| Rig | Harness | Model | Compares |
| --- | --- | --- | --- |
| A | Claude Code | Opus 5.5, API | Harness, against B |
| B | pi | Opus 5.5, API | Shared rig |
| C | pi | Qwen3.8-Flash-Next on Studio's oMLX (`coder`) | Model, against B |
| D | Claude Code | Qwen3.8-Flash-Next on Studio's oMLX (`coder`) | Harness, against C; model, against A |
| E | pi | Kimi K3 on Ollama's cloud (`kimi-k3`) | Model, against B and C |
| F | Codex | GLM-5.4 on Ollama's cloud (`glm-5.4`) | A third harness; joins with [B-36](#codex-harness) |
| G | omp | Qwen3.6-35B-A3B on BladeRunner14's llama.cpp (`qwen3.6-35b-a3b-mtp`) | A laptop GPU, against Studio's oMLX (C and D); a fourth harness; runs on the laptop ([Line G](#line-g-on-bladerunner14)) |

Rig D's proxy key, `rig-d`, has a $1 budget and may call only `coder`. Claude Code also calls a small, fast model for background work, and on that key those calls are refused before they reach a paid API. Rig D shares Studio's oMLX with rig C, so each may wait for the other, and the record's queue wait shows how long. Rigs E and F reach Ollama's cloud through the proxy aliases `kimi-k3` and `glm-5.4`, whose prices are Ollama's list prices, so the record prices their runs. Their keys, `rig-e` and `rig-f`, may call only their own model, with budgets of $15 and $20; Scott raised `rig-f` from $10 on 2026-12-06, when it would have run out around day 13. The subscription's monthly credits pay for the tokens, and Ollama's plan allows a set number of concurrent requests, three on Pro.

pi is the open harness because it runs both Anthropic's models and the local ones, and OpenRig supports it through its RPC runner, so it carries into the framework weeks. AX runs any image, so it places no limit on harnesses.

Rigs join in this order:

1. End of week 1: a Haiku 5.5 rig in pi, for model size and cost; and pi on dev-ai's `workhorse`, a second local model on different hardware and a different server.
2. Week 2: the same rigs as solo seats under OpenRig, against the coded controller. Then OpenRig's `starter` team (builder and reviewer) against a solo seat on the same harness and model, which measures the orchestration tax. n8n takes over intake for comparison with the OpenClaw jobs.
3. Week 4 or after the event, if AI-015 approves on 2026-12-18 and a half-day spike passes: CodeAF's `senior-dev` on `workhorse`, against pi on `workhorse`. CodeAF is a harness built for open models, with a planner and a checker in every run, so it tests whether pi holds the local models back and adds a third design to the team-versus-solo comparison. Its web tools cannot be switched off, so the rig network alone blocks them, and environment variables turn off its telemetry and update check. The research is blogs note 06 (`research/06-codeaf.md`).
4. Week 2 or 3, if AI-012 approves: pi on one or two of Ollama's cloud models, open-weight models too large to run locally, through dev-ai's Ollama.
5. Week 3 and after the event: Gas City, opencode and omp; Hermes as an OpenRig preset if it earns a place; Go and then C++ on one rig.

Every rig that joins late also runs the earlier days, so each rig ends with the full set. With the web blocked and training cutoffs before December, a backfill is as clean as a live run.

Three additions bring in the coordination work single puzzles lack: the shared `common` crate that rigs reuse and extend across the days, part 2 handled as a change request against the rig's part 1 code, and the team-versus-solo comparison in week 2.

A line can grow into several cells, each with its own machine and setup (Scott, 2026-12-05). In `config/rigs.toml` such a line lists its cells in routing order:

```toml
rig-g = { cells = [
  { op = "plan",  harness = "claude-code", model = "claude-opus-5-5", provider = "anthropic" },
  { op = "build", harness = "pi",          model = "coder",           provider = "litellm" },
] }
```

The plan cell receives the recipe's plan half and writes `PLAN.md`. The build cell receives the build half with that `PLAN.md` and builds from it. The record keeps each cell's cycle time and cost, and the explainer's plan check measures the hand-off: how often the builder departed from the plan and which gaps it had to fill. The comparison can then ask whether a premium planner feeding a cheap builder beats a single premium cell on yield per dollar. Multi-cell lines are proposed, not specified.

## Containment

The rigs run in Docker with an internal network ([ADR-0006](decisions/ADR-0006-containment-docker-then-ax.md), proposed). Line G's rig runs on BladeRunner14, where its container and the model's share an internal network and nothing else, and dev reaches the laptop only through the forced command `af-remote` ([ADR-0014](decisions/ADR-0014-line-g-on-bladerunner.md)). Agent Substrate under AX adds gVisor or microVM sandboxes, egress policy, and credentials injected outside the sandbox, so a rig would hold no key at all. It also lacks a completion signal, ships no harness images and needs a large local stack (blogs note 05). AX joins as the containment comparison in week 2 once a half-day spike on dev.local passes:

1. `ax local start` comes up on dev.local, whose kernel must be 6.8 or later.
2. A `Task` runs Claude Code headless on a past puzzle from an image built on the default runner.
3. A `Gateway` admits only the LiteLLM host and injects the rig's proxy key, so the sandbox holds no credential.
4. The controller can tell the run finished and can read the workspace afterward.
5. A release build of a 2024 solution under gVisor takes no more than twice as long as in a plain container.

## Budget and credentials

The cap is the author's monthly Anthropic API credit of $200 ([ADR-0003](decisions/ADR-0003-api-keys-litellm-caps.md)). The factory runs no OpenAI models ([ADR-0012](decisions/ADR-0012-no-openai-models.md)). Local rigs cost GPU time and electricity, which the record tracks and no cap limits.

Anthropic's [monthly API credits](https://support.claude.com/en/articles/17154008-monthly-api-credits-for-max-ultra-and-team-plans) come with the Max plan ($100) and the Ultra plan ($200). They cover API use, including `claude -p` with an API key from the linked Console organization, are shared across that organization, and expire at the end of each billing cycle. When they run out, requests stop unless the organization holds purchased credits or has auto-reload on, so with neither the credit works as a hard cap.

Scott's Console organization, read on 2026-12-04: the Ultra credit of $200 is unspent and expires at 16:00 Pacific on 2026-12-18, when the next one is expected. Auto-reload is off. The organization also holds $34.50 of purchased credit, valid until 2027-04-20, which requests can draw on as well, so the organization on its own would stop at $234.50. The `agent-factory` workspace has a monthly spend limit of $200 with an email alert at $160, and that limit is the factory's hard cap. Console spend limits run by calendar month, so it holds all of December to $200 unless Scott raises it once the next credit arrives. At the limit, requests return HTTP 400 with a message that starts "You have reached your specified workspace API usage limits", and the controller treats that as a budget stop. The proxy's key is a personal key named `agent-factory-litellm`, scoped to that workspace and expiring on 2027-04-30. It lives in `~/.config/agent-factory/env` on dev.local, with its master copy in Bitwarden.

Every Claude rig uses an API key from a dedicated Console workspace, routed through the proxy. The [legal and compliance page](https://code.claude.com/docs/en/legal-and-compliance.md) reserves subscription OAuth for Anthropic's own applications, which rules it out for pi, and API keys everywhere keep the metering uniform. Claude Code runs as `claude -p --bare` with `ANTHROPIC_API_KEY`, since `--bare` reads no OAuth credentials.

| Level | Guardrail |
| --- | --- |
| Provider | The credit, with auto-reload off; the `agent-factory` workspace's $200 monthly limit, which also keeps the factory off the purchased $34.50 |
| Proxy | A LiteLLM budget for the Anthropic route and one per rig key |
| Controller | A token cap and a wall-clock limit per run |

The first allocation assumes about $1.60 per Opus 5.5 part in Rust: a run at list price ($4 input, $0.20 cached, $20 output per million tokens) reading 500,000 tokens, 80% of them cached, and writing 30,000 comes to $1.08, plus half again for compile-and-fix loops. Night two's numbers replace it.

| Item | Anthropic |
| --- | --- |
| Bootstrap build, fourteen issues (AI-018) | $60 to $120 estimated |
| Live runs, Opus rigs A and B, about 24 parts each | $77 |
| Live runs, a Haiku 5.5 rig | $1 |
| Week 2: OpenRig solo seats and the `starter` team on 8 parts | $51 |
| Metering checks and one API dry run per rig | $5 |
| Repeats, disagreements and the hardest days first | The remainder, about $66 before the bootstrap |

The validator seat runs Sonnet 5.5 at $2 input and $10 output per million tokens, and night two's numbers put its cost in the table. The bootstrap comes out of the repeats first and week 2 next. Ollama's cloud models get no budget until AI-012. Secondary sources say Ollama moved its cloud models to per-token pricing in 2026, and they disagree about the free tier, so [ollama.com/pricing](https://ollama.com/pricing) is the check before anything is enabled.

After night two the controller re-projects the month. If the projection passes 80% of the cap, repeats go first and the week-2 subset shrinks next. Claude Code's `total_cost_usd` and the proxy's cost are both estimates at list price, so the Console's billing and usage pages are the authority, and the record is reconciled against them weekly. The checks before the first API run are AI-003.

## Measures

The measures are fixed before December 1:

- success on each part, on the first attempt, and the number of submissions it took;
- the validator's suite against the accepted answer: whether it passed the right answer and blocked the wrong ones;
- wall time from the start of the run;
- tokens and cost;
- for the bootstrap, each build issue's wall time, tokens and cost, and how many times hasami sent it back.

Rust's compile-and-fix loop should spread success rates more than Python would, local models most of all. The trajectory measures separate the rigs that all pass: turns, tool calls, test runs, failed builds, failed attempts, and tokens spent on dead ends.

Each rig runs once live. After the event, each rig runs each part twice more as backfill if the budget allows, which gives three runs per rig and part.

Together the record and the data repo make a small evaluation suite that can be rerun at any time. The data repo keeps each day's text, input and accepted answers, so a rig that joins late runs the earlier days as a backfill, and a dry run tries a new harness or model on a past year without contacting AoC.

Once the first nights have produced data, one more build issue adds a comparison report to the `record` crate. It prints one table for each comparison in the rig line-up: the harness (A against B), the model (B against C), team against solo seat, and each rig that joins later against its pair. A table's rows are its rigs, and its columns are the parts solved, the parts solved on the first attempt, wrong submissions, and the median and spread across runs of cost, tokens, wall time and turns. A local model's cost is its GPU time, since the proxy prices it at nothing. Each table prints its number of parts and runs beside it: about 24 parts with up to three runs each show large differences, such as a local model failing whole days, and cannot rank two close rigs with confidence. Rows from past years' dry runs are kept apart and marked, since those puzzles sit in the models' training data. The report reads only the record and prints no puzzle text, input or answer, so its tables can go into the posts.

At the end of the event, a principles survey reads each rig's `principle` and `category` for each part from the record (Scott, 2026-12-05). It lists each day with the principle each rig named, marks where the rigs agreed and where they read the puzzle differently, and counts the parts in each category, so the event's puzzles can be surveyed by the computer-science and mathematical ideas behind them. Each rig's `PLAN.md` beside its code holds its design, and the explainer's `DECISION.md` holds the cues and the reasons the evidence supports. The book that the [Explainer](#explainer) writes is the survey's companion: a chapter per day teaching the principle and comparing the rigs' designs.

## Rules

- The [AoC FAQ](https://adventofcode.com/2025/about) asks that puzzle text and inputs stay out of repositories. Puzzle text, inputs, answers, rig tests built from the examples, the validator's suites, recorded pages and transcripts live only in the private data repo and its issues (ADR-0008). The solution code goes to the public repo: each passing solution's `src/`, once the day is over. This repo's `.gitignore` excludes `puzzle.md`, `input.txt`, the cache and run directories.
- The factory submits with an AoC account linked to hasami's GitHub account, which sits on no private leaderboard ([ADR-0004](decisions/ADR-0004-aoc-account-on-hasami.md)). The author's own account stays free for solving by hand, on its own inputs.
- `aoc-intake` fetches each page once, caches it, and identifies itself in the User-Agent, per the [subreddit's automation FAQ](https://www.reddit.com/r/adventofcode/wiki/faqs/automation).
- Smoke and functional tests run on dev-ai.local. The API rigs are the explicit request for cloud models, one API run per rig before the first live night confirms the metering, B-00 to B-47 ran on the credit (AI-018), and later builds run on Scott's Claude subscription (ADR-0013).
- Factory code follows red-green-refactor TDD and goes through branches and PRs. For a build the validator's acceptance tests must fail on the base commit before the solver starts: the factory enforced this for B-00 to B-47, and the Studio session enforces it from B-48.
- Harness, OpenRig, OpenClaw, LiteLLM and model versions stay pinned for the event.
- Secrets live in `~/.config/agent-factory/env` (mode 600) on the host that needs them, outside every checkout, with names listed in `.env.example`. The proxy on dev.local also loads `~/.config/llm/vllm.env`, the vLLM key's home on every host.

## Testing

Factory code is test-first with `cargo test`, and each component's section above lists the cases its acceptance tests must cover. Two rules pull against each other for the AoC client's fixtures. The verification-layers guideline wants fixtures recorded from real output, and the AoC FAQ wants puzzle text kept out of repositories. [ADR-0007](decisions/ADR-0007-aoc-fixtures-real-local-synthetic-committed.md) resolves the conflict. This repo commits synthetic pages with AoC's HTML structure. Pages recorded from 2023 and 2024 live in the private data repo's `fixtures/real/`, which the tests find through `AOC_DATA_DIR`. Tests that need them report loudly when the directory is missing, and never pass silently.

## Small classifiers, where they would help

Deterministic code handles everything that has a fixed answer: AoC responses, exit codes, build results and the feedback bounds. Three places have fuzzy text, where a small local classifier could earn a place later:

- **Failure triage.** The gate already knows whether a run failed to build, timed out or gave a wrong answer. A classifier could split wrong answers and give-ups by cause from the transcript: misread the puzzle, wrong algorithm, too slow, stuck in a compile loop. Its labels come from a fixed set. It reads untrusted transcripts, so it runs on dev or Studio with no credentials, and never inside an OpenClaw job.
- **Puzzle tagging.** Each day could be tagged by kind (grid, graph search, simulation, parsing, number theory, dynamic programming), so the posts can group results. Twelve days take minutes to tag by hand, so a classifier is worth it here only as a comparison against the hand tags.
- **A router rig.** A classifier reads each part and picks the model for it, and the result is set against the fixed-model rigs. That tests model routing for the guide.

The LEV notes in the blogs repo (`lev/` on branch `research/local-vlm-vla`) cover typed-decision classifiers run locally, and the `jevmock` tool there could be the first one tried.

## Build schedule

| Day | Work |
| --- | --- |
| Sun 11/29 | This plan; the checks before the bootstrap; stage 0 by hand (the proxy, the build image, the rig network, the seed on both hosts); B-00 through the seed loop |
| Mon 11/30 | B-01 to B-10 through the factory in dependency order, switching to the built controller and gate as each merges; the dry run on two past puzzles, from hasami's issue to its merged PR; one fetch test against AoC with the factory's cookie; armed by 21:00 Pacific, or the fallback under [Budget and fallback](#budget-and-fallback) |
| Tue 12/1 | First live night; B-11 once the night is over |

The dry runs use 2023 and 2024 puzzles from the author's `AdventOfCode` repo, whose 17 solutions are Rust crates. Running them gives known answers, so nothing is submitted. Past puzzles sit in the models' training data, so dry runs test the plumbing and say nothing about capability.

AoC 2025 ran 12 days, and the 2026 page gives only the December 1 unlock so far. If 2026 runs 25 days, the rig expansion stretches to match.

## Glossary

- **Line.** A rig: one route from the recipe to an answer, A to F, competing with the others on the same part.
- **Cell.** A seat on a line, which runs one machine on one or more of the recipe's operations. Every line has one cell today.
- **Machine.** A harness and a model, such as Claude Code on Opus 5.5 or Codex on GLM-5.4.
- **Recipe.** What to produce, in `prompts/recipe/`, the same bytes for every line: the plan operation in `plan.md` and the build operation in `build.md`.
- **Setup.** How a machine is prepared for the recipe: its harness adapter, its model adapter and its settings, in `prompts/harness/` and `prompts/model/`.
- **Routing.** The order in which a line's cells take the recipe's operations.
- **Work in progress.** `PLAN.md`, handed from the plan operation to the build operation.
- **Incoming inspection.** The validator's suite, copied from the puzzle's examples.
- **Final inspection.** The gate: the rebuild in a clean container, then AoC's verdict.
- **Process audit.** The explainer's plan check of each line's work against its plan.
- **Yield.** The share of parts a line gets accepted on its first submission.
- **Cycle time.** A run's wall time from start to answer.
