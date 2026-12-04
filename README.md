# agent-factory

A small software factory that solves Advent of Code 2026 puzzles with several agent rigs, each a harness paired with a model. It starts on December 1 with three rigs and grows during the event. The results feed a blog series that ends with a guide to getting started with software factories.

## How it works

1. An OpenClaw job on hasami fetches each night's puzzle at 00:02 EST, caches it, and opens an issue for each part in the private data repo.
2. dev.local polls those issues. A Rust controller runs every solver rig and a validator rig in their own containers, and a rig can reach only the LiteLLM proxy.
3. When an answer passes the validator's tests, dev comments its branch and commit on the issue. hasami rebuilds and runs it in its own container, submits it, and comments AoC's verdict. A rejection becomes new tests and a rerun.
4. Each accepted part ends with a merged PR in the data repo, and each day ends with a PR of the passing solutions and a scoreboard in the public repo. Every run leaves a record of time, tokens, cost and verdict.

## Layout

| Path | Contents |
| --- | --- |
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
