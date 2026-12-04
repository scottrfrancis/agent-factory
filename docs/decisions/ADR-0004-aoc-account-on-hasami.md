# ADR-0004: Submit with an AoC account linked to hasami's GitHub account

- **Status:** Accepted
- **Date:** 2026-11-26
- **Deciders:** Scott Francis
- **Related ADRs:** ADR-0001 (related)

## Context

AoC accepts each part once per account, so submission can judge only the first answer, and the gate scores every other rig locally once AoC has accepted one. A factory that submits at 00:05 EST would top any private leaderboard its account sits on. The author may want to solve some days by hand. AoC logins work through GitHub, and hasami has its own GitHub account. The AoC FAQ pages read for this plan say nothing about second accounts, and the global leaderboard has been removed.

## Decision

We will submit from an AoC account created by logging in with hasami's GitHub account, kept off every private leaderboard. Only the hasami helpers use its session cookie. The author's own account stays free for solving by hand.

## Consequences

- **Positive:** the factory displaces nobody on any leaderboard. A human baseline is possible on the author's own account.
- **Negative:** the factory and the author get different inputs, so hand-solved results compare on different data. The session cookie expires, so `aoc-intake` must detect the logged-out page and alert.
- **Neutral:** the author logs in once and saves the cookie on hasami (AI-001).

## Alternatives considered

- The author's own account: tops any private leaderboard it sits on, and uses up the author's own chance to solve.
- No submission at all: loses AoC's answer check, which is the factory's holdout.
