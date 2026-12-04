# ADR-0009: Pass all work between hasami and dev.local through issues in the data repo

- **Status:** Accepted
- **Date:** 2026-11-29
- **Deciders:** Scott Francis
- **Related ADRs:** ADR-0001 (amends), ADR-0008 (related), ADR-0010 (related)

## Context

hasami fetches the puzzles and submits the answers, which makes it the factory's gateway and final validator. It acts on GitHub as the bot account `hasami-scootersoft`. The factory runs on dev.local under Scott's gh login. ADR-0001 had hasami push work orders to an `rrsync` inbox on dev over SSH and pull results from an outbox. ADR-0008 put both repos on GitHub under Scott's account, with the data repo private.

## Decision

We will pass all work between the two hosts through issues in `agent-factory-data`, and the hosts will not connect to each other.

1. hasami opens one issue per part, with the puzzle text and a link to the input committed in the repo.
2. dev polls the open issues, runs the factory, pushes each answer it is confident in to a branch, and comments the branch, the commit and the answer on the issue.
3. hasami polls the comments, rebuilds and runs the named commit, submits, and comments AoC's verdict.
4. On a rejection, the verdict carries AoC's feedback for dev to act on. On acceptance, hasami opens and merges a PR of the branch and opens the part 2 issue.

Each side reads only comments in a fixed format from the other side's account. On hasami a plain systemd timer does the polling with no model involved, and it triggers the gate's OpenClaw job only when a new result comment arrives.

## Consequences

- **Positive:** there is no SSH between the hosts and no inbox or outbox to run. The whole exchange for a part sits in one issue thread, with its history, readable from a phone.
- **Negative:** both hosts poll, so a result waits up to one polling interval, and GitHub's API limit of 5,000 requests an hour per account bounds the cadence. A GitHub outage stops the night. dev holds Scott's OAuth token, which reaches every repository he can, on the host where agent-written code runs. Issue bodies are capped at 65,536 characters, so the input stays a file in the repo.
- **Neutral:** the data-diode lists move into the parsers on each host, and those parsers need their own tests.

## Alternatives considered

- The SSH inbox and outbox of ADR-0001: no GitHub credential on dev, two channels to run, and no view from a phone.
- Results through GitHub with work orders over SSH: two channels for one exchange.
- A fine-grained token from Scott's account, limited to the two repos: the same flow with his other repositories out of reach. Scott chose his existing gh login.
