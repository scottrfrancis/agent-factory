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

## Layout

| Path | Contents |
| --- | --- |
| [`docs/floor.md`](docs/floor.md) | The factory floor: hosts, lines, one run and the vocabulary |
| [`docs/plan.md`](docs/plan.md) | The build plan |
| [`docs/decisions/`](docs/decisions/) | Architecture decision records |
| [`ACTION_ITEMS.md`](ACTION_ITEMS.md) | Open items |
| [`CLAUDE.md`](CLAUDE.md) | Instructions for agents working in this repo |
| `session-logs/` | Session logs and handoffs |
| [`2026/`](2026/) | Each finished day's code from every line, its redacted design files, run records without answers and scoreboard |
| [`crates/`](crates/) | The Rust workspace: the controller on dev, the gate, intake and publish helpers on hasami, and the alarms |
| [`config/`](config/) | Rig classes, rigs, roles, limits and line graphs, the proxy's models and the publish list |
| [`images/`](images/) | The containers the rigs and the builds run in |
| [`openclaw/`](openclaw/) | The hasami jobs, declared as code |

## Status

The factory has solved AoC 2026 since 2026-12-01. Lines A to F solve each part on the floor, with lines C and D taking turns on the local coder model ([ADR-0018](docs/decisions/ADR-0018-lines-c-and-d-alternate-on-coder.md)); the resting line reruns the day's parts once the floor is done. Line G runs only as evals ([ADR-0017](docs/decisions/ADR-0017-line-g-leaves-the-floor.md)). The factory built its first components through its own issue loop ([ADR-0011](docs/decisions/ADR-0011-factory-builds-itself.md)), and later builds run in a Claude Code session ([ADR-0013](docs/decisions/ADR-0013-builds-on-studio-subagents.md)). Puzzle text, inputs and answers stay in the private `agent-factory-data` repo ([ADR-0008](docs/decisions/ADR-0008-public-code-private-data.md)).

## License

MIT. See [`LICENSE`](LICENSE).

## Related

Research and the blog series: `/Volumes/workspace/blogs/agent-factory/`.
