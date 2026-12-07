# ADR-0017: Line G leaves the floor and runs the blog's evals on BladeRunner14

- **Status:** Accepted
- **Date:** 2026-12-07
- **Deciders:** Scott
- **Related ADRs:** ADR-0014 (related), ADR-0015 (supersedes)

## Context

ADR-0015 moved line G's model to dev-ai's `workhorse` from day 8, so G could finish hard parts inside the 45-minute wall limit. On workhorse G solved day 6 in 14 and 27 minutes, but its result then said little about the laptop. The blog series asks a different question of BladeRunner14: what a given amount of hardware can and cannot do. Scott chose to answer it with the factory's own puzzles as evals of the agent on the laptop, its model, harness and environment, run as reruns limited to rig G so nothing reaches AoC (Scott, 2026-12-07: "we are purely probing agent (model + harness + environment) on the bladerunner using the AoC suite as evals").

## Decision

We will take line G off the floor from day 8 and give BladeRunner14 to the blog's experiments (Scott, 2026-12-07: "hold G out of the floor"). G runs no live, backfill or dry-run part. It runs reruns limited to rig G on the laptop's own Qwen3.6-35B-A3B, one change at a time, as the blog session asks. Its seats never overlap a live day, since a G seat holds the controller's pass. Until B-65 lands, G is held by leaving `AF_REMOTE_HOST` out of dev's env file and released for each eval window; after it, by `~/af/HOLD`, which still seats a rerun limited to a held line.

## Consequences

- **Positive:** the laptop's results measure the laptop, with the harness and settings varied one at a time, and the floor's day no longer waits on G.
- **Negative:** the floor loses its seventh line and its only local-hardware line. The relay to workhorse stays on the laptop unused. Eval seats compete with the floor's reruns for the controller's passes in the daytime.
- **Neutral:** `config/rigs.toml` names the laptop's model for rig G once B-65 moves the tests off the live file; until then dev reads a local copy. B-65 and B-68 add the configuration and harnesses the evals need.

## Alternatives considered

- Keep G on the floor on workhorse: a seventh line on a shared GPU, measuring dev-ai rather than the laptop.
- Run the evals on a second controller: more moving parts for a few hours of seats a day.
