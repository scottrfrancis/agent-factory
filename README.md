# agent-factory

A small software factory that solves Advent of Code 2026 puzzles with several agent rigs, each a harness paired with a model. It starts on December 1 with three rigs and grows during the event. The results feed a blog series that ends with a guide to getting started with software factories.

## Results

<!-- scorecard:start -->
Through day 12, AoC accepted 23 of 24 parts; each cell holds the parts a line got right of the parts it ran.

| Day | rig-a | rig-b | rig-c | rig-d | rig-e | rig-f | rig-g | rig-h | rig-i |
| --- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| [1](2026/day-01/scoreboard.md) | 2/2 | 2/2 | 2/2 | 2/2 | 2/2 | 2/2 | 2/2 | 2/2 | 2/2 |
| [2](2026/day-02/scoreboard.md) | 2/2 | 2/2 | 2/2 | 2/2 | 2/2 | 2/2 | 2/2 | 2/2 | 1/1 |
| [3](2026/day-03/scoreboard.md) | 2/2 | 2/2 | 1/2 | 2/2 | 1/1 | 2/2 | 2/2 | 2/2 | 2/2 |
| [4](2026/day-04/scoreboard.md) | 2/2 | 2/2 | 2/2 | 2/2 | 2/2 | 2/2 | 2/2 | 2/2 | 2/2 |
| [5](2026/day-05/scoreboard.md) | 2/2 | 2/2 | 2/2 | 2/2 | 2/2 | 2/2 | 2/2 | 2/2 | 2/2 |
| [6](2026/day-06/scoreboard.md) | 2/2 | 2/2 | 2/2 | 1/2 | 1/1 | 1/1 | 1/1 | 2/2 | 2/2 |
| [7](2026/day-07/scoreboard.md) | 2/2 | 2/2 | 1/2 | 2/2 | 2/2 | 2/2 | 2/2 | 2/2 | 2/2 |
| [8](2026/day-08/scoreboard.md) | 2/2 | 2/2 | 1/2 | 2/2 | 2/2 | 2/2 | 2/2 | 2/2 | 1/1 |
| [9](2026/day-09/scoreboard.md) | 2/2 | 2/2 | 1/2 | 2/2 | 2/2 | 2/2 | 1/1 | 2/2 | 2/2 |
| [10](2026/day-10/scoreboard.md) | 2/2 | 2/2 | - | 2/2 | 1/2 | 1/2 | 1/1 | 1/1 | 2/2 |
| [11](2026/day-11/scoreboard.md) | 2/2 | 2/2 | 2/2 | 1/2 | 2/2 | 2/2 | 2/2 | 2/2 | 2/2 |
| [12](2026/day-12/scoreboard.md) | 1/1 | 1/1 | - | 1/1 | 1/1 | 1/1 | - | - | 1/1 |

Each line's runs, time, tokens and cost: [`2026/scoreboard.md`](2026/scoreboard.md).
<!-- scorecard:end -->

## How it works

[`docs/floor.md`](docs/floor.md) describes the factory floor, its lines and one run, with diagrams.

1. Intake on hasami fetches each night's puzzle once, caches it, and opens an issue for each part in the private data repo.
2. dev.local polls those issues. A Rust controller runs a validator unit and each live line's unit in their own containers, and a unit can reach only the LiteLLM proxy.
3. When two lines agree on an answer inside the bounds, dev comments it on the issue. hasami rebuilds and runs it in its own container, submits it, and comments AoC's verdict. A rejection becomes a new bound and a rerun.
4. Each accepted part ends with a merged PR in the data repo, and each day ends with a PR in the public repo of every line's code, its redacted design files and a scoreboard. Every run leaves a record of time, tokens, cost and verdict.

## Build your own

The factory's shape is in configuration and code you can read and copy:

- A line is a graph of sessions in a TOML file ([ADR-0020](docs/decisions/ADR-0020-lines-are-graphs-in-configuration.md)). [`config/graphs/`](config/graphs/) holds the graph lines.
- A rig class is a harness and a model with their setup ([ADR-0022](docs/decisions/ADR-0022-rig-classes-and-roles-in-configuration.md)). [`config/classes.toml`](config/classes.toml) holds the classes, and [`config/rigs.toml`](config/rigs.toml) the rigs, roles and limits.
- [`docs/floor.md`](docs/floor.md) describes the floor, its lines and one run.
- [`crates/controller`](crates/controller/) is the controller that seats the rigs and runs the graphs.

Which code is which. Generic parts would serve a factory that builds anything; Advent of Code parts serve the puzzles and would be replaced for other work.

