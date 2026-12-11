# agent-factory

A small software factory that solves Advent of Code 2026 puzzles with several agent rigs, each a harness paired with a model. It starts on December 1 with three rigs and grows during the event. The results feed a blog series that ends with a guide to getting started with software factories.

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

The proposed code layout (`crates/`, `images/`, `config/`, `contract/`, `openclaw/`) is in the plan.

## Status

The factory builds itself first: a hand-built seed runs build issues for its own components through the same issue loop the puzzles use, and the components replace the seed as they merge (ADR-0011). The first live night is 2026-12-01. The repo lives on GitHub as `agent-factory` under Scott's personal account, with the private `agent-factory-data` beside it (ADR-0008).

## License

MIT. See [`LICENSE`](LICENSE).

## Related

Research and the blog series: `/Volumes/workspace/blogs/agent-factory/`.
