# ADR-0024: Line I runs line B's graph on Codex, and line B goes down

- Status: Accepted
- Date: 2026-12-11
- Deciders: Scott
- Related ADRs: ADR-0016 (related), ADR-0020 (related), ADR-0022 (related), ADR-0023 (related)

## Context

Line B is a plan, build and review graph (ADR-0020, `config/graphs/b.toml`): omp on Opus 5.5 plans, omp on Haiku 5.5 builds, and Codex on dev-ai's `workhorse` reviews, with one rework loop from the review back to the build. Scott asked for the same graph with Codex in place of omp, and for line B to go down (2026-12-11: "clone line B to I and use codex instead of claude code. down line B", then "i meant use codex instead of OMP in line I").

Codex already runs on the floor: line F on GLM-5.4 and line B's reviewer on `workhorse`, both through the proxy's Responses API. It has not run Anthropic's models there before, so the proxy translates Codex's Responses requests for Opus and Haiku for the first time on line I.

## Decision

We will add line I, `rig-i = { graph = "i" }`. Its graph, `config/graphs/i.toml`, is line B's with two classes changed: the planner is `codex-opus` and the builder `codex-haiku`, Codex on line B's models; the reviewer stays `codex-workhorse`; every edge, the rework loop and what each step keeps are line B's.

- Line I takes line B's place on the floor. Line B goes down on dev as a resting coder line does: its key `LITELLM_KEY_RIG_B` is commented out in dev's env file, so B is a line that could not start and its history stays as it is. Restoring the key brings B back.
- Line I has its own proxy key, `rig-i`, for Opus 5.5, Haiku 5.5, `workhorse` and `smoke-local`, with a $30 budget to start, which Scott can raise as the other keys' caps are.
- Line I is published like every line (ADR-0016): `config/publish.toml` names `rig-i`.

## Consequences

- Positive: line B against line I measures the harness on one graph with the same models, as line H does against line G on the laptop (ADR-0023).
- Negative: the two lines overlap on no day until one of them reruns the other's days, since B stops at day 11 and I starts at day 12. Codex on Anthropic's models is untried in this factory, so line I's first run is also its first test.
- Neutral: the scorecard (B-95) shows line I from its first row, and line B's column keeps days 1 to 11.

## Alternatives considered

- Switch line B's planner and builder to Codex in place: line B's history would then mix two harnesses.
- Keep line B running beside line I: two Opus-planned lines on every part, at about twice the spend of one.
