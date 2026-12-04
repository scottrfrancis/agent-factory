# ADR-0008: Keep factory code in a public repo, and everything that quotes AoC in a private data repo

- **Status:** Accepted
- **Date:** 2026-11-29
- **Deciders:** Scott Francis (AI-002)
- **Related ADRs:** ADR-0001 (related), ADR-0004 (related), ADR-0007 (related)

## Context

The blog series will point readers at the factory's code, so the code should be public. The factory's working material quotes Advent of Code throughout:

- the day's puzzle text and input;
- the issue that queues the work;
- the rigs' tests, which are built from the puzzle's examples;
- the transcripts;
- recorded pages used as test fixtures.

The [AoC FAQ](https://adventofcode.com/2025/about) asks that people not put "parts of Advent of Code like the puzzle text or your inputs" in code repositories, which is about publishing them. Keeping all of it out of git makes the queue and the tests awkward. Answers belong to one account's input.

## Decision

We will keep two repositories on GitHub, both owned by Scott's personal account: `agent-factory`, which is public, and `agent-factory-data`, which is private. The public repo holds:

- the factory's code, images, configuration, task contract and OpenClaw job declarations;
- the docs and ADRs, and synthetic fixtures;
- each passing solution's `src/` once the day is over;
- scoreboards without answers.

A private data repo holds:

- the day's issue, puzzle text and input;
- the answers;
- the full rig crates, tests included;
- records with answers;
- recorded pages;
- transcripts, or pointers to them.

Of the factory's hosts, only hasami writes to either repo. hasami's GitHub account is a collaborator with write access on both.

## Consequences

- **Positive:** the issue queue can carry the whole puzzle, the client's tests can use real pages, and nothing AoC asks to keep back is published.
- **Negative:** publishing needs a filter that copies `src/` and strips answers, and that filter needs its own tests. Two repos mean two sets of permissions and backups. A fine-grained token cannot reach a repository where its account is only a collaborator, so hasami's account needs a classic `repo` token, which reaches every repository that account can, or a GitHub App installed on the two repos.
- **Neutral:** publishing rig C's outputs waits on AI-014, the Qwen licence question.

## Alternatives considered

- A GitHub organization that Scott owns, with hasami's account as a member: one fine-grained token would cover both repos. Scott chose his personal account.
- Both repos under hasami's account: one fine-grained token would cover them, and the public code would sit under the bot's name.
- The private repo as a bare repo on vault, with its issues as files: local-first, and the queue loses its GitHub issues and phone view.
- One public repo with all AoC material kept outside git: works, but the queue loses the puzzle and the tests lose real pages.
- One private repo: honors AoC, but the series has no public code to point at.
- Publishing full crates with their tests: puts the puzzle's examples in a public repo.
