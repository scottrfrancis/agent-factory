# ADR-0007: Commit synthetic AoC fixtures here, and keep recorded pages in the private data repo

- **Status:** Proposed
- **Date:** 2026-11-26
- **Deciders:** Scott Francis (pending, AI-011)
- **Related ADRs:** ADR-0001 (related), ADR-0008 (related)

## Context

The AoC client in `aoc-intake` and `aoc-gate` parses puzzle pages, input responses and answer responses, so its tests need fixtures. `~/.claude/guidelines/verification-layers.md` asks that detector fixtures be real output, because hand-written fixtures can encode the author's assumptions and let a test pass that the real system would fail. The [AoC FAQ](https://adventofcode.com/2025/about) asks that puzzle text and inputs stay out of repositories, and real pages carry both. This repo is public (ADR-0008), so the two rules conflict here. `~/.claude/guidelines/rule-conflict-protocol.md` asks that the conflict be decided once and recorded.

## Decision

We will commit synthetic fixtures to this repo that copy the HTML structure of AoC pages and responses, with invented text. Pages recorded from the author's 2023 and 2024 accounts, and the first live responses in December, live in the private data repo's `fixtures/real/`. Tests find that directory through `AOC_DATA_DIR`. Tests that need recorded pages report loudly when it is missing, and never pass silently.

## Consequences

- **Positive:** the public repo honors the AoC FAQ, and the parser is still tested against real pages on every host that has the data repo checked out.
- **Negative:** a clone of the public repo alone tests only against synthetic pages. The synthetic fixtures can drift from AoC's real markup, and the recorded pages catch that only where they are present.
- **Neutral:** the first live responses are recorded into the data repo and checked against the synthetic fixtures. Each December the recorded pages are refreshed.

## Alternatives considered

- Real pages committed to the public repo: breaks the AoC FAQ.
- Synthetic fixtures only: the failure mode the verification-layers guideline warns against.
- Fetching live pages during tests: hits AoC's servers from every test run, against its automation guidance.
