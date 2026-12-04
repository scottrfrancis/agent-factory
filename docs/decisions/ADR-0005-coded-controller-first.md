# ADR-0005: Run night one through a coded controller, and add OpenRig in week 2

- **Status:** Proposed
- **Date:** 2026-11-26
- **Deciders:** Scott Francis (pending, AI-004)
- **Related ADRs:** ADR-0006 (related)

## Context

Blogs note 04 found that published practice favors control flow, budgets and gates in code, with one fresh agent per stage, before adding a team orchestrator. Blogs note 03 found that OpenRig's agents run on the host, that its setup writes trust settings and hooks into `~/.claude.json` and `~/.codex/config.toml`, and that its unattended mode is seats in tmux panes with no one-command batch run. The guide needs a baseline to answer when a reader needs a framework at all. The author leaned toward OpenRig at the start of planning.

## Decision

We will run night one through a Rust controller that starts each run as a one-shot container, with starting a run behind a Strategy trait so a Docker runner and an AX runner are interchangeable. OpenRig joins in week 2, first with the same rigs as solo seats and then with its `starter` team against a solo seat.

## Consequences

- **Positive:** stage order and budgets are enforced by code from night one. Week 2 measures what OpenRig adds against a known baseline, including the orchestration tax.
- **Negative:** the controller is code to write and test before Monday. OpenRig's team features wait a week.
- **Neutral:** OpenRig is pinned for the event when it joins.

## Alternatives considered

- OpenRig from night one: brings team management the first week does not use, and runs agents on the host.
- Gas City: stronger on code-owned control flow than OpenRig, but heavier to run. Kept as a week-3 candidate.