| Path | Generic or AoC | What it is |
| --- | --- | --- |
| `crates/controller`: `runner.rs`, `remote.rs`, `af_remote.rs`, `detached.rs`, `tar.rs` | Generic | Running a seat in a container on dev, or on a remote host over a forced SSH command |
| `crates/controller`: `graph_run.rs`, and `crates/factory-core/src/graph.rs` | Generic | The graph executor and the graph format: nodes, kept files, conditions and bounds |
| `crates/controller`: `prompts.rs`, `equipment.rs`; `crates/factory-core`: `classes.rs`, `rigs.rs` | Generic | Prompt layers and their hashes, rig classes, rigs, roles and limits |
| `crates/controller`: `line_runner.rs`, `controls.rs`, `fill.rs`, `render.rs`, `hold.rs`; `crates/factory-core/src/line.rs` | Generic | Per-line backlogs, holds and controls |
| `crates/controller`: `stream.rs`, `usage.rs`, `transcript.rs`, `budget.rs`, `retry.rs` | Generic | Counters, tokens and cost from a harness's event stream, key budgets and retries |
| `crates/controller`: `tower.rs`, `probe.rs`, `mutation.rs`, `mutants_weekly.rs`, `weekly.rs`; `crates/factory-core`: `activity.rs`, `floor.rs`, `status.rs`, `mutants.rs` | Generic | The Control Tower's metrics, and the mutation runs |
| `crates/controller/src/delegate.rs` | Generic | A spool that lets an outside orchestrator hand a task to a worker seat |
| `crates/alarms`, `crates/poller`, `config/litellm.yaml`, `config/proxy-compose.yaml`, `config/alarms.toml` | Generic | Spend and run-time alarms, the pollers and the stop file, and the metering proxy |
| `crates/factory-core/src/record.rs`, `crates/controller/src/github.rs`, `crates/factory-core/src/thread.rs` | Mixed | The run record and the issue thread: the mechanism is general, and the fields and comment formats carry AoC's day, part and answer |
| `crates/controller`: `puzzle_pass.rs`, `part.rs`, `puzzle.rs` | AoC | The puzzle pass: one issue per puzzle part, rejected answers as bounds, and inspection of a single binary against the puzzle's examples |
| `crates/acceptance` | AoC | Suites built from puzzle examples, their runner and the answer bounds |
| `crates/aoc-intake`, `crates/aoc-gate`, `crates/aoc-client` | AoC | Intake of each part from AoC, and the gate that rebuilds a crate and submits its answer |
| `crates/aoc-publish`, `config/publish.toml` | AoC | Publishing each day's code, redacted design files, records and scoreboard |
| `crates/controller/src/explainer.rs` | AoC | The book chapter for each puzzle day |
| `config/classes.toml`, `config/rigs.toml`, `config/graphs/`, `prompts/harness/`, `prompts/model/` | Generic | The equipment and line shapes as configuration |
| `prompts/recipe/`, `prompts/user/` | Mixed | The recipe and user prompts: plan, build and review are general, and the text names the puzzle |
| `openclaw/`, `images/puzzle/` | AoC | The hasami jobs, and the rig image with the puzzles' vendored crates |

The factory is built for its author's hosts: dev.local runs the controller and the metering proxy, hasami runs intake and the gate under OpenClaw, and a laptop serves a local model. To run it elsewhere, expect to replace the host names, the proxy's setup and the gate, which talks to Advent of Code. A guide to running the smallest factory on one host is in progress. For a line that builds features rather than solving puzzles, [`config/examples/feature/`](config/examples/feature/) holds a sample graph, spec to acceptance tests to build to review, with its prompts and a note on what needs code before it runs end to end.

## Layout

| Path | Contents |
| --- | --- |
| [`docs/floor.md`](docs/floor.md) | The factory floor: hosts, lines, one run and the vocabulary |
| [`docs/plan.md`](docs/plan.md) | The build plan |
| [`docs/decisions/`](docs/decisions/) | Architecture decision records |
| [`docs/build-loop.md`](docs/build-loop.md) | How the factory's later components were built: the validator and solver subagent prompts each build used |
| [`ACTION_ITEMS.md`](ACTION_ITEMS.md) | Open items |
| [`CLAUDE.md`](CLAUDE.md) | Instructions for agents working in this repo |
| `session-logs/` | Session logs and handoffs |
| [`2026/`](2026/) | Each finished day's code from every line, its redacted design files, run records without answers and scoreboard |
| [`crates/`](crates/) | The Rust workspace: the controller on dev, the gate, intake and publish helpers on hasami, and the alarms |
| [`config/`](config/) | Rig classes, rigs, roles, limits and line graphs, the proxy's models and the publish list |
| [`images/`](images/) | The containers the rigs and the builds run in |
| [`openclaw/`](openclaw/) | The hasami jobs, declared as code |

## Status

AoC 2026 ran from December 1 to 12, and the event is over ([ADR-0025](docs/decisions/ADR-0025-the-event-ends-at-day-12-and-the-last-star-stays-unearned.md)). AoC accepted 23 of the 24 parts: both parts of days 1 to 11 and part 1 of day 12. Day 12's part 2 is AoC's closing star, a button rather than a puzzle, and it stays unearned, since pressing it would be a person's act and not the factory's. Nine lines, A to I, took part over the event, each a rig or a graph of rigs. Each finished day is published in [`2026/`](2026/) with every line's code, its redacted design files, run records without answers and a scoreboard, and the scorecard above covers all twelve days.

The factory built its first components through its own issue loop ([ADR-0011](docs/decisions/ADR-0011-factory-builds-itself.md)), and later builds run in a Claude Code session ([ADR-0013](docs/decisions/ADR-0013-builds-on-studio-subagents.md)). Puzzle text, inputs and answers stay in the private `agent-factory-data` repo ([ADR-0008](docs/decisions/ADR-0008-public-code-private-data.md)). Since the event, the factory runs experiments on the laptop's local model, outside the scorecard.

## License

MIT. See [`LICENSE`](LICENSE).

## Related

Research and the blog series: `/Volumes/workspace/blogs/agent-factory/`.
