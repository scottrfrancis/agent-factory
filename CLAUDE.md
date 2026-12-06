# CLAUDE.md

## Role

You are building and operating a small software factory that solves Advent of Code 2026 puzzles with several agent rigs, checks their answers independently, and records the time, tokens and cost of every run. Work as a careful engineer: tests first, small PRs, measured claims.

## Scope

This repo holds the work: code, images, configuration, OpenClaw job declarations, run records and the decisions behind them. Research, discussion and the blog series live in the blogs repo at `/Volumes/workspace/blogs/agent-factory/`. Read there for background (notes 00 to 05, the series plan in `plans/aoc-series.md`); write factory work here.

## Start here

- [`docs/plan.md`](docs/plan.md): the build plan, with hosts, the issue thread, the bootstrap and its build issues, components, rigs, containment, budget, rules and the build schedule.
- [`docs/decisions/`](docs/decisions/): ADRs, in the format of `~/.claude/guidelines/adr.md`.
- [`ACTION_ITEMS.md`](ACTION_ITEMS.md): Scott's open items, announced to Beaufort under project `agent-factory` with ids `AI-NNN`. When an item changes, update Beaufort in the same session (`todo_update`, `todo_close`), per `~/.claude/guidelines/beaufort-todo-announcements.md`.

## Rules

- TDD. Red-green-refactor for all factory code, per `~/.claude/guidelines/testing.md`. `cargo test` is the test runner.
- Branches and PRs. Never commit to `main`. Use `<type>/<slug>` branches and Conventional Commits, per `~/.claude/guidelines/git-workflow.md`.
- Builds. Each component is specified in a section of `docs/plan.md` and numbered B-NN. B-00 to B-47 ran through the factory's own build loop (ADR-0011). From B-48 a Claude Code session on Studio builds them under Scott's subscription, with a validator subagent and a solver subagent, tests them on dev in the toolchain container, and deploys to dev and hasami (ADR-0013). The validator's acceptance tests must fail on the base commit, and a solver must not edit them. For a build, this file is the solver's contract: stay in the workspace, build offline with the vendored dependency set, and stop when `cargo test --offline` passes for the whole workspace on dev. A build may not touch `docs/`, `seed/`, `images/`, `prompts/`, `.github/`, `CLAUDE.md`, `AGENTS.md`, `.gitignore`, `config/litellm.yaml` or `config/proxy-compose.yaml`, and may not change, delete or rename a test file that already exists: the branch is rejected as `out-of-scope`. Note anything the plan should say in your final message instead.
- Spend gate. Smoke and functional tests use `dev-ai.local`. Through the proxy, cloud models run only for the live API rigs, the puzzle validator, the explainer and the metering checks the plan names. B-00 to B-47 ran on the credit through the proxy (AI-018); later builds run on Scott's Claude subscription in a Studio session (ADR-0013). The caps are in ADR-0003.
- AoC rules. Puzzle text, inputs, answers and tests built from the puzzle's examples live only in the private `agent-factory-data` repo and its issues, because the rigs need the puzzle text to solve it. Solution code goes to the public `agent-factory` repo, and none of the private material enters it, its issues or its PR text (ADR-0008, ADR-0009). Fetch once, cache, identify the tool in the User-Agent. Only the hasami helpers hold the AoC session cookie.
- The hasami side. OpenClaw jobs each run one Rust helper. The model never handles an answer, a day number or a date, and never reads puzzle text or rig output. Helpers take no free arguments, print only validated fields, and are idempotent. See ADR-0001.
- Rigs. No rig holds an AoC cookie or a GitHub token, and every harness's web tools are off. The only host a rig can reach is the LiteLLM proxy, except line G's rig on BladeRunner14, whose only host is the model server on its own internal network (ADR-0014).
- Secrets. In `~/.config/agent-factory/env` (mode 600) on the host that needs them, outside every checkout, with names in `.env.example`. Never write real values into tracked files.
- Pins. Harness, OpenRig, OpenClaw, LiteLLM and model versions stay pinned for the event. Record every version in the run record.
- Environments. Develop on Studio. Deploy the controller, rigs and proxy to dev.local, and the helpers and OpenClaw jobs to hasami. Before changing a service on either host, check the ops knowledge base (`kb-mcp`, or `/Volumes/workspace/okf-knowledge`).
- Patterns. Name the pattern you apply (for example, the runner is a Strategy; the issue-thread parsers on both hosts follow data-diode list control; the solvers and the validator are N-version programming with an acceptance test).

## Writing

Follow `~/.claude/guidelines/prose-style.md` for every document, commit body and PR description: plain register, no em-dashes, documents state what is.

## Sessions

Session logs and handoffs go in `session-logs/`, with YAML frontmatter that includes `tool:`.
