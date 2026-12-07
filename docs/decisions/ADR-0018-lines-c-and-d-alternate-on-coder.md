# ADR-0018: Lines C and D alternate on Studio's coder, and the resting line reruns the day

- **Status:** Accepted
- **Date:** 2026-12-07
- **Deciders:** Scott
- **Related ADRs:** ADR-0015 (supersedes, for line C), ADR-0017 (related)

## Context

Lines C (pi) and D (Claude Code) both run on Studio's `coder` model server, and on day 7 they were two of the three lines that reached the 45-minute wall limit on part 2. ADR-0015 took line C out from day 8 to lighten `coder`. That ends the comparison of the two harnesses on the same model, which the series wants.

## Decision

We will run lines C and D on alternate days, one live line on `coder` a night (Scott, 2026-12-07): D on day 8 and the even days, C on day 9 and the odd days. Once the live day ends, the line that rested reruns that day's parts, limited to it (B-56), while `coder` is otherwise idle (Scott, 2026-12-07: "do the reruns"). The gate answers a rerun from its ledger and sends nothing to AoC. The swap is the line's key in dev's env file until B-65 lands, and `~/af/HOLD` after it.

## Consequences

- **Positive:** `coder` serves one line at a time, live or rerun, and both harnesses still solve every day's parts on the same model.
- **Negative:** the resting line never ships an answer, so its results count in the comparison but not in the day. Each night runs longer by up to two parts of reruns, which must end before the daytime evals take the controller.
- **Neutral:** the swap happens before each unlock, with the night's go.

## Alternatives considered

- Keep C out and D on: halves the harness comparison on `coder`.
- Run both live: the contention ADR-0015 removed.
