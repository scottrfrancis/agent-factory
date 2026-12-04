# ADR-0001: Run input and output on hasami through OpenClaw, and the work on dev.local

- **Status:** Accepted; the channel between hasami and dev, and dev's GitHub credential, are amended by ADR-0009
- **Date:** 2026-11-26
- **Deciders:** Scott Francis
- **Related ADRs:** ADR-0004 (related)

## Context

The factory needs an AoC session cookie to fetch puzzles and submit answers, and a GitHub credential to open issues and PRs. Neither should sit where the rigs run, since the rigs execute code written by agents. Input and output are necessary for the factory but are not what the series studies. hasami already runs scheduled OpenClaw jobs, and its GitHub account can act as the factory's identity. OpenClaw runs with `security: full` and `ask: off`, an unrestricted shell as `scott`. Local models copy numbers wrongly in unattended cron jobs, measured at 15% correct before deterministic helpers took over (`~/.claude/guidelines/ai-cron-tool-delegation.md`), and they sometimes skip a run.

## Decision

We will run intake, dispatch, the gate, submission and publishing as OpenClaw cron jobs on hasami, each of which runs one deterministic Rust helper that takes no free arguments. We will run the controller, the rigs and the LiteLLM proxy on dev.local. hasami opens every connection between the two hosts, through an inbox and an outbox on dev reached by a key restricted to `rrsync`. The model never handles an answer, a day number or a date, never reads puzzle text or rig output, and only writes prose around the helpers' output. A systemd timer outside OpenClaw watches for the night's issue.

## Consequences

- **Positive:** dev holds no AoC or GitHub credential. The gate rebuilds on a different host from the builders, so it is independent of them. The factory reuses a runtime the author already operates, and the series gets a measured answer on how dependable an agent runtime is as a scheduler.
- **Negative:** OpenClaw can read the cookie and the token, so both are kept low-value on purpose. OpenClaw's turns share dev-ai's GPU with the local rig. A skipped OpenClaw run delays a night until the watchdog alerts.
- **Neutral:** every helper must be idempotent and print only validated fields. The jobs are declared as code and applied with `openclaw-cron-apply`.

## Alternatives considered

- systemd timers and scripts on hasami, under a dedicated user: works, but adds a second runtime to operate on hasami. Dropped to keep input and output simple.
- Everything on dev.local: puts the AoC cookie and the GitHub token on the host where agent-written code runs.
- n8n for intake: kept as the week-2 comparison.
